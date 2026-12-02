//! The history page (`inkr://history`): visited pages by day, a search box, and ways to forget.
//! A view over rows it is given; it emits events and knows nothing about the database.

use std::ops::Range;

use gpui::{
    div, prelude::*, px, uniform_list, AnyElement, Context, Entity, EventEmitter, IntoElement,
    Render, SharedString, Subscription, UniformListScrollHandle, Window,
};
use gpui_component::input::{Input, InputEvent, InputState};
use inkr_core::{day_label, local_day, time_label};

use crate::{
    icons::Icon,
    theme::{self, metrics, type_scale, PaletteExt as _},
};

/// Height of every row of the list, day headings included (the list needs them all alike).
const ROW_HEIGHT: f32 = 40.0;
const CONTENT_WIDTH: f32 = 720.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRow {
    pub id: i64,
    pub url: SharedString,
    pub title: SharedString,
    /// Unix milliseconds.
    pub last_visit: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClearRange {
    LastHour,
    Today,
    All,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryPageEvent {
    /// The search text changed (it may now be empty).
    Search(String),
    Open(String),
    Delete(i64),
    Clear(ClearRange),
}

#[derive(Debug, Clone)]
enum Item {
    Day(SharedString),
    Entry { row: HistoryRow, time: SharedString },
}

/// Rows newest first, split under a heading for each local day.
fn arrange(rows: &[HistoryRow], offset_secs: i32, now_ms: i64) -> Vec<Item> {
    let today = local_day(now_ms, offset_secs);
    let mut items = Vec::with_capacity(rows.len() + 8);
    let mut current = None;
    for row in rows {
        let day = local_day(row.last_visit, offset_secs);
        if current != Some(day) {
            current = Some(day);
            items.push(Item::Day(day_label(day, today).into()));
        }
        items.push(Item::Entry {
            row: row.clone(),
            time: time_label(row.last_visit, offset_secs).into(),
        });
    }
    items
}

pub struct HistoryPage {
    items: Vec<Item>,
    searching: bool,
    search: Entity<InputState>,
    scroll: UniformListScrollHandle,
    _subscription: Subscription,
}

impl EventEmitter<HistoryPageEvent> for HistoryPage {}

impl HistoryPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search history"));
        let subscription = cx.subscribe_in(
            &search,
            window,
            |this: &mut Self,
             input: &Entity<InputState>,
             event: &InputEvent,
             _window: &mut Window,
             cx: &mut Context<Self>| {
                if let InputEvent::Change = event {
                    let text = input.read(cx).value().to_string();
                    this.searching = !text.trim().is_empty();
                    cx.emit(HistoryPageEvent::Search(text));
                }
            },
        );
        Self {
            items: Vec::new(),
            searching: false,
            search,
            scroll: UniformListScrollHandle::new(),
            _subscription: subscription,
        }
    }

    /// Shows `rows` (newest first). `offset_secs` is the local time's distance from UTC.
    pub fn set_rows(
        &mut self,
        rows: &[HistoryRow],
        offset_secs: i32,
        now_ms: i64,
        cx: &mut Context<Self>,
    ) {
        self.items = arrange(rows, offset_secs, now_ms);
        cx.notify();
    }

    fn render_item(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.palette().clone();
        match &self.items[index] {
            Item::Day(label) => div()
                .w_full()
                .h(px(ROW_HEIGHT))
                .flex()
                .items_end()
                .pb(px(6.))
                .text_size(px(type_scale::UI_S))
                .text_color(p.text_3)
                .child(label.clone())
                .into_any_element(),
            Item::Entry { row, time } => {
                let (id, url) = (row.id, row.url.to_string());
                let group: SharedString = format!("history-row-{id}").into();
                let (hover, press, hover_text) = (p.hover, p.press, p.text);
                div()
                    .id(("history-entry", id as usize))
                    .group(group.clone())
                    .w_full()
                    .h(px(ROW_HEIGHT))
                    .px(px(8.))
                    .gap(px(12.))
                    .rounded(px(metrics::RADIUS_MD))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .active(move |s| s.bg(press))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(HistoryPageEvent::Open(url.clone()));
                    }))
                    .child(
                        div()
                            .w(px(44.))
                            .flex_none()
                            .text_size(px(type_scale::UI_S))
                            .text_color(p.text_3)
                            .child(time.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(type_scale::UI_M))
                            .text_color(p.text)
                            .child(if row.title.is_empty() {
                                row.url.clone()
                            } else {
                                row.title.clone()
                            }),
                    )
                    .child(
                        div()
                            .w(px(220.))
                            .flex_none()
                            .truncate()
                            .text_size(px(type_scale::UI_S))
                            .text_color(p.text_3)
                            .child(row.url.clone()),
                    )
                    .child(
                        div()
                            .id(("history-delete", id as usize))
                            .flex_none()
                            .size(px(metrics::TAB_CLOSE_BUTTON))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(metrics::RADIUS_SM))
                            .invisible()
                            .group_hover(group, |s| s.visible())
                            .hover(move |s| s.bg(press))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.stop_propagation();
                                cx.emit(HistoryPageEvent::Delete(id));
                            }))
                            .child(
                                Icon::X
                                    .svg(metrics::ICON_TAB_CLOSE, p.text_2)
                                    .hover(move |s| s.text_color(hover_text)),
                            ),
                    )
                    .into_any_element()
            }
        }
    }
}

