//! The bookmark manager (`inkr://bookmarks`): the whole tree of folders and addresses, with
//! renaming, deleting, new folders and drag-and-drop reordering. A view over the rows it is given.

use std::{collections::HashMap, ops::Range};

use gpui::{
    div, prelude::*, px, uniform_list, AnyElement, Context, Entity, EventEmitter, IntoElement,
    Render, SharedString, Subscription, UniformListScrollHandle, Window,
};
use gpui_component::input::{Input, InputEvent, InputState, SelectAll};

use crate::{
    icons::Icon,
    theme::{self, metrics, type_scale, PaletteExt as _},
};

const ROW_HEIGHT: f32 = 40.0;
const CONTENT_WIDTH: f32 = 720.0;
const INDENT: f32 = 22.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookmarkRow {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub title: SharedString,
    /// `Some` for an address, `None` for a folder.
    pub url: Option<SharedString>,
    pub position: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BookmarksPageEvent {
    Open(String),
    Delete(i64),
    Rename(i64, String),
    /// A new folder at the top level.
    NewFolder,
    /// Put `id` at `index` among the children of `parent` (`None`: the top level), counted without
    /// `id` itself; `usize::MAX` means the end.
    Move {
        id: i64,
        parent: Option<i64>,
        index: usize,
    },
}

/// What is carried while a row is dragged.
#[derive(Debug, Clone)]
struct DraggedBookmark {
    id: i64,
    title: SharedString,
}

/// The small label that follows the pointer while dragging.
struct DragLabel(SharedString);

impl Render for DragLabel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette().clone();
        div()
            .px(px(12.))
            .h(px(32.))
            .rounded(px(16.))
            .bg(p.popover)
            .border_1()
            .border_color(p.border)
            .flex()
            .items_center()
            .text_size(px(type_scale::UI_M))
            .text_color(p.text)
            .child(self.0.clone())
    }
}

#[derive(Debug, Clone)]
struct FlatRow {
    row: BookmarkRow,
    depth: usize,
}

/// The tree in display order: each folder followed by its contents, indented.
fn flatten(rows: &[BookmarkRow]) -> Vec<FlatRow> {
    let mut children: HashMap<Option<i64>, Vec<&BookmarkRow>> = HashMap::new();
    for row in rows {
        children.entry(row.parent_id).or_default().push(row);
    }
    for list in children.values_mut() {
        list.sort_by_key(|r| (r.position, r.id));
    }
    fn walk(
        parent: Option<i64>,
        depth: usize,
        children: &HashMap<Option<i64>, Vec<&BookmarkRow>>,
        out: &mut Vec<FlatRow>,
    ) {
        for row in children.get(&parent).into_iter().flatten() {
            out.push(FlatRow {
                row: (*row).clone(),
                depth,
            });
            // A depth limit guards against a malformed tree that loops.
            if row.url.is_none() && depth < 32 {
                walk(Some(row.id), depth + 1, children, out);
            }
        }
    }
    let mut out = Vec::with_capacity(rows.len());
    walk(None, 0, &children, &mut out);
    out
}

/// Where dropping `dragged` on `target` puts it: onto a folder, at the end of it; onto an
/// address, just before it among its siblings.
fn drop_destination(
    rows: &[BookmarkRow],
    dragged: i64,
    target: &BookmarkRow,
) -> (Option<i64>, usize) {
    if target.url.is_none() {
        return (Some(target.id), usize::MAX);
    }
    let mut siblings: Vec<&BookmarkRow> = rows
        .iter()
        .filter(|r| r.parent_id == target.parent_id && r.id != dragged)
        .collect();
    siblings.sort_by_key(|r| (r.position, r.id));
    let index = siblings
        .iter()
        .position(|r| r.id == target.id)
        .unwrap_or(usize::MAX);
    (target.parent_id, index)
}

