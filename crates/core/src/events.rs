/// Events sent from the engine to the app. Defined in `core` (not `engine`) so that
/// `BrowserState::apply(EngineEvent)` can live in `core` without a dependency cycle.
///
/// P0/P1 have a single page, so events are not yet tagged with a `TabId` (P2).
#[derive(Debug, Clone, PartialEq)]
pub enum EngineEvent {
    TitleChanged(String),
    LoadingChanged {
        loading: bool,
        success: Option<bool>,
    },
    /// The engine could not start (e.g. WebView2 runtime missing). The page is absent.
    Failed(String),
}
