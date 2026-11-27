//! Web engine abstraction + WebView2 backend. All `unsafe` and COM usage lives in `webview2`.

mod error;
pub mod webview2;

pub use error::EngineError;
pub use vbrowser_core::EngineEvent;
pub use webview2::host::EngineHost;
