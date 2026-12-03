//! One WebView2 page (controller + webview) per tab.
//!
//! A `PageHandle` can be used the moment it is created. Until the environment and controller exist
//! (both are asynchronous) commands are queued and replayed in order once the page is ready.

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::{Rc, Weak},
};

use futures::channel::mpsc::UnboundedSender;
use inkr_core::{ClearRequest, EngineEvent, ExtensionOp, PageFilter, RectI32, TabEvent, TabId};
use webview2_com::{
    CallDevToolsProtocolMethodCompletedHandler, CreateCoreWebView2ControllerCompletedHandler,
    ExecuteScriptCompletedHandler, Microsoft::Web::WebView2::Win32::*, TrySuspendCompletedHandler,
};
use windows::{
    core::Interface,
    Win32::Foundation::{HWND, RECT},
};

use super::{
    blocking, clear_data, downloads, extensions,
    find::Finder,
    handlers::{self, Tokens},
    modules, site_data,
    util::hstring,
};
use crate::PageView;

/// How a page is to be made.
#[derive(Clone)]
pub(super) struct Setup {
    pub filter: Option<Rc<dyn PageFilter>>,
    pub private: bool,
}

/// Cheap to clone; all clones are the same page.
#[derive(Clone)]
pub struct PageHandle {
    pub(super) inner: Rc<RefCell<PageInner>>,
}

pub(super) struct PageInner {
    tab: TabId,
    sender: UnboundedSender<TabEvent>,
    setup: Setup,
    state: State,
}

enum State {
    /// Controller not created yet; commands wait here.
    Pending(Vec<Cmd>),
    Ready(Box<Ready>),
    Closed,
}

/// A live page. Dropping it removes the handlers and closes the controller, so every way a page
/// can go away (closed tab, failed setup, window shutdown) cleans up the same way.
struct Ready {
    controller: ICoreWebView2Controller,
    webview: ICoreWebView2,
    tokens: Tokens,
    filtering: blocking::Tokens,
    /// `None` for a page nothing is filtered on.
    filter: Option<blocking::Filtering>,
    /// `None` on a runtime without the native find API.
    finder: Option<Rc<Finder>>,
    /// What was last applied, so per-frame repeats of the same rectangle cost nothing.
    bounds: Option<RectI32>,
    visible: Option<bool>,
    zoom: Option<f64>,
    /// Read by the key handler.
    capture_escape: Rc<Cell<bool>>,
}

impl Drop for Ready {
    fn drop(&mut self) {
        self.finder = None;
        self.tokens.remove(&self.controller, &self.webview);
        self.filtering.remove(&self.webview);
        // SAFETY: the controller is live and used on its creating thread; a failure only means
        // the page is already gone.
        let _ = unsafe { self.controller.Close() };
    }
}

#[derive(Clone)]
enum Cmd {
    Navigate(String),
    GoBack,
    GoForward,
    Reload,
    HardReload,
    Stop,
    SetBounds(RectI32),
    SetVisible(bool),
    SetZoom(f64),
    Find(String),
    FindStep { forward: bool },
    StopFind,
    OpenDevTools,
    Print,
    ExitFullscreen,
    CaptureEscape(bool),
    SetMuted(bool),
    Suspend,
    ClearData(ClearRequest),
    Extensions(ExtensionOp),
    ReadModules(PathBuf, String),
    ClearSiteData(String),
    ReportPage,
    Focus,
}

impl Cmd {
    /// Commands where only the latest value matters while queued.
    fn supersedes(&self, earlier: &Cmd) -> bool {
        matches!(
            (self, earlier),
            (Cmd::SetBounds(_), Cmd::SetBounds(_))
                | (Cmd::SetVisible(_), Cmd::SetVisible(_))
                | (Cmd::SetZoom(_), Cmd::SetZoom(_))
                | (Cmd::Find(_) | Cmd::StopFind, Cmd::Find(_) | Cmd::StopFind)
                | (Cmd::Focus, Cmd::Focus)
                | (Cmd::CaptureEscape(_), Cmd::CaptureEscape(_))
                | (Cmd::SetMuted(_), Cmd::SetMuted(_))
        )
    }
}

impl PageHandle {
    pub(super) fn new(
        tab: TabId,
        sender: UnboundedSender<TabEvent>,
        setup: Setup,
        initial_url: Option<String>,
    ) -> Self {
        let queued = initial_url.map(Cmd::Navigate).into_iter().collect();
        Self {
            inner: Rc::new(RefCell::new(PageInner {
                tab,
                sender,
                setup,
                state: State::Pending(queued),
            })),
        }
    }

