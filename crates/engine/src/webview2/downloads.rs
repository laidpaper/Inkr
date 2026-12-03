//! Downloads (ADR-011). The default flyout is never shown: each download waits (a deferral) until
//! the app says where it goes, and is then reported as it runs. The operations of every window are
//! kept here, on the main thread, under numbers of our own, so any window can pause or cancel one.

use std::{
    any::Any,
    cell::{Cell, RefCell},
    collections::HashMap,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use futures::channel::mpsc::UnboundedSender;
use inkr_core::{
    utc_seconds, DownloadControl, DownloadEvent, DownloadId, DownloadState, EngineEvent, TabEvent,
    TabId,
};
use webview2_com::{
    BytesReceivedChangedEventHandler, DownloadStartingEventHandler,
    EstimatedEndTimeChangedEventHandler, Microsoft::Web::WebView2::Win32::*,
    StateChangedEventHandler,
};
use windows::core::Interface;

use super::util::{hstring, read_bool, read_string};

/// Progress is passed on at most this often.
const REPORT_EVERY: Duration = Duration::from_millis(200);

#[derive(Clone)]
struct Entry {
    /// Which page it started in (see `page_key`).
    page: usize,
    tab: TabId,
    sender: UnboundedSender<TabEvent>,
    operation: ICoreWebView2DownloadOperation,
    /// Held until the app has said where the file goes.
    pending: Option<(
        ICoreWebView2DownloadStartingEventArgs,
        ICoreWebView2Deferral,
    )>,
    /// Bytes, state and end-time registrations.
    tokens: [i64; 3],
    reported: Option<Instant>,
    paused: bool,
}

thread_local! {
    static TABLE: RefCell<HashMap<u64, Entry>> = RefCell::new(HashMap::new());
    static NEXT: Cell<u64> = const { Cell::new(1) };
    /// Pages that were closed while something of theirs was still downloading, kept alive until it
    /// is over: a closed page no longer reports its downloads.
    static PARKED: RefCell<HashMap<usize, Box<dyn Any>>> = RefCell::new(HashMap::new());
}

/// Names a live page.
pub(super) fn page_key(webview: &ICoreWebView2) -> usize {
    webview.as_raw() as usize
}

/// Whether the page has a download that is not over.
pub(super) fn is_busy(page: usize) -> bool {
    TABLE.with(|t| t.borrow().values().any(|e| e.page == page))
}

/// Keeps `page` alive until its downloads are over.
pub(super) fn park(key: usize, page: Box<dyn Any>) {
    PARKED.with(|p| p.borrow_mut().insert(key, page));
}

/// A copy of the entry, so that no borrow is held across a COM call (which may call back).
fn entry(id: u64) -> Option<Entry> {
    TABLE.with(|t| t.borrow().get(&id).cloned())
}

fn send(entry: &Entry, id: u64, event: DownloadEvent) {
    // The receiver is gone only while that window is shutting down.
    let _ = entry.sender.unbounded_send(TabEvent {
        tab: entry.tab,
        event: EngineEvent::Download {
            id: DownloadId(id),
            event,
        },
    });
}

/// Takes over the downloads of a page. The returned token is for `remove_DownloadStarting`.
pub(super) fn register(
    webview: &ICoreWebView2,
    tab: TabId,
    sender: &UnboundedSender<TabEvent>,
) -> windows::core::Result<i64> {
    let webview4 = webview.cast::<ICoreWebView2_4>()?;
    let sender = sender.clone();
    let page = page_key(webview);
    let handler = DownloadStartingEventHandler::create(Box::new(move |webview, args| {
        let Some(args) = args else {
            return Ok(());
        };
        if let Some(webview) = webview {
            stay_on_page(&webview, tab, &sender);
        }
        if let Err(e) = starting(&args, page, tab, &sender) {
            // Left unhandled, WebView2 downloads it in its own way.
            tracing::warn!(error = %e, "could not take over a download");
        }
        Ok(())
    }));
    let mut token = 0i64;
    // SAFETY: live interface on its creating thread; the handler is ref-counted by COM.
    unsafe { webview4.add_DownloadStarting(&handler, &mut token)? };
    Ok(token)
}

pub(super) fn unregister(webview: &ICoreWebView2, token: i64) {
    if let Ok(webview4) = webview.cast::<ICoreWebView2_4>() {
        // SAFETY: live interface on its creating thread; the token came from `register`.
        let _ = unsafe { webview4.remove_DownloadStarting(token) };
    }
}

/// Says again what the page is. Used when the app shows the address of a navigation that left the
/// page where it was (it turned into a download, or was refused).
pub(super) fn stay_on_page(
    webview: &ICoreWebView2,
    tab: TabId,
    sender: &UnboundedSender<TabEvent>,
) {
    let send = |event| {
        let _ = sender.unbounded_send(TabEvent { tab, event });
    };
    // SAFETY (all three): `webview` is live for the callback that gave it.
    if let Ok(url) = read_string(|p| unsafe { webview.Source(p) }) {
        send(EngineEvent::UrlChanged(url));
    }
    if let Ok(title) = read_string(|p| unsafe { webview.DocumentTitle(p) }) {
        send(EngineEvent::TitleChanged(title));
    }
    let back = read_bool(|b| unsafe { webview.CanGoBack(b) });
    let forward = read_bool(|b| unsafe { webview.CanGoForward(b) });
    if let (Ok(can_go_back), Ok(can_go_forward)) = (back, forward) {
        send(EngineEvent::HistoryChanged {
            can_go_back,
            can_go_forward,
        });
    }
}

fn starting(
    args: &ICoreWebView2DownloadStartingEventArgs,
    page: usize,
    tab: TabId,
    sender: &UnboundedSender<TabEvent>,
) -> windows::core::Result<()> {
    // SAFETY: `args` is live for this callback; the operation it gives is ref-counted.
    let operation = unsafe { args.DownloadOperation()? };
    // SAFETY: as above.
    let url = read_string(|p| unsafe { operation.Uri(p) })?;
    // SAFETY: as above.
    let suggested = read_string(|p| unsafe { args.ResultFilePath(p) })?;
    let total = total_of(&operation);
    let id = NEXT.with(|n| n.replace(n.get() + 1));
    let tokens = watch(&operation, id)?;
    // SAFETY: as above. The deferral keeps `args` usable after this callback returns.
    let deferral = unsafe {
        args.SetHandled(true)?;
        args.GetDeferral()?
    };
    let entry = Entry {
        page,
        tab,
        sender: sender.clone(),
        operation,
        pending: Some((args.clone(), deferral)),
        tokens,
        reported: None,
        paused: false,
    };
    TABLE.with(|t| t.borrow_mut().insert(id, entry.clone()));
    send(
        &entry,
        id,
        DownloadEvent::Starting {
            url,
            suggested_path: PathBuf::from(suggested),
            total,
        },
    );
    Ok(())
}

fn watch(operation: &ICoreWebView2DownloadOperation, id: u64) -> windows::core::Result<[i64; 3]> {
    let bytes = BytesReceivedChangedEventHandler::create(Box::new(move |_, _| {
        progress(id);
        Ok(())
    }));
    let state = StateChangedEventHandler::create(Box::new(move |_, _| {
        state_changed(id);
        Ok(())
    }));
    let end = EstimatedEndTimeChangedEventHandler::create(Box::new(move |_, _| {
        progress(id);
        Ok(())
    }));
    let mut tokens = [0i64; 3];
    // SAFETY: live interface on its creating thread; handlers are ref-counted by COM and removed
    // in `forget`.
    unsafe {
        operation.add_BytesReceivedChanged(&bytes, &mut tokens[0])?;
        operation.add_StateChanged(&state, &mut tokens[1])?;
        operation.add_EstimatedEndTimeChanged(&end, &mut tokens[2])?;
    }
    Ok(tokens)
}

fn total_of(operation: &ICoreWebView2DownloadOperation) -> Option<u64> {
    let mut total = 0i64;
    // SAFETY: live interface on its creating thread; `total` outlives the call.
    unsafe { operation.TotalBytesToReceive(&mut total) }.ok()?;
    u64::try_from(total).ok().filter(|t| *t > 0)
}

fn received_of(operation: &ICoreWebView2DownloadOperation) -> u64 {
    let mut received = 0i64;
    // SAFETY: as above.
    let _ = unsafe { operation.BytesReceived(&mut received) };
    u64::try_from(received).unwrap_or(0)
}

fn seconds_left(operation: &ICoreWebView2DownloadOperation) -> Option<u64> {
    // SAFETY: as above.
    let end = read_string(|p| unsafe { operation.EstimatedEndTime(p) }).ok()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    let left = utc_seconds(&end)?.checked_sub(i64::try_from(now).ok()?)?;
    u64::try_from(left).ok()
}

fn progress(id: u64) {
    let now = Instant::now();
    let due = TABLE.with(|t| {
        let mut table = t.borrow_mut();
        let entry = table.get_mut(&id)?;
        if entry
            .reported
            .is_some_and(|at| now.duration_since(at) < REPORT_EVERY)
        {
            return None;
        }
        entry.reported = Some(now);
        Some(entry.clone())
    });
    let Some(entry) = due else {
        return;
    };
    send(
        &entry,
        id,
        DownloadEvent::Progress {
            received: received_of(&entry.operation),
            total: total_of(&entry.operation),
            seconds_left: seconds_left(&entry.operation),
        },
    );
}

/// What the operation says it is doing.
fn read_state(entry: &Entry) -> (DownloadState, bool) {
    let operation = &entry.operation;
    let mut state = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
    let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE;
    // SAFETY: live interface on its creating thread; the out-parameters outlive the calls.
    unsafe {
        let _ = operation.State(&mut state);
        let _ = operation.InterruptReason(&mut reason);
    }
    // SAFETY: as above.
    let can_resume = read_bool(|b| unsafe { operation.CanResume(b) }).unwrap_or(false);
    let state = match state {
        COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => DownloadState::Completed,
        COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED => match reason {
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED => DownloadState::Cancelled,
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED => DownloadState::Paused,
            other => {
                tracing::info!(reason = other.0, "download interrupted");
                DownloadState::Interrupted
            }
        },
        _ if entry.paused => DownloadState::Paused,
        _ => DownloadState::Running,
    };
    (state, can_resume)
}

fn state_changed(id: u64) {
    let Some(entry) = entry(id) else {
        return;
    };
    let (state, can_resume) = read_state(&entry);
    tracing::debug!(id, ?state, can_resume, "download state");
    send(
        &entry,
        id,
        DownloadEvent::State {
            state,
            received: received_of(&entry.operation),
            can_resume,
        },
    );
    let over = match state {
        DownloadState::Completed | DownloadState::Cancelled => true,
        DownloadState::Interrupted => !can_resume,
        DownloadState::Running | DownloadState::Paused => false,
    };
    if over {
        forget(id);
    }
}

fn forget(id: u64) {
    let Some(entry) = TABLE.with(|t| t.borrow_mut().remove(&id)) else {
        return;
    };
    // SAFETY: live interface on its creating thread; the tokens came from `watch`.
    unsafe {
        let _ = entry.operation.remove_BytesReceivedChanged(entry.tokens[0]);
        let _ = entry.operation.remove_StateChanged(entry.tokens[1]);
        let _ = entry
            .operation
            .remove_EstimatedEndTimeChanged(entry.tokens[2]);
    }
    if !is_busy(entry.page) {
        // Dropped after the borrow ends: closing a page may call back.
        let parked = PARKED.with(|p| p.borrow_mut().remove(&entry.page));
        drop(parked);
    }
}

/// The app's answer to [`DownloadEvent::Starting`]: save to `path`, or not at all.
pub fn decide(id: DownloadId, path: Option<&Path>) {
    let DownloadId(id) = id;
    let pending = TABLE.with(|t| t.borrow_mut().get_mut(&id).and_then(|e| e.pending.take()));
    let Some((args, deferral)) = pending else {
        return;
    };
    let answer = || -> windows::core::Result<()> {
        // SAFETY: `args` and `deferral` are held since the event, on their creating thread; the
        // path temporary outlives its call.
        unsafe {
            match path {
                Some(path) => args.SetResultFilePath(&hstring(&path.to_string_lossy()))?,
                None => args.SetCancel(true)?,
            }
            deferral.Complete()
        }
    };
    if let Err(e) = answer() {
        tracing::warn!(error = %e, "could not answer a download");
    }
    if path.is_none() {
        if let Some(entry) = entry(id) {
            send(
                &entry,
                id,
                DownloadEvent::State {
                    state: DownloadState::Cancelled,
                    received: 0,
                    can_resume: false,
                },
            );
        }
        forget(id);
    }
}

/// Pauses, resumes or cancels a download. Unknown (finished) ones are ignored.
pub fn control(id: DownloadId, control: DownloadControl) {
    let DownloadId(id) = id;
    TABLE.with(|t| {
        if let Some(entry) = t.borrow_mut().get_mut(&id) {
            entry.paused = control == DownloadControl::Pause;
        }
    });
    let Some(entry) = entry(id) else {
        return;
    };
    // SAFETY: live interface on its creating thread.
    let result = unsafe {
        match control {
            DownloadControl::Pause => entry.operation.Pause(),
            DownloadControl::Resume => entry.operation.Resume(),
            DownloadControl::Cancel => entry.operation.Cancel(),
        }
    };
    if let Err(e) = result {
        tracing::warn!(id, error = %e, ?control, "download command failed");
    }
    // Pausing does not always raise a state change: say how things stand now.
    state_changed(id);
}
