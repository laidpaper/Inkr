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

/// Reads a CoTaskMem string out-parameter into a `String` (frees the original).
pub fn read_string(
    get: impl FnOnce(&mut windows::core::PWSTR) -> windows::core::Result<()>,
) -> windows::core::Result<String> {
    let mut raw = windows::core::PWSTR::null();
    get(&mut raw)?;
    Ok(webview2_com::take_pwstr(raw))
}

/// Reads a `BOOL` out-parameter.
pub fn read_bool(
    get: impl FnOnce(&mut windows::core::BOOL) -> windows::core::Result<()>,
) -> windows::core::Result<bool> {
    let mut raw = windows::core::BOOL(0);
    get(&mut raw)?;
    Ok(raw.as_bool())
}

/// Largest favicon we will read; anything bigger is treated as "no favicon".
const MAX_STREAM_BYTES: usize = 1 << 20;

/// Reads a COM stream to the end (capped at [`MAX_STREAM_BYTES`]).
pub fn read_stream(stream: &windows::Win32::System::Com::IStream) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let mut read = 0u32;
        // SAFETY: `buf` and `read` are valid for the duration of the call, and `buf.len()` is the
        // size of the buffer we pass.
        let hr = unsafe {
            stream.Read(
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                Some(std::ptr::addr_of_mut!(read)),
            )
        };
        if hr.is_err() || read == 0 {
            break;
        }
        out.extend_from_slice(&buf[..read as usize]);
        if out.len() > MAX_STREAM_BYTES {
            tracing::warn!("stream larger than {MAX_STREAM_BYTES} bytes; ignoring it");
            return Vec::new();
        }
    }
    out
}

/// Debug builds run by the smoke scripts (see `crates/app/src/test_hook.rs`).
pub fn driven_by_a_script() -> bool {
    cfg!(debug_assertions) && std::env::var_os("INKR_TEST_COMMANDS").is_some()
}
