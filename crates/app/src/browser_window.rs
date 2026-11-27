use std::rc::Rc;

use futures::{channel::mpsc, StreamExt};
use gpui::{
    canvas, div, prelude::*, px, App, Context, Entity, FocusHandle, IntoElement, MouseButton,
    Render, SharedString, Subscription, Window,
};
use raw_window_handle::HasWindowHandle;
use vbrowser_core::{
    url_input::{resolve, DEFAULT_SEARCH_TEMPLATE},
    BrowserState, EngineEvent, RectI32, Tab, TabId, NEW_TAB_URL,
};
use vbrowser_engine::EngineHost;
use vbrowser_ui::{
    omnibox::{Omnibox, OmniboxEvent},
    tab_strip::{Callback, TabCallback, TabItem, TabStrip},
    theme::{self, metrics, type_scale, PaletteExt as _},
    toolbar::Toolbar,
};

use crate::actions::*;

pub struct BrowserWindow {
    state: BrowserState,
    engine: Option<EngineHost>,
    /// Set when the engine could not start; shown in place of the page.
    error: Option<SharedString>,
    omnibox: Entity<Omnibox>,
    /// Root focus target, so keyboard shortcuts work when nothing else in the chrome has focus.
    focus_handle: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl BrowserWindow {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        theme::apply(window, cx);

        let omnibox = cx.new(|cx| Omnibox::new(window, cx));
        let focus_handle = cx.focus_handle();

        let mut state = BrowserState::new();
        state.open_tab(NEW_TAB_URL, None);

        let mut error = None;
        let engine = match create_engine(window) {
            Ok((engine, rx)) => {
                // Drain engine events on the main thread; callbacks themselves never touch GPUI.
                cx.spawn_in(window, async move |this, cx| {
                    let mut rx = rx;
                    while let Some(event) = rx.next().await {
                        let alive = this
                            .update_in(cx, |this, window, cx| {
                                this.on_engine_event(event, window, cx)
                            })
                            .is_ok();
                        if !alive {
                            break;
                        }
                    }
                })
                .detach();
                Some(engine)
            }
            Err(e) => {
                tracing::error!(error = %e, "engine startup failed");
                error = Some(format!("{e:#}").into());
                None
            }
        };

        let subscriptions = vec![
            cx.subscribe_in(&omnibox, window, Self::on_omnibox_event),
            cx.observe_window_appearance(window, |_, window, cx| theme::apply(window, cx)),
            // The window-control circles turn grey while the window is in the background.
            cx.observe_window_activation(window, |_, _, cx| cx.notify()),
        ];

        // Like a fresh browser: start with the address bar ready for typing. Deferred because
        // the window's `Root` layer does not exist yet while this constructor runs.
        cx.defer_in(window, |this, window, cx| {
            this.omnibox
                .update(cx, |omnibox, cx| omnibox.focus_and_select(window, cx));
        });

        Self {
            state,
            engine,
            error,
            omnibox,
            focus_handle,
            _subscriptions: subscriptions,
        }
    }

    // ---- engine and omnibox events --------------------------------------------------------

    fn on_engine_event(&mut self, event: EngineEvent, window: &mut Window, cx: &mut Context<Self>) {
        match &event {
            EngineEvent::Failed(message) => self.error = Some(message.clone().into()),
            // The page took Win32 focus; drop GPUI focus from the omnibox to match.
            EngineEvent::PageFocused => window.focus(&self.focus_handle),
            _ => {}
        }
        self.state.apply(&event);
        self.sync_chrome(window, cx);
    }

