//! The page's context menu stays WebView2's own, with one change: on a link, "Open link in new
//! window" (which would only ever give a tab) becomes "Open link in new tab".

use futures::channel::mpsc::UnboundedSender;
use vbrowser_core::{EngineEvent, TabEvent, TabId};
use webview2_com::{
    ContextMenuRequestedEventHandler, CustomItemSelectedEventHandler,
    Microsoft::Web::WebView2::Win32::*,
};
use windows::{core::Interface, Win32::System::Com::IStream};

use super::util::{hstring, read_bool, read_string};

const LABEL: &str = "Open link in new tab";
/// WebView2's name for the item that is replaced.
const NEW_WINDOW_ITEM: &str = "openLinkInNewWindow";

/// Debug builds run by the smoke scripts (see `crates/app/src/test_hook.rs`).
fn driven_by_a_script() -> bool {
    cfg!(debug_assertions) && std::env::var_os("VBROWSER_TEST_COMMANDS").is_some()
}

/// Registers the handler; the returned token is for `remove_ContextMenuRequested`.
pub(super) fn register(
    webview: &ICoreWebView2,
    tab: TabId,
    sender: &UnboundedSender<TabEvent>,
) -> windows::core::Result<i64> {
    let webview11 = webview.cast::<ICoreWebView2_11>()?;
    // SAFETY (all blocks below): the interfaces are live and used on their creating thread;
    // handlers are ref-counted by COM.
    let environment = unsafe { webview.cast::<ICoreWebView2_2>()?.Environment()? }
        .cast::<ICoreWebView2Environment9>()?;

    let sender = sender.clone();
    let handler = ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else {
            return Ok(());
        };
        // SAFETY: `args` is live for this callback.
        let target = unsafe { args.ContextMenuTarget()? };
        if !read_bool(|b| unsafe { target.HasLinkUri(b) })? {
            return Ok(());
        }
        let url = read_string(|p| unsafe { target.LinkUri(p) })?;

        // SAFETY: `environment` is live; the label temporary outlives the call.
        let item = unsafe {
            environment.CreateContextMenuItem(
                &hstring(LABEL),
                None::<&IStream>,
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
            )?
        };
        let tx = sender.clone();
        let selected = CustomItemSelectedEventHandler::create(Box::new(move |_, _| {
            let event = EngineEvent::OpenLinkInNewTab(url.clone());
            let _ = tx.unbounded_send(TabEvent { tab, event });
            Ok(())
        }));
        // The registration lives as long as the item, which dies with this menu.
        let mut token = 0i64;
        // SAFETY: `item` was just created.
        unsafe { item.add_CustomItemSelected(&selected, &mut token)? };

        // SAFETY: `args` is live for this callback.
        let items = unsafe { args.MenuItems()? };
        let mut count = 0u32;
        unsafe { items.Count(&mut count)? };
        let mut position = 0u32;
        for index in 0..count {
            let existing = unsafe { items.GetValueAtIndex(index)? };
            if read_string(|p| unsafe { existing.Name(p) })? == NEW_WINDOW_ITEM {
                unsafe { items.RemoveValueAtIndex(index)? };
                position = index;
                break;
            }
        }
        unsafe { items.InsertValueAtIndex(position, &item)? };
        if driven_by_a_script() {
            // Choose the new item instead of showing a menu on the user's screen.
            let mut command = 0i32;
            // SAFETY: `item` and `args` are live; `command` outlives the call.
            unsafe {
                item.CommandId(&mut command)?;
                args.SetSelectedCommandId(command)?;
                args.SetHandled(true)?;
            }
        }
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { webview11.add_ContextMenuRequested(&handler, &mut token)? };
    Ok(token)
}

pub(super) fn remove(webview: &ICoreWebView2, token: i64) {
    if let Ok(webview11) = webview.cast::<ICoreWebView2_11>() {
        // SAFETY: live interface on its creating thread; the token came from `register`.
        let _ = unsafe { webview11.remove_ContextMenuRequested(token) };
    }
}
