//! Window styles for popup windows the UI opens (ADR-004).

use std::ffi::c_void;

use raw_window_handle::RawWindowHandle;
use windows::Win32::Foundation::HWND;
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetWindowLongPtrW, GetWindowRect, SetWindowLongPtrW, SetWindowPos,
    GWLP_HWNDPARENT, GWL_EXSTYLE, SET_WINDOW_POS_FLAGS, SWP_NOACTIVATE, SWP_NOOWNERZORDER,
    SWP_NOZORDER, SWP_SHOWWINDOW, WS_EX_NOACTIVATE,
};

use super::util::hwnd_from_raw;

/// How far a window's client area is inset from its window rectangle: left, top, right, bottom.
/// GPUI's borderless windows keep Windows' invisible resize frame (several pixels on the left,
/// right and bottom, more at higher scaling) outside the area they draw in.
fn frame_insets(hwnd: HWND) -> Option<(i32, i32, i32, i32)> {
    let mut window = RECT::default();
    let mut client = RECT::default();
    let mut origin = POINT::default();
    // SAFETY: `hwnd` is a window of this process; the out-parameters outlive the calls.
    unsafe {
        GetWindowRect(hwnd, &mut window).ok()?;
        GetClientRect(hwnd, &mut client).ok()?;
        if !ClientToScreen(hwnd, &mut origin).as_bool() {
            return None;
        }
    }
    Some((
        origin.x - window.left,
        origin.y - window.top,
        window.right - (origin.x + client.right),
        window.bottom - (origin.y + client.bottom),
    ))
}

/// Puts `popup`'s client area, the part GPUI draws in, at `x`, `y`, `width`, `height`: the window
/// rectangle given to Windows is larger by the invisible frame around it.
fn place_client(
    popup: HWND,
    (x, y, width, height): (i32, i32, i32, i32),
    flags: SET_WINDOW_POS_FLAGS,
) -> windows::core::Result<()> {
    let (left, top, right, bottom) = frame_insets(popup).unwrap_or_default();
    // SAFETY: `popup` is a window of this process on this thread.
    unsafe {
        SetWindowPos(
            popup,
            None,
            x - left,
            y - top,
            width + left + right,
            height + top + bottom,
            flags,
        )
    }
}

/// Shows a popup window that was created hidden, without ever making it the active window, so
/// that the keyboard stays where it was (the suggestion list under the address bar: typing must
/// go on in the address bar). The popup is owned by `owner`, which keeps it above the owner's
/// window although the owner stays active. `x`, `y`, `width` and `height` are where its visible
/// area goes, in physical pixels on the screen.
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
    // owner change before it is first shown.
    unsafe {
        let style = GetWindowLongPtrW(popup, GWL_EXSTYLE);
        SetWindowLongPtrW(popup, GWL_EXSTYLE, style | WS_EX_NOACTIVATE.0 as isize);
        SetWindowLongPtrW(popup, GWLP_HWNDPARENT, owner.0 as isize);
    }
    let flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW;
    if let Err(e) = place_client(popup, (x, y, width, height), flags) {
        tracing::warn!(error = %e, "could not show the popup window");
    }
}

/// Moves and resizes a popup shown by [`show_without_activating`], again without activating it.
/// GPUI's own `Window::resize` cannot be used for such a popup: on Windows it calls `SetWindowPos`
/// without `SWP_NOACTIVATE`, which makes the popup the active window, so the browser window loses
/// the keyboard (its title bar turns grey and typing goes nowhere, issue #1). `x`, `y`, `width`
/// and `height` are where its visible area goes, in physical pixels on the screen.
pub fn place_without_activating(popup: RawWindowHandle, x: i32, y: i32, width: i32, height: i32) {
    let Ok(popup) = hwnd_from_raw(popup) else {
        return;
    };
    let flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER;
    if let Err(e) = place_client(popup, (x, y, width, height), flags) {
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
