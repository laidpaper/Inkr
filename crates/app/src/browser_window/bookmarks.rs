//! Bookmarks in the window: the star, Ctrl+D, the bar under the toolbar and the manager page.

use std::rc::Rc;

use gpui::{App, Context, Entity, Pixels, Point, Window};
use inkr_core::url_input::is_recordable;
use inkr_storage::BookmarkKind;
use inkr_ui::{
    bookmarks_bar::{BarItem, BookmarksBar, BookmarksBarCallbacks},
    bookmarks_page::{BookmarkRow, BookmarksPage, BookmarksPageEvent},
    context_menu::MenuItem,
};

use super::{tab_title, BrowserWindow};
use crate::bookmarks::Bookmarks;

impl BrowserWindow {
    /// The star state for the address bar: hidden for pages that cannot be bookmarked.
    pub(super) fn star_state(&self, cx: &App) -> Option<bool> {
        let tab = self.state.active_tab()?;
        is_recordable(&tab.url).then(|| self.bookmarks.read(cx).is_bookmarked(&tab.url))
    }

    /// Ctrl+D and the star.
    pub(super) fn toggle_bookmark(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.state.active_tab() else {
            return;
        };
        if !is_recordable(&tab.url) {
            return;
        }
        let (url, title) = (tab.url.clone(), tab_title(tab));
        self.bookmarks
            .update(cx, |model, cx| model.toggle_page(&url, &title, cx));
        self.sync_chrome(window, cx);
    }

    /// Ctrl+Shift+B.
    pub(super) fn toggle_bookmarks_bar(&mut self, cx: &mut Context<Self>) {
        self.bookmarks.update(cx, |model, cx| {
            let visible = !model.bar_visible();
            model.set_bar_visible(visible, cx);
        });
    }

    /// The model changed (here or in another window): bring the parts that show it up to date.
    pub(super) fn bookmarks_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh_bookmarks_page(cx);
        self.sync_chrome(window, cx);
    }

    pub(super) fn refresh_bookmarks_page(&mut self, cx: &mut Context<Self>) {
        let rows: Vec<BookmarkRow> = self
            .bookmarks
            .read(cx)
            .nodes()
            .iter()
            .map(|n| BookmarkRow {
                id: n.id,
                parent_id: n.parent_id,
                title: n.title.clone().into(),
                url: n.url.clone().map(Into::into),
                position: n.position,
            })
            .collect();
        self.bookmarks_page
            .update(cx, |page, cx| page.set_rows(rows, cx));
    }

    pub(super) fn on_bookmarks_page_event(
        &mut self,
        _page: &Entity<BookmarksPage>,
        event: &BookmarksPageEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        tracing::debug!(?event, "bookmarks page event");
        match event {
            BookmarksPageEvent::Open(url) => self.navigate_active(url.clone(), window, cx),
            BookmarksPageEvent::Delete(id) => {
                let id = *id;
                self.bookmarks.update(cx, |m, cx| m.delete(id, cx));
            }
            BookmarksPageEvent::Rename(id, title) => {
                let (id, title) = (*id, title.clone());
                self.bookmarks.update(cx, |m, cx| m.rename(id, &title, cx));
            }
            BookmarksPageEvent::NewFolder => {
                self.bookmarks
                    .update(cx, |m, cx| m.add_folder("New folder", cx));
            }
            BookmarksPageEvent::Move { id, parent, index } => {
                let (id, parent, index) = (*id, *parent, *index);
                self.bookmarks
                    .update(cx, |m, cx| m.move_to(id, parent, index, cx));
            }
        }
    }

    /// The bar, if it is switched on and there is a toolbar to put it under.
    pub(super) fn bookmarks_bar(&self, cx: &mut Context<Self>) -> Option<BookmarksBar> {
        let model = self.bookmarks.read(cx);
        if !model.bar_visible() {
            return None;
        }
        let items = model
            .top_level()
            .map(|n| BarItem {
                id: n.id,
                title: n.title.clone().into(),
                is_folder: n.kind == BookmarkKind::Folder,
            })
            .collect();
        let view = cx.entity();
        macro_rules! callback {
            (|$this:ident, $window:ident, $cx:ident, $($arg:ident),*| $body:expr) => {{
                let view = view.clone();
                Rc::new(move |$($arg,)* $window: &mut Window, cx: &mut App| {
                    view.update(cx, |$this, $cx| $body)
                })
            }};
        }
        Some(BookmarksBar::new(
            items,
            BookmarksBarCallbacks {
                activate: callback!(
                    |this, window, cx, id, at| this.activate_bookmark(id, at, window, cx)
                ),
                open_in_new_tab: callback!(
                    |this, window, cx, id| this.open_bookmark_in_new_tab(id, window, cx)
                ),
                context_menu: callback!(
                    |this, window, cx, id, at| this.bookmark_menu(id, at, window, cx)
                ),
            },
        ))
    }

    /// A click on a bar button: an address opens here, a folder shows what is in it.
    fn activate_bookmark(
        &mut self,
        id: i64,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(node) = self.bookmarks.read(cx).node(id).cloned() else {
            return;
        };
        match (node.kind, node.url) {
            (BookmarkKind::Url, Some(url)) => self.navigate_active(url, window, cx),
            _ => {
                let children: Vec<(String, Option<String>)> = self
                    .bookmarks
                    .read(cx)
                    .children(id)
                    .into_iter()
                    .map(|c| (c.title.clone(), c.url.clone()))
                    .collect();
                let items = if children.is_empty() {
                    vec![MenuItem {
                        label: "(empty)".into(),
                        enabled: false,
                        separator_before: false,
                    }]
                } else {
                    children
                        .iter()
                        .map(|(title, url)| MenuItem {
                            label: title.clone().into(),
                            // A folder inside a folder is not opened from here.
                            enabled: url.is_some(),
                            separator_before: false,
                        })
                        .collect()
                };
                self.open_popup_menu(at, items, window, cx, move |this, index, window, cx| {
                    if let Some(Some(url)) = children.get(index).map(|(_, url)| url.clone()) {
                        this.navigate_active(url, window, cx);
                    }
                });
            }
        }
    }

    fn open_bookmark_in_new_tab(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.bookmarks.read(cx).node(id).and_then(|n| n.url.clone());
        if let (Some(url), Some(opener)) = (url, self.state.active) {
            self.state.open_background(&url, opener);
            self.reconcile_pages();
            self.sync_chrome(window, cx);
        }
    }

    fn bookmark_menu(
        &mut self,
        id: i64,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_url = self
            .bookmarks
            .read(cx)
            .node(id)
            .is_some_and(|n| n.kind == BookmarkKind::Url);
        let entry = |label: &str, enabled: bool, separator_before: bool| MenuItem {
            label: label.to_owned().into(),
            enabled,
            separator_before,
        };
        let items = vec![
            entry("Open", is_url, false),
            entry("Open in new tab", is_url, false),
            entry("Delete", true, true),
        ];
        self.open_popup_menu(
            at,
            items,
            window,
            cx,
            move |this, index, window, cx| match index {
                0 => {
                    let url = this.bookmarks.read(cx).node(id).and_then(|n| n.url.clone());
                    if let Some(url) = url {
                        this.navigate_active(url, window, cx);
                    }
                }
                1 => this.open_bookmark_in_new_tab(id, window, cx),
                _ => this.bookmarks.update(cx, |m, cx| m.delete(id, cx)),
            },
        );
    }
}

/// For `BrowserWindow::new`.
pub(super) fn model(cx: &App) -> Entity<Bookmarks> {
    crate::bookmarks::model(cx)
}