pub struct BookmarksPage {
    rows: Vec<BookmarkRow>,
    flat: Vec<FlatRow>,
    /// The row being renamed, and the text field it uses.
    editing: Option<i64>,
    edit: Entity<InputState>,
    scroll: UniformListScrollHandle,
    _subscription: Subscription,
}

impl EventEmitter<BookmarksPageEvent> for BookmarksPage {}

impl BookmarksPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let edit = cx.new(|cx| InputState::new(window, cx));
        let subscription = cx.subscribe_in(
            &edit,
            window,
            |this: &mut Self,
             input: &Entity<InputState>,
             event: &InputEvent,
             window: &mut Window,
             cx: &mut Context<Self>| {
                match event {
                    InputEvent::PressEnter { .. } => {
                        if let Some(id) = this.editing.take() {
                            let text = input.read(cx).value().trim().to_string();
                            if !text.is_empty() {
                                cx.emit(BookmarksPageEvent::Rename(id, text));
                            }
                            cx.notify();
                        }
                    }

                    // The field appears with the old name: select it, so that typing replaces it.
                    InputEvent::Focus => window.dispatch_action(Box::new(SelectAll), cx),
                    InputEvent::Blur if this.editing.take().is_some() => cx.notify(),
                    _ => {}
                }
            },
        );
        Self {
            rows: Vec::new(),
            flat: Vec::new(),
            editing: None,
            edit,
            scroll: UniformListScrollHandle::new(),
            _subscription: subscription,
        }
    }

    pub fn set_rows(&mut self, rows: Vec<BookmarkRow>, cx: &mut Context<Self>) {
        self.flat = flatten(&rows);
        self.rows = rows;
        // A row that is gone cannot be edited any more.
        if self
            .editing
            .is_some_and(|id| !self.rows.iter().any(|r| r.id == id))
        {
            self.editing = None;
        }
        cx.notify();
    }

    fn start_rename(
        &mut self,
        id: i64,
        title: &SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editing = Some(id);
        self.edit.update(cx, |input, cx| {
            input.set_value(title.clone(), window, cx);
            input.focus(window, cx);
        });
        cx.notify();
        // The field is only drawn from now on, so select its text once it exists (the focus event
        // does it too, but not in a window that is not in front).
        window.on_next_frame(|window, cx| window.dispatch_action(Box::new(SelectAll), cx));
    }

    fn dropped(&mut self, dragged: i64, target: &BookmarkRow, cx: &mut Context<Self>) {
        if dragged == target.id {
            return;
        }
        let (parent, index) = drop_destination(&self.rows, dragged, target);
        cx.emit(BookmarksPageEvent::Move {
            id: dragged,
            parent,
            index,
        });
    }

    fn render_item(&self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.palette().clone();
        let FlatRow { row, depth } = self.flat[index].clone();
        let id = row.id;
        let is_folder = row.url.is_none();
        let editing = self.editing == Some(id);
        let (hover, press, drop_tint) = (p.hover, p.press, p.accent_soft);
        let group: SharedString = format!("bookmark-row-{id}").into();

        let icon = if is_folder {
            Icon::Folder.svg(metrics::ICON_OMNIBOX, p.text_2)
        } else {
            Icon::Globe.svg(metrics::ICON_OMNIBOX, p.text_3)
        };
        let title: AnyElement = if editing {
            div()
                .flex_1()
                .min_w_0()
                .h(px(30.))
                .rounded(px(metrics::RADIUS_MD))
                .border_1()
                .border_color(p.accent)
                .bg(p.field_focus)
                .child(Input::new(&self.edit).appearance(false).bordered(false))
                .into_any_element()
        } else {
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(type_scale::UI_M))
                .text_color(p.text)
                .child(row.title.clone())
                .into_any_element()
        };
        let action = |id_name: &'static str, icon: Icon, tint: gpui::Hsla| {
            div()
                .id((id_name, id as usize))
                .flex_none()
                .size(px(metrics::TAB_CLOSE_BUTTON))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(metrics::RADIUS_SM))
                .invisible()
                .group_hover(group.clone(), |s| s.visible())
                .hover(move |s| s.bg(press))
                .child(icon.svg(metrics::ICON_TAB_CLOSE, tint))
        };

        let open_url = row.url.clone();
        let target = row.clone();
        let dragged = DraggedBookmark {
            id,
            title: row.title.clone(),
        };
        let rename_title = row.title.clone();

        let mut item = div()
            .id(("bookmark-row", id as usize))
            .group(group.clone())
            .w_full()
            .h(px(ROW_HEIGHT))
            .pl(px(8. + depth as f32 * INDENT))
            .pr(px(8.))
            .gap(px(12.))
            .rounded(px(metrics::RADIUS_MD))
            .flex()
            .items_center()
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .drag_over::<DraggedBookmark>(move |s, _, _, _| s.bg(drop_tint))
            .on_drag(dragged, |dragged, _, _, cx| {
                cx.new(|_| DragLabel(dragged.title.clone()))
            })
            .on_drop(cx.listener(move |this, dragged: &DraggedBookmark, _, cx| {
                this.dropped(dragged.id, &target, cx);
            }))
            .child(div().flex_none().child(icon))
            .child(title);
        if let Some(url) = row.url.clone() {
            item = item.child(
                div()
                    .w(px(220.))
                    .flex_none()
                    .truncate()
                    .text_size(px(type_scale::UI_S))
                    .text_color(p.text_3)
                    .child(url),
            );
        }
        if let (Some(url), false) = (open_url, editing) {
            item = item
                .active(move |s| s.bg(press))
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(BookmarksPageEvent::Open(url.to_string()));
                }));
        }
        let rename = action("bookmark-rename", Icon::Pencil, p.text_2).on_click(cx.listener(
            move |this, _, window, cx| {
                cx.stop_propagation();
                this.start_rename(id, &rename_title, window, cx);
            },
        ));
        let delete = action("bookmark-delete", Icon::X, p.text_2).on_click(cx.listener(
            move |_, _, _, cx| {
                cx.stop_propagation();
                cx.emit(BookmarksPageEvent::Delete(id));
            },
        ));
        let _ = window;
        item.child(rename).child(delete).into_any_element()
    }
}

