//! Minimize / Maximize-Restore / Close for the custom title bar (ADR-005).
//!
//! The buttons carry `WindowControlArea`s: on Windows GPUI answers `WM_NCHITTEST` with them, so
//! Windows itself performs minimize/maximize/close (and shows snap layouts on Maximize). They
//! must therefore be *siblings* of the drag region in the tree, never children of it.

use gpui::{
    div, prelude::*, px, App, IntoElement, RenderOnce, SharedString, Window, WindowControlArea,
};

use crate::{
    icons::Icon,
    theme::{Palette, PaletteExt as _},
};

pub const CONTROL_WIDTH: f32 = 46.0;
const CONTROL_ICON: f32 = 14.0;

#[derive(IntoElement)]
pub struct WindowControls;

impl RenderOnce for WindowControls {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.palette().clone();
        let maximize_icon = if window.is_maximized() {
            Icon::Copy // "restore"
        } else {
            Icon::Square
        };

        div()
            .id("window-controls")
            .flex_none()
            .h_full()
            .flex()
            .flex_row()
            .child(control(
                "window-min",
                Icon::Minus,
                WindowControlArea::Min,
                false,
                &p,
            ))
            .child(control(
                "window-max",
                maximize_icon,
                WindowControlArea::Max,
                false,
                &p,
            ))
            .child(control(
                "window-close",
                Icon::X,
                WindowControlArea::Close,
                true,
                &p,
            ))
    }
}

fn control(
    id: &'static str,
    icon: Icon,
    area: WindowControlArea,
    is_close: bool,
    p: &Palette,
) -> impl IntoElement {
    let (hover_bg, hover_fg, press_bg) = if is_close {
        (p.danger, p.on_accent, p.danger.opacity(0.85))
    } else {
        (p.hover, p.text, p.press)
    };

    div()
        .id(SharedString::from(id))
        .flex_none()
        .w(px(CONTROL_WIDTH))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .text_color(p.text_2)
        // Block the mouse for everything beneath. The focusable root view would otherwise call
        // `prevent_default()` on this click, and GPUI then never hands the non-client click to
        // Windows, so the button would do nothing (see ADR-005).
        .occlude()
        .window_control_area(area)
        .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
        .active(move |s| s.bg(press_bg).text_color(hover_fg))
        .child(InheritedIcon(icon))
}

/// An icon tinted with the surrounding text color, so a parent's hover style recolors it.
#[derive(IntoElement)]
struct InheritedIcon(Icon);

impl RenderOnce for InheritedIcon {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        self.0.svg(CONTROL_ICON, window.text_style().color)
    }
}
