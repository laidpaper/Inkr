//! The find-in-page bar (spec §5 "Bars below the toolbar"). It sits between the toolbar and the
//! page, pushing the page down. Emits events; knows nothing about the engine.

use gpui::{
    actions, div, prelude::*, px, AnyElement, App, Context, Entity, EventEmitter, Focusable as _,
    IntoElement, KeyBinding, MouseButton, MouseDownEvent, Pixels, Point, Render, Subscription,
    Window,
};
use gpui_component::input::{Escape, Input, InputEvent, InputState, SelectAll};

use crate::{
    context_menu::MenuItem,
    icons::Icon,
    text_menu,
    theme::{metrics, type_scale, Palette, PaletteExt as _},
};

const KEY_CONTEXT: &str = "FindBar";

actions!(find_bar, [PreviousMatch]);

/// Binds the bar's own keys. Enter and Escape come from the text input.
pub fn init(cx: &mut App) {
    cx.bind_keys([KeyBinding::new(
        "shift-enter",
        PreviousMatch,
        Some(KEY_CONTEXT),
    )]);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FindBarEvent {
    /// The search text changed (it may now be empty).
    Changed(String),
    Next,
    Previous,
    Close,
    /// The text field was right-clicked here; show [`FindBar::text_menu_items`].
    TextMenu(Point<Pixels>),
    /// The input gained focus; the host should take Win32 focus away from the page.
    Focused,
}

pub struct FindBar {
    input: Entity<InputState>,
    /// `(active, total)` once the engine has answered; `active` counts from 1, 0 means none.
    result: Option<(u32, u32)>,
    /// A menu for the text is open: getting the keyboard back must not select everything.
    keep_selection: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<FindBarEvent> for FindBar {}

impl FindBar {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Find in page"));
        let subscription = cx.subscribe_in(
            &input,
            window,
            |this: &mut Self,
             input: &Entity<InputState>,
             event: &InputEvent,
             window: &mut Window,
             cx: &mut Context<Self>| match event {
                InputEvent::Change => {
                    this.result = None;
                    cx.emit(FindBarEvent::Changed(input.read(cx).value().to_string()));
                    cx.notify();
                }
                // Shift+Enter is bound to `PreviousMatch` and never arrives here.
                InputEvent::PressEnter { .. } => cx.emit(FindBarEvent::Next),
                InputEvent::Focus => {
                    if !std::mem::take(&mut this.keep_selection) {
                        window.dispatch_action(Box::new(SelectAll), cx);
                    }
                    cx.emit(FindBarEvent::Focused);
                    cx.notify();
                }
                InputEvent::Blur => cx.notify(),
            },
        );
        Self {
            input,
            result: None,
            keep_selection: false,
            _subscriptions: vec![subscription],
        }
    }

    /// The rows of the right-click menu.
    pub fn text_menu_items(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<MenuItem> {
        let selected = text_menu::has_selection(&self.input, window, cx);
        self.keep_selection = true;
        text_menu::items(selected, cx)
    }

    /// Carries out row `index` of the right-click menu.
    pub fn run_text_menu(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        text_menu::run(&self.input, index, window, cx);
    }

    fn on_right_click(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Right {
            return;
        }
        // The field would open its own menu, which the page would cover.
        cx.stop_propagation();
        window.prevent_default();
        self.input.update(cx, |input, cx| input.focus(window, cx));
        cx.emit(FindBarEvent::TextMenu(event.position));
    }

    pub fn text(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    /// Focuses the input with its text selected.
    pub fn focus_and_select(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
        window.dispatch_action(Box::new(SelectAll), cx);
    }

    pub fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.input.read(cx).focus_handle(cx).is_focused(window)
    }

    pub fn set_result(&mut self, result: Option<(u32, u32)>, cx: &mut Context<Self>) {
        if self.result != result {
            self.result = result;
            cx.notify();
        }
    }

    fn count_text(&self, cx: &App) -> String {
        match self.result {
            Some((active, total)) if !self.text(cx).is_empty() => format!("{active}/{total}"),
            _ => String::new(),
        }
    }
}

impl Render for FindBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette().clone();
        let focused = self.is_focused(window, cx);
        let no_matches = matches!(self.result, Some((_, 0)));
        let count = self.count_text(cx);

        div()
            .id("find-bar")
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(|_, _: &PreviousMatch, _, cx| cx.emit(FindBarEvent::Previous)))
            .on_action(cx.listener(|_, _: &Escape, _, cx| cx.emit(FindBarEvent::Close)))
            // A click on the bar's buttons must not take the keyboard from the input.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .flex_none()
            .w_full()
            .h(px(metrics::BAR_HEIGHT))
            .px(px(12.))
            .gap(px(4.))
            .flex()
            .flex_row()
            .items_center()
            .justify_end()
            .bg(p.raised)
            .border_b_1()
            .border_color(p.border)
            .text_size(px(type_scale::UI_M))
            .child(
                div()
                    .w(px(280.))
                    .h(px(30.))
                    .rounded(px(metrics::RADIUS_MD))
                    .border_1()
                    .border_color(if focused { p.accent } else { p.border })
                    .bg(if focused { p.field_focus } else { p.field })
                    .flex()
                    .items_center()
                    .capture_any_mouse_down(cx.listener(Self::on_right_click))
                    .child(Input::new(&self.input).appearance(false).bordered(false)),
            )
            .child(
                div()
                    .w(px(64.))
                    .flex_none()
                    .flex()
                    .justify_center()
                    .text_size(px(type_scale::UI_S))
                    .text_color(if no_matches { p.danger } else { p.text_3 })
                    .child(count),
            )
            .child(button(
                "find-previous",
                Icon::ChevronUp,
                &p,
                cx.listener(|_, _, _, cx| cx.emit(FindBarEvent::Previous)),
            ))
            .child(button(
                "find-next",
                Icon::ChevronDown,
                &p,
                cx.listener(|_, _, _, cx| cx.emit(FindBarEvent::Next)),
            ))
            .child(button(
                "find-close",
                Icon::X,
                &p,
                cx.listener(|_, _, _, cx| cx.emit(FindBarEvent::Close)),
            ))
    }
}

/// A 28×28 ghost button.
fn button(
    id: &'static str,
    icon: Icon,
    p: &Palette,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let (hover, press) = (p.hover, p.press);
    div()
        .id(id)
        .flex_none()
        .size(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(metrics::RADIUS_MD))
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(press))
        .on_click(on_click)
        .child(icon.svg(metrics::ICON_OMNIBOX, p.text_2))
        .into_any_element()
}
