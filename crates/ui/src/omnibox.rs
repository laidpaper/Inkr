//! The address bar (spec §5 "Omnibox"). Shows the URL with the host emphasised when idle and a
//! text input when focused. Emits events; knows nothing about the engine.

use std::{cell::Cell, rc::Rc};

use gpui::{
    canvas, div, point, prelude::*, px, App, Bounds, BoxShadow, Context, Entity, EventEmitter,
    FocusHandle, Focusable, HighlightStyle, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    Pixels, Point, Render, SharedString, StyledText, Subscription, Window,
};
use gpui_component::input::{Escape, Input, InputEvent, InputState, SelectAll};
use inkr_core::url_input::display_parts;

use crate::{
    context_menu::MenuItem,
    icons::Icon,
    text_menu,
    theme::{metrics, type_scale, PaletteExt as _},
};

const PLACEHOLDER: &str = "Search or enter address";
/// Horizontal padding gpui-component's `Input` adds around its text.
const INPUT_SIDE_PADDING: f32 = 12.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OmniboxEvent {
    /// The user pressed Enter with this text (not yet resolved to a URL).
    Submit(String),
    /// The omnibox gave up focus on its own (Enter or Escape); the host should refocus itself.
    Dismissed,
    /// The omnibox gained focus; the host should take Win32 focus away from the page.
    Focused,
    /// The text field was right-clicked here; show [`Omnibox::text_menu_items`].
    TextMenu(Point<Pixels>),
    /// The star was clicked.
    ToggleBookmark,
    /// The content-blocking shield was clicked.
    OpenShield,
    /// The icon left of the address was clicked.
    OpenSiteInfo,
    /// The zoom badge was clicked.
    ResetZoom,
    /// The user changed the text (typing, pasting, deleting; not the address being put in).
    Edited(String),
    /// The text field lost focus.
    Blurred,
    /// Up or Down while suggestions are shown: move the selection this many rows.
    MoveSelection(isize),
    /// Shift+Delete on a selected suggestion.
    RemoveSelected,
}

/// What the content-blocking shield shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shield {
    /// Whether blocking is on for the site.
    pub on: bool,
    /// Requests refused on this page.
    pub blocked: u32,
}

