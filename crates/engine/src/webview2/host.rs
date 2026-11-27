use std::{
    cell::RefCell,
    path::Path,
    rc::{Rc, Weak},
};

use futures::channel::mpsc::UnboundedSender;
use raw_window_handle::RawWindowHandle;
use vbrowser_core::RectI32;
use webview2_com::{
    take_pwstr, CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, DocumentTitleChangedEventHandler,
    FocusChangedEventHandler, HistoryChangedEventHandler, Microsoft::Web::WebView2::Win32::*,
    NavigationCompletedEventHandler, NavigationStartingEventHandler, SourceChangedEventHandler,
};
use windows::{
    core::{BOOL, PCWSTR, PWSTR},
    Win32::{
        Foundation::{HWND, RECT},
        UI::Input::KeyboardAndMouse::SetFocus,
    },
};

use super::util::{com_err, hstring, hwnd_from_raw, init_com};
use crate::{EngineError, EngineEvent};

/// Owns the WebView2 environment and (until P2) a single page. Cheap to clone; all clones share
/// state. Must be created and used on the GPUI main thread only.
#[derive(Clone)]
pub struct EngineHost {
    shared: Rc<RefCell<Shared>>,
}

struct Shared {
    sender: UnboundedSender<EngineEvent>,
    parent: HWND,
    env: Option<ICoreWebView2Environment>,
    page: Option<Page>,
    /// Last bounds requested by the app; replayed once the controller exists.
    bounds: Option<RectI32>,
    /// Navigation requested before the page existed; replayed once it does.
    pending_url: Option<String>,
}

/// Which `ICoreWebView2` event a registration token belongs to.
#[derive(Clone, Copy)]
enum Handler {
    Title,
    NavigationStarting,
    NavigationCompleted,
    Source,
    History,
}

/// A live page. Doubles as a cleanup guard: it is built up step by step in
/// `on_controller_ready`, and dropping it (on an early `?` return, when replaced, or when
/// `Shared` drops) removes the handlers registered so far and closes the controller.
struct Page {
    controller: ICoreWebView2Controller,
    webview: ICoreWebView2,
    webview_tokens: Vec<(Handler, i64)>,
    got_focus_token: Option<i64>,
}

impl Drop for Page {
    fn drop(&mut self) {
        // SAFETY: both interfaces are valid (we hold references) and this runs on the thread
        // that created them; failures here only mean the page is already gone.
        unsafe {
            for (handler, token) in &self.webview_tokens {
                let _ = match handler {
                    Handler::Title => self.webview.remove_DocumentTitleChanged(*token),
                    Handler::NavigationStarting => self.webview.remove_NavigationStarting(*token),
                    Handler::NavigationCompleted => self.webview.remove_NavigationCompleted(*token),
                    Handler::Source => self.webview.remove_SourceChanged(*token),
                    Handler::History => self.webview.remove_HistoryChanged(*token),
                };
            }
            if let Some(token) = self.got_focus_token {
                let _ = self.controller.remove_GotFocus(token);
            }
            let _ = self.controller.Close();
        }
    }
}

impl EngineHost {
    /// Starts creating the environment and page asynchronously; returns immediately.
    pub fn new(
        user_data_dir: &Path,
        parent: RawWindowHandle,
        sender: UnboundedSender<EngineEvent>,
    ) -> Result<Self, EngineError> {
        init_com()?;
        let parent = hwnd_from_raw(parent)?;
        std::fs::create_dir_all(user_data_dir)?;

        let shared = Rc::new(RefCell::new(Shared {
            sender,
            parent,
            env: None,
            page: None,
            bounds: None,
            pending_url: None,
        }));
        create_environment(user_data_dir, Rc::downgrade(&shared))?;
        Ok(Self { shared })
    }

    /// Sets the page rectangle in physical pixels relative to the parent client area.
    /// Safe to call before the page exists; the last value is applied once it does.
    pub fn set_bounds(&self, rect: RectI32) {
        let controller = {
            let mut shared = self.shared.borrow_mut();
            if shared.bounds == Some(rect) {
                return;
            }
            shared.bounds = Some(rect);
            tracing::debug!(?rect, "set_bounds");
            shared.page.as_ref().map(|p| p.controller.clone())
        };
        if let Some(controller) = controller {
            apply_bounds(&controller, rect);
        }
    }

    /// Navigates to `url` (must carry a scheme). Before the page exists the last request is
    /// remembered and replayed.
    pub fn navigate(&self, url: &str) {
        let Some(webview) = self.webview() else {
            self.shared.borrow_mut().pending_url = Some(url.to_owned());
            return;
        };
        let url = hstring(url);
        // SAFETY: `webview` is a live interface on its creating thread; `url` outlives the call.
        if let Err(e) = unsafe { webview.Navigate(&url) } {
            tracing::warn!(error = %e, %url, "Navigate failed");
        }
    }

    pub fn go_back(&self) {
        // SAFETY: `w` is a live interface on its creating thread.
        self.with_webview("GoBack", |w| unsafe { w.GoBack() });
    }