    fn on_omnibox_event(
        &mut self,
        _omnibox: &Entity<Omnibox>,
        event: &OmniboxEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            OmniboxEvent::Submit(text) => {
                let url = resolve(text, DEFAULT_SEARCH_TEMPLATE);
                if !url.is_empty() {
                    self.navigate_active(url, window, cx);
                }
            }
            OmniboxEvent::Dismissed => window.focus(&self.focus_handle),
            OmniboxEvent::Focused => {
                if let Some(engine) = &self.engine {
                    engine.release_focus();
                }
            }
        }
    }

    // ---- model changes, mirrored onto the single page (until P2) --------------------------

    fn navigate_active(&mut self, url: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.state.active.and_then(|id| self.state.tab_mut(id)) {
            tab.url.clone_from(&url);
            tab.loading = true;
        }
        if let Some(engine) = &self.engine {
            engine.navigate(&url);
        }
        self.sync_chrome(window, cx);
    }

    /// Makes the page show the active tab. All tabs share one page until P2, so switching tabs
    /// navigates it to the tab's URL (history is not kept per tab yet).
    fn load_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let (Some(engine), Some(tab)) = (&self.engine, self.state.active_tab()) {
            engine.navigate(&tab.url);
        }
        self.sync_chrome(window, cx);
    }

    /// Pushes model state into the omnibox and the window title, and repaints.
    fn sync_chrome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (url, title) = match self.state.active_tab() {
            Some(tab) => (tab.url.clone(), tab_title(tab)),
            None => Default::default(),
        };
        self.omnibox
            .update(cx, |omnibox, cx| omnibox.set_url(&url, cx));
        window.set_window_title(&format!("{title} — V-Browser"));
        cx.notify();
    }

    fn activate_tab(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.active != Some(id) && self.state.activate(id) {
            self.load_active(window, cx);
        }
    }

    fn close_tab(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.state.active;
        let after = self.state.close_tab(id);
        if after != before {
            self.load_active(window, cx);
        } else {
            self.sync_chrome(window, cx);
        }
    }

    fn new_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let after = self.state.active;
        self.state.open_tab(NEW_TAB_URL, after);
        self.load_active(window, cx);
        self.omnibox
            .update(cx, |omnibox, cx| omnibox.focus_and_select(window, cx));
    }

    /// Runs a tab-switching operation and loads the result if the active tab changed.
    fn switch_tab(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        op: impl FnOnce(&mut BrowserState) -> Option<TabId>,
    ) {
        let before = self.state.active;
        if op(&mut self.state).is_some() && self.state.active != before {
            self.load_active(window, cx);
        }
    }

    fn reload_or_stop(&mut self) {
        let Some(engine) = &self.engine else { return };
        if self.state.active_tab().is_some_and(|t| t.loading) {
            engine.stop();
        } else {
            engine.reload();
        }
    }

    fn callback(
        view: &Entity<Self>,
        f: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Callback {
        let view = view.clone();
        Rc::new(move |window, cx| view.update(cx, |this, cx| f(this, window, cx)))
    }
}

/// What to call a tab: its page title, "New tab" for the blank page (WebView2 reports the title
/// "about:blank" there), or the URL while no title has arrived yet.
fn tab_title(tab: &Tab) -> String {
    if tab.url == NEW_TAB_URL {
        "New tab".to_owned()
    } else if tab.title.is_empty() {
        tab.url.clone()
    } else {
        tab.title.clone()
    }
}

fn create_engine(
    window: &Window,
) -> anyhow::Result<(EngineHost, mpsc::UnboundedReceiver<EngineEvent>)> {
    use anyhow::Context as _;

    // `Window` also has an inherent `window_handle()` returning GPUI's own handle type, so call
    // the `raw_window_handle` trait method explicitly.
    let handle = HasWindowHandle::window_handle(window)
        .map_err(|e| anyhow::anyhow!("no window handle: {e}"))?
        .as_raw();
    tracing::info!(?handle, "got raw window handle");

    let user_data_dir = dirs::data_local_dir()
        .context("no %LOCALAPPDATA%")?
        .join("VBrowser")
        .join("Profiles")
        .join("Default")
        .join("WebView2");

    let (tx, rx) = mpsc::unbounded();
    let engine = EngineHost::new(&user_data_dir, handle, tx).context("creating EngineHost")?;
    Ok((engine, rx))
}

/// Registers `on_action` handlers for `Ctrl+1..8` (one action type each).
macro_rules! select_tab_actions {
    ($root:expr, $cx:expr, $($action:ident => $index:expr),+ $(,)?) => {
        $root$(.on_action($cx.listener(|this, _: &$action, window, cx| {
            this.switch_tab(window, cx, |s| s.activate_index($index));
        })))+
    };
}

