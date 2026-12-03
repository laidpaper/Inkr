//! Find in page: the bar's events and the search behind it.

use std::time::{Duration, Instant};

use gpui::{App, Context, Entity, Window};
use inkr_engine::PageView as _;
use inkr_ui::find_bar::{FindBar, FindBarEvent};

use super::BrowserWindow;

/// A page that takes the keyboard this soon after a search started did so because of the search,
/// not because the user clicked it.
const FOCUS_AFTER_SEARCH: Duration = Duration::from_millis(500);

impl BrowserWindow {
    /// Ctrl+F: shows the bar for the active page (searching again for any text left in it).
    pub(super) fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.state.active else {
            return;
        };
        if self.finding != Some(tab) {
            self.finding = Some(tab);
            let term = self.find_bar.read(cx).text(cx);
            self.search(&term, cx);
        }
        self.find_bar
            .update(cx, |bar, cx| bar.focus_and_select(window, cx));
        cx.notify();
    }

    /// Hides the bar, removes the highlights and gives the page the keyboard back.
    pub(super) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.finding.take() else {
            return;
        };
        if let Some(page) = self.pages.get(&tab) {
            page.stop_find();
        }
        self.find_bar.update(cx, |bar, cx| bar.set_result(None, cx));
        if self.find_bar.read(cx).is_focused(window, cx) {
            window.focus(&self.focus_handle);
            self.focus_active_page(window, cx);
        }
        cx.notify();
    }

    pub(super) fn search_took_focus(&self, window: &Window, cx: &App) -> bool {
        self.finding.is_some()
            && self.find_bar.read(cx).is_focused(window, cx)
            && self
                .searched_at
                .is_some_and(|at| at.elapsed() < FOCUS_AFTER_SEARCH)
    }

    /// Searches the page the bar belongs to for `term`; an empty term clears the search.
    fn search(&mut self, term: &str, cx: &mut Context<Self>) {
        let Some(page) = self.finding.and_then(|tab| self.pages.get(&tab)) else {
            return;
        };
        if term.is_empty() {
            page.stop_find();
            self.find_bar.update(cx, |bar, cx| bar.set_result(None, cx));
        } else {
            page.find(term);
            self.searched_at = Some(Instant::now());
        }
    }

    pub(super) fn on_find_event(
        &mut self,
        _bar: &Entity<FindBar>,
        event: &FindBarEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let page = self.finding.and_then(|tab| self.pages.get(&tab));
        match event {
            FindBarEvent::Changed(term) => self.search(term, cx),
            FindBarEvent::Next => {
                if let Some(page) = page {
                    page.find_step(true);
                }
            }
            FindBarEvent::Previous => {
                if let Some(page) = page {
                    page.find_step(false);
                }
            }
            FindBarEvent::TextMenu(at) => {
                let bar = self.find_bar.clone();
                let items = bar.update(cx, |bar, cx| bar.text_menu_items(window, cx));
                self.open_popup_menu(*at, items, window, cx, move |_, index, window, cx| {
                    bar.update(cx, |bar, cx| bar.run_text_menu(index, window, cx));
                });
            }
            FindBarEvent::Close => self.close_find(window, cx),
            FindBarEvent::Focused => {
                if let Some(engine) = &self.engine {
                    engine.release_focus();
                }
            }
        }
    }
}
