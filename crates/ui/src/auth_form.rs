//! The form that stands in for a page asking for a user name and password (ADR-011). The page is
//! hidden while it shows. What is typed is emitted once and forgotten.

use gpui::{
    div, prelude::*, px, AnyElement, App, Context, Entity, EventEmitter, Focusable as _,
    IntoElement, Render, SharedString, Subscription, Window,
};
use gpui_component::input::{Escape, Input, InputEvent, InputState};

use crate::theme::{self, metrics, type_scale, PaletteExt as _};

const WIDTH: f32 = 380.0;

/// Deliberately not `Debug`: it carries a password.
pub enum AuthFormEvent {
    SignIn { user: String, password: String },
    Cancel,
}

pub struct AuthForm {
    /// Who asks, and what the server calls the thing asked for.
    site: SharedString,
    realm: Option<SharedString>,
    user: Entity<InputState>,
    password: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<AuthFormEvent> for AuthForm {}

impl AuthForm {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let user = cx.new(|cx| InputState::new(window, cx).placeholder("User name"));
        let password = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Password")
                .masked(true)
        });
        let subscriptions = vec![
            cx.subscribe_in(&user, window, |this, _, event, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.password
                        .update(cx, |input, cx| input.focus(window, cx));
                }
            }),
            cx.subscribe_in(&password, window, |this, _, event, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.submit(window, cx);
                }
            }),
        ];
        Self {
            site: SharedString::default(),
            realm: None,
            user,
            password,
            _subscriptions: subscriptions,
        }
    }

    /// Starts empty for a new question and takes the keyboard.
    pub fn ask(
        &mut self,
        site: SharedString,
        realm: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.site = site;
        self.realm = realm;
        self.clear(window, cx);
        self.focus(window, cx);
        cx.notify();
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.user.update(cx, |input, cx| input.focus(window, cx));
    }

    pub fn is_focused(&self, window: &Window, cx: &App) -> bool {
        [&self.user, &self.password]
            .iter()
            .any(|input| input.read(cx).focus_handle(cx).is_focused(window))
    }

    /// Forgets what was typed.
    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for input in [&self.user, &self.password] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let user = self.user.read(cx).value().to_string();
        let password = self.password.read(cx).value().to_string();
        self.clear(window, cx);
        cx.emit(AuthFormEvent::SignIn { user, password });
    }
}

fn field(input: &Entity<InputState>, p: &theme::Palette) -> AnyElement {
    div()
        .h(px(38.))
        .rounded(px(metrics::RADIUS_MD))
        .border_1()
        .border_color(p.border_strong)
        .bg(p.field_focus)
        .flex()
        .items_center()
        .child(Input::new(input).appearance(false).bordered(false))
        .into_any_element()
}

impl Render for AuthForm {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette().clone();
        let button = |id: &'static str, label: &'static str, primary: bool| {
            div()
                .id(id)
                .h(px(38.))
                .px(px(18.))
                .rounded(px(19.))
                .border_1()
                .border_color(if primary { p.accent } else { p.border_strong })
                .when(primary, |d| d.bg(p.accent).text_color(p.on_accent))
                .when(!primary, |d| d.text_color(p.text_2))
                .flex()
                .items_center()
                .cursor_pointer()
                .child(label)
        };
        let realm = self
            .realm
            .clone()
            .map(|realm| div().text_color(p.text_3).truncate().child(realm));
        div()
            .id("auth-form")
            .on_action(cx.listener(|this, _: &Escape, window, cx| {
                this.clear(window, cx);
                cx.emit(AuthFormEvent::Cancel);
            }))
            .flex_1()
            .w_full()
            .bg(p.raised)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .font_family(theme::SANS)
            .text_color(p.text)
            .child(
                div()
                    .w(px(WIDTH))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .font_family(theme::SERIF)
                            .text_size(px(type_scale::TITLE))
                            .child("Sign in"),
                    )
                    .child(
                        div()
                            .text_color(p.text_2)
                            .child(format!("{} asks for a user name and password.", self.site)),
                    )
                    .children(realm)
                    .child(field(&self.user, &p))
                    .child(field(&self.password, &p))
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(12.))
                            .child(button("auth-cancel", "Cancel", false).on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.clear(window, cx);
                                    cx.emit(AuthFormEvent::Cancel);
                                },
                            )))
                            .child(button("auth-sign-in", "Sign in", true).on_click(
                                cx.listener(|this, _, window, cx| this.submit(window, cx)),
                            )),
                    ),
            )
    }
}
