//! Content filtering for one page (ADR-007): every request is shown to the app's `PageFilter` and
//! refused if it says so, the filter's scripts run in each new document (and may report back
//! through web messages), and a navigation may be rewritten. Callbacks only ask the filter and send
//! events.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use futures::channel::mpsc::UnboundedSender;
use inkr_core::{EngineEvent, PageFilter, ResourceKind, TabEvent, TabId};
use webview2_com::{
    AddScriptToExecuteOnDocumentCreatedCompletedHandler, ContentLoadingEventHandler,
    ExecuteScriptCompletedHandler, Microsoft::Web::WebView2::Win32::*,
    NavigationCompletedEventHandler, NavigationStartingEventHandler, SourceChangedEventHandler,
    WebMessageReceivedEventHandler, WebResourceRequestedEventHandler,
};
use windows::core::Interface;

use super::util::{hstring, read_bool, read_string};

/// Registration tokens of the filtering handlers.
#[derive(Default)]
pub(super) struct Tokens {
    requested: Option<i64>,
    starting: Option<i64>,
    source: Option<i64>,
    completed: Option<i64>,
    content: Option<i64>,
    message: Option<i64>,
}

impl Tokens {
    pub(super) fn remove(&self, webview: &ICoreWebView2) {
        // SAFETY: the interface is live (the caller holds it) and used on its creating thread;
        // tokens came from the matching `add_*` calls.
        unsafe {
            if let Some(token) = self.requested {
                let _ = webview.remove_WebResourceRequested(token);
            }
            if let Some(token) = self.starting {
                let _ = webview.remove_NavigationStarting(token);
            }
            if let Some(token) = self.source {
                let _ = webview.remove_SourceChanged(token);
            }
            if let Some(token) = self.completed {
                let _ = webview.remove_NavigationCompleted(token);
            }
            if let Some(token) = self.content {
                let _ = webview.remove_ContentLoading(token);
            }
            if let Some(token) = self.message {
                let _ = webview.remove_WebMessageReceived(token);
            }
        }
    }
}

/// What the handlers of one page share.
struct Page {
    tab: TabId,
    sender: UnboundedSender<TabEvent>,
    filter: Rc<dyn PageFilter>,
    /// The address of the page's own document: the one being loaded while navigating.
    url: RefCell<String>,
    /// Requests refused since the page's document started loading.
    blocked: Cell<u32>,
    early: Rc<EarlyScript>,
}

/// The script registered to run before a new document's own scripts. Registering is asynchronous.
/// On a navigation the engine starts by itself (a link) it is normally in place before the
/// document arrives; the very first navigation of a page is too quick for that, so navigations the
/// browser starts wait for it ([`Filtering::navigate`]). Each registration is numbered: one that
/// finishes after a newer one was asked for is taken out again.
#[derive(Default)]
struct EarlyScript {
    latest: Cell<u64>,
    id: RefCell<Option<String>>,
    /// The text registered or being registered.
    text: RefCell<Option<String>>,
    registering: Cell<bool>,
    /// What waits for the registration.
    then: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl EarlyScript {
    fn finish(&self) {
        self.registering.set(false);
        // Taken first: what runs may come back here.
        let then = self.then.borrow_mut().take();
        if let Some(then) = then {
            then();
        }
    }
}

fn remove_early_script(webview: &ICoreWebView2, id: &str) {
    // SAFETY: live interface used on its creating thread; the string outlives the call.
    if let Err(e) = unsafe { webview.RemoveScriptToExecuteOnDocumentCreated(&hstring(id)) } {
        tracing::debug!(error = %e, "could not remove a document script");
    }
}

/// Replaces the registered early script with `script` (or with nothing), then runs `then`. A
/// `then` still waiting from an earlier call is dropped: its navigation has been overtaken.
fn set_early_script(
    webview: &ICoreWebView2,
    early: &Rc<EarlyScript>,
    script: Option<String>,
    then: Option<Box<dyn FnOnce()>>,
) -> windows::core::Result<()> {
    *early.then.borrow_mut() = then;
    if *early.text.borrow() == script {
        // Already there, or on its way: the same site again.
        if !early.registering.get() {
            early.finish();
        }
        return Ok(());
    }
    let number = early.latest.get() + 1;
    early.latest.set(number);
    early.text.borrow_mut().clone_from(&script);
    let old = early.id.borrow_mut().take();
    if let Some(old) = old {
        remove_early_script(webview, &old);
    }
    let Some(script) = script else {
        early.finish();
        return Ok(());
    };
    let state = early.clone();
    let page = webview.clone();
    let done =
        AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |result, id| {
            let newest = state.latest.get() == number;
            match result {
                Ok(()) if newest => *state.id.borrow_mut() = Some(id),
                Ok(()) => remove_early_script(&page, &id),
                Err(e) => tracing::debug!(error = %e, "could not add a document script"),
            }
            if newest {
                state.finish();
            }
            Ok(())
        }));
    early.registering.set(true);
    // SAFETY: live interface used on its creating thread; the string outlives the call; the
    // handler is ref-counted by COM.
    let started = unsafe { webview.AddScriptToExecuteOnDocumentCreated(&hstring(&script), &done) };
    if started.is_err() {
        early.text.borrow_mut().take();
        early.finish();
    }
    started
}