impl Render for BrowserWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette().clone();
        let view = cx.entity();

        let tabs = self
            .state
            .tabs
            .iter()
            .map(|tab| TabItem {
                id: tab.id,
                title: tab_title(tab).into(),
                active: self.state.active == Some(tab.id),
                loading: tab.loading,
            })
            .collect();

        let on_activate: TabCallback = {
            let view = view.clone();
            Rc::new(move |id, window, cx| {
                view.update(cx, |this, cx| this.activate_tab(id, window, cx))
            })
        };
        let on_close: TabCallback = {
            let view = view.clone();
            Rc::new(move |id, window, cx| {
                view.update(cx, |this, cx| this.close_tab(id, window, cx))
            })
        };
        let tab_strip = TabStrip::new(
            tabs,
            on_activate,
            on_close,
            Self::callback(&view, |this, window, cx| this.new_tab(window, cx)),
        );

        let active = self.state.active_tab();
        let toolbar = Toolbar {
            can_go_back: active.is_some_and(|t| t.can_go_back),
            can_go_forward: active.is_some_and(|t| t.can_go_forward),
            loading: active.is_some_and(|t| t.loading),
            omnibox: self.omnibox.clone(),
            on_back: Self::callback(&view, |this, _, _| {
                if let Some(engine) = &this.engine {
                    engine.go_back();
                }
            }),
            on_forward: Self::callback(&view, |this, _, _| {
                if let Some(engine) = &this.engine {
                    engine.go_forward();
                }
            }),
            on_reload: Self::callback(&view, |this, _, _| this.reload_or_stop()),
            on_stop: Self::callback(&view, |this, _, _| this.reload_or_stop()),
            // The app menu is a popup window (ADR-004); it arrives with P3.
            on_menu: Rc::new(|_: &mut Window, _: &mut App| {}),
        };

        let engine = self.engine.clone();
        let content = match self.error.clone() {
            // No page exists, so GPUI may draw in the content area (no airspace issue).
            Some(message) => div()
                .flex_1()
                .w_full()
                .bg(p.raised)
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.))
                .p(px(32.))
                .child(
                    div()
                        .font_family(theme::SERIF)
                        .text_size(px(type_scale::TITLE))
                        .child("The web view could not start"),
                )
                .child(
                    div()
                        .font_family(theme::SERIF)
                        .text_size(px(type_scale::BODY_SERIF))
                        .text_color(p.text_2)
                        .child(message),
                )
                .into_any_element(),
            // GPUI draws nothing here; the WebView2 child window covers this rectangle.
            None => canvas(
                move |bounds, window, _cx| {
                    if let Some(engine) = engine {
                        engine.set_bounds(RectI32::from_logical(
                            f32::from(bounds.origin.x),
                            f32::from(bounds.origin.y),
                            f32::from(bounds.size.width),
                            f32::from(bounds.size.height),
                            window.scale_factor(),
                        ));
                    }
                },
                |_, _, _, _| {},
            )
            .flex_1()
            .w_full()
            .into_any_element(),
        };

        let root = div()
            .key_context("BrowserWindow")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &NewTab, window, cx| this.new_tab(window, cx)))
            .on_action(cx.listener(|this, _: &CloseTab, window, cx| {
                if let Some(id) = this.state.active {
                    this.close_tab(id, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ReopenTab, window, cx| {
                this.switch_tab(window, cx, |s| s.reopen_closed());
            }))
            .on_action(cx.listener(|this, _: &FocusOmnibox, window, cx| {
                this.omnibox
                    .update(cx, |omnibox, cx| omnibox.focus_and_select(window, cx));
            }))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| {
                this.switch_tab(window, cx, |s| s.activate_next());
            }))
            .on_action(cx.listener(|this, _: &PrevTab, window, cx| {
                this.switch_tab(window, cx, |s| s.activate_prev());
            }))
            .on_action(cx.listener(|this, _: &LastTab, window, cx| {
                this.switch_tab(window, cx, |s| s.activate_last());
            }))
            .on_action(cx.listener(|this, _: &Reload, _, _| this.reload_or_stop()))
            .on_action(cx.listener(|this, _: &GoBack, _, _| {
                if let Some(engine) = &this.engine {
                    engine.go_back();
                }
            }))
            .on_action(cx.listener(|this, _: &GoForward, _, _| {
                if let Some(engine) = &this.engine {
                    engine.go_forward();
                }
            }))
            .on_action(cx.listener(|_, _: &ToggleFullscreen, window, _| {
                window.toggle_fullscreen();
            }));
        let root = select_tab_actions!(
            root, cx,
            SelectTab1 => 0, SelectTab2 => 1, SelectTab3 => 2, SelectTab4 => 3,
            SelectTab5 => 4, SelectTab6 => 5, SelectTab7 => 6, SelectTab8 => 7,
        );

        root
            // Clicking the chrome while the page holds Win32 focus must return keyboard focus
            // to GPUI, or shortcuts and typing would keep going to the page.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    if let Some(engine) = &this.engine {
                        engine.release_focus();
                    }
                }),
            )
            .size_full()
            .flex()
            .flex_col()
            .bg(p.chrome)
            .text_color(p.text)
            .font_family(theme::SANS)
            .text_size(px(type_scale::UI_M))
            .child(tab_strip)
            .child(toolbar)
            .child(content)
    }
}

// Keep `metrics` referenced for layout constants used by child views.
#[allow(dead_code)]
const _: f32 = metrics::TAB_STRIP_HEIGHT;
