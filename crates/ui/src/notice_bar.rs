//! A one-line question above the page (a permission request, a blocked popup): some text, a few
//! buttons and a close button. It shrinks the content area; it never lies over the page (ADR-004).

use std::rc::Rc;

use gpui::{div, prelude::*, px, App, IntoElement, RenderOnce, SharedString, Window};

use crate::{
    download_bar::text_button,
    icons::Icon,
    theme::{metrics, PaletteExt as _},
};

pub const NOTICE_HEIGHT: f32 = 48.0;
const BUTTON_WIDTH: f32 = 100.0;

/// Called with the index of the button, or `None` for the close button.
pub type OnNotice = Rc<dyn Fn(Option<usize>, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct NoticeBar {
    pub text: SharedString,
    /// At most a few, with short labels.
    pub buttons: Vec<SharedString>,
    pub on_choose: OnNotice,
}

impl RenderOnce for NoticeBar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.palette().clone();
        let on = self.on_choose;
        let buttons: Vec<_> = self
            .buttons
            .into_iter()
            .enumerate()
            .map(|(index, label)| {
                let on = on.clone();
                text_button(
                    ("notice-button", index),
                    label,
                    BUTTON_WIDTH,
                    &p,
                    move |window, cx| on(Some(index), window, cx),
                )
            })
            .collect();
        let hover = p.hover;
        div()
            .id("notice-bar")
            .flex_none()
            .w_full()
            .h(px(NOTICE_HEIGHT))
            .px(px(12.))
            .gap(px(8.))
            .flex()
            .flex_row()
            .items_center()
            .bg(p.accent_soft)
            .border_b_1()
            .border_color(p.border)
            .child(div().flex_1().min_w_0().truncate().child(self.text))
            .children(buttons)
            .child(
                div()
                    .id("notice-close")
                    .flex_none()
                    .size(px(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(metrics::RADIUS_MD))
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .on_click(move |_, window, cx| on(None, window, cx))
                    .child(Icon::X.svg(metrics::ICON_OMNIBOX, p.text_2)),
            )
    }
}
