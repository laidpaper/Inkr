//! The profile's browser extensions (`ICoreWebView2Profile7`, ADR-010).

use std::rc::Rc;

use futures::channel::mpsc::UnboundedSender;
use inkr_core::{EngineEvent, ExtensionEntry, ExtensionOp, ExtensionOutcome, TabEvent, TabId};
use webview2_com::{
    BrowserExtensionEnableCompletedHandler, BrowserExtensionRemoveCompletedHandler,
    Microsoft::Web::WebView2::Win32::*, ProfileAddBrowserExtensionCompletedHandler,
    ProfileGetBrowserExtensionsCompletedHandler,
};
use windows::core::Interface;

use super::util::{hstring, read_bool, read_string};

type Report = Rc<dyn Fn(Result<ExtensionOutcome, String>)>;

/// An installed extension and its engine object.
type Found = Vec<(ExtensionEntry, ICoreWebView2BrowserExtension)>;

fn describe(extension: &ICoreWebView2BrowserExtension) -> windows::core::Result<ExtensionEntry> {
    // SAFETY (every read): a live interface on its creating thread.
    Ok(ExtensionEntry {
        id: read_string(|p| unsafe { extension.Id(p) })?,
        name: read_string(|p| unsafe { extension.Name(p) })?,
        enabled: read_bool(|b| unsafe { extension.IsEnabled(b) })?,
    })
}

fn collect(list: &ICoreWebView2BrowserExtensionList) -> windows::core::Result<Found> {
    let mut count = 0u32;
    // SAFETY: a live interface on its creating thread; `count` outlives the call.
    unsafe { list.Count(&mut count)? };
    (0..count)
        .map(|index| {
            // SAFETY: as above; `index` is in range.
            let extension = unsafe { list.GetValueAtIndex(index)? };
            Ok((describe(&extension)?, extension))
        })
        .collect()
}

/// Reads the installed extensions and hands them to `then`; a failure goes to `report`.
fn with_list(
    profile: &ICoreWebView2Profile7,
    report: Report,
    then: impl FnOnce(Found, Report) + 'static,
) -> windows::core::Result<()> {
    let handler =
        ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |result, list| {
            match result.and_then(|()| list.map_or_else(|| Ok(Vec::new()), |l| collect(&l))) {
                Ok(found) => then(found, report),
                Err(e) => report(Err(e.to_string())),
            }
            Ok(())
        }));
    // SAFETY: live interface used on its creating thread; the handler is ref-counted by COM.
    unsafe { profile.GetBrowserExtensions(&handler) }
}

/// Ends an operation with the list as it now is.
fn finish(profile: &ICoreWebView2Profile7, report: Report, added: Option<String>) {
    let failed = report.clone();
    let listed = with_list(profile, report, move |found, report| {
        report(Ok(ExtensionOutcome {
            entries: found.into_iter().map(|(entry, _)| entry).collect(),
            added,
        }))
    });
    if let Err(e) = listed {
        failed(Err(e.to_string()));
    }
}

fn start(
    profile: ICoreWebView2Profile7,
    op: ExtensionOp,
    report: Report,
) -> windows::core::Result<()> {
    match op {
        ExtensionOp::List => {
            finish(&profile, report, None);
            Ok(())
        }
        ExtensionOp::Add(folder) => {
            let again = profile.clone();
            let handler = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(
                move |result, extension| {
                    match result.and_then(|()| extension.map(|e| describe(&e)).transpose()) {
                        Ok(Some(entry)) => finish(&again, report.clone(), Some(entry.id)),
                        Ok(None) => report(Err("the engine added nothing".to_owned())),
                        Err(e) => report(Err(e.to_string())),
                    }
                    Ok(())
                },
            ));
            // SAFETY: live interface used on its creating thread; the string outlives the call;
            // the handler is ref-counted by COM.
            unsafe { profile.AddBrowserExtension(&hstring(&folder.to_string_lossy()), &handler) }
        }
        ExtensionOp::SetEnabled { id, on } => {
            change(profile, id, report, move |extension, done| {
                let handler =
                    BrowserExtensionEnableCompletedHandler::create(Box::new(move |result| {
                        done(result);
                        Ok(())
                    }));
                // SAFETY: live interface used on its creating thread; the handler is
                // ref-counted by COM.
                unsafe { extension.Enable(on, &handler) }
            })
        }
        ExtensionOp::Remove(id) => change(profile, id, report, |extension, done| {
            let handler = BrowserExtensionRemoveCompletedHandler::create(Box::new(move |result| {
                done(result);
                Ok(())
            }));
            // SAFETY: as above.
            unsafe { extension.Remove(&handler) }
        }),
    }
}

type Done = Box<dyn FnOnce(windows::core::Result<()>)>;

/// Finds the extension `id` and applies `act` to it.
fn change(
    profile: ICoreWebView2Profile7,
    id: String,
    report: Report,
    act: impl FnOnce(&ICoreWebView2BrowserExtension, Done) -> windows::core::Result<()> + 'static,
) -> windows::core::Result<()> {
    let again = profile.clone();
    with_list(&profile, report, move |found, report| {
        let Some((_, extension)) = found.into_iter().find(|(entry, _)| entry.id == id) else {
            report(Err("that extension is not installed".to_owned()));
            return;
        };
        let after = report.clone();
        let done: Done = Box::new(move |result| match result {
            Ok(()) => finish(&again, after, None),
            Err(e) => after(Err(e.to_string())),
        });
        if let Err(e) = act(&extension, done) {
            report(Err(e.to_string()));
        }
    })
}

/// Carries out `op`; ends with one [`EngineEvent::Extensions`].
pub(super) fn run(
    webview: &ICoreWebView2,
    op: ExtensionOp,
    tab: TabId,
    sender: &UnboundedSender<TabEvent>,
) {
    let sender = sender.clone();
    let report: Report = Rc::new(move |result| {
        // The receiver is gone only while the window is shutting down.
        let _ = sender.unbounded_send(TabEvent {
            tab,
            event: EngineEvent::Extensions(result),
        });
    });
    let profile = webview
        .cast::<ICoreWebView2_13>()
        // SAFETY: live interface used on its creating thread.
        .and_then(|w| unsafe { w.Profile() })
        .and_then(|p| p.cast::<ICoreWebView2Profile7>());
    if let Err(e) = profile.and_then(|profile| start(profile, op, report.clone())) {
        report(Err(format!(
            "this WebView2 runtime cannot manage extensions: {e}"
        )));
    }
}
