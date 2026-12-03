//! What is shown instead of the browser when the WebView2 runtime is missing or too old.

use gpui::{
    div, prelude::*, px, size, App, Bounds, Context, IntoElement, Render, SharedString,
    TitlebarOptions, Window, WindowBounds, WindowOptions,
};
use inkr_ui::theme::{self, type_scale, PaletteExt as _};

struct Notice {
    message: SharedString,
}

impl Render for Notice {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette().clone();
        div()
            .size_full()
            .bg(p.raised)
            .text_color(p.text)
            .font_family(theme::SANS)
            .p(px(32.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .font_family(theme::SERIF)
                    .text_size(px(type_scale::TITLE))
                    .child("Inkr needs WebView2"),
            )
            .child(
                div()
                    .font_family(theme::SERIF)
                    .text_size(px(type_scale::BODY_SERIF))
                    .text_color(p.text_2)
                    .child(self.message.clone()),
            )
            .child(
                div()
                    .id("get-runtime")
                    .h(px(38.))
                    .w(px(260.))
                    .rounded(px(19.))
                    .bg(p.accent)
                    .text_color(p.on_accent)
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(cx.listener(|_, _, _, _| {
                        if let Err(e) = inkr_engine::open_runtime_download() {
                            tracing::error!(error = %e, "could not open the download page");
                        }
                    }))
                    .child("Install the WebView2 Runtime"),
            )
    }
}

/// Opens the notice; `found` is the version there is, if any.
pub fn open(found: Option<&str>, cx: &mut App) -> anyhow::Result<()> {
    let message: SharedString = match found {
        None => "The Microsoft Edge WebView2 Runtime, which shows web pages, is not installed. \
                 Install it from Microsoft, then start Inkr again."
            .into(),
        Some(version) => format!(
            "The installed Microsoft Edge WebView2 Runtime ({version}) is too old. Update it from \
             Microsoft, then start Inkr again."
        )
        .into(),
    };
    let bounds = Bounds::centered(None, size(px(560.), px(300.)), cx);
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Inkr".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
        |window, cx| {
            theme::apply(window, cx);
            window.set_window_title("Inkr needs WebView2");
            cx.new(|_| Notice { message })
        },
    )?;
    Ok(())
}