    pub fn tab(&self) -> TabId {
        self.inner.borrow().tab
    }

    fn send(&self, cmd: Cmd) {
        dispatch(&self.inner, cmd);
    }
}

/// Runs `cmd` now if the page is ready, queues it if not, drops it if the page is closed.
fn dispatch(page: &Rc<RefCell<PageInner>>, cmd: Cmd) {
    let (controller, webview, finder, filter, tab, sender) = {
        let mut guard = page.borrow_mut();
        let inner = &mut *guard;
        match &mut inner.state {
            State::Pending(queue) => {
                queue.retain(|earlier| !cmd.supersedes(earlier));
                queue.push(cmd);
                return;
            }
            State::Ready(ready) => {
                // Skip commands that would change nothing.
                match &cmd {
                    Cmd::SetBounds(r) => {
                        if ready.bounds == Some(*r) {
                            return;
                        }
                        ready.bounds = Some(*r);
                    }
                    Cmd::SetVisible(v) => {
                        if ready.visible == Some(*v) {
                            return;
                        }
                        ready.visible = Some(*v);
                    }
                    // Compared with what the *app* set last, so that adopting a zoom the user
                    // chose in the page goes through, once.
                    Cmd::SetZoom(factor) => {
                        if ready.zoom == Some(*factor) {
                            return;
                        }
                        ready.zoom = Some(*factor);
                    }
                    Cmd::CaptureEscape(capture) => {
                        ready.capture_escape.set(*capture);
                        return;
                    }
                    _ => {}
                }
                (
                    ready.controller.clone(),
                    ready.webview.clone(),
                    ready.finder.clone(),
                    ready.filter.clone(),
                    inner.tab,
                    inner.sender.clone(),
                )
            }
            State::Closed => return,
        }
    };
    // The borrow is released: COM calls may call back into event handlers.
    let page = Live {
        controller: &controller,
        webview: &webview,
        finder: finder.as_deref(),
        filter: filter.as_ref(),
        tab,
        sender: &sender,
    };
    run(&page, cmd);
}

impl PageView for PageHandle {
    fn navigate(&self, url: &str) {
        self.send(Cmd::Navigate(url.to_owned()));
    }
    fn go_back(&self) {
        self.send(Cmd::GoBack);
    }
    fn go_forward(&self) {
        self.send(Cmd::GoForward);
    }
    fn reload(&self) {
        self.send(Cmd::Reload);
    }
    fn hard_reload(&self) {
        self.send(Cmd::HardReload);
    }
    fn stop(&self) {
        self.send(Cmd::Stop);
    }
    fn set_zoom(&self, factor: f64) {
        self.send(Cmd::SetZoom(factor));
    }
    fn find(&self, term: &str) {
        self.send(Cmd::Find(term.to_owned()));
    }
    fn find_step(&self, forward: bool) {
        self.send(Cmd::FindStep { forward });
    }
    fn stop_find(&self) {
        self.send(Cmd::StopFind);
    }
    fn open_dev_tools(&self) {
        self.send(Cmd::OpenDevTools);
    }
    fn clear_browsing_data(&self, request: ClearRequest) {
        self.send(Cmd::ClearData(request));
    }
    fn report_page(&self) {
        self.send(Cmd::ReportPage);
    }
    fn clear_site_data(&self, origin: &str) {
        self.send(Cmd::ClearSiteData(origin.to_owned()));
    }
    fn manage_extensions(&self, op: ExtensionOp) {
        self.send(Cmd::Extensions(op));
    }
    fn read_modules(&self, folder: &Path, page: &str) {
        self.send(Cmd::ReadModules(folder.to_owned(), page.to_owned()));
    }
    fn print(&self) {
        self.send(Cmd::Print);
    }
    fn exit_fullscreen(&self) {
        self.send(Cmd::ExitFullscreen);
    }
    fn set_capture_escape(&self, capture: bool) {
        self.send(Cmd::CaptureEscape(capture));
    }
    fn suspend(&self) {
        self.send(Cmd::Suspend);
    }
    fn set_muted(&self, muted: bool) {
        self.send(Cmd::SetMuted(muted));
    }
    fn set_bounds(&self, physical: RectI32) {
        self.send(Cmd::SetBounds(physical));
    }
    fn set_visible(&self, visible: bool) {
        self.send(Cmd::SetVisible(visible));
    }
    fn focus(&self) {
        self.send(Cmd::Focus);
    }
    fn close(&self) {
        // Take the state out first and drop it after the borrow ends: closing the controller can
        // re-enter event handlers.
        let old = std::mem::replace(&mut self.inner.borrow_mut().state, State::Closed);
        match old {
            State::Ready(ready) => retire(ready),
            other => drop(other),
        }
    }
}

