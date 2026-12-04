//! The suggestions under the address bar. They overlap the page, so they fill a window of their
//! own (ADR-004) that never takes the keyboard: typing, the arrow keys and Enter stay with the
//! address bar, which tells this list what is selected.
//!
//! The list continues the address bar downwards as one panel: the bar squares off its bottom
//! corners while the list is open, and the list's window starts [`OVERLAP`] pixels up inside the
//! bar, painting the bar's background and side borders there, so that the two join without a
//! seam. The first row is what Enter does with the text as typed (search for it, or open it as
//! an address); the matches from the history and the bookmarks follow, with the typed words in
//! bold.

use std::rc::Rc;

use std::ops::Range;

use gpui::{
    div, prelude::*, px, size, AnyElement, App, Context, FontWeight, HighlightStyle, Hsla,
    IntoElement, MouseButton, MouseDownEvent, Pixels, Render, SharedString, Size, StyledText,
    Window,
};
use inkr_core::url_input::match_ranges;

use crate::{
    icons::Icon,
    theme::{self, metrics, type_scale, PaletteExt as _},
};

/// The most matches shown (under the row for the text as typed).
pub const MAX_ROWS: usize = 8;
/// How far the list's window reaches up into the address bar (logical pixels). It must stay
/// within the bar's bottom padding, and covers Windows 11's rounding of the window's top corners.
pub const OVERLAP: f32 = 8.0;
/// The radius of the list's bottom corners: Windows 11 rounds the window's corners by this much.
pub const CORNER: f32 = 8.0;
const ROW_HEIGHT: f32 = 36.0;
/// Space between rows, so that a highlighted row never touches its neighbours; with the panel's
/// padding it gives the highlight even room on every side.
const ROW_GAP: f32 = 4.0;
const BORDER: f32 = 1.0;
/// The line between the address bar and the rows, inset from the sides.
const SEPARATOR_INSET: f32 = 12.0;

/// The first row: what Enter does with the text as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TypedRow {
    /// The text as typed.
    pub text: SharedString,
    /// "Search with DuckDuckGo", "Open address".
    pub hint: SharedString,
    /// Opens an address rather than searching.
    pub address: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestionRow {
    pub title: SharedString,
    pub url: SharedString,
    pub bookmarked: bool,
}

/// Called in the list's window with the match that was clicked, or `None` for the row of the text
/// as typed.
pub type Choose = Rc<dyn Fn(Option<usize>, &mut Window, &mut App)>;

pub struct SuggestionList {
    typed: TypedRow,
    rows: Vec<SuggestionRow>,
    /// The match selected with the arrow keys; `None` is the row of the text as typed.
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
        typed: TypedRow,
        rows: Vec<SuggestionRow>,
        choose: Choose,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        theme::apply(window, cx);
        Self {
            typed,
            rows,
            selected: None,
            choose,
        }
    }

    /// The size of a window that fits the typed-text row and `matches` matches; `width` is the
    /// address bar's.
    pub fn window_size(matches: usize, width: Pixels) -> Size<Pixels> {
        let rows = 1 + matches.min(MAX_ROWS);
        let height = OVERLAP
            + BORDER
            + rows as f32 * ROW_HEIGHT
            + (rows - 1) as f32 * ROW_GAP
            + 2. * metrics::MENU_PADDING
            + BORDER;
        size(width, px(height))
    }

    pub fn set_rows(&mut self, typed: TypedRow, rows: Vec<SuggestionRow>, cx: &mut Context<Self>) {
        self.typed = typed;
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

/// `text` with the parts that match `query` in bold (and in `strong`, when given).
fn highlighted(text: &SharedString, query: &str, strong: Option<Hsla>) -> AnyElement {
    let ranges: Vec<Range<usize>> = match_ranges(text, query);
    if ranges.is_empty() {
        return text.clone().into_any_element();
    }
    let style = HighlightStyle {
        font_weight: Some(FontWeight::SEMIBOLD),
        color: strong,
        ..Default::default()
    };
    StyledText::new(text.clone())
        .with_highlights(ranges.into_iter().map(|r| (r, style)))
        .into_any_element()
}

impl Render for SuggestionList {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette().clone();
        let query = self.typed.text.to_string();

        let row = |id: usize, selected: bool, choice: Option<usize>, choose: Choose| {
            let hover = p.hover;
            div()
                .id(("suggestion", id))
                .flex_none()
                .h(px(ROW_HEIGHT))
                .px(px(10.))
                .gap(px(10.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .cursor_pointer()
                .when(selected, |d| d.bg(p.accent_soft))
                .when(!selected, |d| d.hover(move |s| s.bg(hover)))
                // On press, not release: the list never has focus to lose in between.
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, window, cx| {
                    choose(choice, window, cx)
                })
        };

        let typed_icon = if self.typed.address {
            Icon::Globe
        } else {
            Icon::Search
        };
        let typed_row = row(0, self.selected.is_none(), None, self.choose.clone())
            .child(typed_icon.svg(14., p.text_2))
            .child(
                div()
                    .flex_none()
                    .max_w(px(280.))
                    .truncate()
                    .text_color(p.text)
                    .child(self.typed.text.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(type_scale::UI_S))
                    .text_color(p.text_3)
                    .child(format!("— {}", self.typed.hint)),
            );

        let mut rows = div()
            .flex()
            .flex_col()
            .gap(px(ROW_GAP))
            .p(px(metrics::MENU_PADDING))
            .child(typed_row);
        for (index, suggestion) in self.rows.iter().enumerate() {
            let icon = if suggestion.bookmarked {
                Icon::StarFilled.svg(14., p.accent)
            } else {
                Icon::Globe.svg(14., p.text_3)
            };
            let title = if suggestion.title.is_empty() {
                &suggestion.url
            } else {
                &suggestion.title
            };
            rows = rows.child(
                row(
                    index + 1,
                    self.selected == Some(index),
                    Some(index),
                    self.choose.clone(),
                )
                .child(icon)
                .child(
                    div()
                        .flex_none()
                        .max_w(px(280.))
                        .truncate()
                        .text_color(p.text)
                        .child(highlighted(title, &query, None)),
                )
                .when(!suggestion.title.is_empty(), |d| {
                    d.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(type_scale::UI_S))
                            .text_color(p.text_3)
                            .child(highlighted(&suggestion.url, &query, Some(p.text_2))),
                    )
                }),
            );
        }

        // One panel with the address bar above: its background, its side borders and rounded
        // bottom corners (Windows 11 clips the window's corners to the same radius).
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.field_focus)
            .border_l_1()
            .border_r_1()
            .border_b_1()
            .border_color(p.border)
            .rounded_b(px(CORNER))
            .font_family(theme::SANS)
            .text_size(px(type_scale::UI_M))
            .child(div().flex_none().h(px(OVERLAP)))
            .child(
                div()
                    .flex_none()
                    .h(px(BORDER))
                    .mx(px(SEPARATOR_INSET))
                    .bg(p.border),
            )
            .child(rows)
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
        let none = f32::from(SuggestionList::window_size(0, width).height);
        let one = f32::from(SuggestionList::window_size(1, width).height);
        let eight = f32::from(SuggestionList::window_size(8, width).height);
        let nine = f32::from(SuggestionList::window_size(9, width).height);
        assert_eq!(one - none, ROW_HEIGHT + ROW_GAP);
        assert_eq!(eight - one, 7. * (ROW_HEIGHT + ROW_GAP));
        assert_eq!(nine, eight);
        // The typed-text row is always there.
        assert!(none >= OVERLAP + ROW_HEIGHT);
    }
}
