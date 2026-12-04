use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::{Rc, Weak},
};

use futures::channel::mpsc::UnboundedSender;
use inkr_core::{PageFilter, TabEvent, TabId};
use raw_window_handle::RawWindowHandle;
use webview2_com::{
    CoreWebView2EnvironmentOptions, CreateCoreWebView2EnvironmentCompletedHandler,
    Microsoft::Web::WebView2::Win32::*,
};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{HWND, POINT},
        Graphics::Gdi::ClientToScreen,
        UI::Input::KeyboardAndMouse::SetFocus,
    },
};

use super::{
    page::{self, PageHandle, PageInner, Setup},
    util::{com_err, hstring, hwnd_from_raw, init_com},
};
use crate::EngineError;

/// How the engine and its pages are set up.
#[derive(Default, Clone)]
pub struct EngineOptions {
    /// Extra Chromium switches: `--disable-gpu` without graphics acceleration (ADR-013), and
    /// whatever a measurement run tries.
    pub browser_arguments: String,
    /// Switches to start with instead when another process of the profile already runs WebView2
    /// on the same data folder with different ones (WebView2 then refuses `browser_arguments`):
    /// the browser's other setting of graphics acceleration, so that a window still opens.
    pub browser_arguments_if_busy: Option<String>,
    /// Content filtering; `None` leaves every request alone.
    pub filter: Option<Rc<dyn PageFilter>>,
    /// Pages browse privately: their cookies and storage are gone with the last of them.
    pub private: bool,
}

/// Owns the WebView2 environment shared by every tab of a window. Cheap to clone; all clones share
/// state. Must be created and used on the GPUI main thread only.
#[derive(Clone)]
pub struct EngineHost {
    inner: Rc<RefCell<HostInner>>,
}

struct HostInner {
    sender: UnboundedSender<TabEvent>,
    parent: HWND,
    filter: Option<Rc<dyn PageFilter>>,
    private: bool,
    env: EnvState,
    /// When creation of the environment started, for the `env_ready` timing.
    created: std::time::Instant,
}

enum EnvState {
    /// Environment still being created; pages created meanwhile wait here.
    Creating(Vec<Weak<RefCell<PageInner>>>),
    Ready(ICoreWebView2Environment),
    Failed(String),
}

impl EngineHost {
    /// Starts creating the environment asynchronously; returns immediately.
    pub fn new(
        user_data_dir: &Path,
        parent: RawWindowHandle,
        sender: UnboundedSender<TabEvent>,
        options: EngineOptions,
    ) -> Result<Self, EngineError> {
        init_com()?;
        let parent = hwnd_from_raw(parent)?;
        std::fs::create_dir_all(user_data_dir)?;

        let inner = Rc::new(RefCell::new(HostInner {
            sender,
            parent,
            filter: options.filter,
            private: options.private,
            env: EnvState::Creating(Vec::new()),
            created: std::time::Instant::now(),
        }));
        create_environment(
            user_data_dir,
            &options.browser_arguments,
            options.browser_arguments_if_busy,
            Rc::downgrade(&inner),
        )?;
        Ok(Self { inner })
    }

    /// Creates a page for `tab`. The handle is usable immediately: commands wait until the page
    /// exists. The page starts hidden; call `set_visible(true)` to show it.
    pub fn create_page(&self, tab: TabId, initial_url: Option<String>) -> PageHandle {
        let (sender, parent, setup) = {
            let host = self.inner.borrow();
            let setup = Setup {
                filter: host.filter.clone(),
                private: host.private,
            };
            (host.sender.clone(), host.parent, setup)
        };
        let handle = PageHandle::new(tab, sender, setup, initial_url);

        self.start(parent, &handle);
        handle
    }

    /// Creates the controller of `handle` now, or once the environment exists.
    fn start(&self, parent: HWND, handle: &PageHandle) {
        enum Next {
            Start(ICoreWebView2Environment),
            Waiting,
            Fail(String),
        }
        let next = {
            let mut host = self.inner.borrow_mut();
            match &mut host.env {
                EnvState::Ready(env) => Next::Start(env.clone()),
                EnvState::Creating(waiting) => {
                    waiting.push(Rc::downgrade(&handle.inner));
                    Next::Waiting
                }
                EnvState::Failed(message) => Next::Fail(message.clone()),
            }
        };
        match next {
            Next::Start(env) => page::start(&env, parent, &handle.inner),
            Next::Waiting => {}
            Next::Fail(message) => page::fail(&Rc::downgrade(&handle.inner), message),
        }
    }

    /// A page for the browser's own errands: nothing it loads is filtered.
    pub fn create_utility_page(&self, tab: TabId) -> PageHandle {
        let (sender, parent, private) = {
            let host = self.inner.borrow();
            (host.sender.clone(), host.parent, host.private)
        };
        let setup = Setup {
            filter: None,
            private,
        };
        let handle = PageHandle::new(tab, sender, setup, None);
        self.start(parent, &handle);
        handle
    }