/// Closes a page, or sets it aside while it still has a download going.
fn retire(mut ready: Box<Ready>) {
    let key = downloads::page_key(&ready.webview);
    if !downloads::is_busy(key) {
        drop(ready);
        return;
    }
    tracing::info!("page kept until its downloads are over");
    // Nothing more is heard from it, and it shows and plays nothing.
    ready.finder = None;
    std::mem::take(&mut ready.tokens).remove(&ready.controller, &ready.webview);
    // SAFETY: live interfaces on their creating thread.
    unsafe {
        let _ = ready.controller.SetIsVisible(false);
        if let Ok(webview8) = ready.webview.cast::<ICoreWebView2_8>() {
            let _ = webview8.SetIsMuted(true);
        }
        let _ = ready.webview.Navigate(&hstring("about:blank"));
    }
    downloads::park(key, ready);
}

fn to_rect(r: RectI32) -> RECT {
    RECT {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

/// What a command needs of a live page.
struct Live<'a> {
    controller: &'a ICoreWebView2Controller,
    webview: &'a ICoreWebView2,
    finder: Option<&'a Finder>,
    filter: Option<&'a blocking::Filtering>,
    tab: TabId,
    sender: &'a UnboundedSender<TabEvent>,
}

fn run(page: &Live, cmd: Cmd) {
    let Live {
        controller,
        webview,
        finder,
        filter,
        tab,
        sender,
    } = *page;
    // Find has its own object; without it (old runtime) these commands do nothing.
    let with_finder = |op: &dyn Fn(&Finder) -> windows::core::Result<()>| match finder {
        Some(finder) => op(finder),
        None => {
            tracing::warn!("find in page needs a newer WebView2 runtime");
            Ok(())
        }
    };
    // SAFETY: both interfaces are live COM objects used on the thread that created them; `url`
    // (an HSTRING temporary) outlives the call.
    let result = unsafe {
        match &cmd {
            Cmd::Navigate(url) => match filter {
                Some(filter) => filter.navigate(webview, url),
                None => webview.Navigate(&hstring(url)),
            },
            Cmd::GoBack => webview.GoBack(),
            Cmd::GoForward => webview.GoForward(),
            Cmd::Reload => webview.Reload(),
            // There is no "reload without cache" method, so ask through the DevTools protocol.
            Cmd::HardReload => webview.CallDevToolsProtocolMethod(
                &hstring("Page.reload"),
                &hstring(r#"{"ignoreCache":true}"#),
                &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|result, _| {
                    if let Err(e) = result {
                        tracing::warn!(error = %e, "hard reload failed");
                    }
                    Ok(())
                })),
            ),
            Cmd::Stop => webview.Stop(),
            Cmd::SetBounds(r) => controller.SetBounds(to_rect(*r)),
            Cmd::SetVisible(v) => set_visible(webview, controller, *v, tab, sender),
            Cmd::Suspend => suspend(webview, tab, sender),
            Cmd::ReadModules(folder, page) => {
                modules::read(webview, folder, page, tab, sender);
                Ok(())
            }
            Cmd::Extensions(op) => {
                extensions::run(webview, op.clone(), tab, sender);
                Ok(())
            }
            Cmd::ClearData(request) => {
                clear_data::clear(webview, *request, tab, sender);
                Ok(())
            }
            Cmd::ReportPage => {
                downloads::stay_on_page(webview, tab, sender);
                Ok(())
            }
            Cmd::ClearSiteData(origin) => site_data::clear(webview, origin),
            Cmd::SetZoom(factor) => controller.SetZoomFactor(*factor),
            Cmd::Find(term) => with_finder(&|f| f.start(term)),
            Cmd::FindStep { forward } => with_finder(&|f| f.step(*forward)),
            Cmd::StopFind => with_finder(&|f| f.stop()),
            Cmd::OpenDevTools => webview.OpenDevToolsWindow(),
            Cmd::Print => webview
                .cast::<ICoreWebView2_16>()
                .and_then(|w| w.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER)),
            Cmd::ExitFullscreen => webview.ExecuteScript(
                &hstring("if (document.fullscreenElement) document.exitFullscreen();"),
                &ExecuteScriptCompletedHandler::create(Box::new(|result, _| {
                    if let Err(e) = result {
                        tracing::warn!(error = %e, "leaving page fullscreen failed");
                    }
                    Ok(())
                })),
            ),
            // Handled in `dispatch`; nothing to tell WebView2.
            Cmd::CaptureEscape(_) => Ok(()),
            Cmd::SetMuted(muted) => webview
                .cast::<ICoreWebView2_8>()
                .and_then(|w| w.SetIsMuted(*muted)),
            Cmd::Focus => controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC),
        }
    };
    if let Err(e) = result {
        tracing::warn!(error = %e, "page command failed");
    }
}

