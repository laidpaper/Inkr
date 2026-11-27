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
    Microsoft::Web::WebView2::Win32::*, NavigationCompletedEventHandler,
};
use windows::{
    core::{HSTRING, PCWSTR, PWSTR},
    Win32::Foundation::{HWND, RECT},
};

use super::util::{com_err, hstring, hwnd_from_raw, init_com};
use crate::{EngineError, EngineEvent};

const START_URL: &str = "https://example.com";

/// Owns the WebView2 environment and (in P0) a single page. Cheap to clone; all clones share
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
}

/// A live page. Doubles as a cleanup guard: it is built up step by step in
/// `on_controller_ready`, and dropping it (on an early `?` return, when replaced, or when
/// `Shared` drops) removes the handlers registered so far and closes the controller.
struct Page {
    controller: ICoreWebView2Controller,
    webview: ICoreWebView2,
    title_token: Option<i64>,
    nav_token: Option<i64>,
}

impl Drop for Page {
    fn drop(&mut self) {
        // SAFETY: both interfaces are valid (we hold references) and this runs on the thread
        // that created them; failures here only mean the page is already gone.
        unsafe {
            if let Some(token) = self.title_token {
                let _ = self.webview.remove_DocumentTitleChanged(token);
            }
            if let Some(token) = self.nav_token {
                let _ = self.webview.remove_NavigationCompleted(token);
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
    let (sender, bounds) = {
        let s = shared.borrow();
        (s.sender.clone(), s.bounds)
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
        title_token: None,
        nav_token: None,
    };
    if let Some(bounds) = bounds {
        apply_bounds(&page.controller, bounds);
    }
    unsafe { page.controller.SetIsVisible(true)? };

    let title_sender = sender.clone();
    let title_handler = DocumentTitleChangedEventHandler::create(Box::new(move |webview, _| {
        let Some(webview) = webview else {
            return Ok(());
        };
        let mut title = PWSTR::null();
        // SAFETY: `title` receives a CoTaskMem string that `take_pwstr` copies and frees.
        unsafe { webview.DocumentTitle(&mut title)? };
        let title = take_pwstr(title);
        tracing::debug!(%title, "title changed");
        let _ = title_sender.unbounded_send(EngineEvent::TitleChanged(title));
        Ok(())
    }));
    let mut token = 0i64;
    // SAFETY: handler is ref-counted by COM; the token is removed in `Page::drop`.
    unsafe {
        page.webview
            .add_DocumentTitleChanged(&title_handler, &mut token)?
    };
    page.title_token = Some(token);

    let nav_handler = NavigationCompletedEventHandler::create(Box::new(move |_, args| {
        let success = match args {
            Some(args) => {
                let mut ok = windows::core::BOOL(0);
                // SAFETY: `args` is a live event-args interface for this callback.
                unsafe { args.IsSuccess(&mut ok)? };
                Some(ok.as_bool())
            }
            None => None,
        };
        tracing::debug!(?success, "navigation completed");
        let _ = sender.unbounded_send(EngineEvent::LoadingChanged {
            loading: false,
            success,
        });
        Ok(())
    }));
    let mut token = 0i64;
    // SAFETY: as above.
    unsafe {
        page.webview
            .add_NavigationCompleted(&nav_handler, &mut token)?
    };
    page.nav_token = Some(token);

    let url: HSTRING = hstring(START_URL);
    // SAFETY: `url` outlives the call.
    unsafe { page.webview.Navigate(&url)? };

    shared.borrow_mut().page = Some(page);
    tracing::info!("page created, navigating to {START_URL}");
    Ok(())
}
