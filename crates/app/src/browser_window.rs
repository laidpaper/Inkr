use std::{cell::Cell, collections::HashMap, rc::Rc, sync::Arc, time::Instant};

use futures::{channel::mpsc, StreamExt};
use gpui::{
    canvas, div, prelude::*, px, App, Context, Entity, FocusHandle, ImageFormat, IntoElement,
    KeyDownEvent, MouseButton, NavigationDirection, PromptLevel, Render, ScrollHandle,
    SharedString, Subscription, Window,
};
use inkr_core::{
    internal_page, is_internal_url,
    url_input::{host_of, resolve, view_source_url},
    zoom_in, zoom_out, zoom_percent, BrowserState, DownloadId, EngineEvent, Fullscreen,
    InternalPage, LifecyclePolicy, RectI32, RequestId, ShortcutKey, Tab, TabEvent, TabId,
    TabLifecycle, WindowSnapshot, DEFAULT_ZOOM, NEW_TAB_URL,
};
use inkr_engine::{EngineHost, EngineOptions, PageHandle, PageView as _};
use inkr_ui::{
    auth_form::AuthForm,
    bookmarks_page::BookmarksPage,
    clear_data_page::ClearDataPage,
    downloads_page::DownloadsPage,
    extensions_page::ExtensionsPage,
    find_bar::FindBar,
    history_page::HistoryPage,
    omnibox::{Omnibox, OmniboxEvent},
    settings_page::SettingsPage,
    tab_strip::Callback,
    theme::{self, type_scale, PaletteExt as _},
    toolbar::{ProfileChip, Toolbar},
};
use raw_window_handle::HasWindowHandle;

use crate::{
    actions::*,
    app_windows, keymap, profile,
    session::{self, Startup},
    shields, site_zoom,
};

mod app_menu;
mod auth;
mod bookmarks;
mod certificates;
mod clear_data;
mod downloads;
mod extensions;
mod find;
mod fullscreen;
mod graphics;
mod history;
mod lifecycle;
mod permissions;
mod popup_menu;
mod popups;
mod scriptlets;
mod settings_page;
mod shield;
mod suggest;

pub use lifecycle::DEFAULT_TICK as DEFAULT_LIFECYCLE_TICK;
mod tabs;
mod update;

