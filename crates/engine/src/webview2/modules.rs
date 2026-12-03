//! Running a folder of JavaScript modules the browser downloaded (ADR-009): the folder is served as
//! a web origin of its own to one page, which posts back what it found.

use std::{cell::Cell, path::Path};

use futures::channel::mpsc::UnboundedSender;
use inkr_core::{EngineEvent, TabEvent, TabId};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, WebMessageReceivedEventHandler};
use windows::core::Interface;

use super::util::{hstring, read_string};

/// A name that can never be a real site's.
const HOST: &str = "inkr-modules.invalid";

/// Loads `page` out of `folder`. Ends with one [`EngineEvent::ModulesRead`], unless the page never
/// answers (the caller gives up after a while). The handler goes away with the page.
pub(super) fn read(
    webview: &ICoreWebView2,
    folder: &Path,
    page: &str,
    tab: TabId,
    sender: &UnboundedSender<TabEvent>,
) {
    let report = {
        let sender = sender.clone();
        move |result: Result<String, String>| {
            // The receiver is gone only while the window is shutting down.
            let _ = sender.unbounded_send(TabEvent {
                tab,
                event: EngineEvent::ModulesRead(result),
            });
        }
    };
    let answer = report.clone();
    let answered = Cell::new(false);
    let handler = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else {
            return Ok(());
        };
        // SAFETY (both reads): `args` is live for this callback.
        let source = read_string(|p| unsafe { args.Source(p) })?;
        if source.starts_with(&format!("https://{HOST}/")) && !answered.replace(true) {
            answer(read_string(|p| unsafe { args.WebMessageAsJson(p) }).map_err(|e| e.to_string()));
        }
        Ok(())
    }));
    let start = || -> windows::core::Result<()> {
        let webview3 = webview.cast::<ICoreWebView2_3>()?;
        let host = hstring(HOST);
        let mut token = 0i64;
        // SAFETY: live interfaces used on their creating thread; strings and `token` outlive the
        // calls; the handler is ref-counted by COM and released when the page is closed.
        unsafe {
            webview3.SetVirtualHostNameToFolderMapping(
                &host,
                &hstring(&folder.to_string_lossy()),
                COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY_CORS,
            )?;
            webview.add_WebMessageReceived(&handler, &mut token)?;
            webview.Navigate(&hstring(&format!("https://{HOST}/{page}")))
        }
    };
    if let Err(e) = start() {
        report(Err(e.to_string()));
    }
}