pub struct Omnibox {
    input: Entity<InputState>,
    /// URL of the active tab, shown when not editing.
    url: SharedString,
    /// Zoom percentage to show as a badge; `None` at 100%.
    zoom: Option<u32>,
    /// The star: `None` for a page that cannot be bookmarked, else whether it is.
    bookmark: Option<bool>,
    /// The shield: `None` on pages that are not filtered.
    shield: Option<Shield>,
    /// The page came despite a bad certificate, or was refused for it.
    unsafe_page: bool,
    /// The last text put in by the host, which is not an edit when it comes back as a change.
    set_text: SharedString,
    /// A menu for the text is open: getting the keyboard back must not select everything.
    keep_selection: bool,
    /// The right click that asked for the menu also focused the field.
    focused_by_menu: bool,
    /// Whether suggestions are shown: then the arrow keys and Shift+Delete are theirs.
    suggestions_open: bool,
    /// Where the pill was last drawn, in window coordinates (for placing the suggestions).
    bounds: Rc<Cell<Bounds<Pixels>>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<OmniboxEvent> for Omnibox {}

impl Omnibox {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(PLACEHOLDER));
        let subscription = cx.subscribe_in(
            &input,
            window,
            |this: &mut Self,
             input: &Entity<InputState>,
             event: &InputEvent,
             window: &mut Window,
             cx: &mut Context<Self>| match event {
                InputEvent::PressEnter { .. } => {
                    let text = input.read(cx).value().to_string();
                    cx.emit(OmniboxEvent::Submit(text));
                    cx.emit(OmniboxEvent::Dismissed);
                }
                InputEvent::Focus => {
                    // Focusing the address bar selects the whole URL. Done here rather than
                    // right after `focus()`, when the input is guaranteed to be the focused
                    // element the action is dispatched to.
                    // Not when the user has typed since: the suggestion list opening and giving the
                    // window back re-focuses the field, and must not select what was typed.
                    // Nor after the text menu, which keeps what was selected.
                    let after_menu = std::mem::take(&mut this.keep_selection);
                    if !after_menu && input.read(cx).value().as_ref() == this.set_text.as_ref() {
                        window.dispatch_action(Box::new(SelectAll), cx);
                    }
                    cx.emit(OmniboxEvent::Focused);
                    cx.notify();
                }
                InputEvent::Blur => {
                    cx.emit(OmniboxEvent::Blurred);
                    cx.notify();
                }
                InputEvent::Change => {
                    let text = input.read(cx).value().to_string();
                    if text != this.set_text.as_ref() {
                        cx.emit(OmniboxEvent::Edited(text));
                    }
                }
            },
        );
        Self {
            input,
            url: SharedString::default(),
            zoom: None,
            bookmark: None,
            shield: None,
            unsafe_page: false,
            set_text: SharedString::default(),
            suggestions_open: false,
            keep_selection: false,
            focused_by_menu: false,
            bounds: Rc::new(Cell::new(Bounds::default())),
            _subscriptions: vec![subscription],
        }
    }

    /// Sets the URL shown when the omnibox is not being edited.
    pub fn set_url(&mut self, url: &str, cx: &mut Context<Self>) {
        if self.url != url {
            self.url = url.to_owned().into();
            cx.notify();
        }
    }

    /// Sets the zoom badge: the percentage to show, or `None` to hide it.
    pub fn set_zoom(&mut self, percent: Option<u32>, cx: &mut Context<Self>) {
        if self.zoom != percent {
            self.zoom = percent;
            cx.notify();
        }
    }

    /// Sets the star: `None` hides it, `Some(true)` fills it.
    pub fn set_bookmark(&mut self, state: Option<bool>, cx: &mut Context<Self>) {
        if self.bookmark != state {
            self.bookmark = state;
            cx.notify();
        }
    }

    /// Sets the content-blocking shield: `None` hides it.
    pub fn set_shield(&mut self, shield: Option<Shield>, cx: &mut Context<Self>) {
        if self.shield != shield {
            self.shield = shield;
            cx.notify();
        }
    }

    /// Marks the page as one whose certificate is not valid.
    pub fn set_unsafe(&mut self, unsafe_page: bool, cx: &mut Context<Self>) {
        if self.unsafe_page != unsafe_page {
            self.unsafe_page = unsafe_page;
            cx.notify();
        }
    }

    /// Focuses the omnibox with the full URL selected (Ctrl+L, new tab, click).
    pub fn focus_and_select(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = if display_parts(&self.url).is_some() {
            self.url.clone()
        } else {
            SharedString::default()
        };
        self.set_text = url.clone();
        self.input.update(cx, |input, cx| {
            input.set_value(url, window, cx);
            input.focus(window, cx);
        });
        // Select here too: if the input already had focus (Ctrl+L twice) no focus event follows.
        window.dispatch_action(Box::new(SelectAll), cx);
    }

    /// The rows of the right-click menu.
    pub fn text_menu_items(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<MenuItem> {
        // A field that has only just been focused selects its whole text a moment later.
        let selected = if self.focused_by_menu {
            !self.input.read(cx).value().is_empty()
        } else {
            text_menu::has_selection(&self.input, window, cx)
        };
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
        self.focused_by_menu = !self.is_focused(window, cx);
        if self.focused_by_menu {
            self.focus_and_select(window, cx);
        }
        cx.emit(OmniboxEvent::TextMenu(event.position));
    }

    /// Tells the omnibox whether suggestions are shown. While they are, the pill becomes the top
    /// of one panel with the list (see `suggestion_list`).
    pub fn set_suggestions_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.suggestions_open != open {
            self.suggestions_open = open;
            cx.notify();
        }
    }

    /// The text field's current text.
    pub fn text(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    /// The pill's bounds in window coordinates, as of the last frame.
    pub fn bounds(&self) -> Bounds<Pixels> {
        self.bounds.get()
    }

    fn on_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if !self.suggestions_open {
            return;
        }
        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;
        let plain = !modifiers.control && !modifiers.alt && !modifiers.platform;
        match key {
            "down" if plain => cx.emit(OmniboxEvent::MoveSelection(1)),
            "up" if plain => cx.emit(OmniboxEvent::MoveSelection(-1)),
            "delete" if plain && modifiers.shift => cx.emit(OmniboxEvent::RemoveSelected),
            _ => return,
        }
        // The text field would move its cursor.
        cx.stop_propagation();
    }

    pub fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.input.read(cx).focus_handle(cx).is_focused(window)
    }
}

impl Focusable for Omnibox {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }
}

impl Render for Omnibox {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette().clone();
        let focused = self.is_focused(window, cx);
        let parts = display_parts(&self.url);

        let site_icon = match (&parts, self.url.starts_with("https://")) {
            (None, _) => Icon::Search,
            (Some(_), _) if self.unsafe_page => Icon::CircleAlert,
            (Some(_), true) => Icon::Lock,
            (Some(_), false) => Icon::Info,
        };
        let site_color = if self.unsafe_page { p.danger } else { p.text_3 };
        let pill_bg = if focused { p.field_focus } else { p.field };
        let joined = focused && self.suggestions_open;
        let web = inkr_core::origin_of(&self.url).is_some();

        // Idle text: host at full strength, path/query dimmed; or the placeholder.
        let idle_text = match parts {
            Some((host, rest)) => {
                let split = host.len();
                let full = format!("{host}{rest}");
                let end = full.len();
                let text = StyledText::new(full);
                if rest.is_empty() {
                    text.into_any_element()
                } else {
                    text.with_highlights(vec![(
                        split..end,
                        HighlightStyle {
                            color: Some(p.text_3),
                            ..Default::default()
                        },
                    )])
                    .into_any_element()
                }
            }
            None => div()
                .text_color(p.text_3)
                .child(PLACEHOLDER)
                .into_any_element(),
        };

