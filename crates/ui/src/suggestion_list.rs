//! The suggestions under the address bar. They overlap the page, so they fill a window of their
//! own (ADR-004) that never takes the keyboard: typing, the arrow keys and Enter stay with the
//! address bar, which tells this list what is selected.

use std::rc::Rc;

use gpui::{
    div, prelude::*, px, size, App, Context, IntoElement, MouseButton, MouseDownEvent, Pixels,
    Render, SharedString, Size, Window,
};

use crate::{
    icons::Icon,
    theme::{self, metrics, type_scale, PaletteExt as _},
};

/// The most rows shown.
pub const MAX_ROWS: usize = 8;
const ROW_HEIGHT: f32 = 40.0;
const BORDER: f32 = 1.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestionRow {
    pub title: SharedString,
    pub url: SharedString,
    pub bookmarked: bool,
}

/// Called in the list's window with the index of the row that was clicked.
pub type Choose = Rc<dyn Fn(usize, &mut Window, &mut App)>;

pub struct SuggestionList {
    rows: Vec<SuggestionRow>,
    selected: Option<usize>,
    choose: Choose,
}

/// The row after `selected` when moving `step` rows (1 down, -1 up) through `len` rows. Going past
/// either end passes through "no row" (the text as typed) and wraps.
pub fn move_selection(selected: Option<usize>, len: usize, step: isize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    // -1 stands for "no row".
    let at = selected.map_or(-1, |i| i as isize);
    let next = (at + 1 + step).rem_euclid(len as isize + 1) - 1;
    (next >= 0).then_some(next as usize)
}

impl SuggestionList {
    pub fn new(
        rows: Vec<SuggestionRow>,
        choose: Choose,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        theme::apply(window, cx);
        Self {
            rows,
            selected: None,
            choose,
        }
    }

    /// The height of a window that fits `rows` rows; `width` is the address bar's.
    pub fn window_size(rows: usize, width: Pixels) -> Size<Pixels> {
        let height = rows.min(MAX_ROWS) as f32 * ROW_HEIGHT + 2. * (metrics::MENU_PADDING + BORDER);
        size(width, px(height))
    }

    pub fn set_rows(&mut self, rows: Vec<SuggestionRow>, cx: &mut Context<Self>) {
        self.rows = rows;
        self.selected = None;
        cx.notify();
    }

    pub fn set_selected(&mut self, selected: Option<usize>, cx: &mut Context<Self>) {
        if self.selected != selected {
            self.selected = selected;
            cx.notify();
        }
    }
}

impl Render for SuggestionList {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette().clone();
        let mut list = div()
            .size_full()
            .flex()
            .flex_col()
            .p(px(metrics::MENU_PADDING))
            .bg(p.popover)
            .border_1()
            .border_color(p.border)
            .font_family(theme::SANS)
            .text_size(px(type_scale::UI_M));

        for (index, row) in self.rows.iter().enumerate() {
            let (hover, selected) = (p.hover, self.selected == Some(index));
            let choose = self.choose.clone();
            let icon = if row.bookmarked {
                Icon::StarFilled.svg(14., p.accent)
            } else {
                Icon::Globe.svg(14., p.text_3)
            };
            list = list.child(
                div()
                    .id(("suggestion", index))
                    .flex_none()
                    .h(px(ROW_HEIGHT))
                    .px(px(10.))
                    .gap(px(10.))
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .when(selected, |d| d.bg(p.accent_soft))
                    .hover(move |s| s.bg(hover))
                    // On press, not release: the list never has focus to lose in between.
                    .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, window, cx| {
                        choose(index, window, cx)
                    })
                    .child(icon)
                    .child(
                        div()
                            .flex_none()
                            .max_w(px(280.))
                            .truncate()
                            .text_color(p.text)
                            .child(if row.title.is_empty() {
                                row.url.clone()
                            } else {
                                row.title.clone()
                            }),
                    )
                    .when(!row.title.is_empty(), |d| {
                        d.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(type_scale::UI_S))
                                .text_color(p.text_3)
                                .child(row.url.clone()),
                        )
                    }),
            );
        }
        list
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn down_walks_the_rows_then_returns_to_the_typed_text() {
        assert_eq!(move_selection(None, 3, 1), Some(0));
        assert_eq!(move_selection(Some(0), 3, 1), Some(1));
        assert_eq!(move_selection(Some(2), 3, 1), None);
        assert_eq!(move_selection(None, 3, 1), Some(0));
    }

    #[test]
    fn up_from_the_typed_text_goes_to_the_last_row() {
        assert_eq!(move_selection(None, 3, -1), Some(2));
        assert_eq!(move_selection(Some(0), 3, -1), None);
        assert_eq!(move_selection(Some(2), 3, -1), Some(1));
    }

    #[test]
    fn no_rows_means_nothing_is_selected() {
        assert_eq!(move_selection(None, 0, 1), None);
        assert_eq!(move_selection(Some(0), 0, -1), None);
    }

    #[test]
    fn the_window_fits_at_most_the_maximum_rows() {
        let width = px(400.);
        let one = f32::from(SuggestionList::window_size(1, width).height);
        let eight = f32::from(SuggestionList::window_size(8, width).height);
        let nine = f32::from(SuggestionList::window_size(9, width).height);
        assert_eq!(eight - one, 7. * ROW_HEIGHT);
        assert_eq!(nine, eight);
    }
}
