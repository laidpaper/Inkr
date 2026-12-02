//! The bookmarks bar under the toolbar (Ctrl+Shift+B): the top-level bookmarks and folders as
//! small buttons. It sits above the page, never over it (ADR-004).

use std::rc::Rc;

use gpui::{
    div, prelude::*, px, AnyElement, App, ClickEvent, IntoElement, MouseButton, MouseDownEvent,
    Pixels, Point, RenderOnce, SharedString, Window,
};

use crate::{
    icons::Icon,
    theme::{metrics, type_scale, PaletteExt as _},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarItem {
    pub id: i64,
    pub title: SharedString,
    pub is_folder: bool,
}

/// A bookmark id and where the pointer is.
pub type PointCallback = Rc<dyn Fn(i64, Point<Pixels>, &mut Window, &mut App)>;
/// A bookmark id.
pub type IdCallback = Rc<dyn Fn(i64, &mut Window, &mut App)>;

/// What the bar reports: the id of a bookmark and, for clicks, where the pointer is (a folder's
/// menu opens there).
#[derive(Clone)]
pub struct BookmarksBarCallbacks {
    /// Left click: open the address, or open the folder's menu.
    pub activate: PointCallback,
    /// Middle click: open in a new tab.
    pub open_in_new_tab: IdCallback,
    /// Right click: this bookmark's menu.
    pub context_menu: PointCallback,
}

#[derive(IntoElement)]
pub struct BookmarksBar {
    items: Vec<BarItem>,
    callbacks: BookmarksBarCallbacks,
}

impl BookmarksBar {
    pub fn new(items: Vec<BarItem>, callbacks: BookmarksBarCallbacks) -> Self {
        Self { items, callbacks }
    }
}

impl RenderOnce for BookmarksBar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.palette().clone();
        let (hover, press) = (p.hover, p.press);

        let buttons: Vec<AnyElement> = self
            .items
            .iter()
            .map(|item| {
                let id = item.id;
                let (activate, middle, context) = (
                    self.callbacks.activate.clone(),
                    self.callbacks.open_in_new_tab.clone(),
                    self.callbacks.context_menu.clone(),
                );
                let icon = if item.is_folder {
                    Icon::Folder.svg(14., p.text_2)
                } else {
                    Icon::Globe.svg(14., p.text_3)
                };
                div()
                    .id(("bookmark", id as usize))
                    .flex_none()
                    .max_w(px(180.))
                    .h(px(28.))
                    .px(px(8.))
                    .gap(px(6.))
                    .rounded(px(metrics::RADIUS_MD))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .active(move |s| s.bg(press))
                    .on_click(move |event: &ClickEvent, window, cx| {
                        activate(id, event.position(), window, cx);
                    })
                    .on_mouse_down(MouseButton::Middle, move |_, window, cx| {
                        middle(id, window, cx)
                    })
                    .on_mouse_down(
                        MouseButton::Right,
                        move |event: &MouseDownEvent, window, cx| {
                            context(id, event.position, window, cx)
                        },
                    )
                    .child(icon)
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(type_scale::UI_M))
                            .text_color(p.text_2)
                            .child(item.title.clone()),
                    )
                    .into_any_element()
            })
            .collect();

        let empty = buttons.is_empty();
        div()
            .id("bookmarks-bar")
            .flex_none()
            .w_full()
            .h(px(metrics::BOOKMARKS_BAR_HEIGHT))
            .px(px(metrics::TOOLBAR_PADDING_X))
            .gap(px(2.))
            .flex()
            .flex_row()
            .items_center()
            .overflow_hidden()
            .bg(p.raised)
            .border_b_1()
            .border_color(p.border)
            .children(buttons)
            .when(empty, |d| {
                d.child(
                    div()
                        .px(px(8.))
                        .text_size(px(type_scale::UI_S))
                        .text_color(p.text_3)
                        .child("Bookmarks you add are shown here. Ctrl+D bookmarks a page."),
                )
            })
    }
}
