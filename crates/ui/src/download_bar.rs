//! The bar below the page that shows the newest download (ADR-011). It shrinks the content area; it
//! never lies over the page.

use std::rc::Rc;

use gpui::{
    div, prelude::*, px, relative, AnyElement, App, ElementId, IntoElement, RenderOnce,
    SharedString, Window,
};
use inkr_core::{DownloadControl, DownloadItem, DownloadState};

use crate::{
    icons::Icon,
    theme::{metrics, type_scale, Palette, PaletteExt as _},
};

pub const BAR_HEIGHT: f32 = 56.0;

/// What a button of the bar or of the downloads page asks for. Downloads are named by their key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadAction {
    Control(i64, DownloadControl),
    Open(i64),
    Reveal(i64),
    Remove(i64),
    ClearFinished,
    ShowAll,
    CloseBar,
}

pub type OnDownload = Rc<dyn Fn(DownloadAction, &mut Window, &mut App)>;

/// A button's label and what it asks for.
pub(crate) type Button = Option<(&'static str, DownloadAction)>;

/// The buttons that fit a download's state: the first one and the second.
pub(crate) fn state_buttons(item: &DownloadItem) -> (Button, Button) {
    let key = item.key;
    let control = |c| DownloadAction::Control(key, c);
    match item.state {
        DownloadState::Running => (
            Some(("Pause", control(DownloadControl::Pause))),
            Some(("Cancel", control(DownloadControl::Cancel))),
        ),
        DownloadState::Paused => (
            Some(("Resume", control(DownloadControl::Resume))),
            Some(("Cancel", control(DownloadControl::Cancel))),
        ),
        DownloadState::Completed => (None, Some(("Open", DownloadAction::Open(key)))),
        DownloadState::Interrupted if item.can_resume && item.engine.is_some() => {
            (None, Some(("Resume", control(DownloadControl::Resume))))
        }
        DownloadState::Interrupted | DownloadState::Cancelled => (None, None),
    }
}

/// A thin line filled as far as the download has come.
pub(crate) fn progress_line(item: &DownloadItem, p: &Palette) -> AnyElement {
    let fraction = item.fraction().unwrap_or(0.0);
    div()
        .w_full()
        .h(px(3.))
        .rounded(px(1.5))
        .bg(p.border)
        .child(
            div()
                .h_full()
                .rounded(px(1.5))
                .bg(p.accent)
                .w(relative(fraction)),
        )
        .into_any_element()
}

/// A text button of a fixed width.
pub(crate) fn text_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    width: f32,
    p: &Palette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let (hover, press) = (p.hover, p.press);
    div()
        .id(id)
        .flex_none()
        .w(px(width))
        .h(px(30.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(15.))
        .border_1()
        .border_color(p.border)
        .cursor_pointer()
        .text_size(px(type_scale::UI_S))
        .text_color(p.text)
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(press))
        .on_click(move |_, window, cx| on_click(window, cx))
        .child(label.into())
        .into_any_element()
}

#[derive(IntoElement)]
pub struct DownloadBar {
    pub item: DownloadItem,
    /// How many other downloads are still going.
    pub others: usize,
    pub on_action: OnDownload,
}

impl RenderOnce for DownloadBar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.palette().clone();
        let on = self.on_action;
        let act = |action: DownloadAction| {
            let on = on.clone();
            move |window: &mut Window, cx: &mut App| on(action, window, cx)
        };
        // Fixed slots, so that a button does not move when another one goes.
        let slot = |id: &'static str, button: Option<(&'static str, DownloadAction)>| match button {
            Some((label, action)) => text_button(id, label, 80., &p, act(action)),
            None => div().flex_none().w(px(80.)).into_any_element(),
        };
        let (first, second) = state_buttons(&self.item);
        let mut status = self.item.status();
        if self.others > 0 {
            status.push_str(&format!(" · {} more downloading", self.others));
        }
        let close_hover = p.hover;
        let close = act(DownloadAction::CloseBar);

        div()
            .id("download-bar")
            .flex_none()
            .w_full()
            .h(px(BAR_HEIGHT))
            .px(px(12.))
            .gap(px(8.))
            .flex()
            .flex_row()
            .items_center()
            .bg(p.raised)
            .border_t_1()
            .border_color(p.border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .flex()
                            .gap(px(12.))
                            .child(div().truncate().child(self.item.file_name()))
                            .child(
                                div()
                                    .flex_none()
                                    .text_color(p.text_3)
                                    .text_size(px(type_scale::UI_S))
                                    .child(status),
                            ),
                    )
                    .when(self.item.state.is_active(), |d| {
                        d.child(progress_line(&self.item, &p))
                    }),
            )
            .child(slot("download-first", first))
            .child(slot("download-second", second))
            .child(text_button(
                "download-reveal",
                "Show in folder",
                120.,
                &p,
                act(DownloadAction::Reveal(self.item.key)),
            ))
            .child(text_button(
                "download-all",
                "All downloads",
                120.,
                &p,
                act(DownloadAction::ShowAll),
            ))
            .child(
                div()
                    .id("download-close")
                    .flex_none()
                    .size(px(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(metrics::RADIUS_MD))
                    .cursor_pointer()
                    .hover(move |s| s.bg(close_hover))
                    .on_click(move |_, window, cx| close(window, cx))
                    .child(Icon::X.svg(metrics::ICON_OMNIBOX, p.text_2)),
            )
    }
}
