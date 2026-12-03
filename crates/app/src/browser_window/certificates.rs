//! This window's part in certificate errors: the warning drawn in place of the page, and what its
//! buttons do.

use gpui::{Context, Window};
use inkr_core::{origin_of, TabId};
use inkr_engine::{certificates, PageView as _};

use super::BrowserWindow;

/// A page that was refused for its certificate.
#[derive(Debug, Clone)]
pub(super) struct Refused {
    pub url: String,
    pub reason: String,
}

impl BrowserWindow {
    pub(super) fn on_certificate_error(
        &mut self,
        tab: TabId,
        url: String,
        reason: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(t) = self.state.tab_mut(tab) {
            t.url.clone_from(&url);
            t.title.clear();
        }
        self.refused.insert(tab, Refused { url, reason });
        self.apply_visibility();
        if self.state.active == Some(tab) {
            // The page is hidden now; the keyboard is the warning's.
            if let Some(engine) = &self.engine {
                engine.release_focus();
            }
            window.focus(&self.focus_handle);
        }
        self.sync_chrome(window, cx);
    }

    /// "Go back": the refused address is forgotten and the tab shows where it was.
    pub(super) fn leave_refused(
        &mut self,
        tab: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.refused.remove(&tab).is_none() {
            return;
        }
        tracing::info!(?tab, "left a page with a certificate error");
        if let Some(page) = self.pages.get(&tab) {
            page.report_page();
        }
        self.apply_visibility();
        self.focus_active_page(window, cx);
        self.sync_chrome(window, cx);
    }

    /// "Proceed (unsafe)": the origin is allowed for this run and loaded again.
    pub(super) fn proceed_refused(
        &mut self,
        tab: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(refused) = self.refused.remove(&tab) else {
            return;
        };
        let Some(origin) = origin_of(&refused.url) else {
            return;
        };
        tracing::warn!(%origin, "going on despite a certificate error");
        certificates::allow(&origin);
        if let Some(page) = self.pages.get(&tab) {
            page.navigate(&refused.url);
        }
        self.apply_visibility();
        self.focus_active_page(window, cx);
        self.sync_chrome(window, cx);
    }

    /// Whether what the tab shows at `url` came despite a bad certificate, or was refused for one.
    pub(super) fn is_unsafe(&self, tab: TabId, url: &str) -> bool {
        self.refused.contains_key(&tab)
            || origin_of(url).is_some_and(|o| certificates::is_allowed(&o))
    }
}
