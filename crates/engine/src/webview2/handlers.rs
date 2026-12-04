//! WebView2 event handlers for one page. Every closure only sends a `TabEvent` into the channel
//! (never touches GPUI) and captures just the tab id and a sender clone, so there is no reference
//! cycle with the page that owns the registration tokens.

use std::{cell::Cell, rc::Rc, sync::Arc};

use futures::channel::mpsc::UnboundedSender;
use inkr_core::{EngineEvent, KeyPress, ShortcutKey, TabEvent, TabId};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, ContainsFullScreenElementChangedEventHandler,
    DocumentTitleChangedEventHandler, FaviconChangedEventHandler, FocusChangedEventHandler,
    GetFaviconCompletedHandler, HistoryChangedEventHandler,
    IsDocumentPlayingAudioChangedEventHandler, IsMutedChangedEventHandler,
    Microsoft::Web::WebView2::Win32::*, NavigationCompletedEventHandler,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler, ProcessFailedEventHandler,
    SourceChangedEventHandler, WindowCloseRequestedEventHandler, ZoomFactorChangedEventHandler,
};
use windows::{
    core::Interface,
    Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_MENU, VK_SHIFT,
    },
};

use super::{
    auth, certificates, context_menu, downloads, permissions,
    util::{read_bool, read_stream, read_string},
};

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
    accelerator: Option<i64>,
    zoom: Option<i64>,
    favicon: Option<i64>,
    /// "Playing audio" and "muted" changes.
    audio: Option<(i64, i64)>,
    context_menu: Option<i64>,
    downloads: Option<i64>,
    permissions: Option<i64>,
    auth: Option<i64>,
    certificates: Option<certificates::Tokens>,
}