fn clear_button(
    id: &'static str,
    label: &'static str,
    range: ClearRange,
    p: &theme::Palette,
    cx: &mut Context<HistoryPage>,
) -> AnyElement {
    let (hover, press) = (p.hover, p.press);
    div()
        .id(id)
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
        .on_click(cx.listener(move |_, _, _, cx| cx.emit(HistoryPageEvent::Clear(range))))
        .child(label)
        .into_any_element()
}

impl Render for HistoryPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette().clone();
        let count = self.items.len();
        let message = if self.searching {
            "Nothing found."
        } else {
            "Pages you visit will be listed here."
        };

        let list: AnyElement = if count == 0 {
            div()
                .flex_1()
                .pt(px(32.))
                .font_family(theme::SERIF)
                .text_size(px(type_scale::BODY_SERIF))
                .text_color(p.text_2)
                .child(message)
                .into_any_element()
        } else {
            uniform_list(
                "history-list",
                count,
                cx.processor(|this, range: Range<usize>, _window, cx| {
                    range.map(|i| this.render_item(i, cx)).collect::<Vec<_>>()
                }),
            )
            .track_scroll(self.scroll.clone())
            .flex_1()
            .into_any_element()
        };

        div()
            .id("history-page")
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
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(
                        div()
                            .font_family(theme::SERIF)
                            .text_size(px(type_scale::TITLE))
                            .text_color(p.text)
                            .child("History"),
                    )
                    .child(
                        div()
                            .h(px(metrics::OMNIBOX_HEIGHT))
                            .rounded(px(metrics::OMNIBOX_HEIGHT / 2.))
                            .bg(p.field)
                            .border_1()
                            .border_color(p.border)
                            .px(px(12.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(Icon::Search.svg(metrics::ICON_OMNIBOX, p.text_3))
                            .child(
                                div().flex_1().min_w_0().mx(px(-12.)).child(
                                    Input::new(&self.search).appearance(false).bordered(false),
                                ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(clear_button(
                                "clear-hour",
                                "Clear last hour",
                                ClearRange::LastHour,
                                &p,
                                cx,
                            ))
                            .child(clear_button(
                                "clear-today",
                                "Clear today",
                                ClearRange::Today,
                                &p,
                                cx,
                            ))
                            .child(clear_button(
                                "clear-all",
                                "Clear all history",
                                ClearRange::All,
                                &p,
                                cx,
                            )),
                    )
                    .child(list),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkr_core::days_from_civil;

    fn row(id: i64, day: i64, secs_into_day: i64) -> HistoryRow {
        HistoryRow {
            id,
            url: format!("https://{id}.test/").into(),
            title: format!("Page {id}").into(),
            last_visit: (day * 86_400 + secs_into_day) * 1000,
        }
    }

    fn describe(items: &[Item]) -> Vec<String> {
        items
            .iter()
            .map(|item| match item {
                Item::Day(label) => format!("# {label}"),
                Item::Entry { row, time } => format!("{time} {}", row.title),
            })
            .collect()
    }

    #[test]
    fn rows_are_grouped_under_a_heading_per_day() {
        let today = days_from_civil(2026, 12, 2);
        let now = (today * 86_400 + 12 * 3600) * 1000;
        let rows = [
            row(1, today, 11 * 3600 + 5 * 60),
            row(2, today, 9 * 3600),
            row(3, today - 1, 20 * 3600),
            row(4, today - 5, 8 * 3600 + 30 * 60),
        ];
        assert_eq!(
            describe(&arrange(&rows, 0, now)),
            [
                "# Today",
                "11:05 Page 1",
                "09:00 Page 2",
                "# Yesterday",
                "20:00 Page 3",
                "# Fri, 27 Nov 2026",
                "08:30 Page 4",
            ]
        );
        assert!(arrange(&[], 0, now).is_empty());
    }

    #[test]
    fn the_local_offset_moves_entries_across_midnight() {
        let today = days_from_civil(2026, 12, 2);
        let now = (today * 86_400 + 12 * 3600) * 1000;
        // 23:30 UTC on the 1st is 06:30 on the 2nd at UTC+7.
        let rows = [row(1, today - 1, 23 * 3600 + 30 * 60)];
        assert_eq!(
            describe(&arrange(&rows, 7 * 3600, now)),
            ["# Today", "06:30 Page 1"]
        );
        assert_eq!(
            describe(&arrange(&rows, 0, now)),
            ["# Yesterday", "23:30 Page 1"]
        );
    }
}
