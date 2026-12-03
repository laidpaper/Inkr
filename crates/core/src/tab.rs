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
    /// The tab this one was opened from in the background, so that siblings stay in order.
    pub opener: Option<TabId>,
    /// The page's process died; the UI shows a "This page crashed" state until it reloads.
    pub crashed: bool,
    /// The page is playing sound (even when muted).
    pub audible: bool,
    pub muted: bool,
    /// Page zoom factor (`1.0` = 100%).
    pub zoom: f64,
    /// Requests refused by content filtering on the page now shown.
    pub blocked: u32,
    /// Something of the page is under way (a download, a question to the user), so it must keep
    /// running.
    pub busy: bool,
}

impl Tab {
    /// Showing a page the browser draws itself (`inkr://…`): no web page behind it.
    pub fn is_internal(&self) -> bool {
        crate::internal::is_internal_url(&self.url)
    }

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
            opener: None,
            crashed: false,
            audible: false,
            muted: false,
            zoom: crate::zoom::DEFAULT_ZOOM,
            blocked: 0,
            busy: false,
        }
    }
}

/// What `Ctrl+Shift+T` needs to bring a tab back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosedTab {
    pub url: String,
    pub title: String,
    pub pinned: bool,
    /// Position the tab had in the strip when it was closed.
    pub index: usize,
}
