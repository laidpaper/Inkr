//! The saved session: the tabs of every open window, written to the database shortly after they
//! change and when the last window closes, and read back at the next start.

use std::time::Duration;

use gpui::{App, AppContext as _, Context, Entity, Global};
use inkr_core::{SessionSnapshot, StartupChoice, WindowSnapshot};
use inkr_storage::queries;

use crate::{app_windows, browser_window::BrowserWindow, data, profile, settings};

/// The key in the database's key-value table.
const SESSION_KEY: &str = "session";
/// A crash loses at most this much.
const SAVE_DELAY: Duration = Duration::from_secs(2);

/// What the windows have reported, in the order they opened.
pub struct Session {
    windows: Vec<(u64, WindowSnapshot)>,
    save_pending: bool,
}

struct Handle(Entity<Session>);

impl Global for Handle {}

pub fn init(cx: &mut App) {
    let model = cx.new(|_| Session {
        windows: Vec::new(),
        save_pending: false,
    });
    cx.set_global(Handle(model));
}

pub fn model(cx: &App) -> Entity<Session> {
    cx.global::<Handle>().0.clone()
}

impl Session {
    /// A window's tabs changed (`None`: it has nothing worth saving, such as a blank tab).
    pub fn update_window(
        &mut self,
        id: u64,
        snapshot: Option<WindowSnapshot>,
        cx: &mut Context<Self>,
    ) {
        let position = self.windows.iter().position(|(known, _)| *known == id);
        match (position, snapshot) {
            (Some(at), Some(snapshot)) => self.windows[at].1 = snapshot,
            (None, Some(snapshot)) => self.windows.push((id, snapshot)),
            (Some(at), None) => {
                self.windows.remove(at);
            }
            (None, None) => return,
        }
        self.save_soon(cx);
    }

    /// A window is closing. The last one stays in the saved session (that is what the next start
    /// brings back), written at once; the others leave it.
    pub fn window_closing(&mut self, id: u64, last: bool, cx: &mut Context<Self>) {
        if last {
            self.save_now(cx);
        } else {
            self.windows.retain(|(known, _)| *known != id);
            self.save_soon(cx);
        }
    }

    /// Writes every open window now: the browser is about to restart to update (ADR-014), so all
    /// of them come back, not only the last to close.
    pub fn save_all(&mut self, cx: &mut Context<Self>) {
        self.save_now(cx);
    }

    fn save_soon(&mut self, cx: &mut Context<Self>) {
        if self.save_pending {
            return;
        }
        self.save_pending = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                this.save_pending = false;
                this.save_now(cx);
            });
        })
        .detach();
    }

    fn save_now(&self, cx: &mut Context<Self>) {
        // A private run, or a second process of the profile, leaves the saved session alone.
        if !profile::keeps_session(cx) {
            return;
        }
        let storage = data::storage(cx);
        if self.windows.is_empty() {
            storage.run(|conn| queries::kv_delete(conn, SESSION_KEY));
            return;
        }
        let json =
            SessionSnapshot::new(self.windows.iter().map(|(_, w)| w.clone()).collect()).to_json();
        storage.run(move |conn| queries::kv_set(conn, SESSION_KEY, &json));
    }
}

/// How a window starts.
pub enum Startup {
    /// A new tab.
    Blank,
    /// The first window of a run: it shows chrome only until the saved session has been read,
    /// then restores it (or opens a new tab).
    AwaitSession,
    /// These tabs.
    Restore(WindowSnapshot),
}

/// Reads the saved session and brings it back: the first window (already open, waiting) gets the
/// first saved window, more windows open for the others. With nothing to restore, or the startup
/// setting at "new tab", the first window just opens a new tab.
pub fn restore_on_startup(cx: &mut App, addresses: Vec<String>) {
    let chosen = settings::get(cx);
    let reply = data::storage(cx).call(|conn| queries::kv_get(conn, SESSION_KEY));
    cx.spawn(async move |cx| {
        let saved = match reply.await {
            Ok(Some(json)) if chosen.startup == StartupChoice::Restore => {
                SessionSnapshot::from_json(&json)
            }
            Ok(_) => None,
            Err(e) => {
                tracing::warn!(error = %e, "could not read the saved session");
                None
            }
        };
        let _ = cx.update(|cx| {
            let mut windows = saved.map(|s| s.windows).unwrap_or_default().into_iter();
            // Whichever window is open now is the one that was waiting.
            let Some(first) = app_windows::browser_windows(cx).into_iter().next() else {
                return;
            };
            let first_snapshot = windows.next();
            tracing::info!(restoring = first_snapshot.is_some(), "session read");
            let _ = first.update(cx, |root, window, cx| {
                if let Ok(view) = root.view().clone().downcast::<BrowserWindow>() {
                    view.update(cx, |view, cx| {
                        view.finish_startup(first_snapshot, window, cx);
                        if chosen.startup == StartupChoice::Homepage {
                            view.go_home(window, cx);
                        }
                        view.open_addresses(&addresses, window, cx);
                    });
                }
            });
            for (index, snapshot) in windows.enumerate() {
                let bounds = app_windows::cascaded_n(cx, index + 1);
                if let Err(e) = app_windows::open(cx, Some(bounds), Startup::Restore(snapshot)) {
                    tracing::error!(error = %e, "failed to restore a window");
                }
            }
        });
    })
    .detach();
}