/// Reports a setup failure to the app (once) and stops the page.
pub(super) fn fail(page: &Weak<RefCell<PageInner>>, message: String) {
    let Some(page) = page.upgrade() else {
        return;
    };
    let (tab, sender, was_pending) = {
        let mut guard = page.borrow_mut();
        let inner = &mut *guard;
        let was_pending = matches!(inner.state, State::Pending(_));
        if was_pending {
            inner.state = State::Closed;
        }
        (inner.tab, inner.sender.clone(), was_pending)
    };
    if was_pending {
        tracing::error!(?tab, %message, "page setup failed");
        let _ = sender.unbounded_send(TabEvent {
            tab,
            event: EngineEvent::Failed(message),
        });
    }
}

/// Starts creating the controller for `page` in `env`. Asynchronous: the result arrives on the
/// message loop.
pub(super) fn start(env: &ICoreWebView2Environment, parent: HWND, page: &Rc<RefCell<PageInner>>) {
    let weak = Rc::downgrade(page);
    let failure = weak.clone();
    let environment = env.clone();
    let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
        move |error_code, controller| {
            match (error_code, controller) {
                (Ok(()), Some(controller)) => on_controller_ready(&environment, controller, &weak),
                (Err(e), _) => fail(&weak, format!("Could not create the web view: {e}")),
                (Ok(()), None) => fail(&weak, "WebView2 returned no controller".into()),
            }
            Ok(())
        },
    ));

    let private = page.borrow().setup.private;
    if let Err(e) = create_controller(env, parent, private, &handler) {
        fail(&failure, format!("Could not create the web view: {e}"));
    }
}

/// Asks for a controller. A private page is never made any other way: a runtime without private
/// mode fails the page instead.
fn create_controller(
    env: &ICoreWebView2Environment,
    parent: HWND,
    private: bool,
    handler: &ICoreWebView2CreateCoreWebView2ControllerCompletedHandler,
) -> windows::core::Result<()> {
    if !private {
        // SAFETY: `parent` is the GPUI window's HWND, valid for the life of the window.
        return unsafe { env.CreateCoreWebView2Controller(parent, handler) };
    }
    let env10 = env.cast::<ICoreWebView2Environment10>()?;
    // SAFETY: live interface on its creating thread; `parent` as above; the options and the
    // handler are ref-counted by COM.
    unsafe {
        let options = env10.CreateCoreWebView2ControllerOptions()?;
        options.SetIsInPrivateModeEnabled(true)?;
        env10.CreateCoreWebView2ControllerWithOptions(parent, &options, handler)
    }
}

