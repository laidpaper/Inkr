//! HTTP authentication (ADR-011). WebView2's own dialog never shows: the request waits (a
//! deferral) until the app passes on what the user typed, or cancels. Nothing is kept or logged.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
};

use futures::channel::mpsc::UnboundedSender;
use inkr_core::{EngineEvent, RequestId, TabEvent, TabId};
use webview2_com::{BasicAuthenticationRequestedEventHandler, Microsoft::Web::WebView2::Win32::*};
use windows::core::Interface;

use super::util::{hstring, read_string};

type Waiting = (
    ICoreWebView2BasicAuthenticationRequestedEventArgs,
    ICoreWebView2Deferral,
);

thread_local! {
    static WAITING: RefCell<HashMap<u64, Waiting>> = RefCell::new(HashMap::new());
    static NEXT: Cell<u64> = const { Cell::new(1) };
}

/// Takes over the sign-in prompts of a page. Needs `ICoreWebView2_10`.
pub(super) fn register(
    webview: &ICoreWebView2,
    tab: TabId,
    sender: &UnboundedSender<TabEvent>,
) -> windows::core::Result<i64> {
    let webview10 = webview.cast::<ICoreWebView2_10>()?;
    let sender = sender.clone();
    let handler = BasicAuthenticationRequestedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else {
            return Ok(());
        };
        if let Err(e) = requested(&args, tab, &sender) {
            tracing::warn!(error = %e, "could not take over a sign-in prompt");
        }
        Ok(())
    }));
    let mut token = 0i64;
    // SAFETY: live interface on its creating thread; the handler is ref-counted by COM.
    unsafe { webview10.add_BasicAuthenticationRequested(&handler, &mut token)? };
    Ok(token)
}

pub(super) fn unregister(webview: &ICoreWebView2, token: i64) {
    if let Ok(webview10) = webview.cast::<ICoreWebView2_10>() {
        // SAFETY: live interface on its creating thread; the token came from `register`.
        let _ = unsafe { webview10.remove_BasicAuthenticationRequested(token) };
    }
}

fn requested(
    args: &ICoreWebView2BasicAuthenticationRequestedEventArgs,
    tab: TabId,
    sender: &UnboundedSender<TabEvent>,
) -> windows::core::Result<()> {
    // SAFETY (all three): `args` is live for this callback.
    let url = read_string(|p| unsafe { args.Uri(p) })?;
    let challenge = read_string(|p| unsafe { args.Challenge(p) })?;
    let deferral = unsafe { args.GetDeferral()? };
    let id = NEXT.with(|n| n.replace(n.get() + 1));
    WAITING.with(|w| w.borrow_mut().insert(id, (args.clone(), deferral)));
    let _ = sender.unbounded_send(TabEvent {
        tab,
        event: EngineEvent::AuthRequested {
            request: RequestId(id),
            url,
            challenge,
        },
    });
    Ok(())
}

/// Answers a prompt with a user name and password, or (`None`) gives up. Unknown (already
/// answered) ones are ignored.
pub fn answer(request: RequestId, credentials: Option<(&str, &str)>) {
    let Some((args, deferral)) = WAITING.with(|w| w.borrow_mut().remove(&request.0)) else {
        return;
    };
    let respond = || -> windows::core::Result<()> {
        // SAFETY: `args` and `deferral` are held since the event, on their creating thread; the
        // temporaries outlive their calls.
        unsafe {
            match credentials {
                Some((user, password)) => {
                    let response = args.Response()?;
                    response.SetUserName(&hstring(user))?;
                    response.SetPassword(&hstring(password))?;
                }
                None => args.SetCancel(true)?,
            }
            deferral.Complete()
        }
    };
    if let Err(e) = respond() {
        // The page that asked may be gone.
        tracing::debug!(error = %e, "could not answer a sign-in prompt");
    }
}
