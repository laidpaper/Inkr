//! The notice that a newer Inkr is ready to install, or out (ADR-014). A bar above the page, like
//! the other notices (ADR-004).

use std::rc::Rc;

use gpui::{AnyElement, Context, IntoElement as _};
use inkr_ui::notice_bar::NoticeBar;

use super::BrowserWindow;
use crate::update::{self, Offer};

impl BrowserWindow {
    pub(super) fn update_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let model = update::model(cx);
        let (offer, dismissed) = {
            let m = model.read(cx);
            (m.offer.clone(), m.dismissed)
        };
        if dismissed {
            return None;
        }
        let view = cx.entity();
        let (text, button) = match offer {
            Offer::None => return None,
            Offer::Ready { version, .. } => (
                format!("Inkr {version} is ready to install."),
                "Restart to update",
            ),
            Offer::Available { version, .. } => {
                (format!("Inkr {version} is out."), "Download page")
            }
        };
        Some(
            NoticeBar {
                text: text.into(),
                buttons: vec![button.into()],
                on_choose: Rc::new(move |choice, window, cx| {
                    if choice != Some(0) {
                        update::dismiss(cx);
                        return;
                    }
                    match update::model(cx).read(cx).offer.clone() {
                        Offer::Ready { .. } => update::restart_to_update(cx),
                        Offer::Available { page, .. } => {
                            update::dismiss(cx);
                            view.update(cx, |this, cx| this.open_addresses(&[page], window, cx));
                        }
                        Offer::None => {}
                    }
                }),
            }
            .into_any_element(),
        )
    }
}
