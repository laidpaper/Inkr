//! Close / Minimize / Maximize-Restore as colored circles (macOS and Linux style) for the custom
//! title bar (ADR-005). A circle darkens slightly when the pointer is over it, and the circles
//! turn grey while the window is not active.
//!
//! Each circle sits in a larger transparent hit box carrying a `WindowControlArea`: on Windows GPUI
//! answers `WM_NCHITTEST` with it, so Windows itself minimizes/maximizes/closes (and shows snap
//! layouts on Maximize). The hit boxes must be *siblings* of the drag region in the tree, never
//! children of it, and each must `occlude()` the mouse (see ADR-005).

use gpui::{
    div, prelude::*, px, App, Hsla, IntoElement, RenderOnce, SharedString, Window,
    WindowControlArea,
};

use crate::theme::{Palette, PaletteExt as _};

/// Which end of the tab strip holds the controls. macOS puts them on the left (close, minimize,
/// maximize); most Linux desktops on the right (minimize, maximize, close).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// Change this one value to move the controls.
pub const SIDE: Side = Side::Right;

const CIRCLE: f32 = 14.0;
const HIT_BOX: f32 = 20.0;
const GAP: f32 = 2.0;
const PADDING_X: f32 = 12.0;

/// Width of the three circles with their gaps and padding.
pub const WIDTH: f32 = 3.0 * HIT_BOX + 2.0 * GAP + 2.0 * PADDING_X;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Close,
    Minimize,
    Maximize,
}

#[derive(IntoElement)]
pub struct WindowControls;

impl RenderOnce for WindowControls {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.palette().clone();
        let active = window.is_window_active();

        let order = match SIDE {
            Side::Right => [Kind::Minimize, Kind::Maximize, Kind::Close],
            Side::Left => [Kind::Close, Kind::Minimize, Kind::Maximize],
        };

        div()
            .id("window-controls")
            .flex_none()
            .h_full()
            .px(px(PADDING_X))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(GAP))
            .children(order.map(|kind| control(kind, active, &p)))
    }
}

fn control(kind: Kind, active: bool, p: &Palette) -> impl IntoElement {
    let (id, area, color) = match kind {
        Kind::Close => ("window-close", WindowControlArea::Close, p.control_close),
        Kind::Minimize => ("window-min", WindowControlArea::Min, p.control_minimize),
        Kind::Maximize => ("window-max", WindowControlArea::Max, p.control_maximize),
    };
    // Grey circles while the window is in the background, like macOS; hovering shows the color.
    let fill: Hsla = if active { color } else { p.border_strong };
    let hover_fill = darker(color);
    let group = SharedString::from(id);

    div()
        .id(SharedString::from(id))
        // Each hit box blocks the mouse for everything beneath it. The focusable root view would
        // otherwise call `prevent_default()` on these clicks, and GPUI then never hands the
        // non-client click to Windows (see ADR-005). Each circle has its own hover group so it
        // stays hoverable while blocking.
        .group(group.clone())
        .occlude()
        .flex_none()
        .size(px(HIT_BOX))
        .flex()
        .items_center()
        .justify_center()
        .window_control_area(area)
        .child(
            div()
                .size(px(CIRCLE))
                .rounded_full()
                .bg(fill)
                .group_hover(group, move |s| s.bg(hover_fill)),
        )
}

/// The color a circle shows under the pointer: a little darker than at rest.
fn darker(color: Hsla) -> Hsla {
    Hsla {
        l: (color.l - 0.07).max(0.0),
        ..color
    }
}
