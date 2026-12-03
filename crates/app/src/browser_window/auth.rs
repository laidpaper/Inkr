//! This window's part in HTTP authentication: the form that stands in for a page asking for a
//! user name and password.

use gpui::{Context, Entity, Window};
use inkr_core::{auth_realm, origin_label, origin_of, RequestId, TabId};
use inkr_engine::auth;
use inkr_ui::auth_form::{AuthForm, AuthFormEvent};

use super::BrowserWindow;

/// A sign-in prompt waiting for the user.
pub(super) struct SignIn {
    pub tab: TabId,
    request: RequestId,
    site: String,
    realm: Option<String>,
}

impl BrowserWindow {
    pub(super) fn on_auth_request(
        &mut self,
        tab: TabId,
        request: RequestId,
        url: &str,
        challenge: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let origin = origin_of(url);
        let site = origin.as_deref().map_or(url, origin_label).to_owned();
        tracing::info!(?tab, %site, "sign-in asked");
        // One at a time for a tab; a second one (another picture on the page) is given up.
        if self.sign_ins.iter().any(|s| s.tab == tab) {
            auth::answer(request, None);
            return;
        }
        self.sign_ins.push(SignIn {
            tab,
            request,
            site,
            realm: auth_realm(challenge),
        });
        self.update_busy(tab);
        self.apply_visibility();
        self.show_sign_in(window, cx);
        cx.notify();
    }

    /// The prompt of the tab in front.
    pub(super) fn sign_in(&self) -> Option<&SignIn> {
        self.sign_ins
            .iter()
            .find(|s| Some(s.tab) == self.state.active)
    }

    /// Puts the question of the tab in front into the form and gives it the keyboard.
    pub(super) fn show_sign_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sign_in) = self.sign_in() else {
            self.sign_in_shown = None;
            return;
        };
        let (request, site, realm) = (sign_in.request, sign_in.site.clone(), sign_in.realm.clone());
        // The page is hidden now; the keyboard is the form's.
        if let Some(engine) = &self.engine {
            engine.release_focus();
        }
        let same = self.sign_in_shown.replace(request) == Some(request);
        self.auth_form.update(cx, |form, cx| {
            if same {
                form.focus(window, cx);
            } else {
                form.ask(site.into(), realm.map(Into::into), window, cx);
            }
        });
    }

    /// Gives up the prompts of the pages that `gone` picks.
    pub(super) fn drop_sign_ins(&mut self, gone: impl Fn(TabId) -> bool) {
        let mut dropped = Vec::new();
        self.sign_ins.retain(|s| {
            let drop = gone(s.tab);
            if drop {
                auth::answer(s.request, None);
                dropped.push(s.tab);
            }
            !drop
        });
        for tab in dropped {
            self.update_busy(tab);
        }
    }

    pub(super) fn on_auth_form(
        &mut self,
        _form: &Entity<AuthForm>,
        event: &AuthFormEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self
            .sign_ins
            .iter()
            .position(|s| Some(s.tab) == self.state.active)
        else {
            return;
        };
        let answered = self.sign_ins.remove(index);
        match event {
            AuthFormEvent::SignIn { user, password } => {
                tracing::info!(site = %answered.site, "signing in");
                auth::answer(answered.request, Some((user, password)));
            }
            AuthFormEvent::Cancel => {
                tracing::info!(site = %answered.site, "sign-in cancelled");
                auth::answer(answered.request, None);
            }
        }
        self.sign_in_shown = None;
        self.update_busy(answered.tab);
        self.apply_visibility();
        window.focus(&self.focus_handle);
        self.focus_active_page(window, cx);
        cx.notify();
    }
}
