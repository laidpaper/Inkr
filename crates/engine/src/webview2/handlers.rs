//! WebView2 event handlers for one page. Every closure only sends a `TabEvent` into the channel
//! (never touches GPUI) and captures just the tab id and a sender clone, so there is no reference
//! cycle with the page that owns the registration tokens.

use std::sync::Arc;

use futures::channel::mpsc::UnboundedSender;
use vbrowser_core::{EngineEvent, TabEvent, TabId};
use webview2_com::{
    ContainsFullScreenElementChangedEventHandler, DocumentTitleChangedEventHandler,
    FaviconChangedEventHandler, FocusChangedEventHandler, GetFaviconCompletedHandler,
    HistoryChangedEventHandler, Microsoft::Web::WebView2::Win32::*,
    NavigationCompletedEventHandler, NavigationStartingEventHandler,
    NewWindowRequestedEventHandler, ProcessFailedEventHandler, SourceChangedEventHandler,
    WindowCloseRequestedEventHandler,
};
use windows::core::Interface;

use super::util::{read_bool, read_stream, read_string};

type Tx = UnboundedSender<TabEvent>;

fn send(tx: &Tx, tab: TabId, event: EngineEvent) {
    // The receiver is gone only while the window is shutting down; nothing to do then.
    let _ = tx.unbounded_send(TabEvent { tab, event });
}

/// Which `ICoreWebView2` event a registration token belongs to.
#[derive(Clone, Copy)]
enum Kind {
    Title,
    Source,
    History,
    NavigationStarting,
    NavigationCompleted,
    NewWindow,
    WindowClose,
    ProcessFailed,
    Fullscreen,
}

/// Registration tokens for one page, so every handler can be removed again.
#[derive(Default)]
pub(super) struct Tokens {
    webview: Vec<(Kind, i64)>,
    got_focus: Option<i64>,
    favicon: Option<i64>,
}

impl Tokens {
    /// Removes every registered handler. Failures only mean the page is already gone.
    pub(super) fn remove(&self, controller: &ICoreWebView2Controller, webview: &ICoreWebView2) {
        // SAFETY: both interfaces are live (the caller holds them) and used on their creating
        // thread; tokens were returned by the matching `add_*` calls.
        unsafe {
            for (kind, token) in &self.webview {
                let token = *token;
                let _ = match kind {
                    Kind::Title => webview.remove_DocumentTitleChanged(token),
                    Kind::Source => webview.remove_SourceChanged(token),
                    Kind::History => webview.remove_HistoryChanged(token),
                    Kind::NavigationStarting => webview.remove_NavigationStarting(token),
                    Kind::NavigationCompleted => webview.remove_NavigationCompleted(token),
                    Kind::NewWindow => webview.remove_NewWindowRequested(token),
                    Kind::WindowClose => webview.remove_WindowCloseRequested(token),
                    Kind::ProcessFailed => webview.remove_ProcessFailed(token),
                    Kind::Fullscreen => webview.remove_ContainsFullScreenElementChanged(token),
                };
            }
            if let Some(token) = self.favicon {
                if let Ok(webview15) = webview.cast::<ICoreWebView2_15>() {
                    let _ = webview15.remove_FaviconChanged(token);
                }
            }
            if let Some(token) = self.got_focus {
                let _ = controller.remove_GotFocus(token);
            }
        }
    }
}

