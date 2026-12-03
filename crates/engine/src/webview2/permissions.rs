//! Permission requests (ADR-011). WebView2's own prompt never shows: each request waits (a
//! deferral) for the app's answer. Our database is the only memory of answers, so the engine is
//! told not to keep them in its profile.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
};

use futures::channel::mpsc::UnboundedSender;
use inkr_core::{EngineEvent, PermissionKind, RequestId, TabEvent, TabId};
use webview2_com::{
    Microsoft::Web::WebView2::Win32::*, NotificationReceivedEventHandler,
    PermissionRequestedEventHandler,
};
use windows::core::Interface;

use super::util::{driven_by_a_script, read_string};

type Waiting = (
    ICoreWebView2PermissionRequestedEventArgs,
    ICoreWebView2Deferral,
);

thread_local! {
    static WAITING: RefCell<HashMap<u64, Waiting>> = RefCell::new(HashMap::new());
    static NEXT: Cell<u64> = const { Cell::new(1) };
}

/// The kinds the app asks about; anything else stays as WebView2 has it.
fn kind_of(kind: COREWEBVIEW2_PERMISSION_KIND) -> Option<PermissionKind> {
    use PermissionKind as K;
    Some(match kind {
        COREWEBVIEW2_PERMISSION_KIND_CAMERA => K::Camera,
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => K::Microphone,
        COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => K::Location,
        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => K::Notifications,
        COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => K::ClipboardRead,
        COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS => K::MultipleDownloads,
        COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS => K::Sensors,
        COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE => K::FileEditing,
        COREWEBVIEW2_PERMISSION_KIND_LOCAL_FONTS => K::LocalFonts,
        COREWEBVIEW2_PERMISSION_KIND_MIDI_SYSTEM_EXCLUSIVE_MESSAGES => K::Midi,
        COREWEBVIEW2_PERMISSION_KIND_WINDOW_MANAGEMENT => K::WindowPlacement,
        _ => return None,
    })
}

/// Takes over the permission requests of a page. The returned token is for
/// `remove_PermissionRequested`.
pub(super) fn register(
    webview: &ICoreWebView2,
    tab: TabId,
    sender: &UnboundedSender<TabEvent>,
) -> windows::core::Result<i64> {
    let sender = sender.clone();
    let handler = PermissionRequestedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else {
            return Ok(());
        };
        if let Err(e) = requested(&args, tab, &sender) {
            tracing::warn!(error = %e, "could not take over a permission request");
        }
        Ok(())
    }));
    let mut token = 0i64;
    // SAFETY: live interface on its creating thread; the handler is ref-counted by COM.
    unsafe { webview.add_PermissionRequested(&handler, &mut token)? };
    if driven_by_a_script() {
        if let Err(e) = catch_notifications(webview) {
            tracing::info!(error = %e, "notifications are not caught");
        }
    }
    Ok(token)
}

/// Web notifications are WebView2's own (Windows toasts). A scripted run only notes that one
/// arrived, so nothing appears on the user's screen. The handler lasts as long as the page.
fn catch_notifications(webview: &ICoreWebView2) -> windows::core::Result<()> {
    let webview24 = webview.cast::<ICoreWebView2_24>()?;
    let handler = NotificationReceivedEventHandler::create(Box::new(|_, args| {
        let Some(args) = args else {
            return Ok(());
        };
        // SAFETY (all): `args` and the notification are live for this callback.
        let notification = unsafe { args.Notification()? };
        let title = read_string(|p| unsafe { notification.Title(p) })?;
        tracing::info!(%title, "notification received");
        unsafe {
            args.SetHandled(true)?;
            notification.ReportShown()
        }
    }));
    let mut token = 0i64;
    // SAFETY: live interface on its creating thread; the handler is ref-counted by COM.
    unsafe { webview24.add_NotificationReceived(&handler, &mut token) }
}

fn requested(
    args: &ICoreWebView2PermissionRequestedEventArgs,
    tab: TabId,
    sender: &UnboundedSender<TabEvent>,
) -> windows::core::Result<()> {
    let mut raw = COREWEBVIEW2_PERMISSION_KIND_UNKNOWN_PERMISSION;
    // SAFETY: `args` is live for this callback; `raw` outlives the call.
    unsafe { args.PermissionKind(&mut raw)? };
    let Some(kind) = kind_of(raw) else {
        return Ok(());
    };
    // SAFETY: as above.
    let url = read_string(|p| unsafe { args.Uri(p) })?;
    // SAFETY: as above. On a runtime without `args3` the profile remembers answers too.
    let deferral = unsafe {
        if let Ok(args3) = args.cast::<ICoreWebView2PermissionRequestedEventArgs3>() {
            args3.SetSavesInProfile(false)?;
        }
        args.GetDeferral()?
    };
    let id = NEXT.with(|n| n.replace(n.get() + 1));
    WAITING.with(|w| w.borrow_mut().insert(id, (args.clone(), deferral)));
    let _ = sender.unbounded_send(TabEvent {
        tab,
        event: EngineEvent::PermissionRequested {
            request: RequestId(id),
            url,
            kind,
        },
    });
    Ok(())
}

/// Answers a request. Unknown (already answered) ones are ignored.
pub fn answer(request: RequestId, allow: bool) {
    let Some((args, deferral)) = WAITING.with(|w| w.borrow_mut().remove(&request.0)) else {
        return;
    };
    let state = if allow {
        COREWEBVIEW2_PERMISSION_STATE_ALLOW
    } else {
        COREWEBVIEW2_PERMISSION_STATE_DENY
    };
    // SAFETY: held since the event, used on their creating thread.
    let result = unsafe { args.SetState(state).and_then(|()| deferral.Complete()) };
    if let Err(e) = result {
        // The page that asked may be gone.
        tracing::debug!(error = %e, "could not answer a permission request");
    }
}