pub struct BrowserWindow {
    state: BrowserState,
    engine: Option<EngineHost>,
    /// One live page per tab. Kept in step with `state.tabs` by `reconcile_pages`.
    pages: HashMap<TabId, PageHandle>,
    /// The content area in physical pixels, written every frame by the content canvas, so a page
    /// that is shown later (tab switch) gets the right rectangle immediately.
    content_rect: Rc<Cell<Option<RectI32>>>,
    /// Decoded favicons by tab.
    favicons: HashMap<TabId, Arc<gpui::Image>>,
    /// The site each tab's zoom was last set for (`None`: no site yet). Not the tab's address,
    /// which changes the moment a navigation is typed in.
    zoom_hosts: HashMap<TabId, Option<String>>,
    /// Whose window this is: shown in the toolbar and the window title.
    profile_chip: Option<ProfileChip>,
    title_suffix: String,
    /// Set when the engine could not start; shown in place of the page.
    error: Option<SharedString>,
    omnibox: Entity<Omnibox>,
    find_bar: Entity<FindBar>,
    history_page: Entity<HistoryPage>,
    bookmarks: Entity<crate::bookmarks::Bookmarks>,
    bookmarks_page: Entity<BookmarksPage>,
    clear_data_page: Entity<ClearDataPage>,
    downloads_page: Entity<DownloadsPage>,
    settings_page: Entity<SettingsPage>,
    /// The downloads still going that started in this window's tabs.
    running_downloads: Vec<(TabId, DownloadId)>,
    /// Tabs a page opened (`target=_blank`, `window.open`) that have shown nothing yet: closed
    /// again if all they do is start a download.
    opened_by_pages: std::collections::HashSet<TabId>,
    /// The user agreed to close the window although downloads were still going.
    close_confirmed: bool,
    /// The question about closing is showing; a second click on Close does not ask again.
    asking_to_close: bool,
    /// Permission requests waiting for the user.
    asks: Vec<permissions::Ask>,
    /// Tabs whose page was refused for its certificate; the warning shows instead of the page.
    /// Addresses of windows a tab's page asked for without a click, oldest first.
    blocked_popups: HashMap<TabId, Vec<String>>,
    refused: HashMap<TabId, certificates::Refused>,
    /// Sign-in prompts waiting for the user, the form that asks, and which one it holds.
    sign_ins: Vec<auth::SignIn>,
    auth_form: Entity<AuthForm>,
    sign_in_shown: Option<RequestId>,
    extensions_page: Entity<ExtensionsPage>,
    /// The extension operation under way, and how many there have been.
    extension_op: Option<extensions::Running>,
    extension_ops: u64,
    /// The page that is converting downloaded scriptlets, while it does.
    converting: Option<PageHandle>,
    /// The page that is clearing browsing data, while it does.
    clearing: Option<PageHandle>,
    suggest: suggest::Suggest,
    /// What the history page is searching for.
    history_query: String,
    /// The first window of a run has no pages until the saved session has been read.
    awaiting_session: bool,
    /// What was last reported to the saved session, to report only changes.
    last_reported: Option<Option<WindowSnapshot>>,
    /// The tab the find bar is searching; the bar is shown while this is set.
    finding: Option<TabId>,
    /// When the last search was started (see `find.rs`).
    searched_at: Option<Instant>,
    lifecycle_policy: LifecyclePolicy,
    fullscreen: Fullscreen,
    /// Whether the window has been asked to be fullscreen.
    window_is_fullscreen: bool,
    hovered_tab: Option<TabId>,
    tab_scroll: ScrollHandle,
    /// The active tab position and tab count the strip was last scrolled for.
    scrolled_to: Option<(usize, usize)>,
    /// When the last tab switch started, until the frame that shows it is drawn.
    switch_started: Option<Instant>,
    /// When each tab's current navigation started.
    load_started: HashMap<TabId, Instant>,
    /// Root focus target, so keyboard shortcuts work when nothing else in the chrome has focus.
    focus_handle: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl BrowserWindow {
    pub fn new(window: &mut Window, startup: Startup, cx: &mut Context<Self>) -> Self {
        theme::apply(window, cx);

        let omnibox = cx.new(|cx| Omnibox::new(window, cx));
        let find_bar = cx.new(|cx| FindBar::new(window, cx));
        let history_page = cx.new(|cx| HistoryPage::new(window, cx));
        let bookmarks = bookmarks::model(cx);
        let bookmarks_page = cx.new(|cx| BookmarksPage::new(window, cx));
        let clear_data_page = cx.new(|_| ClearDataPage::default());
        let extensions_page = cx.new(|_| ExtensionsPage::default());
        let downloads_page = cx.new(|_| DownloadsPage::default());
        let settings_page = cx.new(|cx| SettingsPage::new(window, cx));
        let settings = crate::settings::model(cx);
        let auth_form = cx.new(|cx| AuthForm::new(window, cx));
        let download_model = crate::downloads::model(cx);
        let focus_handle = cx.focus_handle();

        let blank = || {
            let mut state = BrowserState::new();
            state.open_tab(NEW_TAB_URL, None);
            state
        };
        let awaiting_session = matches!(startup, Startup::AwaitSession);
        let restored = match &startup {
            Startup::Restore(snapshot) => BrowserState::from_snapshot(snapshot),
            _ => None,
        };
        let from_session = restored.is_some();
        let state = restored.unwrap_or_else(blank);

        let mut error = None;
        let engine = match create_engine(window, cx) {
            Ok((engine, rx)) => {
                // Drain engine events on the main thread; callbacks themselves never touch GPUI.
                cx.spawn_in(window, async move |this, cx| {
                    let mut rx = rx;
                    while let Some(event) = rx.next().await {
                        let alive = this
                            .update_in(cx, |this, window, cx| this.on_tab_event(event, window, cx))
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
            cx.subscribe_in(&find_bar, window, Self::on_find_event),
            cx.subscribe_in(&history_page, window, Self::on_history_event),
            cx.subscribe_in(&bookmarks_page, window, Self::on_bookmarks_page_event),
            cx.subscribe(&clear_data_page, Self::on_clear_data_event),
            cx.subscribe_in(&extensions_page, window, Self::on_extensions_event),
            cx.subscribe_in(&auth_form, window, Self::on_auth_form),
            cx.subscribe_in(&settings_page, window, Self::on_settings_event),
            cx.observe_in(&settings, window, |this, _, window, cx| {
                this.settings_changed(window, cx)
            }),
            cx.subscribe_in(&downloads_page, window, |this, _, action, window, cx| {
                this.download_action(*action, window, cx)
            }),
            cx.observe(&download_model, |this, _, cx| {
                this.refresh_downloads_page(cx);
                cx.notify();
            }),
            cx.observe_in(&bookmarks, window, |this, _, window, cx| {
                this.bookmarks_changed(window, cx)
            }),
            cx.observe_window_appearance(window, |_, window, cx| theme::apply(window, cx)),
            // The notice that repeated GPU crashes turned graphics acceleration off.
            cx.observe(&crate::graphics::model(cx), |_, _, cx| cx.notify()),
            cx.observe(&crate::update::model(cx), |_, _, cx| cx.notify()),
            // The window-control circles turn grey while the window is in the background, and the
            // address bar suggestions close.
            cx.observe_window_activation(window, |this, window, cx| {
                this.suggestions_activation_changed(window, cx);
                cx.notify();
            }),
            // The suggestions are a window of their own: they follow the address bar.
            cx.observe_window_bounds(window, |this, window, cx| {
                this.suggestions_window_moved(window, cx)
            }),
            // Close every page cleanly before the window goes away.
            cx.on_release(|this, _| this.close_all_pages()),
        ];

        Self::start_lifecycle_timer(window, cx);
        Self::start_scriptlet_watch(window, cx);

        // Close the pages while the window they live in still exists.
        let view = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            let Some(view) = view.upgrade() else {
                return true;
            };
            // Closing would cancel the downloads still going: ask first (P9 9.8).
            let downloading = view.read(cx).running_downloads.len();
            if downloading > 0 && !view.read(cx).close_confirmed && !scripted() {
                view.update(cx, |this, cx| this.confirm_close(downloading, window, cx));
                return false;
            }
            view.update(cx, |this, cx| this.prepare_close(window, cx));
            true
        });

        // Like a fresh browser: start with the address bar ready for typing. Deferred because
        // the window's `Root` layer does not exist yet while this constructor runs.
        if !from_session {
            cx.defer_in(window, |this, window, cx| {
                this.omnibox
                    .update(cx, |omnibox, cx| omnibox.focus_and_select(window, cx));
            });
        }

        let (profile_chip, title_suffix) = app_menu::identity();
        let mut this = Self {
            profile_chip,
            title_suffix,
            state,
            engine,
            pages: HashMap::new(),
            content_rect: Rc::new(Cell::new(None)),
            favicons: HashMap::new(),
            zoom_hosts: HashMap::new(),
            error,
            omnibox,
            find_bar,
            history_page,
            bookmarks,
            bookmarks_page,
            clear_data_page,
            extensions_page,
            downloads_page,
            settings_page: settings_page.clone(),
            running_downloads: Vec::new(),
            opened_by_pages: Default::default(),
            close_confirmed: false,
            asking_to_close: false,
            asks: Vec::new(),
            blocked_popups: HashMap::new(),
            refused: HashMap::new(),
            sign_ins: Vec::new(),
            auth_form,
            sign_in_shown: None,
            extension_op: None,
            extension_ops: 0,
            converting: None,
            clearing: None,
            suggest: Default::default(),
            history_query: String::new(),
            awaiting_session,
            last_reported: None,
            finding: None,
            searched_at: None,
            lifecycle_policy: crate::lifecycle_policy(cx),
            fullscreen: Fullscreen::default(),
            window_is_fullscreen: false,
            hovered_tab: None,
            tab_scroll: ScrollHandle::new(),
            scrolled_to: None,
            switch_started: None,
            load_started: HashMap::new(),
            focus_handle,
            _subscriptions: subscriptions,
        };
        this.reconcile_pages();
        this.sync_chrome(window, cx);
        this
    }

    // ---- pages ------------------------------------------------------------------------------

    /// Makes the set of live pages match the tab model: creates a page for every tab that lacks
    /// one, closes pages whose tab is gone, then shows exactly the active tab's page. Every tab
    /// operation (open, close, reopen, switch) ends here.
    fn reconcile_pages(&mut self) {
        // Until the saved session is known there is nothing to create pages for.
        if self.awaiting_session {
            return;
        }
        if let Some(engine) = &self.engine {
            // A discarded tab has no page until it is activated.
            for tab in self
                .state
                .tabs
                .iter()
                .filter(|t| t.lifecycle != TabLifecycle::Discarded && !t.is_internal())
            {
                self.pages.entry(tab.id).or_insert_with(|| {
                    let url = (tab.url != NEW_TAB_URL).then(|| tab.url.clone());
                    let page = engine.create_page(tab.id, url);
                    // A revived tab gets back what a page does not remember itself.
                    if tab.zoom != DEFAULT_ZOOM {
                        page.set_zoom(tab.zoom);
                    }
                    if tab.muted {
                        page.set_muted(true);
                    }
                    page
                });
            }
        }
        let state = &self.state;
        self.pages.retain(|id, page| {
            // An internal page has no web page behind it.
            let keep = state.tab(*id).is_some_and(|t| !t.is_internal());
            if !keep {
                page.close();
            }
            keep
        });
        self.favicons.retain(|id, _| state.tab(*id).is_some());
        self.zoom_hosts.retain(|id, _| state.tab(*id).is_some());
        self.load_started.retain(|id, _| state.tab(*id).is_some());
        self.blocked_popups.retain(|id, _| state.tab(*id).is_some());
        self.opened_by_pages.retain(|id| state.tab(*id).is_some());
        self.refused
            .retain(|id, _| state.tab(*id).is_some_and(|t| !t.is_internal()));
        let open: Vec<TabId> = self.pages.keys().copied().collect();
        self.drop_asks(|tab| !open.contains(&tab));
        self.drop_sign_ins(|tab| !open.contains(&tab));
        self.apply_visibility();
    }

    /// Only the active, non-crashed tab's page is visible; a forgotten hide would stack two pages.
    fn apply_visibility(&self) {
        let rect = self.content_rect.get();
        for (id, page) in &self.pages {
            let show = self.state.active == Some(*id)
                && self.state.tab(*id).is_some_and(|t| !t.crashed)
                && !self.refused.contains_key(id)
                && !self.sign_ins.iter().any(|s| s.tab == *id);
            if show {
                if let Some(rect) = rect {
                    page.set_bounds(rect);
                }
            }
            page.set_visible(show);
        }
    }

    fn close_all_pages(&mut self) {
        self.drop_asks(|_| true);
        self.drop_sign_ins(|_| true);
        for page in self.pages.values() {
            page.close();
        }
        self.pages.clear();
        self.stop_converting();
        self.stop_extension_op();
        if let Some(page) = self.clearing.take() {
            page.close();
        }
    }

    fn active_page(&self) -> Option<&PageHandle> {
        self.state.active.and_then(|id| self.pages.get(&id))
    }

    /// Gives the active page keyboard focus, unless the omnibox or the find bar is being used.
    fn focus_active_page(&self, window: &Window, cx: &App) {
        if self.omnibox.read(cx).is_focused(window, cx)
            || self.find_bar.read(cx).is_focused(window, cx)
            || self.sign_in().is_some()
        {
            return;
        }
        if let Some(page) = self.active_page() {
            page.focus();
        }
    }

    // ---- engine and omnibox events ----------------------------------------------------------

    fn on_tab_event(&mut self, event: TabEvent, window: &mut Window, cx: &mut Context<Self>) {
        let TabEvent { tab, event } = event;
        if tab == extensions::EXTENSIONS_PAGE {
            self.on_extension_engine_event(event, cx);
            return;
        }
        if tab == scriptlets::CONVERTING_PAGE {
            self.on_converting_event(event, cx);
            return;
        }
        if tab == clear_data::CLEARING_PAGE {
            self.on_clearing_event(event, cx);
            return;
        }
        // About the engine as a whole, whichever page heard it.
        if matches!(event, EngineEvent::GpuProcessExited) {
            crate::graphics::gpu_process_exited(cx);
            return;
        }
        // A download goes on, and is reported, also when its tab is gone.
        if let EngineEvent::Download { id, event } = event {
            self.on_download_event(tab, id, event, window, cx);
            return;
        }
        // An event for a tab that was closed while it was in flight.
        if !self.pages.contains_key(&tab) {
            tracing::debug!(?tab, "ignoring event for a closed tab");
            return;
        }
        let is_active = self.state.active == Some(tab);
        self.state.apply(tab, &event);
        // Refused requests come in bursts and change nothing but the shield.
        if matches!(event, EngineEvent::BlockedCountChanged(_)) {
            if is_active {
                self.sync_shield(cx);
            }
            return;
        }
        if matches!(event, EngineEvent::UrlChanged(_)) {
            self.apply_site_zoom(tab, cx);
        }

        match event {
            EngineEvent::Failed(message) => self.error = Some(message.into()),
            // Replacing a running search moves the keyboard to the page by itself: take it back.
            EngineEvent::PageFocused if is_active && self.search_took_focus(window, cx) => {
                if let Some(engine) = &self.engine {
                    engine.release_focus();
                }
            }
            // The page took Win32 focus; drop GPUI focus from the omnibox to match.
            EngineEvent::PageFocused if is_active => window.focus(&self.focus_handle),
            EngineEvent::Shortcut(key) if is_active => self.run_shortcut(key, window, cx),
            EngineEvent::FaviconChanged(png) => {
                if png.is_empty() {
                    self.favicons.remove(&tab);
                } else {
                    let image = gpui::Image::from_bytes(ImageFormat::Png, png.to_vec());
                    self.favicons.insert(tab, Arc::new(image));
                }
            }
            // `target=_blank` / `window.open`.
            EngineEvent::NewWindowRequested {
                url,
                user_initiated,
            } => self.on_new_window(tab, url, user_initiated, window, cx),
            // The page context menu: behind the current tab.
            EngineEvent::OpenLinkInNewTab(url) => {
                if is_new_window_url_allowed(&url) {
                    self.state.open_background(&url, tab);
                    self.reconcile_pages();
                }
            }
            EngineEvent::CloseRequested => {
                self.close_tab(tab, window, cx);
                return;
            }
            // A crash hides the page (the crash UI shows instead); a new navigation shows it again.
            EngineEvent::ProcessFailed { .. } | EngineEvent::LoadingChanged { .. } => {
                match &event {
                    EngineEvent::LoadingChanged { loading: true, .. } => {
                        // What the page that is going away asked for.
                        self.drop_asks(|t| t == tab);
                        self.refused.remove(&tab);
                        self.blocked_popups.remove(&tab);
                        self.drop_sign_ins(|t| t == tab);
                        self.load_started.insert(tab, Instant::now());
                    }
                    EngineEvent::LoadingChanged {
                        loading: false,
                        success: Some(true),
                        ..
                    } => {
                        let started = self.load_started.remove(&tab);
                        let real_page = self.state.tab(tab).is_some_and(|t| t.url != NEW_TAB_URL);
                        if let (Some(started), true) = (started, real_page) {
                            crate::perf::page_load(started.elapsed());
                        }
                        if real_page {
                            self.record_visit(tab, cx);
                        }
                    }
                    _ => {}
                }
                // The search belongs to the page that is going away.
                let leaving = !matches!(event, EngineEvent::LoadingChanged { loading: false, .. });
                if leaving && self.finding == Some(tab) {
                    self.close_find(window, cx);
                }
                self.apply_visibility();
            }
            // Zoom chosen in the page (Ctrl+wheel) lasts only until the next navigation unless
            // the app adopts it.
            EngineEvent::ZoomChanged(factor) => self.page_zoom_changed(tab, factor, cx),
            EngineEvent::TitleChanged(title) => self.record_title(tab, &title, cx),
            EngineEvent::CertificateError { url, reason } => {
                self.on_certificate_error(tab, url, reason, window, cx);
                return;
            }
            EngineEvent::AuthRequested {
                request,
                url,
                challenge,
            } => self.on_auth_request(tab, request, &url, &challenge, window, cx),
            EngineEvent::PermissionRequested { request, url, kind } => {
                self.on_permission_request(tab, request, &url, kind, cx)
            }
            EngineEvent::FindResult { active, total } if self.finding == Some(tab) => {
                self.find_bar.update(cx, |bar, cx| {
                    bar.set_result(Some((active, total)), cx);
                });
            }
            EngineEvent::FullscreenChanged(on) => {
                self.page_fullscreen_changed(tab, on, window, cx);
            }
            EngineEvent::EscapePressed if is_active => self.exit_fullscreen(window, cx),
            _ => {}
        }
        self.sync_chrome(window, cx);
    }

    /// A shortcut pressed while the page had focus: run the very action the keymap would. Actions
    /// that need typing in the app (new tab, address bar) take Win32 focus back themselves.
    pub(crate) fn run_shortcut(
        &mut self,
        key: ShortcutKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Actions are dispatched from the focused element; the root is where the handlers are.
        window.focus(&self.focus_handle);
        if let Some(action) = keymap::action_for(key) {
            window.dispatch_action(action, cx);
        }
    }

    fn on_omnibox_event(
        &mut self,
        _omnibox: &Entity<Omnibox>,
        event: &OmniboxEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        tracing::debug!(?event, "omnibox event");
        match event {
            OmniboxEvent::Submit(text) => {
                // A suggestion picked with the arrow keys wins over the text.
                let url = self.selected_suggestion().unwrap_or_else(|| {
                    resolve(text, crate::settings::get(cx).search_engine.template())
                });
                self.close_suggestions(cx);
                if !url.is_empty() {
                    self.navigate_active(url, window, cx);
                }
            }
            OmniboxEvent::Dismissed => {
                self.close_suggestions(cx);
                window.focus(&self.focus_handle);
            }
            OmniboxEvent::Edited(text) => self.suggestions_for(text.clone(), window, cx),
            OmniboxEvent::Blurred => self.suggestions_blurred(window, cx),
            OmniboxEvent::MoveSelection(step) => self.move_suggestion(*step, cx),
            OmniboxEvent::RemoveSelected => self.remove_selected_suggestion(window, cx),
            OmniboxEvent::ToggleBookmark => self.toggle_bookmark(window, cx),
            OmniboxEvent::TextMenu(at) => {
                // The menu takes the keyboard; the list would be left over the page under it.
                self.close_suggestions(cx);
                let omnibox = self.omnibox.clone();
                let items = omnibox.update(cx, |omnibox, cx| omnibox.text_menu_items(window, cx));
                self.open_popup_menu(*at, items, window, cx, move |_, index, window, cx| {
                    omnibox.update(cx, |omnibox, cx| omnibox.run_text_menu(index, window, cx));
                });
            }
            OmniboxEvent::OpenShield => self.open_shield_menu(window, cx),
            OmniboxEvent::OpenSiteInfo => self.open_site_menu(window, cx),
            OmniboxEvent::ResetZoom => {
                self.set_active_zoom(|_| DEFAULT_ZOOM, window, cx);
                self.focus_active_page(window, cx);
            }
            OmniboxEvent::Focused => {
                if let Some(engine) = &self.engine {
                    engine.release_focus();
                }
            }
        }
    }

    // ---- tab operations ---------------------------------------------------------------------

    pub(crate) fn navigate_active(
        &mut self,
        url: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let internal = is_internal_url(&url);
        let had_page = self.active_page().is_some();
        if let Some(tab) = self.state.active.and_then(|id| self.state.tab_mut(id)) {
            tab.url.clone_from(&url);
            tab.loading = !internal;
            // Whatever it showed before is not what it shows now.
            tab.title.clear();
            tab.can_go_back = false;
            tab.can_go_forward = false;
        }
        // Between a web page and an internal one the page is closed or created here; a tab that
        // already has one is navigated.
        self.reconcile_pages();
        if !internal && had_page {
            if let Some(page) = self.active_page() {
                page.navigate(&url);
            }
        }
        if internal {
            self.after_internal_shown(window, cx);
        }
        self.sync_chrome(window, cx);
    }

    /// Addresses from outside (the command line, a later start): the first takes an untouched
    /// blank tab's place, the others get tabs of their own; the last one is shown.
    pub(crate) fn open_addresses(
        &mut self,
        addresses: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for address in addresses {
            let blank = self
                .state
                .active_tab()
                .is_some_and(|t| t.url == NEW_TAB_URL && !t.loading);
            if blank {
                // The field must not keep what the blank tab had.
                window.focus(&self.focus_handle);
                self.navigate_active(address.clone(), window, cx);
                if let Some(tab) = self.state.active.and_then(|id| self.state.tab_mut(id)) {
                    tab.loading = true;
                }
            } else {
                let after = self.state.active;
                self.state.open_tab(address, after);
                self.after_tab_change(window, cx);
            }
        }
    }

    /// Alt+Home: the homepage, or the new-tab page if there is none.
    pub(crate) fn go_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let home = crate::settings::get(cx).homepage;
        let url = if home.is_empty() {
            NEW_TAB_URL.to_owned()
        } else {
            home
        };
        self.navigate_active(url, window, cx);
    }

    /// An internal page is in front: fill it with fresh data.
    fn after_internal_shown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = self
            .state
            .active_tab()
            .and_then(|tab| internal_page(&tab.url));
        match page {
            Some(InternalPage::History) => self.refresh_history(window, cx),
            Some(InternalPage::Extensions) => self.refresh_extensions(window, cx),
            Some(InternalPage::Downloads) => self.refresh_downloads_page(cx),
            Some(InternalPage::Settings) => self.refresh_settings_page(cx),
            Some(InternalPage::Bookmarks) => self.refresh_bookmarks_page(cx),
            Some(InternalPage::ClearData) => {
                self.clear_data_page.update(cx, |page, cx| page.reset(cx))
            }
            None => {}
        }
    }

    /// Opens an internal page in a tab next to the active one, or switches to it if a tab already
    /// shows it.
    fn open_internal(&mut self, page: InternalPage, window: &mut Window, cx: &mut Context<Self>) {
        let existing = self
            .state
            .tabs
            .iter()
            .find(|t| internal_page(&t.url) == Some(page))
            .map(|t| t.id);
        match existing {
            Some(id) => {
                self.state.activate(id);
            }
            None => {
                let after = self.state.active;
                let id = self.state.open_tab(page.url(), after);
                if let Some(tab) = self.state.tab_mut(id) {
                    tab.title = page.title().to_owned();
                }
            }
        }
        self.after_tab_change(window, cx);
    }

    /// The tab went to another site: it takes that site's saved zoom (or the default).
    fn apply_site_zoom(&mut self, tab: TabId, cx: &App) {
        let Some(t) = self.state.tab_mut(tab) else {
            return;
        };
        let host = host_of(&t.url);
        let before = self.zoom_hosts.insert(tab, host.clone()).flatten();
        if host == before {
            return;
        }
        let zoom = host
            .as_deref()
            .and_then(|h| site_zoom::get(cx, h))
            .unwrap_or(DEFAULT_ZOOM);
        tracing::debug!(
            ?tab,
            ?host,
            from = t.zoom,
            to = zoom,
            "site zoom on navigation"
        );
        if (t.zoom - zoom).abs() > 1e-6 {
            t.zoom = zoom;
            if let Some(page) = self.pages.get(&tab) {
                page.set_zoom(zoom);
            }
        }
    }

    /// The page's zoom changed: ours (the zoom keys, a site's saved zoom) or the user's in the page
    /// (Ctrl+wheel). The tab already holds it (`BrowserState::apply`). Zoom chosen in the page is
    /// the engine's and lasts only until the next navigation, so it is set again from here to make
    /// it ours; and it is saved for the site.
    fn page_zoom_changed(&mut self, tab: TabId, factor: f64, cx: &App) {
        if let Some(page) = self.pages.get(&tab) {
            page.set_zoom(factor);
        }
        if let Some(host) = self.state.tab(tab).and_then(|t| host_of(&t.url)) {
            site_zoom::set(cx, &host, factor);
        }
    }

    /// Changes the active tab's zoom to `next(current)`.
    fn set_active_zoom(
        &mut self,
        next: impl FnOnce(f64) -> f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.state.active.and_then(|id| self.state.tab_mut(id)) else {
            return;
        };
        tab.zoom = next(tab.zoom);
        let factor = tab.zoom;
        if let Some(host) = host_of(&tab.url) {
            site_zoom::set(cx, &host, factor);
        }
        self.with_active_page(|page| page.set_zoom(factor));
        self.sync_chrome(window, cx);
    }

    /// The first window of a run learns what to start with: the saved tabs, or (`None`, or when
    /// something was typed already) a new tab. A window that is not waiting ignores this.
    pub(crate) fn finish_startup(
        &mut self,
        saved: Option<WindowSnapshot>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.awaiting_session {
            return;
        }
        self.awaiting_session = false;
        let untouched = self.state.tabs.len() == 1
            && self
                .state
                .active_tab()
                .is_some_and(|t| t.url == NEW_TAB_URL && !t.loading);
        if let Some(restored) = saved
            .filter(|_| untouched)
            .and_then(|s| BrowserState::from_snapshot(&s))
        {
            self.state = restored;
            // The address bar was ready for typing; a restored window starts on its page.
            window.focus(&self.focus_handle);
        }
        self.after_tab_change(window, cx);
    }

    /// Tells the saved session what this window holds, if that changed.
    fn report_session(&mut self, window: &Window, cx: &mut Context<Self>) {
        // Until the session has been read, a blank window must not overwrite it.
        if self.awaiting_session {
            return;
        }
        let snapshot = self.state.snapshot();
        if self.last_reported.as_ref() == Some(&snapshot) {
            return;
        }
        self.last_reported = Some(snapshot.clone());
        let id = Window::window_handle(window).window_id().as_u64();
        session::model(cx).update(cx, |s, cx| s.update_window(id, snapshot, cx));
    }

    /// Pushes model state into the omnibox and the window title, and repaints.
    fn sync_chrome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (url, title, zoom) = match self.state.active_tab() {
            Some(tab) => (tab.url.clone(), tab_title(tab), zoom_percent(tab.zoom)),
            None => (String::new(), String::new(), 100),
        };
        let star = self.star_state(cx);
        let shield = self.shield_state(cx);
        let unsafe_page = self
            .state
            .active_tab()
            .is_some_and(|t| self.is_unsafe(t.id, &t.url));
        self.omnibox.update(cx, |omnibox, cx| {
            omnibox.set_unsafe(unsafe_page, cx);
            omnibox.set_url(&url, cx);
            omnibox.set_zoom((zoom != 100).then_some(zoom), cx);
            omnibox.set_bookmark(star, cx);
            omnibox.set_shield(shield, cx);
        });
        window.set_window_title(&format!("{title} — Inkr{}", self.title_suffix));
        self.report_session(window, cx);
        cx.notify();
    }

