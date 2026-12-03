//! The shield in the address bar and its menu.

use gpui::{point, px, Context, Pixels, Point, Window};
use inkr_core::{url_input::host_of, InternalPage};
use inkr_engine::PageView as _;
use inkr_ui::{context_menu::MenuItem, omnibox::Shield, theme::metrics};

use super::BrowserWindow;
use crate::shields;

impl BrowserWindow {
    /// What the shield shows for the active tab: nothing on pages that are not from the web.
    pub(super) fn shield_state(&self, cx: &Context<Self>) -> Option<Shield> {
        let tab = self.state.active_tab()?;
        let host = host_of(&tab.url)?;
        Some(Shield {
            on: shields::is_on(cx)
                && !shields::extension_blocks(cx)
                && shields::enabled_for(cx, &host),
            blocked: tab.blocked,
        })
    }

    /// Only the shield changed (a request was refused): cheaper than `sync_chrome`.
    pub(super) fn sync_shield(&mut self, cx: &mut Context<Self>) {
        let shield = self.shield_state(cx);
        self.omnibox
            .update(cx, |omnibox, cx| omnibox.set_shield(shield, cx));
    }

    pub(super) fn open_shield_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shield) = self.shield_state(cx) else {
            return;
        };
        if shields::extension_blocks(cx) {
            self.open_handed_over_menu(window, cx);
            return;
        }
        let Some(host) = self.state.active_tab().and_then(|t| host_of(&t.url)) else {
            return;
        };
        let everywhere = shields::is_on(cx);
        let summary = if !everywhere {
            "Ad blocking is off".to_owned()
        } else if !shields::is_ready(cx) {
            "Filters are not loaded yet".to_owned()
        } else if !shield.on {
            "Blocking is off for this site".to_owned()
        } else {
            format!("{} blocked on this page", shield.blocked)
        };
        let toggle = if !everywhere {
            "Turn ad blocking on"
        } else if shield.on {
            "Allow ads on this site"
        } else {
            "Block ads on this site"
        };
        let items = vec![
            MenuItem {
                label: summary.into(),
                enabled: false,
                separator_before: false,
            },
            MenuItem {
                label: toggle.into(),
                enabled: true,
                separator_before: true,
            },
        ];
        let at = self.shield_menu_position(cx);
        let turn_on = !shield.on;
        self.open_popup_menu(at, items, window, cx, move |this, _, window, cx| {
            if everywhere {
                shields::set_enabled(cx, &host, turn_on);
                this.reload_filtered(window, cx);
            } else {
                this.set_blocking(true, window, cx);
            }
        });
    }

    /// The shield's menu while an extension does the blocking.
    fn open_handed_over_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = vec![
            MenuItem {
                label: "An extension blocks ads".into(),
                enabled: false,
                separator_before: false,
            },
            MenuItem {
                label: "Manage extensions".into(),
                enabled: true,
                separator_before: true,
            },
        ];
        let at = self.shield_menu_position(cx);
        self.open_popup_menu(at, items, window, cx, |this, _, window, cx| {
            this.open_internal(InternalPage::Extensions, window, cx);
        });
    }

    fn shield_menu_position(&self, cx: &Context<Self>) -> Point<Pixels> {
        let pill = self.omnibox.read(cx).bounds();
        point(
            pill.origin.x + pill.size.width - px(metrics::MENU_WIDTH),
            pill.origin.y + pill.size.height + px(6.),
        )
    }

    /// The switch for blocking as a whole.
    pub(super) fn set_blocking(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        shields::set_on(cx, on);
        self.reload_filtered(window, cx);
    }

    /// Shows the page under the new rules.
    fn reload_filtered(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_active_page(|page| page.reload());
        self.sync_chrome(window, cx);
    }
}
