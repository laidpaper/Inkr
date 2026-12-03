//! Forgetting what one site stored: its cookies, and through the DevTools protocol its storage,
//! caches and service workers. The page is reloaded afterwards.

use webview2_com::{
    CallDevToolsProtocolMethodCompletedHandler, GetCookiesCompletedHandler,
    Microsoft::Web::WebView2::Win32::*,
};
use windows::core::Interface;

use super::util::hstring;

/// A JSON string literal; origins hold nothing else that needs escaping.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

pub(super) fn clear(webview: &ICoreWebView2, origin: &str) -> windows::core::Result<()> {
    let manager = webview.cast::<ICoreWebView2_2>()?;
    // SAFETY: live interface on its creating thread.
    let manager = unsafe { manager.CookieManager()? };
    let (cookies, view, origin) = (manager.clone(), webview.clone(), origin.to_owned());
    let url = origin.clone();
    let found = GetCookiesCompletedHandler::create(Box::new(move |result, list| {
        result?;
        let mut count = 0u32;
        if let Some(list) = list {
            // SAFETY: `list` is live for this callback and `count` outlives the call.
            unsafe { list.Count(&mut count)? };
            for index in 0..count {
                // SAFETY: as above; the manager is held by this closure.
                unsafe { cookies.DeleteCookie(&list.GetValueAtIndex(index)?)? };
            }
        }
        tracing::info!(cookies = count, "site cookies deleted");
        clear_storage(&view, &origin)
    }));
    // SAFETY: `manager` is live; the address temporary outlives the call.
    unsafe { manager.GetCookies(&hstring(&url), &found) }
}

fn clear_storage(webview: &ICoreWebView2, origin: &str) -> windows::core::Result<()> {
    let view = webview.clone();
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, _| {
        match result {
            Ok(()) => tracing::info!("site data cleared"),
            Err(e) => tracing::warn!(error = %e, "could not clear the site's storage"),
        }
        // SAFETY: `view` is held by this closure and used on its creating thread.
        unsafe { view.Reload() }
    }));
    let parameters = format!("{{\"origin\":{},\"storageTypes\":\"all\"}}", quoted(origin));
    // SAFETY: live interface on its creating thread; the temporaries outlive the call.
    unsafe {
        webview.CallDevToolsProtocolMethod(
            &hstring("Storage.clearDataForOrigin"),
            &hstring(&parameters),
            &done,
        )
    }
}
