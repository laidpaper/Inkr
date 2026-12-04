//! Window styles for popup windows the UI opens (ADR-004).

use std::ffi::c_void;

use raw_window_handle::RawWindowHandle;
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWLP_HWNDPARENT, GWL_EXSTYLE,
    SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER, SWP_SHOWWINDOW, WS_EX_NOACTIVATE,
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

/// Moves and resizes a popup shown by [`show_without_activating`], again without activating it.
/// GPUI's own `Window::resize` cannot be used for such a popup: on Windows it calls `SetWindowPos`
/// without `SWP_NOACTIVATE`, which makes the popup the active window, so the browser window loses
/// the keyboard (its title bar turns grey and typing goes nowhere, issue #1). `x`, `y`, `width`
/// and `height` are physical pixels on the screen.
pub fn place_without_activating(popup: RawWindowHandle, x: i32, y: i32, width: i32, height: i32) {
    let Ok(popup) = hwnd_from_raw(popup) else {
        return;
    };
    // SAFETY: `popup` is a window of this process on this thread; it is only moved and sized,
    // never activated or reordered.
    if let Err(e) = unsafe {
        SetWindowPos(
            popup,
            None,
            x,
            y,
            width,
            height,
            SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER,
        )
    } {
        tracing::warn!(error = %e, "could not move the popup window");
    }
}

/// Asks Windows 11 to round a popup window's corners (by 8 logical pixels), without the thin
/// border it would draw around them: the popup draws its own. Windows 10 does not know these
/// attributes and keeps square corners, which is harmless, so failures are only logged.
pub fn round_popup_corners(popup: RawWindowHandle) {
    let Ok(popup) = hwnd_from_raw(popup) else {
        return;
    };
    let corners = DWMWCP_ROUND;
    let border = DWMWA_COLOR_NONE;
    // SAFETY: `popup` is a window of this process; each value outlives its call and the sizes
    // passed are those of the values.
    let result = unsafe {
        DwmSetWindowAttribute(
            popup,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corners as *const _ as *const c_void,
            std::mem::size_of_val(&corners) as u32,
        )
        .and_then(|()| {
            DwmSetWindowAttribute(
                popup,
                DWMWA_BORDER_COLOR,
                &border as *const _ as *const c_void,
                std::mem::size_of_val(&border) as u32,
            )
        })
    };
    if let Err(e) = result {
        tracing::debug!(error = %e, "no rounded corners for the popup (Windows 10?)");
    }
}