    /// After the model changed which tabs exist or which is active.
    fn after_tab_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(active) = self.state.active {
            self.state.wake(active);
        }
        if self.finding != self.state.active {
            self.close_find(window, cx);
        }
        self.reconcile_pages();
        self.fullscreen_follows_tab(window, cx);
        self.focus_active_page(window, cx);
        self.show_sign_in(window, cx);
        self.after_internal_shown(window, cx);
        self.sync_chrome(window, cx);
    }

    /// Ctrl+L and new tabs need the address bar, so they end fullscreen.
    fn focus_omnibox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.exit_fullscreen(window, cx);
        self.omnibox
            .update(cx, |omnibox, cx| omnibox.focus_and_select(window, cx));
    }

    /// `after_tab_change` for a switch the user asked for, timed (plan/00-vision.md: UI < 16 ms).
    fn timed_tab_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let started = Instant::now();
        self.after_tab_change(window, cx);
        crate::perf::log("tab_switch_ui", started.elapsed());
        self.switch_started = Some(started);
    }

    fn activate_tab(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.active != Some(id) && self.state.activate(id) {
            self.timed_tab_change(window, cx);
        }
    }

    /// Everything that must happen before the window goes: the session notes it, and its pages
    /// close (with their downloads) while the window they live in still exists.
    fn prepare_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The session keeps the last window to close (what the next start brings back).
        let id = Window::window_handle(window).window_id().as_u64();
        let last = app_windows::browser_windows(cx).len() <= 1;
        session::model(cx).update(cx, |s, cx| s.window_closing(id, last, cx));
        self.close_suggestions(cx);
        self.abandon_downloads(cx);
        self.close_all_pages();
    }

    /// Asks whether to close the window although `count` downloads are still going; closes it if
    /// the user says so.
    fn confirm_close(&mut self, count: usize, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.asking_to_close, true) {
            return;
        }
        let message = if count == 1 {
            "A download is still in progress".to_owned()
        } else {
            format!("{count} downloads are still in progress")
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &message,
            Some("Closing this window cancels them."),
            &["Close and cancel", "Keep downloading"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let close = answer.await == Ok(0);
            let _ = this.update_in(cx, |this, window, cx| {
                this.asking_to_close = false;
                if !close {
                    return;
                }
                this.close_confirmed = true;
                this.prepare_close(window, cx);
                window.remove_window();
            });
        })
        .detach();
    }

    fn close_tab(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.close_tab(id).is_some() {
            self.after_tab_change(window, cx);
        }
    }

    fn new_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_find(window, cx);
        let after = self.state.active;
        self.state.open_tab(NEW_TAB_URL, after);
        self.reconcile_pages();
        // Show the new tab's (empty) URL *before* focusing: focusing copies the omnibox's current
        // URL into the input, which would otherwise be the previous tab's.
        self.sync_chrome(window, cx);
        self.focus_omnibox(window, cx);
    }

    /// Runs a tab-switching operation and updates the pages if the active tab changed.
    fn switch_tab(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        op: impl FnOnce(&mut BrowserState) -> Option<TabId>,
    ) {
        let before = (self.state.active, self.state.tabs.len());
        if op(&mut self.state).is_some() && (self.state.active, self.state.tabs.len()) != before {
            self.timed_tab_change(window, cx);
        }
    }

    /// Ctrl+U: the active page's source in a new tab next to it.
    fn view_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.state.active_tab() else {
            return;
        };
        if let Some(url) = view_source_url(&tab.url) {
            let after = tab.id;
            self.state.open_tab(&url, Some(after));
            self.after_tab_change(window, cx);
        }
    }

    /// Runs `op` on the active page, if there is one.
    fn with_active_page(&self, op: impl FnOnce(&PageHandle)) {
        if let Some(page) = self.active_page() {
            op(page);
        }
    }

    /// The toolbar button: Reload, or Stop while the page is loading.
    fn reload_or_stop(&mut self) {
        let loading = self.state.active_tab().is_some_and(|t| t.loading);
        self.with_active_page(|page| {
            if loading {
                page.stop();
            } else {
                page.reload();
            }
        });
    }

    fn callback(
        view: &Entity<Self>,
        f: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Callback {
        let view = view.clone();
        Rc::new(move |window, cx| view.update(cx, |this, cx| f(this, window, cx)))
    }
}

