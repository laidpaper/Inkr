//! This window's part in site permissions: the bar that asks, and the site menu behind the icon
//! left of the address.

use std::{rc::Rc, time::Duration};

use gpui::{point, px, AnyElement, Context, IntoElement as _, Window};
use inkr_core::{origin_label, origin_of, PermissionKind, RequestId, TabId};
use inkr_engine::{permissions as engine, PageView as _};
use inkr_ui::{context_menu::MenuItem, notice_bar::NoticeBar};

use super::BrowserWindow;
use crate::permissions;

/// How long after a choice the site menu comes back.
const REOPEN_AFTER: Duration = Duration::from_millis(150);

/// A request waiting for the user.
pub(super) struct Ask {
    pub tab: TabId,
    pub request: RequestId,
    pub origin: String,
    pub kind: PermissionKind,
}

/// The kinds the site menu always lists; others appear once they were answered.
const LISTED: [PermissionKind; 4] = [
    PermissionKind::Camera,
    PermissionKind::Microphone,
    PermissionKind::Location,
    PermissionKind::Notifications,
];

#[derive(Clone, Copy)]
enum SiteCommand {
    Cycle(PermissionKind),
    ClearData,
}

impl BrowserWindow {
    pub(super) fn on_permission_request(
        &mut self,
        tab: TabId,
        request: RequestId,
        url: &str,
        kind: PermissionKind,
        cx: &mut Context<Self>,
    ) {
        let Some(origin) = origin_of(url) else {
            tracing::info!(%url, "refusing a permission to an address without an origin");
            engine::answer(request, false);
            return;
        };
        if let Some(allow) = permissions::get(cx, &origin, kind) {
            tracing::info!(%origin, kind = kind.as_str(), allow, "permission answered as saved");
            engine::answer(request, allow);
            return;
        }
        tracing::info!(%origin, kind = kind.as_str(), "permission asked");
        self.asks.push(Ask {
            tab,
            request,
            origin,
            kind,
        });
        self.update_busy(tab);
        cx.notify();
    }

    /// Refuses (for now) what the pages that `gone` picks were waiting for.
    pub(super) fn drop_asks(&mut self, gone: impl Fn(TabId) -> bool) {
        let mut dropped = Vec::new();
        self.asks.retain(|ask| {
            let drop = gone(ask.tab);
            if drop {
                engine::answer(ask.request, false);
                dropped.push(ask.tab);
            }
            !drop
        });
        for tab in dropped {
            self.update_busy(tab);
        }
    }

    /// The user answered the bar: `Some(allow)` is remembered, `None` (closed) is not.
    fn answer_ask(&mut self, request: RequestId, answer: Option<bool>, cx: &mut Context<Self>) {
        let Some(ask) = self.asks.iter().find(|a| a.request == request) else {
            return;
        };
        let (origin, kind) = (ask.origin.clone(), ask.kind);
        if let Some(allow) = answer {
            permissions::set(cx, &origin, kind, Some(allow));
        }
        // The same question from other frames and tabs has its answer too.
        let mut answered = Vec::new();
        self.asks.retain(|a| {
            let same =
                a.request == request || (answer.is_some() && a.origin == origin && a.kind == kind);
            if same {
                engine::answer(a.request, answer == Some(true));
                answered.push(a.tab);
            }
            !same
        });
        for tab in answered {
            self.update_busy(tab);
        }
        cx.notify();
    }

    /// The bar that asks the first question of the tab in front.
    pub(super) fn permission_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ask = self
            .asks
            .iter()
            .find(|a| Some(a.tab) == self.state.active)?;
        let request = ask.request;
        let view = cx.entity();
        Some(
            NoticeBar {
                text: format!("{} wants to {}", origin_label(&ask.origin), ask.kind.wish()).into(),
                buttons: vec!["Allow".into(), "Block".into()],
                on_choose: Rc::new(move |choice, _, cx| {
                    view.update(cx, |this, cx| {
                        this.answer_ask(request, choice.map(|i| i == 0), cx)
                    })
                }),
            }
            .into_any_element(),
        )
    }

    /// Whether the user went on past a certificate error to this address.
    fn is_excepted(&self, _url: &str) -> bool {
        false
    }

    pub(super) fn open_site_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(url) = self.state.active_tab().map(|t| t.url.clone()) else {
            return;
        };
        let Some(origin) = origin_of(&url) else {
            return;
        };
        let secure = origin.starts_with("https://") && !self.is_excepted(&url);
        let summary = if secure {
            "Connection is secure"
        } else {
            "Connection is not secure"
        };
        let mut items = vec![MenuItem {
            label: summary.into(),
            enabled: false,
            separator_before: false,
        }];
        let mut commands = Vec::new();
        for kind in PermissionKind::ALL {
            let saved = permissions::get(cx, &origin, kind);
            if saved.is_none() && !LISTED.contains(&kind) {
                continue;
            }
            let word = match saved {
                Some(true) => "allowed",
                Some(false) => "blocked",
                None => "ask",
            };
            items.push(MenuItem {
                label: format!("{}: {word}", kind.label()).into(),
                enabled: true,
                separator_before: commands.is_empty(),
            });
            commands.push(SiteCommand::Cycle(kind));
        }
        items.push(MenuItem {
            label: "Clear site data".into(),
            enabled: true,
            separator_before: true,
        });
        commands.push(SiteCommand::ClearData);

        let pill = self.omnibox.read(cx).bounds();
        let at = point(pill.origin.x, pill.origin.y + pill.size.height + px(6.));
        self.open_popup_menu(at, items, window, cx, move |this, index, window, cx| {
            // The first row only says something.
            match index.checked_sub(1).and_then(|i| commands.get(i)) {
                Some(SiteCommand::Cycle(kind)) => {
                    let next = match permissions::get(cx, &origin, *kind) {
                        None => Some(true),
                        Some(true) => Some(false),
                        Some(false) => None,
                    };
                    permissions::set(cx, &origin, *kind, next);
                    // Shown again, with what it says now. A moment later: the window is made
                    // active again after the first menu closes, which would close the second.
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(REOPEN_AFTER).await;
                        let _ =
                            this.update_in(cx, |this, window, cx| this.open_site_menu(window, cx));
                    })
                    .detach();
                }
                Some(SiteCommand::ClearData) => {
                    tracing::info!(%origin, "clearing site data");
                    this.with_active_page(|page| page.clear_site_data(&origin));
                }
                None => {}
            }
        });
    }
}