        let idle_overlay = div()
            .id("omnibox-idle")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .bg(pill_bg)
            .cursor_text()
            .on_click(cx.listener(|this, _, window, cx| this.focus_and_select(window, cx)))
            .child(div().truncate().child(idle_text));

        div()
            .id("omnibox")
            .on_key_down(
                cx.listener(|this, event: &KeyDownEvent, _window, cx| this.on_key(event, cx)),
            )
            .on_action(cx.listener(|_, _: &Escape, _window, cx| cx.emit(OmniboxEvent::Dismissed)))
            .flex_1()
            .min_w_0()
            .h(px(metrics::OMNIBOX_HEIGHT))
            .bg(pill_bg)
            .border_1()
            .when(!joined, |d| {
                d.rounded(px(metrics::OMNIBOX_HEIGHT / 2.))
                    .border_color(if focused { p.accent } else { p.border })
            })
            // The top of one panel with the suggestion list, which continues it downwards: square
            // bottom corners, the list's border colour and no halo to break the join.
            .when(joined, |d| {
                d.rounded_t(px(metrics::RADIUS_LG))
                    .rounded_b(px(0.))
                    .border_color(p.border)
            })
            .when(focused && !joined, |d| {
                // 3px soft halo outside the border.
                d.shadow(vec![BoxShadow {
                    color: p.accent_soft,
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(3.),
                }])
            })
            .pl(px(12.))
            .pr(px(12.))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.))
            .text_size(px(type_scale::UI_L))
            .text_color(p.text)
            .child({
                let hover = p.hover;
                div()
                    .id("omnibox-site")
                    .flex_none()
                    .size(px(24.))
                    .mx(px(-4.))
                    .rounded(px(metrics::RADIUS_SM))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(web, |d| {
                        d.cursor_pointer().hover(move |s| s.bg(hover)).on_click(
                            cx.listener(|_, _, _, cx| cx.emit(OmniboxEvent::OpenSiteInfo)),
                        )
                    })
                    .child(site_icon.svg(metrics::ICON_OMNIBOX, site_color))
            })
            .child({
                // Records where the pill is, for the suggestions window.
                let bounds = self.bounds.clone();
                canvas(move |at, _, _| bounds.set(at), |_, _, _, _| {})
                    .absolute()
                    .size_full()
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .capture_any_mouse_down(cx.listener(Self::on_right_click))
                    .flex()
                    .items_center()
                    .child(
                        // `Input` carries its own 12px side padding; cancel it so the edited
                        // text lines up exactly with the idle text.
                        div()
                            .flex_1()
                            .min_w_0()
                            .mx(px(-INPUT_SIDE_PADDING))
                            .child(Input::new(&self.input).appearance(false).bordered(false)),
                    )
                    .when(!focused, |d| d.child(idle_overlay)),
            )
            .when_some(self.zoom, |d, percent| {
                let hover = p.press;
                d.child(
                    div()
                        .id("omnibox-zoom")
                        .flex_none()
                        .h(px(20.))
                        .px(px(8.))
                        .rounded(px(10.))
                        .bg(p.hover)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .text_size(px(type_scale::UI_S))
                        .text_color(p.text_2)
                        .hover(move |s| s.bg(hover))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(OmniboxEvent::ResetZoom)))
                        .child(format!("{percent}%")),
                )
            })
            .when_some(self.shield, |d, shield| {
                let hover = p.hover;
                let (icon, color) = if shield.on {
                    (Icon::Shield, p.accent)
                } else {
                    (Icon::ShieldOff, p.text_3)
                };
                d.child(
                    div()
                        .id("omnibox-shield")
                        .flex_none()
                        .h(px(24.))
                        .min_w(px(24.))
                        .px(px(4.))
                        .rounded(px(metrics::RADIUS_SM))
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(4.))
                        .cursor_pointer()
                        .text_size(px(type_scale::UI_S))
                        .text_color(p.text_2)
                        .hover(move |s| s.bg(hover))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(OmniboxEvent::OpenShield)))
                        .child(icon.svg(metrics::ICON_OMNIBOX, color))
                        .when(shield.on && shield.blocked > 0, |d| {
                            d.child(shield.blocked.to_string())
                        }),
                )
            })
            .when_some(self.bookmark, |d, filled| {
                let hover = p.hover;
                d.child(
                    div()
                        .id("omnibox-star")
                        .flex_none()
                        .size(px(24.))
                        .rounded(px(metrics::RADIUS_SM))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(OmniboxEvent::ToggleBookmark)))
                        .child(if filled {
                            Icon::StarFilled.svg(metrics::ICON_OMNIBOX, p.accent)
                        } else {
                            Icon::Star.svg(metrics::ICON_OMNIBOX, p.text_3)
                        }),
                )
            })
    }
}
