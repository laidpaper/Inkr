use std::sync::Arc;

use crate::{
    downloads::{DownloadEvent, DownloadId},
    extension::ExtensionOutcome,
    permissions::{PermissionKind, RequestId},
    shortcuts::ShortcutKey,
    tab::TabId,
};

/// An engine event together with the tab it belongs to. This is what travels over the engine ->
/// UI channel; events for a tab that no longer exists are ignored by the receiver.
#[derive(Debug, Clone, PartialEq)]
pub struct TabEvent {
    pub tab: TabId,
    pub event: EngineEvent,
}

/// Events sent from the engine to the app. Defined in `core` (not `engine`) so that
/// `BrowserState::apply` can live in `core` without a dependency cycle.
#[derive(Debug, Clone, PartialEq)]
pub enum EngineEvent {
    /// The page's URL changed (`SourceChanged`).
    UrlChanged(String),
    TitleChanged(String),
    /// `loading: true` on navigation start; on completion `success` and the main document's HTTP
    /// status (when the runtime reports one) are filled in.
    LoadingChanged {
        loading: bool,
        success: Option<bool>,
        http_status: Option<i32>,
    },
    HistoryChanged {
        can_go_back: bool,
        can_go_forward: bool,
    },
    /// PNG bytes of the page's favicon.
    FaviconChanged(Arc<[u8]>),
    /// The page asked for a new window (`target=_blank`, `window.open`). The engine cancelled the
    /// popup; the app opens a tab for `url` instead.
    NewWindowRequested {
        url: String,
        /// Whether the request came from a user gesture (a click) rather than a script.
        user_initiated: bool,
    },
    /// "Open link in new tab" in the page's context menu: a tab in the background.
    OpenLinkInNewTab(String),
    /// The page called `window.close()`.
    CloseRequested,
    /// The page was suspended (`true`) or resumed (`false`) by the engine.
    Suspended(bool),
    /// The page started or stopped playing sound.
    AudibleChanged(bool),
    MutedChanged(bool),
    /// Clearing browsing data finished; `error` says why if it did not work.
    BrowsingDataCleared {
        error: Option<String>,
    },
    /// What the modules read with `read_modules` reported (a JSON message), or why they could not
    /// be loaded.
    ModulesRead(Result<String, String>),
    /// An operation on the profile's extensions finished.
    Extensions(Result<ExtensionOutcome, String>),
    /// Something happened to a download the page started.
    Download {
        id: DownloadId,
        event: DownloadEvent,
    },
    /// The page asks for a permission. It waits until the engine is told the answer.
    PermissionRequested {
        request: RequestId,
        url: String,
        kind: PermissionKind,
    },
    /// The page at `url` was refused because its certificate is not valid. `reason` says what
    /// is wrong with it.
    CertificateError {
        url: String,
        reason: String,
    },
    /// A server asks for a user name and password (HTTP authentication). The request waits until
    /// the engine is answered. `challenge` is what the server sent (`Basic realm="…"`).
    AuthRequested {
        request: RequestId,
        url: String,
        challenge: String,
    },
    /// How many requests content filtering has refused since the page started loading.
    BlockedCountChanged(u32),
    /// The zoom factor changed, by the app or by the user in the page (Ctrl+wheel).
    ZoomChanged(f64),
    /// Progress of a find-in-page search: the highlighted match (counting from 1, 0 for none) and
    /// the number of matches.
    FindResult {
        active: u32,
        total: u32,
    },
    /// Escape was pressed in a page the app asked to report it (while fullscreen).
    EscapePressed,
    /// A page element entered or left fullscreen.
    FullscreenChanged(bool),
    /// A browser or renderer process behind this page died; the page is unusable until reloaded.
    ProcessFailed {
        kind: String,
    },
    /// The engine's GPU process exited. The engine starts a new one by itself; repeated exits
    /// turn graphics acceleration off (ADR-013). Every page of the window reports the same exit.
    GpuProcessExited,
    /// A browser shortcut was pressed while the page had keyboard focus. The engine kept it from
    /// the page; the app carries it out.
    Shortcut(ShortcutKey),
    /// The page (the WebView2 child window) received keyboard focus, so GPUI no longer has it.
    PageFocused,
    /// The engine could not start (e.g. WebView2 runtime missing). The page is absent.
    Failed(String),
}
