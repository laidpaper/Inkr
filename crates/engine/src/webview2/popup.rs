//! Window styles for popup windows the UI opens (ADR-004).

use raw_window_handle::RawWindowHandle;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWLP_HWNDPARENT, GWL_EXSTYLE,
    SWP_NOACTIVATE, SWP_NOZORDER, SWP_SHOWWINDOW, WS_EX_NOACTIVATE,
};

use super::util::hwnd_from_raw;

/// Shows a popup window that was created hidden, without ever making it the active window, so
/// that the keyboard stays where it was (the suggestion list under the address bar: typing must
/// go on in the address bar). The popup is owned by `owner`, which keeps it above the owner's
/// window although the owner stays active. `x`, `y`, `width` and `height` are physical pixels on
/// the screen.
pub fn show_without_activating(
    popup: RawWindowHandle,
    owner: RawWindowHandle,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) {
    let (Ok(popup), Ok(owner)) = (hwnd_from_raw(popup), hwnd_from_raw(owner)) else {
        return;
    };
    // SAFETY: both are windows of this process on this thread. The popup's extended style and
    // owner change before it is first shown, and it is placed without being activated.
    unsafe {
        let style = GetWindowLongPtrW(popup, GWL_EXSTYLE);
        SetWindowLongPtrW(popup, GWL_EXSTYLE, style | WS_EX_NOACTIVATE.0 as isize);
        SetWindowLongPtrW(popup, GWLP_HWNDPARENT, owner.0 as isize);
        if let Err(e) = SetWindowPos(
            popup,
            None,
            x,
            y,
            width,
            height,
            SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW,
        ) {
            tracing::warn!(error = %e, "could not show the popup window");
        }
    }
}
