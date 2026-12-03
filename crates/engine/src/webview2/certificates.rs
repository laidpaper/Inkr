//! Certificate errors (ADR-011). WebView2's own warning never shows: the request is refused and,
//! when it was the page itself, reported so the app can draw its own. An origin the user chose to
//! go on to is allowed from then on, for this run only.

use std::{cell::RefCell, collections::HashSet, rc::Rc};

use futures::channel::mpsc::UnboundedSender;
use inkr_core::{origin_of, EngineEvent, TabEvent, TabId};
use webview2_com::{
    Microsoft::Web::WebView2::Win32::*, NavigationStartingEventHandler,
    ServerCertificateErrorDetectedEventHandler,
};
use windows::core::Interface;

use super::util::read_string;

thread_local! {
    static ALLOWED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// Lets requests to `origin` through although its certificate is not valid.
pub fn allow(origin: &str) {
    ALLOWED.with(|a| a.borrow_mut().insert(origin.to_owned()));
}

/// Whether the user chose to go on to `origin` despite its certificate.
pub fn is_allowed(origin: &str) -> bool {
    ALLOWED.with(|a| a.borrow().contains(origin))
}

pub(super) struct Tokens {
    starting: i64,
    error: i64,
}

fn reason(status: COREWEBVIEW2_WEB_ERROR_STATUS) -> &'static str {
    match status {
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT => {
            "The certificate is for a different address."
        }
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED => {
            "The certificate has expired, or is not valid yet."
        }
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED => "The certificate has been revoked.",
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID => {
            "The certificate is not signed by anyone this computer trusts."
        }
        _ => "The certificate cannot be verified.",
    }
}

fn without_fragment(url: &str) -> &str {
    url.split('#').next().unwrap_or(url)
}

/// Watches a page for certificate errors. Needs `ICoreWebView2_14`.
pub(super) fn register(
    webview: &ICoreWebView2,
    tab: TabId,
    sender: &UnboundedSender<TabEvent>,
) -> windows::core::Result<Tokens> {
    let webview14 = webview.cast::<ICoreWebView2_14>()?;
    // Where the page is going: only an error of the page itself is told to the user.
    let going = Rc::new(RefCell::new(String::new()));

    let to = going.clone();
    let starting = NavigationStartingEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args {
            // SAFETY: `args` is live for this callback.
            *to.borrow_mut() = read_string(|p| unsafe { args.Uri(p) })?;
        }
        Ok(())
    }));

    let sender = sender.clone();
    let error = ServerCertificateErrorDetectedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else {
            return Ok(());
        };
        // SAFETY: `args` is live for this callback.
        let url = read_string(|p| unsafe { args.RequestUri(p) })?;
        let allowed = origin_of(&url).is_some_and(|o| is_allowed(&o));
        let action = if allowed {
            COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_ALWAYS_ALLOW
        } else {
            COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL
        };
        // SAFETY: as above.
        unsafe { args.SetAction(action)? };
        if allowed || without_fragment(&url) != without_fragment(&going.borrow()) {
            return Ok(());
        }
        let mut status = COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN;
        // SAFETY: as above; `status` outlives the call.
        unsafe { args.ErrorStatus(&mut status)? };
        tracing::info!(?tab, %url, status = status.0, "certificate error");
        let _ = sender.unbounded_send(TabEvent {
            tab,
            event: EngineEvent::CertificateError {
                url,
                reason: reason(status).to_owned(),
            },
        });
        Ok(())
    }));

    let mut tokens = Tokens {
        starting: 0,
        error: 0,
    };
    // SAFETY: live interfaces on their creating thread; handlers are ref-counted by COM and
    // removed in `unregister`.
    unsafe {
        webview.add_NavigationStarting(&starting, &mut tokens.starting)?;
        if let Err(e) = webview14.add_ServerCertificateErrorDetected(&error, &mut tokens.error) {
            let _ = webview.remove_NavigationStarting(tokens.starting);
            return Err(e);
        }
    }
    Ok(tokens)
}

pub(super) fn unregister(webview: &ICoreWebView2, tokens: &Tokens) {
    // SAFETY: live interfaces on their creating thread; the tokens came from `register`.
    unsafe {
        let _ = webview.remove_NavigationStarting(tokens.starting);
        if let Ok(webview14) = webview.cast::<ICoreWebView2_14>() {
            let _ = webview14.remove_ServerCertificateErrorDetected(tokens.error);
        }
    }
}
