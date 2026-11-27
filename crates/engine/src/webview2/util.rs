use raw_window_handle::RawWindowHandle;
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{HWND, RPC_E_CHANGED_MODE},
        System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED},
    },
};

use crate::EngineError;

/// Wraps a `windows::core::Error` with the name of the call that produced it.
pub fn com_err(context: &'static str) -> impl FnOnce(windows::core::Error) -> EngineError {
    move |e| EngineError::WebView2 {
        context,
        message: e.message(),
        code: e.code().0,
    }
}

pub fn hstring(s: &str) -> HSTRING {
    HSTRING::from(s)
}

/// Ensures the calling thread is an STA COM thread. GPUI calls `OleInitialize` on its main
/// thread, so `S_FALSE` ("already initialized") is the expected result there.
pub fn init_com() -> Result<(), EngineError> {
    // SAFETY: plain FFI call with no pointer arguments; safe to call on any thread.
    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if hr == RPC_E_CHANGED_MODE {
        tracing::error!("CoInitializeEx returned RPC_E_CHANGED_MODE");
        return Err(EngineError::ComChangedMode);
    }
    hr.ok().map_err(com_err("CoInitializeEx"))?;
    tracing::debug!(?hr, "COM apartment ready");
    Ok(())
}

pub fn hwnd_from_raw(handle: RawWindowHandle) -> Result<HWND, EngineError> {
    match handle {
        RawWindowHandle::Win32(h) => Ok(HWND(h.hwnd.get() as *mut _)),
        _ => Err(EngineError::UnsupportedWindowHandle),
    }
}