/// Only web pages may open as new tabs; a page cannot use `window.open` to reach, say, `file:`.
fn is_new_window_url_allowed(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower == NEW_TAB_URL
}

/// What to call a tab: its page title, "New tab" for the blank page (WebView2 reports the title
/// "about:blank" there), or the URL while no title has arrived yet.
fn tab_title(tab: &Tab) -> String {
    if let Some(page) = internal_page(&tab.url) {
        page.title().to_owned()
    } else if tab.url == NEW_TAB_URL {
        "New tab".to_owned()
    } else if tab.title.is_empty() {
        tab.url.clone()
    } else {
        tab.title.clone()
    }
}

fn create_engine(
    window: &Window,
    cx: &App,
) -> anyhow::Result<(EngineHost, mpsc::UnboundedReceiver<TabEvent>)> {
    use anyhow::Context as _;

    // `Window` also has an inherent `window_handle()` returning GPUI's own handle type, so call
    // the `raw_window_handle` trait method explicitly.
    let handle = HasWindowHandle::window_handle(window)
        .map_err(|e| anyhow::anyhow!("no window handle: {e}"))?
        .as_raw();
    tracing::info!(?handle, "got raw window handle");

    let user_data_dir = crate::data::profile_dir()
        .context("no %LOCALAPPDATA%")?
        .join("WebView2");

    let (tx, rx) = mpsc::unbounded();
    let (arguments, if_busy) = crate::graphics::browser_arguments(cx, &extra_browser_arguments());
    let options = EngineOptions {
        browser_arguments: arguments,
        browser_arguments_if_busy: Some(if_busy),
        filter: filtering().then(|| shields::filter(cx)),
        private: profile::is_private(),
    };
    let engine =
        EngineHost::new(&user_data_dir, handle, tx, options).context("creating EngineHost")?;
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette().clone();
        crate::perf::first_frame();
        let frame_started = Instant::now();
        if let Some(started) = self.switch_started.take() {
            crate::perf::log("tab_switch_frame", started.elapsed());
        }
        let view = cx.entity();

        let tab_strip = self.tab_strip(window, cx);

        let active = self.state.active_tab();
        let toolbar = Toolbar {
            can_go_back: active.is_some_and(|t| t.can_go_back),
            can_go_forward: active.is_some_and(|t| t.can_go_forward),
            loading: active.is_some_and(|t| t.loading),
            omnibox: self.omnibox.clone(),
            profile: self.profile_chip.clone(),
            on_back: Self::callback(&view, |this, _, _| this.with_active_page(|p| p.go_back())),
            on_forward: Self::callback(&view, |this, _, _| {
                this.with_active_page(|p| p.go_forward())
            }),
            on_reload: Self::callback(&view, |this, _, _| this.reload_or_stop()),
            on_stop: Self::callback(&view, |this, _, _| this.reload_or_stop()),
            on_menu: Self::callback(&view, |this, window, cx| this.open_app_menu(window, cx)),
        };

        let bar = self.bookmarks_bar(cx);
        let download_bar = self.download_bar(cx);
        let permission_bar = self.permission_bar(cx);
        let popup_bar = self.popup_bar(cx);
        let graphics_bar = self.graphics_bar(cx);
        let update_bar = self.update_bar(cx);
        let active_page = self.active_page().cloned();
        let content_rect = self.content_rect.clone();
        let crashed = active.is_some_and(|t| t.crashed);
        let content = if let Some(message) = self.error.clone() {
            // No page exists, so GPUI may draw in the content area (no airspace issue).
            message_page(&p, "The web view could not start", message, Vec::new())
        } else if let Some(tab) = active.filter(|t| t.is_internal()) {
            // Pages of the browser itself are drawn by GPUI: there is no web page behind them.
            match internal_page(&tab.url) {
                Some(InternalPage::History) => self.history_page.clone().into_any_element(),
                Some(InternalPage::Downloads) => self.downloads_page.clone().into_any_element(),
                Some(InternalPage::Settings) => self.settings_page.clone().into_any_element(),
                Some(InternalPage::Extensions) => self.extensions_page.clone().into_any_element(),
                Some(InternalPage::Bookmarks) => self.bookmarks_page.clone().into_any_element(),
                Some(InternalPage::ClearData) => self.clear_data_page.clone().into_any_element(),
                None => message_page(
                    &p,
                    "No such page",
                    format!("{} is not a page of Inkr.", tab.url).into(),
                    Vec::new(),
                ),
            }
        } else if let Some((id, refused)) =
            active.and_then(|t| self.refused.get(&t.id).map(|r| (t.id, r.clone())))
        {
            // The page is hidden while it is refused, so GPUI may draw here too.
            message_page(
                &p,
                "Your connection is not private",
                format!(
                    "{} {} Someone could be reading or changing what you send.",
                    refused.url, refused.reason
                )
                .into(),
                vec![
                    (
                        "Go back",
                        Self::callback(&view, move |this, window, cx| {
                            this.leave_refused(id, window, cx)
                        }),
                    ),
                    (
                        "Proceed (unsafe)",
                        Self::callback(&view, move |this, window, cx| {
                            this.proceed_refused(id, window, cx)
                        }),
                    ),
                ],
            )
        } else if self.sign_in().is_some() {
            // The page is hidden while it asks, so GPUI may draw here too.
            self.auth_form.clone().into_any_element()
        } else if crashed {
            // The page is hidden while it is crashed, so GPUI may draw here too.
            message_page(
                &p,
                "This page stopped working.",
                "Something went wrong while showing it. Reloading usually fixes it.".into(),
                vec![(
                    "Reload",
                    Self::callback(&view, |this, _, _| this.with_active_page(|p| p.reload())),
                )],
            )
        } else {
            // GPUI draws nothing here; the WebView2 child window covers this rectangle.
            canvas(
                move |bounds, window, _cx| {
                    let rect = RectI32::from_logical(
                        f32::from(bounds.origin.x),
                        f32::from(bounds.origin.y),
                        f32::from(bounds.size.width),
                        f32::from(bounds.size.height),
                        window.scale_factor(),
                    );
                    content_rect.set(Some(rect));
                    if let Some(page) = &active_page {
                        page.set_bounds(rect);
                    }
                },
                move |_, _, _, _| crate::perf::frame(frame_started.elapsed()),
            )
            .flex_1()
            .w_full()
            .into_any_element()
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
            .on_action(
                cx.listener(|this, _: &FocusOmnibox, window, cx| this.focus_omnibox(window, cx)),
            )
            .on_action(cx.listener(|this, _: &NextTab, window, cx| {
                this.switch_tab(window, cx, |s| s.activate_next());
            }))
            .on_action(cx.listener(|this, _: &PrevTab, window, cx| {
                this.switch_tab(window, cx, |s| s.activate_prev());
            }))
            .on_action(cx.listener(|this, _: &LastTab, window, cx| {
                this.switch_tab(window, cx, |s| s.activate_last());
            }))
            .on_action(cx.listener(|this, _: &Reload, window, cx| {
                if this.state.active_tab().is_some_and(|t| t.is_internal()) {
                    this.after_internal_shown(window, cx);
                } else {
                    this.with_active_page(|p| p.reload());
                }
            }))
            .on_action(
                cx.listener(|this, _: &BookmarkPage, window, cx| this.toggle_bookmark(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ToggleBookmarksBar, _, cx| this.toggle_bookmarks_bar(cx)),
            )
            .on_action(cx.listener(|this, _: &OpenBookmarkManager, window, cx| {
                this.open_internal(InternalPage::Bookmarks, window, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| {
                this.open_internal(InternalPage::Settings, window, cx)
            }))
            .on_action(cx.listener(|this, _: &GoHome, window, cx| this.go_home(window, cx)))
            .on_action(cx.listener(|this, _: &OpenClearData, window, cx| {
                this.open_internal(InternalPage::ClearData, window, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenDownloads, window, cx| {
                this.open_internal(InternalPage::Downloads, window, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenHistory, window, cx| {
                this.open_internal(InternalPage::History, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &HardReload, _, _| {
                    this.with_active_page(|p| p.hard_reload())
                }),
            )
            .on_action(cx.listener(|this, _: &GoBack, _, _| this.with_active_page(|p| p.go_back())))
            .on_action(
                cx.listener(|this, _: &GoForward, _, _| this.with_active_page(|p| p.go_forward())),
            )
            // The side buttons of the mouse over the chrome; over a page WebView2 handles them.
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, _, _| this.with_active_page(|p| p.go_back())),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|this, _, _, _| this.with_active_page(|p| p.go_forward())),
            )
            .on_action(
                cx.listener(|this, _: &ZoomIn, window, cx| {
                    this.set_active_zoom(zoom_in, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ZoomOut, window, cx| {
                this.set_active_zoom(zoom_out, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ZoomReset, window, cx| {
                this.set_active_zoom(|_| DEFAULT_ZOOM, window, cx)
            }))
            .on_action(cx.listener(|this, _: &Find, window, cx| this.open_find(window, cx)))
            .on_action(cx.listener(|this, _: &OpenDevTools, _, _| {
                this.with_active_page(|p| p.open_dev_tools())
            }))
            .on_action(cx.listener(|this, _: &Print, _, _| this.with_active_page(|p| p.print())))
            .on_action(cx.listener(|this, _: &ViewSource, window, cx| this.view_source(window, cx)))
            .on_action(cx.listener(|this, _: &NewWindow, window, cx| this.new_window(window, cx)))
            .on_action(cx.listener(|this, _: &NewPrivateWindow, window, cx| {
                this.new_private_window(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleFullscreen, window, cx| {
                this.toggle_fullscreen(window, cx)
            }))
            // Escape that nothing else wanted (the find bar takes its own first). In a focused
            // page it arrives as an engine event instead.
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && this.fullscreen.is_active() {
                    this.exit_fullscreen(window, cx);
                }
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
            // In fullscreen the page (and the find bar, if open) gets the whole window.
            .when(!self.fullscreen.is_active(), |d| {
                d.child(tab_strip).child(toolbar).children(bar)
            })
            // Above the page, never over it: the content area shrinks (ADR-004).
            .children(permission_bar)
            .children(popup_bar)
            .children(graphics_bar)
            .children(update_bar)
            .when(self.finding.is_some(), |d| d.child(self.find_bar.clone()))
            .child(content)
            .children(download_bar)
    }
}

/// A full-content-area message page in the editorial style: a serif title, an explanation, and an
/// optional primary button. Used for engine errors and for a crashed page.
fn message_page(
    p: &inkr_ui::theme::Palette,
    title: &'static str,
    body: SharedString,
    buttons: Vec<(&'static str, Callback)>,
) -> gpui::AnyElement {
    let mut page = div()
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
                .child(title),
        )
        .child(
            div()
                .max_w(px(560.))
                .font_family(theme::SERIF)
                .text_size(px(type_scale::BODY_SERIF))
                .text_color(p.text_2)
                .child(body),
        );
    if !buttons.is_empty() {
        let mut row = div().mt(px(12.)).flex().gap(px(12.));
        for (index, (label, on_click)) in buttons.into_iter().enumerate() {
            // The first is what to do; the others are there if the user insists.
            let primary = index == 0;
            row = row.child(
                div()
                    .id(("message-page-button", index))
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
                    .on_click(move |_, window, cx| on_click(window, cx))
                    .child(label),
            );
        }
        page = page.child(row);
    }
    page.into_any_element()
}

/// Whether pages are filtered at all (a measurement run may say no).
fn filtering() -> bool {
    #[cfg(any(debug_assertions, feature = "test-hook"))]
    if crate::test_hook::filtering_off() {
        return false;
    }
    true
}

/// Chromium switches a scripted run tries with `INKR_BROWSER_ARGS` (plan/notes/perf.md), besides
/// the one graphics acceleration may add (`crate::graphics`).
fn extra_browser_arguments() -> String {
    #[cfg(any(debug_assertions, feature = "test-hook"))]
    if let Some(args) = crate::test_hook::browser_arguments() {
        return args;
    }
    String::new()
}

/// Scripted runs (the smoke scripts) close windows without being asked anything.
fn scripted() -> bool {
    #[cfg(any(debug_assertions, feature = "test-hook"))]
    {
        crate::test_hook::active()
    }
    #[cfg(not(any(debug_assertions, feature = "test-hook")))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_window_urls_are_limited_to_web_pages() {
        for (url, ok) in [
            ("https://example.com/x", true),
            ("HTTP://example.com", true),
            ("about:blank", true),
            ("  https://example.com  ", true),
            ("file:///C:/Windows/win.ini", false),
            ("javascript:alert(1)", false),
            ("data:text/html,hi", false),
            ("edge://settings", false),
            ("", false),
        ] {
            assert_eq!(is_new_window_url_allowed(url), ok, "{url:?}");
        }
    }
}