    /// Where the parent window's client area starts on the screen, in physical pixels. Needed to
    /// place popup windows: GPUI's own window bounds are wrong while maximized (ADR-004).
    pub fn client_origin(&self) -> Option<(i32, i32)> {
        let parent = self.inner.borrow().parent;
        let mut origin = POINT::default();
        // SAFETY: `parent` is the GPUI window's HWND and `origin` outlives the call.
        let ok = unsafe { ClientToScreen(parent, &mut origin) }.as_bool();
        ok.then_some((origin.x, origin.y))
    }

    /// Moves Win32 keyboard focus from the page back to the GPUI window, so typing goes to GPUI
    /// widgets (e.g. the omnibox) instead of the page.
    pub fn release_focus(&self) {
        let parent = self.inner.borrow().parent;
        // SAFETY: `parent` is the GPUI window's HWND, owned by this thread's message loop.
        if let Err(e) = unsafe { SetFocus(Some(parent)) } {
            tracing::warn!(error = %e, "SetFocus on the parent window failed");
        }
    }
}

/// What WebView2 answers when the data folder is already in use with other environment options:
/// `HRESULT_FROM_WIN32(ERROR_INVALID_STATE)`.
const OPTIONS_MISMATCH: windows::core::HRESULT = windows::core::HRESULT(0x8007_139F_u32 as i32);

fn create_environment(
    user_data_dir: &Path,
    browser_arguments: &str,
    if_busy: Option<String>,
    weak: Weak<RefCell<HostInner>>,
) -> Result<(), EngineError> {
    let retry_dir: PathBuf = user_data_dir.to_owned();
    let mismatch_note = "the data folder is in use with other switches; using theirs";
    let data_dir = hstring(&user_data_dir.to_string_lossy());
    let options = CoreWebView2EnvironmentOptions::default();
    // Always, so that every process sharing a data folder asks for the same (ADR-010).
    // SAFETY: nothing else holds the options yet; they are only read by WebView2 after this.
    unsafe { options.set_are_browser_extensions_enabled(true) };
    if !browser_arguments.is_empty() {
        // SAFETY: nothing else holds the options yet; they are only read by WebView2 after this.
        unsafe { options.set_additional_browser_arguments(browser_arguments.to_owned()) };
    }

    let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
        move |error_code, environment| {
            let Some(host) = weak.upgrade() else {
                return Ok(());
            };
            match (error_code, environment) {
                (Ok(()), Some(env)) => on_environment_ready(&host, env),
                // Another process of the profile runs WebView2 here with the other setting of
                // graphics acceleration: open with that one; the setting applies at a restart.
                (Err(e), _) if e.code() == OPTIONS_MISMATCH && if_busy.is_some() => {
                    let args = if_busy.clone().unwrap_or_default();
                    tracing::warn!(%args, "{mismatch_note}");
                    drop(host);
                    if let Err(e) = create_environment(&retry_dir, &args, None, weak.clone()) {
                        if let Some(host) = weak.upgrade() {
                            on_environment_failed(&host, format!("Could not start WebView2: {e}"));
                        }
                    }
                }
                (Err(e), _) => {
                    on_environment_failed(&host, format!("Could not start WebView2: {e}"))
                }
                (Ok(()), None) => {
                    on_environment_failed(&host, "WebView2 returned no environment".into())
                }
            }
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

fn on_environment_ready(host: &Rc<RefCell<HostInner>>, env: ICoreWebView2Environment) {
    tracing::info!(
        "perf env_ready ms={:.1}",
        host.borrow().created.elapsed().as_secs_f64() * 1000.0
    );
    let (waiting, parent) = {
        let mut inner = host.borrow_mut();
        let previous = std::mem::replace(&mut inner.env, EnvState::Ready(env.clone()));
        let waiting = match previous {
            EnvState::Creating(waiting) => waiting,
            _ => Vec::new(),
        };
        (waiting, inner.parent)
    };
    // Pages created before the environment existed (closed tabs have dropped theirs).
    for page in waiting.into_iter().filter_map(|w| w.upgrade()) {
        page::start(&env, parent, &page);
    }
}

fn on_environment_failed(host: &Rc<RefCell<HostInner>>, message: String) {
    tracing::error!(%message, "environment creation failed");
    let waiting = {
        let mut inner = host.borrow_mut();
        let previous = std::mem::replace(&mut inner.env, EnvState::Failed(message.clone()));
        match previous {
            EnvState::Creating(waiting) => waiting,
            _ => Vec::new(),
        }
    };
    for page in waiting {
        page::fail(&page, message.clone());
    }
}
