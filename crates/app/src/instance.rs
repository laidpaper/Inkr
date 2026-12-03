//! One running browser per profile (ADR-012): handing a new start's addresses to it, and taking
//! them on when this process is the one running.

use std::path::Path;

use futures::StreamExt as _;
use gpui::App;
use inkr_core::{decode_open, encode_open, file_address, is_external_address, pipe_name};

use crate::{app_windows, browser_window::BrowserWindow, data, profile, session::Startup};

/// What the command line asks to have opened: web addresses, and files that exist. Anything else
/// is ignored.
pub fn addresses(targets: &[String]) -> Vec<String> {
    targets
        .iter()
        .filter_map(|target| {
            if is_external_address(target) {
                return Some(target.clone());
            }
            let path = Path::new(target);
            // Relative to where this start was made, which the running browser does not know.
            let full = std::path::absolute(path).ok()?;
            path.is_file().then(|| file_address(&full))
        })
        .collect()
}

fn name() -> Option<String> {
    data::profile_dir().map(|dir| pipe_name(&dir))
}

/// Hands this start over to the running browser of the profile, if there is one. A private start
/// is always its own.
pub fn hand_over(addresses: &[String]) -> bool {
    if profile::is_private() {
        return false;
    }
    let Some(name) = name() else {
        return false;
    };
    let sent = inkr_engine::send_to_running(&name, &encode_open(addresses));
    if sent {
        tracing::info!(
            count = addresses.len(),
            "handed over to the running browser"
        );
    }
    sent
}

/// Listens for later starts, if this is the profile's first process.
pub fn listen(cx: &mut App) {
    if !profile::keeps_session(cx) {
        return;
    }
    let Some(name) = name() else {
        return;
    };
    let mut messages = match inkr_engine::listen_for_starts(&name) {
        Ok(messages) => messages,
        Err(e) => {
            tracing::warn!(error = %e, "later starts will open their own window");
            return;
        }
    };
    cx.spawn(async move |cx| {
        while let Some(message) = messages.next().await {
            let Some(addresses) = decode_open(&message) else {
                tracing::warn!("an unreadable message on the instance pipe");
                continue;
            };
            if cx.update(|cx| open(&addresses, cx)).is_err() {
                break;
            }
        }
    })
    .detach();
}

/// Opens `addresses` as tabs of the newest window and brings it forward; none opens a window.
pub fn open(addresses: &[String], cx: &mut App) {
    tracing::info!(count = addresses.len(), "asked to open");
    let newest = app_windows::browser_windows(cx).pop();
    let Some(handle) = newest.filter(|_| !addresses.is_empty()) else {
        let bounds = app_windows::cascaded_n(cx, 1);
        if let Err(e) = app_windows::open(cx, Some(bounds), Startup::Blank) {
            tracing::error!(error = %e, "failed to open a window");
        }
        if !addresses.is_empty() {
            open(addresses, cx);
        }
        return;
    };
    let result = handle.update(cx, |root, window, cx| {
        window.activate_window();
        if let Ok(view) = root.view().clone().downcast::<BrowserWindow>() {
            view.update(cx, |view, cx| view.open_addresses(addresses, window, cx));
        }
    });
    if let Err(e) = result {
        tracing::warn!(error = %e, "the window to open in is gone");
    }
}
