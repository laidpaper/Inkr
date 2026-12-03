//! The Extensions page (`inkr://extensions`): what is installed, and ways to add, switch and
//! remove. A view over rows it is given; it knows nothing about files or the engine.

use gpui::{
    div, prelude::*, px, AnyElement, Context, EventEmitter, IntoElement, Render, SharedString,
    Window,
};

use crate::theme::{self, metrics, type_scale, Palette, PaletteExt as _};

const CONTENT_WIDTH: f32 = 720.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionRow {
    pub id: String,
    pub name: SharedString,
    /// Empty when unknown.
    pub version: SharedString,
    pub enabled: bool,
    pub has_settings: bool,
    /// It blocks requests, so it stands in for Inkr's own blocking while enabled.
    pub blocks: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtensionsEvent {
    AddArchive,
    AddFolder,
    SetEnabled { id: String, on: bool },
    Remove(String),
    OpenSettings(String),
}

#[derive(Default)]
pub struct ExtensionsPage {
    rows: Vec<ExtensionRow>,
    status: SharedString,
    busy: bool,
    /// A private run manages nothing.
    private: bool,
}

impl EventEmitter<ExtensionsEvent> for ExtensionsPage {}

impl ExtensionsPage {
    pub fn set_rows(&mut self, rows: Vec<ExtensionRow>, cx: &mut Context<Self>) {
        self.rows = rows;
        cx.notify();
    }

    /// Whether something is being done, and what to say about it (or about how it ended).
    pub fn set_status(
        &mut self,
        busy: bool,
        status: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.busy = busy;
        self.status = status.into();
        cx.notify();
    }

    pub fn set_private(&mut self, private: bool) {
        self.private = private;
    }

    fn button(
        &self,
        id: impl Into<gpui::ElementId>,
        label: &'static str,
        event: ExtensionsEvent,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ready = !self.busy && !self.private;
        let (hover, press) = (p.hover, p.press);
        div()
            .id(id)
            .flex_none()
            .h(px(32.))
            .px(px(14.))
            .rounded(px(16.))
            .border_1()
            .border_color(p.border)
            .flex()
            .items_center()
            .text_size(px(type_scale::UI_M))
            .text_color(if ready { p.text_2 } else { p.text_3 })
            .when(ready, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .active(move |s| s.bg(press))
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(event.clone())))
            })
            .child(label)
            .into_any_element()
    }

    fn row(&self, index: usize, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let row = self.rows[index].clone();
        let mut detail = if row.enabled { "On" } else { "Off" }.to_owned();
        if !row.version.is_empty() {
            detail = format!("{detail} · version {}", row.version);
        }
        if row.enabled && row.blocks {
            detail.push_str(" · blocks ads instead of Inkr");
        }
        let toggle = self.button(
            ("extension-toggle", index),
            if row.enabled { "Turn off" } else { "Turn on" },
            ExtensionsEvent::SetEnabled {
                id: row.id.clone(),
                on: !row.enabled,
            },
            p,
            cx,
        );
        let settings = (row.has_settings && row.enabled).then(|| {
            self.button(
                ("extension-settings", index),
                "Settings",
                ExtensionsEvent::OpenSettings(row.id.clone()),
                p,
                cx,
            )
        });
        let remove = self.button(
            ("extension-remove", index),
            "Remove",
            ExtensionsEvent::Remove(row.id.clone()),
            p,
            cx,
        );
        div()
            .h(px(64.))
            .px(px(12.))
            .rounded(px(metrics::RADIUS_MD))
            .border_1()
            .border_color(p.border)
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(row.name))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(type_scale::UI_S))
                            .text_color(p.text_3)
                            .child(detail),
                    ),
            )
            .children(settings)
            .child(toggle)
            .child(remove)
            .into_any_element()
    }
}

impl Render for ExtensionsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette().clone();
        let rows: Vec<AnyElement> = (0..self.rows.len()).map(|i| self.row(i, &p, cx)).collect();
        let add_zip = self.button(
            "extension-add-zip",
            "Add from .zip",
            ExtensionsEvent::AddArchive,
            &p,
            cx,
        );
        let add_folder = self.button(
            "extension-add-folder",
            "Add from folder",
            ExtensionsEvent::AddFolder,
            &p,
            cx,
        );
        let note = if self.private {
            "Extensions are managed in a normal window."
        } else {
            "Extensions can read and change the pages you visit. Add only ones you trust. \
             Inkr never downloads or updates them by itself."
        };
        div()
            .id("extensions-page")
            .flex_1()
            .w_full()
            .min_h_0()
            .overflow_y_scroll()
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
                    .px(px(16.))
                    .pt(px(40.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(
                        div()
                            .font_family(theme::SERIF)
                            .text_size(px(type_scale::TITLE))
                            .child("Extensions"),
                    )
                    .child(div().text_color(p.text_2).child(note))
                    .child(div().flex().gap(px(8.)).child(add_zip).child(add_folder))
                    .child(
                        div()
                            .min_h(px(24.))
                            .text_color(p.text_2)
                            .child(self.status.clone()),
                    )
                    .when(self.rows.is_empty(), |d| {
                        d.child(
                            div()
                                .font_family(theme::SERIF)
                                .text_size(px(type_scale::BODY_SERIF))
                                .text_color(p.text_2)
                                .child("No extensions added."),
                        )
                    })
                    .children(rows),
            )
    }
}
