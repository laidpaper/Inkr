//! Clearing the profile's data (`ICoreWebView2Profile2`).

use futures::channel::mpsc::UnboundedSender;
use inkr_core::{ClearKinds, ClearRequest, EngineEvent, TabEvent, TabId};
use webview2_com::{ClearBrowsingDataCompletedHandler, Microsoft::Web::WebView2::Win32::*};
use windows::core::Interface;

fn data_kinds(kinds: ClearKinds) -> COREWEBVIEW2_BROWSING_DATA_KINDS {
    let chosen = [
        (
            kinds.history,
            &[COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY][..],
        ),
        (
            kinds.cookies,
            &[
                COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES,
                COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_DOM_STORAGE,
            ][..],
        ),
        (
            kinds.cache,
            &[
                COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE,
                COREWEBVIEW2_BROWSING_DATA_KINDS_CACHE_STORAGE,
            ][..],
        ),
        (
            kinds.downloads,
            &[COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY][..],
        ),
    ];
    let bits = chosen
        .iter()
        .filter(|(wanted, _)| *wanted)
        .flat_map(|(_, kinds)| kinds.iter())
        .fold(0, |bits, kind| bits | kind.0);
    COREWEBVIEW2_BROWSING_DATA_KINDS(bits)
}

/// Starts clearing; the outcome arrives as one [`EngineEvent::BrowsingDataCleared`].
pub(super) fn clear(
    webview: &ICoreWebView2,
    request: ClearRequest,
    tab: TabId,
    sender: &UnboundedSender<TabEvent>,
) {
    let report = {
        let sender = sender.clone();
        move |error: Option<String>| {
            // The receiver is gone only while the window is shutting down.
            let _ = sender.unbounded_send(TabEvent {
                tab,
                event: EngineEvent::BrowsingDataCleared { error },
            });
        }
    };
    if !request.kinds.any() {
        report(None);
        return;
    }
    let done = report.clone();
    let handler = ClearBrowsingDataCompletedHandler::create(Box::new(move |result| {
        done(result.err().map(|e| e.to_string()));
        Ok(())
    }));
    let start = || -> windows::core::Result<()> {
        let webview13 = webview.cast::<ICoreWebView2_13>()?;
        // SAFETY: live interface used on its creating thread.
        let profile = unsafe { webview13.Profile()? }.cast::<ICoreWebView2Profile2>()?;
        let kinds = data_kinds(request.kinds);
        // SAFETY: as above; the handler is ref-counted by COM. Times are seconds since 1970.
        unsafe {
            match request.from_ms {
                Some(from) => profile.ClearBrowsingDataInTimeRange(
                    kinds,
                    from as f64 / 1000.0,
                    // Past the present, so that what was stored this instant goes too.
                    (request.to_ms as f64 / 1000.0) + 60.0,
                    &handler,
                ),
                None => profile.ClearBrowsingData(kinds, &handler),
            }
        }
    };
    if let Err(e) = start() {
        report(Some(e.to_string()));
    }
}
