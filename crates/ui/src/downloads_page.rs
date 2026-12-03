//! The page of downloads (`inkr://downloads`): every one, newest first, with what can be done with
//! it. A view that emits [`DownloadAction`]s; it knows nothing about the engine or the database.

use gpui::{div, prelude::*, px, AnyElement, Context, EventEmitter, IntoElement, Render, Window};
use inkr_core::DownloadItem;

use crate::{
    download_bar::{progress_line, state_buttons, text_button, DownloadAction},
    theme::{self, metrics, type_scale, Palette, PaletteExt as _},
};

const CONTENT_WIDTH: f32 = 860.0;

#[derive(Default)]
pub struct DownloadsPage {
    items: Vec<DownloadItem>,
}

impl EventEmitter<DownloadAction> for DownloadsPage {}

impl DownloadsPage {
    pub fn set_items(&mut self, items: Vec<DownloadItem>, cx: &mut Context<Self>) {
        if self.items != items {
            self.items = items;
            cx.notify();
        }
    }

    fn button(
        &self,
        index: usize,
        slot: &'static str,
        button: Option<(&'static str, DownloadAction)>,
        width: f32,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some((label, action)) = button else {
            return div().flex_none().w(px(width)).into_any_element();
        };
        let view = cx.entity();
        text_button((slot, index), label, width, p, move |_, cx| {
            view.update(cx, |_, cx| cx.emit(action));
        })
    }

    fn row(&self, index: usize, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let item = &self.items[index];
        let (first, second) = state_buttons(item);
        let remove =
            (!item.state.is_active()).then_some(("Remove", DownloadAction::Remove(item.key)));
        let reveal = Some(("Show in folder", DownloadAction::Reveal(item.key)));
        let hover = p.hover;
        div()
            .id(("download-row", index))
            .flex_none()
            .h(px(64.))
            .px(px(8.))
            .gap(px(8.))
            .rounded(px(metrics::RADIUS_SM))
            .flex()
            .items_center()
            .hover(move |s| s.bg(hover))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().truncate().child(item.file_name()))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(type_scale::UI_S))
                            .text_color(p.text_3)
                            .child(format!("{} · {}", item.status(), item.url)),
                    )
                    .when(item.state.is_active(), |d| d.child(progress_line(item, p))),
            )
            .child(self.button(index, "row-first", first, 80., p, cx))
            .child(self.button(index, "row-second", second, 80., p, cx))
            .child(self.button(index, "row-reveal", reveal, 120., p, cx))
            .child(self.button(index, "row-remove", remove, 80., p, cx))
            .into_any_element()
    }
}

impl Render for DownloadsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette().clone();
        let rows: Vec<AnyElement> = (0..self.items.len()).map(|i| self.row(i, &p, cx)).collect();
        let view = cx.entity();
        let clear = text_button("downloads-clear", "Clear list", 100., &p, move |_, cx| {
            view.update(cx, |_, cx| cx.emit(DownloadAction::ClearFinished));
        });

        div()
            .id("downloads-page")
            .flex_1()
            .w_full()
            .min_h_0()
            .bg(p.raised)
            .flex()
            .flex_col()
            .items_center()
            .font_family(theme::SANS)
            .text_color(p.text)
            .child(
                div()
                    .w_full()
                    .max_w(px(CONTENT_WIDTH))
                    .h_full()
                    .min_h_0()
                    .px(px(16.))
                    .pt(px(40.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .font_family(theme::SERIF)
                                    .text_size(px(type_scale::TITLE))
                                    .child("Downloads"),
                            )
                            .child(clear),
                    )
                    .child(
                        div()
                            .id("downloads-list")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .when(rows.is_empty(), |d| {
                                d.child(div().text_color(p.text_3).child("No downloads yet."))
                            })
                            .children(rows),
                    ),
            )
    }
}