/// Registers all handlers, recording each token in `tokens` as soon as it exists so that a failure
/// part-way still leaves everything registered so far removable.
pub(super) fn register(
    controller: &ICoreWebView2Controller,
    webview: &ICoreWebView2,
    tab: TabId,
    tx: &Tx,
    tokens: &mut Tokens,
) -> windows::core::Result<()> {
    // SAFETY (for every `unsafe` block below): handlers are ref-counted by COM; the interfaces
    // are live and used on their creating thread; tokens are removed in `Tokens::remove`.

    let tx2 = tx.clone();
    let handler = DocumentTitleChangedEventHandler::create(Box::new(move |webview, _| {
        let Some(webview) = webview else {
            return Ok(());
        };
        // SAFETY: `webview` is live for this callback.
        let title = read_string(|p| unsafe { webview.DocumentTitle(p) })?;
        send(&tx2, tab, EngineEvent::TitleChanged(title));
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { webview.add_DocumentTitleChanged(&handler, &mut token)? };
    tokens.webview.push((Kind::Title, token));

    let tx2 = tx.clone();
    let handler = SourceChangedEventHandler::create(Box::new(move |webview, _| {
        let Some(webview) = webview else {
            return Ok(());
        };
        // SAFETY: as above.
        let url = read_string(|p| unsafe { webview.Source(p) })?;
        send(&tx2, tab, EngineEvent::UrlChanged(url));
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { webview.add_SourceChanged(&handler, &mut token)? };
    tokens.webview.push((Kind::Source, token));

    let tx2 = tx.clone();
    let handler = HistoryChangedEventHandler::create(Box::new(move |webview, _| {
        let Some(webview) = webview else {
            return Ok(());
        };
        // SAFETY: as above.
        let can_go_back = read_bool(|b| unsafe { webview.CanGoBack(b) })?;
        let can_go_forward = read_bool(|b| unsafe { webview.CanGoForward(b) })?;
        send(
            &tx2,
            tab,
            EngineEvent::HistoryChanged {
                can_go_back,
                can_go_forward,
            },
        );
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { webview.add_HistoryChanged(&handler, &mut token)? };
    tokens.webview.push((Kind::History, token));

    let tx2 = tx.clone();
    let handler = NavigationStartingEventHandler::create(Box::new(move |_, _| {
        send(
            &tx2,
            tab,
            EngineEvent::LoadingChanged {
                loading: true,
                success: None,
                http_status: None,
            },
        );
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { webview.add_NavigationStarting(&handler, &mut token)? };
    tokens.webview.push((Kind::NavigationStarting, token));

    let tx2 = tx.clone();
    let handler = NavigationCompletedEventHandler::create(Box::new(move |_, args| {
        let (mut success, mut http_status) = (None, None);
        if let Some(args) = args {
            // SAFETY: `args` is live for this callback.
            success = Some(read_bool(|b| unsafe { args.IsSuccess(b) })?);
            // `HttpStatusCode` lives on a newer interface; older runtimes simply don't report it.
            if let Ok(args2) = args.cast::<ICoreWebView2NavigationCompletedEventArgs2>() {
                let mut code = 0i32;
                // SAFETY: `code` outlives the call.
                if unsafe { args2.HttpStatusCode(&mut code) }.is_ok() && code != 0 {
                    http_status = Some(code);
                }
            }
        }
        send(
            &tx2,
            tab,
            EngineEvent::LoadingChanged {
                loading: false,
                success,
                http_status,
            },
        );
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { webview.add_NavigationCompleted(&handler, &mut token)? };
    tokens.webview.push((Kind::NavigationCompleted, token));

    // `target=_blank` / `window.open`: cancel the popup window and let the app open a tab. This
    // simple approach does not keep `window.opener` (see the architecture doc).
    let tx2 = tx.clone();
    let handler = NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else {
            return Ok(());
        };
        // SAFETY: `args` is live for this callback.
        unsafe { args.SetHandled(true)? };
        let url = read_string(|p| unsafe { args.Uri(p) })?;
        // SAFETY: `args` is live for this callback.
        let user_initiated = read_bool(|b| unsafe { args.IsUserInitiated(b) }).unwrap_or(false);
        send(
            &tx2,
            tab,
            EngineEvent::NewWindowRequested {
                url,
                user_initiated,
            },
        );
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { webview.add_NewWindowRequested(&handler, &mut token)? };
    tokens.webview.push((Kind::NewWindow, token));

    let tx2 = tx.clone();
    let handler = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
        send(&tx2, tab, EngineEvent::CloseRequested);
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { webview.add_WindowCloseRequested(&handler, &mut token)? };
    tokens.webview.push((Kind::WindowClose, token));

    let tx2 = tx.clone();
    let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else {
            return Ok(());
        };
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND(-1);
        // SAFETY: `kind` outlives the call.
        unsafe { args.ProcessFailedKind(&mut kind)? };
        // Only deaths that leave this page unusable. (An unresponsive renderer or a dead GPU /
        // utility process recovers by itself.)
        let name = match kind {
            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => "BrowserProcessExited",
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => "RenderProcessExited",
            other => {
                tracing::debug!(kind = other.0, "ignoring non-fatal process failure");
                return Ok(());
            }
        };
        tracing::warn!(?tab, kind = name, "page process failed");
        send(
            &tx2,
            tab,
            EngineEvent::ProcessFailed {
                kind: name.to_owned(),
            },
        );
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { webview.add_ProcessFailed(&handler, &mut token)? };
    tokens.webview.push((Kind::ProcessFailed, token));

    let tx2 = tx.clone();
    let handler =
        ContainsFullScreenElementChangedEventHandler::create(Box::new(move |webview, _| {
            let Some(webview) = webview else {
                return Ok(());
            };
            // SAFETY: as above.
            let on = read_bool(|b| unsafe { webview.ContainsFullScreenElement(b) })?;
            send(&tx2, tab, EngineEvent::FullscreenChanged(on));
            Ok(())
        }));
    let mut token = 0i64;
    unsafe { webview.add_ContainsFullScreenElementChanged(&handler, &mut token)? };
    tokens.webview.push((Kind::Fullscreen, token));

    // Favicons need `ICoreWebView2_15`; on an older runtime tabs just keep their placeholder icon.
    match webview.cast::<ICoreWebView2_15>() {
        Ok(webview15) => {
            let tx2 = tx.clone();
            let handler = FaviconChangedEventHandler::create(Box::new(move |webview, _| {
                let Some(webview) = webview else {
                    return Ok(());
                };
                let Ok(webview15) = webview.cast::<ICoreWebView2_15>() else {
                    return Ok(());
                };
                let tx3 = tx2.clone();
                let done = GetFaviconCompletedHandler::create(Box::new(move |hr, stream| {
                    // No favicon (or a failed fetch) is reported as empty bytes: "clear it".
                    let png = match (hr, stream) {
                        (Ok(()), Some(stream)) => read_stream(&stream),
                        _ => Vec::new(),
                    };
                    send(&tx3, tab, EngineEvent::FaviconChanged(Arc::from(png)));
                    Ok(())
                }));
                // SAFETY: `webview15` is live; the handler is ref-counted by COM.
                if let Err(e) =
                    unsafe { webview15.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &done) }
                {
                    tracing::debug!(error = %e, "GetFavicon failed");
                }
                Ok(())
            }));
            let mut token = 0i64;
            unsafe { webview15.add_FaviconChanged(&handler, &mut token)? };
            tokens.favicon = Some(token);
        }
        Err(_) => tracing::info!("WebView2 runtime too old for favicons (ICoreWebView2_15)"),
    }

    let tx2 = tx.clone();
    let handler = FocusChangedEventHandler::create(Box::new(move |_, _| {
        send(&tx2, tab, EngineEvent::PageFocused);
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { controller.add_GotFocus(&handler, &mut token)? };
    tokens.got_focus = Some(token);

    Ok(())
}
