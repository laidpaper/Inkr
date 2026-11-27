/// Events sent from the engine to the app. Defined in `core` (not `engine`) so that
/// `BrowserState::apply(EngineEvent)` can live in `core` without a dependency cycle.
///
/// P0/P1 have a single page, so events are not yet tagged with a `TabId` (P2).
#[derive(Debug, Clone, PartialEq)]
pub enum EngineEvent {
    /// The page's URL changed (`SourceChanged`).
    UrlChanged(String),
    TitleChanged(String),
    LoadingChanged {
        loading: bool,
        success: Option<bool>,
    },
    HistoryChanged {
        can_go_back: bool,
        can_go_forward: bool,
    },
    /// The page (the WebView2 child window) received keyboard focus, so GPUI no longer has it.
    PageFocused,
    /// The engine could not start (e.g. WebView2 runtime missing). The page is absent.
    Failed(String),
}