/// The filtering of one registered page, as far as the page's commands need it.
#[derive(Clone)]
pub(super) struct Filtering {
    filter: Rc<dyn PageFilter>,
    early: Rc<EarlyScript>,
}

impl Filtering {
    /// Goes to `url` once the script that has to be there first is registered.
    pub(super) fn navigate(&self, webview: &ICoreWebView2, url: &str) -> windows::core::Result<()> {
        let script = self.filter.document_script(url);
        let (page, url) = (webview.clone(), url.to_owned());
        let go = Box::new(move || {
            // SAFETY: live interface used on its creating thread; the string outlives the call.
            if let Err(e) = unsafe { page.Navigate(&hstring(&url)) } {
                tracing::warn!(error = %e, "navigation failed");
            }
        });
        set_early_script(webview, &self.early, script, Some(go))
    }
}

/// Runs `script` in the page's document.
fn run_script(webview: &ICoreWebView2, script: &str) -> windows::core::Result<()> {
    let done = ExecuteScriptCompletedHandler::create(Box::new(|result, _| {
        if let Err(e) = result {
            tracing::debug!(error = %e, "could not hide page elements");
        }
        Ok(())
    }));
    // SAFETY: live interface used on its creating thread; the string outlives the call; the
    // handler is ref-counted by COM.
    unsafe { webview.ExecuteScript(&hstring(script), &done) }
}

impl Page {
    fn report(&self) {
        // The receiver is gone only while the window is shutting down.
        let _ = self.sender.unbounded_send(TabEvent {
            tab: self.tab,
            event: EngineEvent::BlockedCountChanged(self.blocked.get()),
        });
    }

    fn follow(&self, webview: &ICoreWebView2) -> windows::core::Result<()> {
        // SAFETY: `webview` is live for the calling callback.
        let url = read_string(|p| unsafe { webview.Source(p) })?;
        *self.url.borrow_mut() = url;
        Ok(())
    }
}

