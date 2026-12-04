//! The notice that repeated crashes of the engine's GPU process turned graphics acceleration off
//! (ADR-013). A bar above the page, like the other notices (ADR-004).

use std::rc::Rc;

use gpui::{AnyElement, Context, IntoElement as _};
use inkr_core::{InternalPage, CRASHES_TO_TURN_OFF};
use inkr_ui::notice_bar::NoticeBar;

use super::BrowserWindow;
use crate::graphics;

impl BrowserWindow {
    pub(super) fn graphics_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !graphics::model(cx).read(cx).turned_off {
            return None;
        }
        let view = cx.entity();
        let text = format!(
            "The graphics process stopped {CRASHES_TO_TURN_OFF} times, so Inkr will draw pages \
             without graphics acceleration from the next start."
        );
        Some(
            NoticeBar {
                text: text.into(),
                buttons: vec!["Settings".into()],
                on_choose: Rc::new(move |choice, window, cx| {
                    graphics::dismiss_notice(cx);
                    if choice == Some(0) {
                        view.update(cx, |this, cx| {
                            this.open_internal(InternalPage::Settings, window, cx)
                        });
                    }
                }),
            }
            .into_any_element(),
        )
    }
}
