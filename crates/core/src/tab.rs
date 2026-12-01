use std::{sync::Arc, time::Instant};

/// Monotonically increasing, never reused within a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TabId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabLifecycle {
    Live,
    Suspended,
    Discarded,
}

#[derive(Debug, Clone)]
pub struct Tab {
    pub id: TabId,
    pub url: String,
    pub title: String,
    /// PNG bytes.
    pub favicon: Option<Arc<[u8]>>,
    pub loading: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub pinned: bool,
    pub lifecycle: TabLifecycle,
    pub last_active: Instant,
    /// The page's process died; the UI shows a "This page crashed" state until it reloads.
    pub crashed: bool,
    /// Page zoom factor (`1.0` = 100%).
    pub zoom: f64,
}

impl Tab {
    pub(crate) fn new(id: TabId, url: String) -> Self {
        Self {
            id,
            url,
            title: String::new(),
            favicon: None,
            loading: false,
            can_go_back: false,
            can_go_forward: false,
            pinned: false,
            lifecycle: TabLifecycle::Live,
            last_active: Instant::now(),
            crashed: false,
            zoom: crate::zoom::DEFAULT_ZOOM,
        }
    }
}

/// What `Ctrl+Shift+T` needs to bring a tab back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosedTab {
    pub url: String,
    pub title: String,
    /// Position the tab had in the strip when it was closed.
    pub index: usize,
}