impl Render for BookmarksPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette().clone();
        let count = self.flat.len();
        let (hover, press) = (p.hover, p.press);

        let list: AnyElement = if count == 0 {
            div()
                .flex_1()
                .pt(px(32.))
                .font_family(theme::SERIF)
                .text_size(px(type_scale::BODY_SERIF))
                .text_color(p.text_2)
                .child("No bookmarks yet. Press Ctrl+D on a page to add it.")
                .into_any_element()
        } else {
            uniform_list(
                "bookmarks-list",
                count,
                cx.processor(|this, range: Range<usize>, window, cx| {
                    range
                        .map(|i| this.render_item(i, window, cx))
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(self.scroll.clone())
            .flex_1()
            .into_any_element()
        };

        // Dropping here moves a bookmark to the end of the top level.
        let to_top_level = div()
            .id("bookmarks-drop-end")
            .flex_none()
            .w_full()
            .h(px(36.))
            .rounded(px(metrics::RADIUS_MD))
            .flex()
            .items_center()
            .px(px(8.))
            .text_size(px(type_scale::UI_S))
            .text_color(p.text_3)
            .drag_over::<DraggedBookmark>({
                let tint = p.accent_soft;
                move |s, _, _, _| s.bg(tint)
            })
            .on_drop(cx.listener(|_, dragged: &DraggedBookmark, _, cx| {
                cx.emit(BookmarksPageEvent::Move {
                    id: dragged.id,
                    parent: None,
                    index: usize::MAX,
                });
            }))
            .child(if count == 0 {
                ""
            } else {
                "Drop here for the top level"
            });

        div()
            .id("bookmarks-page")
            .flex_1()
            .w_full()
            .min_h_0()
            .bg(p.raised)
            .flex()
            .flex_col()
            .items_center()
            .font_family(theme::SANS)
            .child(
                div()
                    .w_full()
                    .max_w(px(CONTENT_WIDTH))
                    .h_full()
                    .px(px(16.))
                    .pt(px(40.))
                    .pb(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(
                        div()
                            .font_family(theme::SERIF)
                            .text_size(px(type_scale::TITLE))
                            .text_color(p.text)
                            .child("Bookmarks"),
                    )
                    .child(
                        div()
                            .id("bookmarks-new-folder")
                            .flex_none()
                            .w(px(112.))
                            .h(px(32.))
                            .px(px(14.))
                            .rounded(px(16.))
                            .border_1()
                            .border_color(p.border)
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .text_size(px(type_scale::UI_M))
                            .text_color(p.text_2)
                            .hover(move |s| s.bg(hover))
                            .active(move |s| s.bg(press))
                            .on_click(
                                cx.listener(|_, _, _, cx| cx.emit(BookmarksPageEvent::NewFolder)),
                            )
                            .child("New folder"),
                    )
                    .child(list)
                    .child(to_top_level),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: i64, parent: Option<i64>, position: i64, url: Option<&str>) -> BookmarkRow {
        BookmarkRow {
            id,
            parent_id: parent,
            title: format!("n{id}").into(),
            url: url.map(|u| u.to_owned().into()),
            position,
        }
    }

    fn ids(flat: &[FlatRow]) -> Vec<(i64, usize)> {
        flat.iter().map(|f| (f.row.id, f.depth)).collect()
    }

    #[test]
    fn the_tree_is_flattened_folder_by_folder_with_depth() {
        let rows = [
            row(3, None, 1, Some("https://c.test")),
            row(1, None, 0, None),
            row(2, Some(1), 0, None),
            row(5, Some(2), 0, Some("https://deep.test")),
            row(4, Some(1), 1, Some("https://b.test")),
        ];
        // folder 1 { folder 2 { 5 }, 4 }, then 3 at the top level.
        assert_eq!(
            ids(&flatten(&rows)),
            [(1, 0), (2, 1), (5, 2), (4, 1), (3, 0)]
        );
        assert!(flatten(&[]).is_empty());
    }

    #[test]
    fn a_looping_tree_does_not_hang_the_page() {
        // Two folders that are each other's parent are not reachable from the top level at all.
        let rows = [row(1, Some(2), 0, None), row(2, Some(1), 0, None)];
        assert!(flatten(&rows).is_empty());
        // A folder inside itself would recurse; the depth limit stops it.
        let rows = [row(1, None, 0, None), row(2, Some(2), 0, None)];
        assert_eq!(ids(&flatten(&rows)), [(1, 0)]);
    }

    #[test]
    fn dropping_on_a_folder_puts_it_inside_and_on_an_address_before_it() {
        let rows = [
            row(1, None, 0, Some("https://a.test")),
            row(2, None, 1, Some("https://b.test")),
            row(3, None, 2, None),
            row(4, Some(3), 0, Some("https://in.test")),
            row(5, Some(3), 1, Some("https://in2.test")),
        ];
        let target = |id: i64| rows.iter().find(|r| r.id == id).expect("row").clone();
        // Onto the folder: its end.
        assert_eq!(
            drop_destination(&rows, 1, &target(3)),
            (Some(3), usize::MAX)
        );
        // Onto address 2 (top level), dragging 1: 1 leaves first, so 2 is at index 0.
        assert_eq!(drop_destination(&rows, 1, &target(2)), (None, 0));
        // Dragging 4 (from the folder) onto address 1: before it.
        assert_eq!(drop_destination(&rows, 4, &target(1)), (None, 0));
        // Dragging 4 onto 5 within the folder: 4 is left out, so 5 is at index 0.
        assert_eq!(drop_destination(&rows, 4, &target(5)), (Some(3), 0));
        // Dragging 5 onto 4: before it.
        assert_eq!(drop_destination(&rows, 5, &target(4)), (Some(3), 0));
    }
}
