//! The list of downloads every window shows (ADR-011): what is running and what ran before, kept in
//! the database except in a private window.

use std::path::{Path, PathBuf};

use gpui::{App, AppContext as _, Context, Entity, Global};
use inkr_core::{DownloadEvent, DownloadId, DownloadItem, DownloadState};
use inkr_storage::{queries, DownloadRecord};

use crate::{data, profile, settings};

/// Set to "1" when the user wants to be asked where each download goes.
const ASK_KEY: &str = "ask_download_location";
/// How many past downloads are shown.
const LIMIT: usize = 200;

pub struct Downloads {
    /// Newest first.
    items: Vec<DownloadItem>,
    ask: bool,
    /// The download the bar below the page shows; `None` once the bar was closed.
    in_bar: Option<i64>,
    last_key: i64,
}

struct Handle(Entity<Downloads>);

impl Global for Handle {}

/// Creates the model and reads the past downloads. Call once, after [`profile::init`].
pub fn init(cx: &mut App) {
    // Only the profile's first process knows that nobody else is still downloading.
    let tidy = profile::keeps_session(cx);
    let reply = data::storage(cx).call(move |conn| {
        if tidy {
            queries::download_mark_abandoned(conn)?;
        }
        Ok((
            queries::download_list(conn, LIMIT)?,
            queries::kv_get(conn, ASK_KEY)?,
        ))
    });
    let private = profile::is_private();
    let model = cx.new(|cx| {
        cx.spawn(async move |this, cx| match reply.await {
            Ok((records, ask)) => {
                let _ = this.update(cx, |this: &mut Downloads, cx| {
                    this.ask = ask.as_deref() == Some("1");
                    // A private window starts with an empty list.
                    if !private {
                        this.items.extend(records.into_iter().map(from_record));
                    }
                    cx.notify();
                });
            }
            Err(e) => tracing::warn!(error = %e, "could not read the downloads"),
        })
        .detach();
        Downloads {
            items: Vec::new(),
            ask: false,
            in_bar: None,
            last_key: 0,
        }
    });
    cx.set_global(Handle(model));
}

/// The app's model.
pub fn model(cx: &App) -> Entity<Downloads> {
    cx.global::<Handle>().0.clone()
}

/// Where downloads go: the folder chosen in the settings, else the system's. A scripted run names
/// its own.
pub fn folder(cx: &App) -> Option<PathBuf> {
    #[cfg(any(debug_assertions, feature = "test-hook"))]
    if let Some(dir) = std::env::var_os("INKR_DOWNLOAD_DIR") {
        return Some(dir.into());
    }
    settings::get(cx)
        .download_folder
        .map(PathBuf::from)
        .or_else(dirs::download_dir)
}

fn from_record(r: DownloadRecord) -> DownloadItem {
    DownloadItem {
        key: r.key,
        engine: None,
        url: r.url,
        path: PathBuf::from(r.path),
        total: r.total.and_then(|t| u64::try_from(t).ok()),
        received: u64::try_from(r.received).unwrap_or(0),
        seconds_left: None,
        state: DownloadState::from_stored(&r.state),
        can_resume: false,
        started_at: r.started_at,
    }
}

fn to_record(d: &DownloadItem) -> DownloadRecord {
    let signed = |n: u64| i64::try_from(n).unwrap_or(i64::MAX);
    DownloadRecord {
        key: d.key,
        url: d.url.clone(),
        path: d.path.to_string_lossy().into_owned(),
        total: d.total.map(signed),
        received: signed(d.received),
        state: d.state.as_str().to_owned(),
        started_at: d.started_at,
    }
}

fn save(item: &DownloadItem, cx: &App) {
    if profile::is_private() {
        return;
    }
    let record = to_record(item);
    data::storage(cx).run(move |conn| queries::download_save(conn, &record));
}

impl Downloads {
    pub fn items(&self) -> &[DownloadItem] {
        &self.items
    }

    pub fn item(&self, key: i64) -> Option<&DownloadItem> {
        self.items.iter().find(|d| d.key == key)
    }

    /// Whether a download that is still going writes to `path`.
    pub fn claims(&self, path: &Path) -> bool {
        self.items
            .iter()
            .any(|d| d.state.is_active() && d.path == path)
    }

    /// The download the bar shows, and how many others are still going.
    pub fn bar(&self) -> Option<(&DownloadItem, usize)> {
        let shown = self.item(self.in_bar?)?;
        let others = self
            .items
            .iter()
            .filter(|d| d.key != shown.key && d.state.is_active())
            .count();
        Some((shown, others))
    }

    pub fn close_bar(&mut self, cx: &mut Context<Self>) {
        self.in_bar = None;
        cx.notify();
    }

    /// A download was given a place and is running.
    pub fn begin(
        &mut self,
        id: DownloadId,
        url: String,
        path: PathBuf,
        total: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        let now = data::now_ms();
        // Unique also for downloads started within one millisecond.
        self.last_key = (self.last_key + 1).max(now * 1000);
        let item = DownloadItem {
            key: self.last_key,
            engine: Some(id),
            url,
            path,
            total,
            received: 0,
            seconds_left: None,
            state: DownloadState::Running,
            can_resume: false,
            started_at: now,
        };
        tracing::info!(id = id.0, path = %item.path.display(), "download started");
        save(&item, cx);
        self.in_bar = Some(item.key);
        self.items.insert(0, item);
        cx.notify();
    }

    /// The engine reported on a download.
    pub fn report(&mut self, id: DownloadId, event: &DownloadEvent, cx: &mut Context<Self>) {
        let Some(item) = self.items.iter_mut().find(|d| d.engine == Some(id)) else {
            return;
        };
        if item.apply(event) {
            tracing::info!(
                id = id.0,
                state = item.state.as_str(),
                received = item.received,
                "download changed"
            );
            if !item.state.is_active() && !item.can_resume {
                item.engine = None;
            }
            save(item, cx);
        }
        cx.notify();
    }

    /// The pages behind these downloads are gone with their window: they will not finish.
    pub fn abandon(&mut self, ids: &[DownloadId], cx: &mut Context<Self>) {
        for item in &mut self.items {
            if item.engine.is_some_and(|id| ids.contains(&id)) {
                item.engine = None;
                item.can_resume = false;
                if item.state.is_active() {
                    item.state = DownloadState::Interrupted;
                    save(item, cx);
                }
            }
        }
        cx.notify();
    }

    /// Takes a download that is not running off the list. The file stays.
    pub fn remove(&mut self, key: i64, cx: &mut Context<Self>) {
        if self.item(key).is_none_or(|d| d.state.is_active()) {
            return;
        }
        self.items.retain(|d| d.key != key);
        if !profile::is_private() {
            data::storage(cx).run(move |conn| queries::download_delete(conn, key));
        }
        cx.notify();
    }

    /// Forgets the finished downloads started since `from` (unix ms).
    pub fn clear_since(&mut self, from: i64, cx: &mut Context<Self>) {
        self.items
            .retain(|d| d.state.is_active() || d.started_at < from);
        if !profile::is_private() {
            data::storage(cx).run(move |conn| queries::download_clear_range(conn, from, i64::MAX));
        }
        cx.notify();
    }

    pub fn asks_where(&self) -> bool {
        self.ask
    }

    pub fn set_asks_where(&mut self, ask: bool, cx: &mut Context<Self>) {
        self.ask = ask;
        if !profile::is_private() {
            data::storage(cx)
                .run(move |conn| queries::kv_set(conn, ASK_KEY, if ask { "1" } else { "0" }));
        }
        cx.notify();
    }
}