    pub fn go_forward(&self) {
        // SAFETY: `w` is a live interface on its creating thread.
        self.with_webview("GoForward", |w| unsafe { w.GoForward() });
    }

    pub fn reload(&self) {
        // SAFETY: `w` is a live interface on its creating thread.
        self.with_webview("Reload", |w| unsafe { w.Reload() });
    }

    pub fn stop(&self) {
        // SAFETY: `w` is a live interface on its creating thread.
        self.with_webview("Stop", |w| unsafe { w.Stop() });
    }

    /// Moves Win32 keyboard focus from the page back to the GPUI window, so typing goes to GPUI
    /// widgets (e.g. the omnibox) instead of the page.
    pub fn release_focus(&self) {
        let parent = self.shared.borrow().parent;
        // SAFETY: `parent` is the GPUI window's HWND, owned by this thread's message loop.
        if let Err(e) = unsafe { SetFocus(Some(parent)) } {
            tracing::warn!(error = %e, "SetFocus on the parent window failed");
        }
    }

    fn webview(&self) -> Option<ICoreWebView2> {
        self.shared
            .borrow()
            .page
            .as_ref()
            .map(|p| p.webview.clone())
    }

    /// Runs `f` on the page's webview if it exists, logging (not propagating) failures.
    fn with_webview(
        &self,
        what: &'static str,
        f: impl FnOnce(&ICoreWebView2) -> windows::core::Result<()>,
    ) {
        if let Some(webview) = self.webview() {
            // The borrow on `shared` is already released here, so re-entrant events are fine.
            if let Err(e) = f(&webview) {
                tracing::warn!(error = %e, "{what} failed");
            }
        }
    }
}

/// Logs a startup failure and tells the app so it can show it instead of an empty window.
fn report_failure(weak: &Weak<RefCell<Shared>>, message: String) {
    tracing::error!(%message, "engine startup failed");
    if let Some(shared) = weak.upgrade() {
        let _ = shared
            .borrow()
            .sender
            .unbounded_send(EngineEvent::Failed(message));
    }
}

fn to_rect(r: RectI32) -> RECT {
    RECT {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

fn apply_bounds(controller: &ICoreWebView2Controller, rect: RectI32) {
    // SAFETY: `controller` is a live COM interface used on its creating thread.
    if let Err(e) = unsafe { controller.SetBounds(to_rect(rect)) } {
        tracing::warn!(error = %e, "SetBounds failed");
    }
}

fn create_environment(
    user_data_dir: &Path,
    weak: Weak<RefCell<Shared>>,
) -> Result<(), EngineError> {
    let data_dir = hstring(&user_data_dir.to_string_lossy());
    let options = CoreWebView2EnvironmentOptions::default();

    let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
        move |error_code, environment| {
            if let Err(e) = error_code {
                report_failure(&weak, format!("Could not start WebView2: {e}"));
                return Ok(());
            }
            let Some(environment) = environment else {
                report_failure(&weak, "WebView2 returned no environment".into());
                return Ok(());
            };
            let Some(shared) = weak.upgrade() else {
                return Ok(());
            };
            tracing::info!("WebView2 environment ready");
            let parent = {
                let mut s = shared.borrow_mut();
                s.env = Some(environment.clone());
                s.parent
            };
            create_controller(&environment, parent, weak.clone());
            Ok(())
        },
    ));

    // SAFETY: `data_dir` and `options` outlive the call; the handler is reference-counted by
    // COM. The callback runs later on this thread's message loop.
    unsafe {
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            &data_dir,
            &ICoreWebView2EnvironmentOptions::from(options),
            &handler,
        )
    }
    .map_err(com_err("CreateCoreWebView2EnvironmentWithOptions"))
}

fn create_controller(env: &ICoreWebView2Environment, parent: HWND, weak: Weak<RefCell<Shared>>) {
    let failure_weak = weak.clone();
    let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
        move |error_code, controller| {
            if let Err(e) = error_code {
                report_failure(&weak, format!("Could not create the web view: {e}"));
                return Ok(());
            }
            let Some(controller) = controller else {
                report_failure(&weak, "WebView2 returned no controller".into());
                return Ok(());
            };
            if let Err(e) = on_controller_ready(controller, &weak) {
                report_failure(&weak, format!("Could not set up the web view: {e}"));
            }
            Ok(())
        },
    ));

    // SAFETY: `parent` is the GPUI window's HWND, valid for the life of the window.
    if let Err(e) = unsafe { env.CreateCoreWebView2Controller(parent, &handler) } {
        report_failure(&failure_weak, format!("Could not create the web view: {e}"));
    }
}

/// Reads a CoTaskMem string out-parameter into a `String` (frees the original).
fn read_string(
    get: impl FnOnce(&mut PWSTR) -> windows::core::Result<()>,
) -> windows::core::Result<String> {
    let mut raw = PWSTR::null();
    get(&mut raw)?;
    Ok(take_pwstr(raw))
}