fn on_controller_ready(
    env: &ICoreWebView2Environment,
    controller: ICoreWebView2Controller,
    weak: &Weak<RefCell<PageInner>>,
) {
    // The tab may have been closed while the controller was being created; then just clean up.
    let close = |controller: &ICoreWebView2Controller| {
        // SAFETY: live interface on its creating thread.
        let _ = unsafe { controller.Close() };
    };
    let Some(page) = weak.upgrade() else {
        close(&controller);
        return;
    };
    let (tab, sender, filter) = {
        let inner = page.borrow();
        if !matches!(inner.state, State::Pending(_)) {
            drop(inner);
            close(&controller);
            return;
        }
        (inner.tab, inner.sender.clone(), inner.setup.filter.clone())
    };

    // SAFETY: live interface on its creating thread.
    let webview = match unsafe { controller.CoreWebView2() } {
        Ok(webview) => webview,
        Err(e) => {
            close(&controller);
            fail(weak, format!("Could not set up the web view: {e}"));
            return;
        }
    };

    // From here on dropping `ready` removes whatever was registered and closes the controller.
    let mut ready = Ready {
        controller,
        webview,
        tokens: Tokens::default(),
        filtering: Default::default(),
        filter: None,
        finder: None,
        bounds: None,
        // Hidden below, before anything can show it.
        visible: Some(false),
        zoom: None,
        capture_escape: Rc::new(Cell::new(false)),
    };
    let mut setup = || -> windows::core::Result<()> {
        // A new controller is visible by default; pages stay hidden until the app shows the
        // active one, so two pages are never stacked.
        // SAFETY: live interface on its creating thread.
        unsafe { ready.controller.SetIsVisible(false)? };
        set_memory_level(&ready.webview, true);
        // The status bubble that shows a hovered link is switched off: the app will draw its own
        // (backlog), outside the page. Script dialogs stay on (the default).
        // SAFETY: live interface on its creating thread.
        if let Ok(settings) = unsafe { ready.webview.Settings() } {
            let _ = unsafe { settings.SetIsStatusBarEnabled(false) };
        }
        handlers::register(
            &ready.controller,
            &ready.webview,
            tab,
            &sender,
            &mut ready.tokens,
            ready.capture_escape.clone(),
        )?;
        if let Some(filter) = filter.clone() {
            ready.filter = Some(blocking::register(
                env,
                &ready.webview,
                tab,
                &sender,
                filter,
                &mut ready.filtering,
            )?);
        }
        Ok(())
    };
    if let Err(e) = setup() {
        drop(ready);
        fail(weak, format!("Could not set up the web view: {e}"));
        return;
    }
    match Finder::new(&ready.webview, tab, &sender) {
        Ok(finder) => ready.finder = Some(Rc::new(finder)),
        Err(e) => tracing::info!(error = %e, "native find is not available"),
    }

    let queued = {
        let mut guard = page.borrow_mut();
        let inner = &mut *guard;
        match std::mem::replace(&mut inner.state, State::Ready(Box::new(ready))) {
            State::Pending(queue) => queue,
            _ => Vec::new(),
        }
    };
    tracing::info!(?tab, queued = queued.len(), "page ready");
    for cmd in queued {
        dispatch(&page, cmd);
    }
}

/// Shows or hides the page. A hidden page is asked to use less memory; a shown one gets its normal
/// budget back and, if it was suspended, is resumed.
fn set_visible(
    webview: &ICoreWebView2,
    controller: &ICoreWebView2Controller,
    visible: bool,
    tab: TabId,
    sender: &UnboundedSender<TabEvent>,
) -> windows::core::Result<()> {
    // Showing a suspended page makes WebView2 resume it by itself, so look first: the app has to
    // be told that the tab is live again.
    let mut was_suspended = false;
    if visible {
        if let Ok(webview3) = webview.cast::<ICoreWebView2_3>() {
            let mut suspended = windows::core::BOOL(0);
            // SAFETY: live interface used on its creating thread.
            was_suspended =
                unsafe { webview3.IsSuspended(&mut suspended) }.is_ok() && suspended.as_bool();
        }
    }
    // SAFETY: live interface used on its creating thread.
    unsafe { controller.SetIsVisible(visible)? };
    set_memory_level(webview, !visible);
    if was_suspended {
        tracing::debug!(?tab, "page resumed");
        let _ = sender.unbounded_send(TabEvent {
            tab,
            event: EngineEvent::Suspended(false),
        });
    }
    Ok(())
}

/// `MemoryUsageTargetLevel`: LOW lets the engine trim a hidden page; NORMAL is the default. Needs
/// `ICoreWebView2_19`; older runtimes just keep the default.
pub(super) fn set_memory_level(webview: &ICoreWebView2, low: bool) {
    let Ok(webview19) = webview.cast::<ICoreWebView2_19>() else {
        return;
    };
    let level = if low {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
    } else {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
    };
    // SAFETY: live interface used on its creating thread.
    if let Err(e) = unsafe { webview19.SetMemoryUsageTargetLevel(level) } {
        tracing::debug!(error = %e, "could not set the memory usage level");
    }
}

/// Suspends a hidden page (scripts and timers stop, memory is partly given back).
fn suspend(
    webview: &ICoreWebView2,
    tab: TabId,
    sender: &UnboundedSender<TabEvent>,
) -> windows::core::Result<()> {
    let webview3 = webview.cast::<ICoreWebView2_3>()?;
    let sender = sender.clone();
    let done = TrySuspendCompletedHandler::create(Box::new(move |result, suspended| {
        let on = result.is_ok() && suspended;
        tracing::debug!(?tab, on, "page suspend finished");
        let _ = sender.unbounded_send(TabEvent {
            tab,
            event: EngineEvent::Suspended(on),
        });
        Ok(())
    }));
    // SAFETY: live interface used on its creating thread; the handler is ref-counted by COM.
    unsafe { webview3.TrySuspend(&done) }
}