fn resource_kind(context: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> ResourceKind {
    match context {
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => ResourceKind::Subdocument,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => ResourceKind::Stylesheet,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => ResourceKind::Image,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => ResourceKind::Media,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => ResourceKind::Font,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => ResourceKind::Script,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST => ResourceKind::Xhr,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => ResourceKind::Fetch,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => ResourceKind::WebSocket,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => ResourceKind::Ping,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_CSP_VIOLATION_REPORT => ResourceKind::CspReport,
        _ => ResourceKind::Other,
    }
}

fn without_fragment(url: &str) -> &str {
    url.split('#').next().unwrap_or(url)
}

/// Asks the engine to report every request, from frames and workers too where the runtime can.
fn watch_all_requests(webview: &ICoreWebView2) -> windows::core::Result<()> {
    let all = hstring("*");
    // SAFETY: live interface used on its creating thread; `all` outlives the calls.
    unsafe {
        match webview.cast::<ICoreWebView2_22>() {
            Ok(webview22) => webview22.AddWebResourceRequestedFilterWithRequestSourceKinds(
                &all,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
            ),
            Err(_) => {
                webview.AddWebResourceRequestedFilter(&all, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)
            }
        }
    }
}

/// Registers the filtering of one page, recording tokens as they come.
pub(super) fn register(
    env: &ICoreWebView2Environment,
    webview: &ICoreWebView2,
    tab: TabId,
    sender: &UnboundedSender<TabEvent>,
    filter: Rc<dyn PageFilter>,
    tokens: &mut Tokens,
) -> windows::core::Result<Filtering> {
    let page = Rc::new(Page {
        tab,
        sender: sender.clone(),
        filter,
        url: RefCell::new(String::new()),
        blocked: Cell::new(0),
        early: Rc::default(),
    });

    // SAFETY (for the `add_*` calls below): handlers are ref-counted by COM; the interfaces are
    // live and used on their creating thread; tokens are removed in `Tokens::remove`.

    let state = page.clone();
    let handler = NavigationStartingEventHandler::create(Box::new(move |webview, args| {
        let (Some(webview), Some(args)) = (webview, args) else {
            return Ok(());
        };
        // SAFETY: `args` is live for this callback.
        let url = read_string(|p| unsafe { args.Uri(p) })?;
        // A request with a body is a form being sent: navigating again would lose it.
        // SAFETY: `args` is live; `has_body` outlives the call.
        let has_body = unsafe {
            args.RequestHeaders().is_ok_and(|headers| {
                let mut has = windows::core::BOOL(0);
                headers.Contains(&hstring("Content-Type"), &mut has).is_ok() && has.as_bool()
            })
        };
        if !has_body {
            if let Some(clean) = state.filter.rewrite_navigation(&url) {
                // SAFETY: both are live for this callback; the string outlives the call.
                unsafe {
                    args.SetCancel(true)?;
                    webview.Navigate(&hstring(&clean))?;
                }
                tracing::debug!(tab = ?state.tab, "tracking parameters removed");
                return Ok(());
            }
        }
        let script = state.filter.document_script(&url);
        set_early_script(&webview, &state.early, script, None)?;
        *state.url.borrow_mut() = url;
        state.blocked.set(0);
        state.report();
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { webview.add_NavigationStarting(&handler, &mut token)? };
    tokens.starting = Some(token);

    // Within a document the address changes without a navigation (history API).
    let state = page.clone();
    let handler = SourceChangedEventHandler::create(Box::new(move |webview, _| match webview {
        Some(webview) => state.follow(&webview),
        None => Ok(()),
    }));
    let mut token = 0i64;
    unsafe { webview.add_SourceChanged(&handler, &mut token)? };
    tokens.source = Some(token);

    // A navigation that came to nothing (a download, an error) leaves the old document in place.
    let state = page.clone();
    let handler = NavigationCompletedEventHandler::create(Box::new(move |webview, args| {
        let (Some(webview), Some(args)) = (webview, args) else {
            return Ok(());
        };
        // SAFETY: `args` is live for this callback.
        if !read_bool(|b| unsafe { args.IsSuccess(b) })? {
            state.follow(&webview)?;
        }
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { webview.add_NavigationCompleted(&handler, &mut token)? };
    tokens.completed = Some(token);

    let state = page.clone();
    let handler = ContentLoadingEventHandler::create(Box::new(move |webview, _| {
        let Some(webview) = webview else {
            return Ok(());
        };
        // SAFETY: `webview` is live for this callback.
        let url = read_string(|p| unsafe { webview.Source(p) })?;
        match state.filter.cosmetic_script(&url) {
            Some(script) => run_script(&webview, &script),
            None => Ok(()),
        }
    }));
    let mut token = 0i64;
    unsafe { webview.add_ContentLoading(&handler, &mut token)? };
    tokens.content = Some(token);

    // What the page's scripts report back (top-level document only; frames are not listened to).
    let state = page.clone();
    let handler = WebMessageReceivedEventHandler::create(Box::new(move |webview, args| {
        let (Some(webview), Some(args)) = (webview, args) else {
            return Ok(());
        };
        // SAFETY (both reads): `args` is live for this callback.
        let source = read_string(|p| unsafe { args.Source(p) })?;
        let message = read_string(|p| unsafe { args.WebMessageAsJson(p) })?;
        match state.filter.page_message(&source, &message) {
            Some(script) => run_script(&webview, &script),
            None => Ok(()),
        }
    }));
    let mut token = 0i64;
    unsafe { webview.add_WebMessageReceived(&handler, &mut token)? };
    tokens.message = Some(token);

    let state = page.clone();
    let env = env.clone();
    let handler = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else {
            return Ok(());
        };
        let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
        // SAFETY: `args` is live for this callback and `context` outlives the call.
        unsafe { args.ResourceContext(&mut context)? };
        // SAFETY: as above.
        let request = unsafe { args.Request()? };
        // SAFETY: `request` is live for this callback.
        let url = read_string(|p| unsafe { request.Uri(p) })?;
        let blocked = {
            let page_url = state.url.borrow();
            // The page's own document is the user's choice, never refused.
            let own_document = context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT
                && without_fragment(&url) == without_fragment(&page_url);
            !own_document
                && state
                    .filter
                    .should_block(&url, &page_url, resource_kind(context))
        };
        if !blocked {
            return Ok(());
        }
        // SAFETY: `env` is the live environment of this page; no content stream; the strings
        // outlive the call.
        unsafe {
            let response = env.CreateWebResourceResponse(
                None::<&windows::Win32::System::Com::IStream>,
                403,
                &hstring("Blocked"),
                &hstring(""),
            )?;
            args.SetResponse(&response)?;
        }
        state.blocked.set(state.blocked.get().saturating_add(1));
        state.report();
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { webview.add_WebResourceRequested(&handler, &mut token)? };
    tokens.requested = Some(token);

    watch_all_requests(webview)?;
    Ok(Filtering {
        filter: page.filter.clone(),
        early: page.early.clone(),
    })
}
