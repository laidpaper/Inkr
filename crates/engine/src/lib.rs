//! Web engine abstraction + WebView2 backend. All `unsafe` and COM usage lives in `webview2`.

mod error;
pub mod webview2;

pub use error::EngineError;
pub use webview2::host::EngineHost;

/// Events sent from the engine to the app. P0 has a single page, so events are not yet tagged
/// with a `TabId`.
#[derive(Debug, Clone, PartialEq)]
pub enum EngineEvent {
    TitleChanged(String),
    LoadingChanged {
        loading: bool,
        success: Option<bool>,
    },
}
