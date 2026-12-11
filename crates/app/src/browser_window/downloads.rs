//! This window's part in downloads: deciding where a new one goes, keeping its tab alive, and the
//! bar and page that show them.

use std::path::{Path, PathBuf};

use gpui::{AnyElement, Context, IntoElement as _, Window};
use inkr_core::{free_path, DownloadControl, DownloadEvent, DownloadId, InternalPage, TabId};
use inkr_engine::downloads as engine;
use inkr_ui::download_bar::{DownloadAction, DownloadBar};

use super::BrowserWindow;
use crate::downloads;

impl BrowserWindow {
    pub(super) fn on_download_event(
        &mut self,
        tab: TabId,
        id: DownloadId,
        event: DownloadEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            DownloadEvent::Starting {
                url,
                suggested_path,
                total,
            } => self.place_download(tab, id, url, &suggested_path, total, window, cx),
            event => {
                downloads::model(cx).update(cx, |m, cx| m.report(id, &event, cx));
                if matches!(event, DownloadEvent::State { state, .. } if !state.is_active()) {
                    self.running_downloads.retain(|(_, d)| *d != id);
                    self.update_busy(tab);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn place_download(
        &mut self,
        tab: TabId,
        id: DownloadId,
        url: String,
        suggested: &Path,
        total: Option<u64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = suggested
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let Some(folder) = downloads::folder(cx) else {
            tracing::warn!("there is no Downloads folder; the engine's choice is used");
            self.start_download(tab, id, url.clone(), suggested.to_owned(), total, cx);
            self.close_if_only_download(tab, &url, window, cx);
            return;
        };
        let model = downloads::model(cx);
        let path = free_path(&folder, &name, |p| p.exists() || model.read(cx).claims(p));
        if !model.read(cx).asks_where() {
            self.start_download(tab, id, url.clone(), path, total, cx);
            self.close_if_only_download(tab, &url, window, cx);
            return;
        }
        let suggested_name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        let answer = cx.prompt_for_new_path(&folder, suggested_name.as_deref());
        // The page waits for the answer, so it must stay alive meanwhile.
        self.running_downloads.push((tab, id));
        self.update_busy(tab);
        cx.spawn_in(window, async move |this, cx| {
            let chosen: Option<PathBuf> = match answer.await {
                Ok(Ok(chosen)) => chosen,
                Ok(Err(e)) => {
                    tracing::warn!(error = %e, "the save dialog failed");
                    None
                }
                Err(_) => None,
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.running_downloads.retain(|(_, d)| *d != id);
                match chosen {
                    Some(path) => this.start_download(tab, id, url.clone(), path, total, cx),
                    None => {
                        tracing::info!(id = id.0, "download not wanted");
                        engine::decide(id, None);
                        this.update_busy(tab);
                    }
                }
                this.close_if_only_download(tab, &url, window, cx);
            });
        })
        .detach();
    }

    fn start_download(
        &mut self,
        tab: TabId,
        id: DownloadId,
        url: String,
        path: PathBuf,
        total: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        downloads::model(cx).update(cx, |m, cx| m.begin(id, url, path.clone(), total, cx));
        self.running_downloads.push((tab, id));
        self.update_busy(tab);
        engine::decide(id, Some(&path));
        cx.notify();
    }

    /// Closes a tab a page opened (`target=_blank`) if all it did was start this download: the
    /// download goes on, its page kept out of sight until it is over (P7 findings).
    fn close_if_only_download(
        &mut self,
        tab: TabId,
        url: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.opened_by_pages.remove(&tab) {
            return;
        }
        if self
            .state
            .tab(tab)
            .is_some_and(|t| t.shows_only_download(url))
        {
            tracing::info!(?tab, "closing the tab a download left empty");
            self.close_tab(tab, window, cx);
        }
    }

    /// A tab with a download or a question under way is neither suspended nor discarded.
    pub(super) fn update_busy(&mut self, tab: TabId) {
        let busy = self.running_downloads.iter().any(|(t, _)| *t == tab)
            || self.asks.iter().any(|a| a.tab == tab)
            || self.sign_ins.iter().any(|s| s.tab == tab);
        if let Some(t) = self.state.tab_mut(tab) {
            t.busy = busy;
        }
    }

    /// The window is closing: its pages go, and their downloads with them.
    pub(super) fn abandon_downloads(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<DownloadId> = self.running_downloads.drain(..).map(|(_, d)| d).collect();
        if ids.is_empty() {
            return;
        }
        for id in &ids {
            engine::decide(*id, None);
            engine::control(*id, DownloadControl::Cancel);
        }
        downloads::model(cx).update(cx, |m, cx| m.abandon(&ids, cx));
    }

    pub(super) fn download_action(
        &mut self,
        action: DownloadAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let model = downloads::model(cx);
        let found = |key: i64| model.read(cx).item(key).map(|d| (d.engine, d.path.clone()));
        tracing::debug!(?action, "download action");
        match action {
            DownloadAction::Control(key, control) => {
                if let Some((Some(id), _)) = found(key) {
                    engine::control(id, control);
                }
            }
            DownloadAction::Open(key) => {
                if let Some((_, path)) = found(key) {
                    open(&path, cx);
                }
            }
            DownloadAction::Reveal(key) => {
                if let Some((_, path)) = found(key) {
                    reveal(&path, cx);
                }
            }
            DownloadAction::Remove(key) => model.update(cx, |m, cx| m.remove(key, cx)),
            DownloadAction::ClearFinished => model.update(cx, |m, cx| m.clear_since(i64::MIN, cx)),
            DownloadAction::ShowAll => self.open_internal(InternalPage::Downloads, window, cx),
            DownloadAction::CloseBar => model.update(cx, |m, cx| m.close_bar(cx)),
        }
    }

    /// The bar below the page, while there is something to show.
    pub(super) fn download_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        // The page of downloads shows all of it already.
        if self
            .state
            .active_tab()
            .is_some_and(|t| inkr_core::internal_page(&t.url) == Some(InternalPage::Downloads))
        {
            return None;
        }
        let view = cx.entity();
        let (item, others) = downloads::model(cx)
            .read(cx)
            .bar()
            .map(|(item, others)| (item.clone(), others))?;
        Some(
            DownloadBar {
                item,
                others,
                on_action: std::rc::Rc::new(move |action, window, cx| {
                    view.update(cx, |this, cx| this.download_action(action, window, cx))
                }),
            }
            .into_any_element(),
        )
    }

    pub(super) fn refresh_downloads_page(&mut self, cx: &mut Context<Self>) {
        let items = downloads::model(cx).read(cx).items().to_vec();
        self.downloads_page
            .update(cx, |page, cx| page.set_items(items, cx));
    }
}

/// Opens a downloaded file with whatever the system opens it with.
fn open(path: &Path, cx: &mut Context<BrowserWindow>) {
    if !path.is_file() {
        tracing::info!(path = %path.display(), "the downloaded file is gone");
        return;
    }
    // Scripted runs must not start other programs on the user's desktop.
    #[cfg(any(debug_assertions, feature = "test-hook"))]
    if crate::test_hook::active() {
        tracing::info!(path = %path.display(), "would open");
        return;
    }
    cx.open_with_system(path);
}

/// Shows the file in Explorer; its folder if the file is gone.
fn reveal(path: &Path, cx: &mut Context<BrowserWindow>) {
    // Scripted runs must not open Explorer windows on the user's desktop.
    #[cfg(any(debug_assertions, feature = "test-hook"))]
    if crate::test_hook::active() {
        tracing::info!(path = %path.display(), "would show in folder");
        return;
    }
    if path.exists() {
        cx.reveal_path(path);
    } else if let Some(folder) = path.parent() {
        cx.open_with_system(folder);
    }
}
