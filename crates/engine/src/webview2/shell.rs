//! Asking the Windows shell to open things.

use windows::{
    core::PCWSTR,
    Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
};

use super::util::hstring;
use crate::EngineError;

/// Opens `target` (a settings page or a web address) with whatever Windows uses for it. Only for
/// targets the browser itself names, never for anything a page or the user's input supplies.
fn open(target: &str) -> Result<(), EngineError> {
    let verb = hstring("open");
    let file = hstring(target);
    // SAFETY: both strings are NUL-terminated HSTRINGs that outlive the call; no window, no
    // parameters, no working folder.
    let result = unsafe {
        ShellExecuteW(
            None,
            &verb,
            &file,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // Success is a value above 32 (a legacy convention of this function).
    if result.0 as usize > 32 {
        Ok(())
    } else {
        Err(EngineError::Shell(result.0 as usize))
    }
}

/// Microsoft's page for installing or updating the WebView2 runtime.
pub fn open_runtime_download() -> Result<(), EngineError> {
    if cfg!(debug_assertions) && std::env::var_os("INKR_TEST_COMMANDS").is_some() {
        tracing::info!("would open the WebView2 download page");
        return Ok(());
    }
    open("https://developer.microsoft.com/microsoft-edge/webview2/")
}

/// Windows' own page for choosing the default browser; programs cannot choose it themselves.
pub fn open_default_apps_settings() -> Result<(), EngineError> {
    // Scripted runs must not open anything on the user's screen.
    if cfg!(debug_assertions) && std::env::var_os("INKR_TEST_COMMANDS").is_some() {
        tracing::info!("would open the Windows default apps settings");
        return Ok(());
    }
    open("ms-settings:defaultapps")
}
