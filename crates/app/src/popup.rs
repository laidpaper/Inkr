//! P0 airspace spike: a borderless `WindowKind::PopUp` window shown over the WebView2 area.
//! Closes on Escape or when it loses activation (click outside). Removed or replaced in P1.

use gpui::{
    div, prelude::*, px, Context, FocusHandle, Focusable, IntoElement, KeyDownEvent, Render, Window,
};
use gpui_component::ActiveTheme as _;

pub struct Popup {
    focus: FocusHandle,
}

impl Popup {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus);
        cx.observe_window_activation(window, |_, window, _cx| {
            if !window.is_window_active() {
                tracing::info!("popup lost activation, closing");
                window.remove_window();
            }
        })
        .detach();
        Self { focus }
    }
}

impl Focusable for Popup {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Popup {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .id("popup")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_, ev: &KeyDownEvent, window, _cx| {
                tracing::info!(key = %ev.keystroke.key, "popup key");
                if ev.keystroke.key == "escape" {
                    window.remove_window();
                }
            }))
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .border_1()
            .border_color(theme.border)
            .child(div().p(px(12.)).child("Popup over WebView2 — Esc to close"))
    }
}
