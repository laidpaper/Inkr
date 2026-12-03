//! Which WebView2 runtime this computer has.

use webview2_com::Microsoft::Web::WebView2::Win32::GetAvailableCoreWebView2BrowserVersionString;
use windows::core::PCWSTR;

use super::util::read_string;

/// The installed runtime's version (such as `140.0.1.2`), or `None` if there is none.
pub fn runtime_version() -> Option<String> {
    // Scripted runs may pretend: "missing", or a version.
    #[cfg(debug_assertions)]
    if let Ok(pretend) = std::env::var("INKR_RUNTIME") {
        return (pretend != "missing").then_some(pretend);
    }
    // SAFETY: no folder (the installed runtime); the out-string is read and freed by `read_string`.
    let version =
        read_string(|p| unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), p) });
    version.ok().filter(|v| !v.is_empty())
}
