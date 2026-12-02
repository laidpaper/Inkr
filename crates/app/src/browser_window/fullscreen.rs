//! Fullscreen: F11 and page elements (videos). In both, the tab strip and toolbar go away and the
//! page fills the window. The rules live in `vbrowser_core::Fullscreen`; this applies them.

use gpui::{Context, Window};
use vbrowser_core::TabId;
use vbrowser_engine::PageView as _;

use super::BrowserWindow;

impl BrowserWindow {
    /// F11.
    pub(super) fn toggle_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let leave = self.fullscreen.toggle();
        self.apply_fullscreen(leave, window, cx);
    }

    /// Escape, or anything that needs the toolbar.
    pub(super) fn exit_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let leave = self.fullscreen.exit();
        self.apply_fullscreen(leave, window, cx);
    }

    pub(super) fn page_fullscreen_changed(
        &mut self,
        tab: TabId,
        on: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A background page cannot take the window over.
        if on && self.state.active != Some(tab) {
            if let Some(page) = self.pages.get(&tab) {
                page.exit_fullscreen();
            }
            return;
        }
        self.fullscreen.page_changed(tab, on);
        self.apply_fullscreen(None, window, cx);
    }

    /// After the active tab changed or tabs were closed.
    pub(super) fn fullscreen_follows_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let leave = self.fullscreen.tab_changed(self.state.active);
        self.apply_fullscreen(leave, window, cx);
    }

    /// Makes the window and the pages match the model; `leave` is a page that still has to be told
    /// to end its element fullscreen.
    fn apply_fullscreen(
        &mut self,
        leave: Option<TabId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(page) = leave.and_then(|tab| self.pages.get(&tab)) {
            page.exit_fullscreen();
        }
        let active = self.fullscreen.is_active();
        for (id, page) in &self.pages {
            page.set_capture_escape(active && self.state.active == Some(*id));
        }
        if active != self.window_is_fullscreen {
            self.window_is_fullscreen = active;
            tracing::debug!(active, "fullscreen");
            if !keep_window_in_place() {
                window.toggle_fullscreen();
            }
            cx.notify();
        }
    }
}

/// The smoke scripts must not throw a window over the user's screen.
fn keep_window_in_place() -> bool {
    #[cfg(any(debug_assertions, feature = "test-hook"))]
    return crate::test_hook::active();
    #[cfg(not(any(debug_assertions, feature = "test-hook")))]
    false
}