fn read_bool(
    get: impl FnOnce(&mut BOOL) -> windows::core::Result<()>,
) -> windows::core::Result<bool> {
    let mut raw = BOOL(0);
    get(&mut raw)?;
    Ok(raw.as_bool())
}

fn on_controller_ready(
    controller: ICoreWebView2Controller,
    weak: &Weak<RefCell<Shared>>,
) -> windows::core::Result<()> {
    let Some(shared) = weak.upgrade() else {
        // The engine was dropped while the controller was being created; don't leak the page.
        // SAFETY: `controller` is a live interface on its creating thread.
        let _ = unsafe { controller.Close() };
        return Ok(());
    };
    let (sender, bounds, pending_url) = {
        let mut s = shared.borrow_mut();
        (s.sender.clone(), s.bounds, s.pending_url.take())
    };

    // SAFETY: all calls are on live interfaces, on the thread that created them.
    let webview = match unsafe { controller.CoreWebView2() } {
        Ok(webview) => webview,
        Err(e) => {
            let _ = unsafe { controller.Close() };
            return Err(e);
        }
    };
    // From here on `page` cleans up after itself on any early return.
    let mut page = Page {
        controller,
        webview,
        webview_tokens: Vec::new(),
        got_focus_token: None,
    };
    if let Some(bounds) = bounds {
        apply_bounds(&page.controller, bounds);
    }
    unsafe { page.controller.SetIsVisible(true)? };

    // Each handler only sends into the channel; failures to send mean the window is gone.
    let tx = sender.clone();
    let handler = DocumentTitleChangedEventHandler::create(Box::new(move |webview, _| {
        let Some(webview) = webview else {
            return Ok(());
        };
        // SAFETY: `webview` is a live interface for the duration of this callback.
        let title = read_string(|p| unsafe { webview.DocumentTitle(p) })?;
        tracing::debug!(%title, "title changed");
        let _ = tx.unbounded_send(EngineEvent::TitleChanged(title));
        Ok(())
    }));
    let mut token = 0i64;
    // SAFETY: handlers are ref-counted by COM; tokens are removed in `Page::drop`.
    unsafe {
        page.webview
            .add_DocumentTitleChanged(&handler, &mut token)?
    };
    page.webview_tokens.push((Handler::Title, token));

    let tx = sender.clone();
    let handler = SourceChangedEventHandler::create(Box::new(move |webview, _| {
        let Some(webview) = webview else {
            return Ok(());
        };
        // SAFETY: as above.
        let url = read_string(|p| unsafe { webview.Source(p) })?;
        tracing::debug!(%url, "url changed");
        let _ = tx.unbounded_send(EngineEvent::UrlChanged(url));
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { page.webview.add_SourceChanged(&handler, &mut token)? };
    page.webview_tokens.push((Handler::Source, token));

    let tx = sender.clone();
    let handler = HistoryChangedEventHandler::create(Box::new(move |webview, _| {
        let Some(webview) = webview else {
            return Ok(());
        };
        // SAFETY: as above.
        let can_go_back = read_bool(|b| unsafe { webview.CanGoBack(b) })?;
        let can_go_forward = read_bool(|b| unsafe { webview.CanGoForward(b) })?;
        let _ = tx.unbounded_send(EngineEvent::HistoryChanged {
            can_go_back,
            can_go_forward,
        });
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { page.webview.add_HistoryChanged(&handler, &mut token)? };
    page.webview_tokens.push((Handler::History, token));

    let tx = sender.clone();
    let handler = NavigationStartingEventHandler::create(Box::new(move |_, _| {
        let _ = tx.unbounded_send(EngineEvent::LoadingChanged {
            loading: true,
            success: None,
        });
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { page.webview.add_NavigationStarting(&handler, &mut token)? };
    page.webview_tokens
        .push((Handler::NavigationStarting, token));

    let tx = sender.clone();
    let handler = NavigationCompletedEventHandler::create(Box::new(move |_, args| {
        let success = match args {
            // SAFETY: `args` is a live event-args interface for this callback.
            Some(args) => Some(read_bool(|b| unsafe { args.IsSuccess(b) })?),
            None => None,
        };
        tracing::debug!(?success, "navigation completed");
        let _ = tx.unbounded_send(EngineEvent::LoadingChanged {
            loading: false,
            success,
        });
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { page.webview.add_NavigationCompleted(&handler, &mut token)? };
    page.webview_tokens
        .push((Handler::NavigationCompleted, token));

    let handler = FocusChangedEventHandler::create(Box::new(move |_, _| {
        let _ = sender.unbounded_send(EngineEvent::PageFocused);
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { page.controller.add_GotFocus(&handler, &mut token)? };
    page.got_focus_token = Some(token);

    if let Some(url) = pending_url {
        let url = hstring(&url);
        // SAFETY: `url` outlives the call.
        unsafe { page.webview.Navigate(&url)? };
    }

    shared.borrow_mut().page = Some(page);
    tracing::info!("page created");
    Ok(())
}