/// Whether `key` is held down, as of the keyboard message being handled.
fn is_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: plain FFI call with no pointers. The high bit of the result means "down".
    unsafe { GetKeyState(i32::from(key.0)) < 0 }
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
            if let Some((playing, muted)) = self.audio {
                if let Ok(webview8) = webview.cast::<ICoreWebView2_8>() {
                    let _ = webview8.remove_IsDocumentPlayingAudioChanged(playing);
                    let _ = webview8.remove_IsMutedChanged(muted);
                }
            }
            if let Some(token) = self.context_menu {
                context_menu::remove(webview, token);
            }
            if let Some(token) = self.downloads {
                downloads::unregister(webview, token);
            }
            if let Some(token) = self.permissions {
                let _ = webview.remove_PermissionRequested(token);
            }
            if let Some(tokens) = &self.certificates {
                certificates::unregister(webview, tokens);
            }
            if let Some(token) = self.auth {
                auth::unregister(webview, token);
            }
            if let Some(token) = self.got_focus {
                let _ = controller.remove_GotFocus(token);
            }
            if let Some(token) = self.accelerator {
                let _ = controller.remove_AcceleratorKeyPressed(token);
            }
            if let Some(token) = self.zoom {
                let _ = controller.remove_ZoomFactorChanged(token);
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
    capture_escape: Rc<Cell<bool>>,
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
        // utility process recovers by itself.) A dead GPU process is still reported: repeated
        // ones turn graphics acceleration off (ADR-013).
        let name = match kind {
            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => "BrowserProcessExited",
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => "RenderProcessExited",
            COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED => {
                tracing::warn!(?tab, "the engine's GPU process exited");
                send(&tx2, tab, EngineEvent::GpuProcessExited);
                return Ok(());
            }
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

    // Sound needs `ICoreWebView2_8`; without it tabs show no speaker and cannot be muted.
    match webview.cast::<ICoreWebView2_8>() {
        Ok(webview8) => register_audio(&webview8, tab, tx, tokens)?,
        Err(_) => tracing::info!("WebView2 runtime too old for audio state (ICoreWebView2_8)"),
    }

    match context_menu::register(webview, tab, tx) {
        Ok(token) => tokens.context_menu = Some(token),
        Err(e) => tracing::info!(error = %e, "the page context menu stays unchanged"),
    }

    match downloads::register(webview, tab, tx) {
        Ok(token) => tokens.downloads = Some(token),
        Err(e) => tracing::info!(error = %e, "downloads stay with WebView2's own flyout"),
    }

    match permissions::register(webview, tab, tx) {
        Ok(token) => tokens.permissions = Some(token),
        Err(e) => tracing::info!(error = %e, "permission prompts stay WebView2's own"),
    }

    match certificates::register(webview, tab, tx) {
        Ok(registered) => tokens.certificates = Some(registered),
        Err(e) => tracing::info!(error = %e, "certificate warnings stay WebView2's own"),
    }

    match auth::register(webview, tab, tx) {
        Ok(token) => tokens.auth = Some(token),
        Err(e) => tracing::info!(error = %e, "sign-in prompts stay WebView2's own"),
    }

    // Keys pressed while the page has focus never reach GPUI, so the app's shortcuts are caught
    // here, kept from the page, and forwarded.
    let tx2 = tx.clone();
    let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else {
            return Ok(());
        };
        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND(-1);
        // SAFETY (the `args` calls below): `args` is live for this callback and every
        // out-parameter outlives its call.
        unsafe { args.KeyEventKind(&mut kind)? };
        if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
            && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
        {
            return Ok(());
        }
        let mut vk = 0u32;
        unsafe { args.VirtualKey(&mut vk)? };
        let ctrl = is_down(VK_CONTROL);
        let alt = is_down(VK_MENU);
        if vk == u32::from(VK_ESCAPE.0) && capture_escape.get() && !ctrl && !alt {
            unsafe { args.SetHandled(true)? };
            send(&tx2, tab, EngineEvent::EscapePressed);
            return Ok(());
        }
        let press = KeyPress {
            vk,
            ctrl,
            shift: is_down(VK_SHIFT),
            alt,
        };
        let Some(key) = ShortcutKey::from_key_press(press).filter(|k| k.intercept_in_page()) else {
            return Ok(());
        };
        unsafe { args.SetHandled(true)? };
        let mut status = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
        unsafe { args.PhysicalKeyStatus(&mut status)? };
        // Auto-repeat of a held key: still kept from the page, but not run again.
        if status.WasKeyDown.as_bool() && key.ignores_repeat() {
            return Ok(());
        }
        tracing::debug!(?tab, ?key, "page shortcut");
        send(&tx2, tab, EngineEvent::Shortcut(key));
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { controller.add_AcceleratorKeyPressed(&handler, &mut token)? };
    tokens.accelerator = Some(token);

    let tx2 = tx.clone();
    let handler = ZoomFactorChangedEventHandler::create(Box::new(move |controller, _| {
        let Some(controller) = controller else {
            return Ok(());
        };
        let mut factor = 1.0f64;
        // SAFETY: `controller` is live for this callback and `factor` outlives the call.
        unsafe { controller.ZoomFactor(&mut factor)? };
        tracing::debug!(?tab, factor, "zoom changed");
        send(&tx2, tab, EngineEvent::ZoomChanged(factor));
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { controller.add_ZoomFactorChanged(&handler, &mut token)? };
    tokens.zoom = Some(token);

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

/// "The page is playing sound" and "the page is muted".
fn register_audio(
    webview: &ICoreWebView2_8,
    tab: TabId,
    tx: &Tx,
    tokens: &mut Tokens,
) -> windows::core::Result<()> {
    let tx2 = tx.clone();
    let playing = IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |webview, _| {
        let Some(webview) = webview else {
            return Ok(());
        };
        let webview = webview.cast::<ICoreWebView2_8>()?;
        // SAFETY: `webview` is live for this callback.
        let on = read_bool(|b| unsafe { webview.IsDocumentPlayingAudio(b) })?;
        tracing::debug!(?tab, on, "page audio changed");
        send(&tx2, tab, EngineEvent::AudibleChanged(on));
        Ok(())
    }));
    let tx2 = tx.clone();
    let muted = IsMutedChangedEventHandler::create(Box::new(move |webview, _| {
        let Some(webview) = webview else {
            return Ok(());
        };
        let webview = webview.cast::<ICoreWebView2_8>()?;
        // SAFETY: `webview` is live for this callback.
        let on = read_bool(|b| unsafe { webview.IsMuted(b) })?;
        tracing::debug!(?tab, on, "page muted changed");
        send(&tx2, tab, EngineEvent::MutedChanged(on));
        Ok(())
    }));
    let (mut playing_token, mut muted_token) = (0i64, 0i64);
    // SAFETY: handlers are ref-counted by COM; `webview` is live and used on its creating thread;
    // the tokens are removed in `Tokens::remove`.
    unsafe {
        webview.add_IsDocumentPlayingAudioChanged(&playing, &mut playing_token)?;
        if let Err(e) = webview.add_IsMutedChanged(&muted, &mut muted_token) {
            let _ = webview.remove_IsDocumentPlayingAudioChanged(playing_token);
            return Err(e);
        }
    }
    tokens.audio = Some((playing_token, muted_token));
    Ok(())
}
