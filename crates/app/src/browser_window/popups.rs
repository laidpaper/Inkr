//! New windows pages ask for (ADR-011): after a click they open as tabs; asked for by a script
//! alone they are held back, and a bar above the page offers them.

use std::rc::Rc;

use gpui::{AnyElement, Context, IntoElement as _, Window};
use inkr_core::{origin_label, origin_of, PermissionKind, TabId};
use inkr_ui::notice_bar::NoticeBar;

use super::BrowserWindow;
use crate::permissions;

/// How many held-back addresses a tab keeps: a page in a loop must not fill memory.
const KEPT: usize = 5;

impl BrowserWindow {
    pub(super) fn on_new_window(
        &mut self,
        tab: TabId,
        url: String,
        user_initiated: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        tracing::info!(?tab, %url, user_initiated, "page requested a new window");
        if !super::is_new_window_url_allowed(&url) {
            return;
        }
        let allowed = user_initiated
            || self
                .state
                .tab(tab)
                .and_then(|t| origin_of(&t.url))
                .is_some_and(|o| permissions::get(cx, &o, PermissionKind::Popups) == Some(true));
        if allowed {
            self.open_requested(tab, &url, window, cx);
            return;
        }
        tracing::info!(?tab, "popup blocked");
        let held = self.blocked_popups.entry(tab).or_default();
        held.retain(|u| *u != url);
        held.push(url);
        if held.len() > KEPT {
            held.remove(0);
        }
        cx.notify();
    }

    /// A new tab right after the one that asked.
    fn open_requested(
        &mut self,
        opener: TabId,
        url: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = self.state.open_tab(url, Some(opener));
        self.opened_by_pages.insert(tab);
        self.after_tab_change(window, cx);
    }

    /// The bar's buttons: 0 opens the newest, 1 allows the site, `None` closes the bar.
    fn answer_popups(
        &mut self,
        tab: TabId,
        choice: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut held) = self.blocked_popups.remove(&tab) else {
            return;
        };
        match choice {
            Some(0) => {
                if let Some(url) = held.pop() {
                    if !held.is_empty() {
                        self.blocked_popups.insert(tab, held);
                    }
                    self.open_requested(tab, &url, window, cx);
                }
            }
            Some(_) => {
                if let Some(origin) = self.state.tab(tab).and_then(|t| origin_of(&t.url)) {
                    permissions::set(cx, &origin, PermissionKind::Popups, Some(true));
                }
                for url in held {
                    self.open_requested(tab, &url, window, cx);
                }
            }
            None => {}
        }
        cx.notify();
    }

    pub(super) fn popup_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tab = self.state.active?;
        let held = self.blocked_popups.get(&tab)?;
        let newest = held.last()?;
        let origin = self.state.tab(tab).and_then(|t| origin_of(&t.url));
        let site = origin.as_deref().map_or("This page", origin_label);
        let text = match held.len() {
            1 => format!("{site} tried to open a window: {newest}"),
            n => format!("{site} tried to open {n} windows, the last one: {newest}"),
        };
        let view = cx.entity();
        Some(
            NoticeBar {
                text: text.into(),
                buttons: vec!["Open".into(), "Always allow".into()],
                on_choose: Rc::new(move |choice, window, cx| {
                    view.update(cx, |this, cx| this.answer_popups(tab, choice, window, cx))
                }),
            }
            .into_any_element(),
        )
    }
}
