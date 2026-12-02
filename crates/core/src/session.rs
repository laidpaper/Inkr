//! What is saved of the open windows so that the next start can bring the tabs back: for each
//! window its tabs (address, title, pinned, zoom) and which one is in front. Stored as JSON.

use serde::{Deserialize, Serialize};

use crate::{
    internal::is_internal_url,
    state::{BrowserState, NEW_TAB_URL},
    tab::TabLifecycle,
    zoom::DEFAULT_ZOOM,
};

/// Bumped when the format changes in a way an older reader cannot follow.
const VERSION: u32 = 1;

fn default_zoom() -> f64 {
    DEFAULT_ZOOM
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TabSnapshot {
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default = "default_zoom")]
    pub zoom: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowSnapshot {
    pub tabs: Vec<TabSnapshot>,
    /// Index into `tabs` of the tab that was in front.
    #[serde(default)]
    pub active: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionSnapshot {
    pub version: u32,
    pub windows: Vec<WindowSnapshot>,
}

impl SessionSnapshot {
    pub fn new(windows: Vec<WindowSnapshot>) -> Self {
        Self {
            version: VERSION,
            windows,
        }
    }

    pub fn to_json(&self) -> String {
        // Plain data with string keys: serializing cannot fail.
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The saved session, or `None` if the text is not one (damaged, or from a newer version) or
    /// holds no tab at all.
    pub fn from_json(text: &str) -> Option<Self> {
        let mut session: Self = serde_json::from_str(text).ok()?;
        if session.version > VERSION {
            return None;
        }
        session.windows.retain(|w| !w.tabs.is_empty());
        (!session.windows.is_empty()).then_some(session)
    }
}

impl BrowserState {
    /// The tabs of this window as saved. Blank tabs are left out (nothing to bring back), unless
    /// that would leave nothing: then `None`.
    pub fn snapshot(&self) -> Option<WindowSnapshot> {
        let mut tabs = Vec::new();
        let mut active = 0;
        for tab in &self.tabs {
            if tab.url == NEW_TAB_URL {
                continue;
            }
            if self.active == Some(tab.id) {
                active = tabs.len();
            }
            tabs.push(TabSnapshot {
                url: tab.url.clone(),
                title: tab.title.clone(),
                pinned: tab.pinned,
                zoom: tab.zoom,
            });
        }
        (!tabs.is_empty()).then_some(WindowSnapshot { tabs, active })
    }

    /// A window's tabs as they were saved: the front one live, the others without a page until
    /// they are used (see P4 4.2). `None` if there is no tab to bring back.
    pub fn from_snapshot(snapshot: &WindowSnapshot) -> Option<Self> {
        if snapshot.tabs.is_empty() {
            return None;
        }
        let active = snapshot.active.min(snapshot.tabs.len() - 1);
        let mut state = BrowserState::new();
        let mut front = None;
        for (index, saved) in snapshot.tabs.iter().enumerate() {
            let id = state.open_discarded(&saved.url, &saved.title, None);
            if let Some(tab) = state.tab_mut(id) {
                tab.pinned = saved.pinned;
                // A damaged value must not leave a page at 0% or NaN.
                tab.zoom = if saved.zoom.is_finite() && saved.zoom > 0.0 {
                    saved.zoom
                } else {
                    DEFAULT_ZOOM
                };
                // Internal pages have no web page to wait for.
                if index == active || is_internal_url(&saved.url) {
                    tab.lifecycle = TabLifecycle::Live;
                }
            }
            if index == active {
                front = Some(id);
            }
        }
        // `open_discarded` puts a tab among its own kind; the saved order already has the pinned
        // ones first, so nothing moved. Pin flags were set after, which can leave a pinned tab
        // behind unpinned ones only if the data was hand-edited: put them first.
        let mut order: Vec<_> = state.tabs.iter().map(|t| (t.pinned, t.id)).collect();
        order.sort_by_key(|(pinned, _)| !*pinned);
        for (index, (_, id)) in order.into_iter().enumerate() {
            state.move_tab(id, index);
        }
        if let Some(front) = front {
            state.activate(front);
        }
        Some(state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tab::TabId;

    fn saved(url: &str, pinned: bool) -> TabSnapshot {
        TabSnapshot {
            url: url.into(),
            title: format!("T {url}"),
            pinned,
            zoom: 1.0,
        }
    }

    fn urls(state: &BrowserState) -> Vec<&str> {
        state.tabs.iter().map(|t| t.url.as_str()).collect()
    }

    #[test]
    fn a_window_survives_a_save_and_a_restore() {
        let mut state = BrowserState::new();
        let a = state.open_tab("https://a.test/", None);
        let b = state.open_tab("https://b.test/", None);
        state.open_tab("https://c.test/", None);
        state.tab_mut(a).expect("a").title = "Alpha".into();
        state.tab_mut(b).expect("b").zoom = 1.5;
        state.set_pinned(a, true);
        state.activate(b);

        let snapshot = state.snapshot().expect("snapshot");
        assert_eq!(snapshot.active, 1);
        let json = SessionSnapshot::new(vec![snapshot]).to_json();
        let back = SessionSnapshot::from_json(&json).expect("parsed");
        let restored = BrowserState::from_snapshot(&back.windows[0]).expect("restored");

        assert_eq!(
            urls(&restored),
            ["https://a.test/", "https://b.test/", "https://c.test/"]
        );
        assert_eq!(restored.tabs[0].title, "Alpha");
        assert!(restored.tabs[0].pinned && !restored.tabs[1].pinned);
        assert_eq!(restored.tabs[1].zoom, 1.5);
        assert_eq!(
            restored.active_tab().map(|t| t.url.as_str()),
            Some("https://b.test/")
        );
    }

    #[test]
    fn only_the_front_tab_has_a_page() {
        let snapshot = WindowSnapshot {
            tabs: vec![
                saved("https://a.test/", false),
                saved("https://b.test/", false),
                saved("https://c.test/", false),
            ],
            active: 2,
        };
        let state = BrowserState::from_snapshot(&snapshot).expect("restored");
        let lifecycles: Vec<_> = state.tabs.iter().map(|t| t.lifecycle).collect();
        assert_eq!(
            lifecycles,
            [
                TabLifecycle::Discarded,
                TabLifecycle::Discarded,
                TabLifecycle::Live
            ]
        );
        assert_eq!(state.active, Some(state.tabs[2].id));
    }

    #[test]
    fn internal_pages_come_back_as_they_are() {
        let snapshot = WindowSnapshot {
            tabs: vec![
                saved("https://a.test/", false),
                saved("inkr://history", false),
            ],
            active: 0,
        };
        let state = BrowserState::from_snapshot(&snapshot).expect("restored");
        assert_eq!(state.tabs[1].lifecycle, TabLifecycle::Live);
        assert!(state.tabs[1].is_internal());
    }

    #[test]
    fn blank_tabs_are_not_saved_and_the_active_index_follows() {
        let mut state = BrowserState::new();
        state.open_tab(NEW_TAB_URL, None);
        state.open_tab("https://a.test/", None);
        state.open_tab(NEW_TAB_URL, None);
        let b = state.open_tab("https://b.test/", None);
        state.activate(b);
        let snapshot = state.snapshot().expect("snapshot");
        assert_eq!(snapshot.tabs.len(), 2);
        assert_eq!(snapshot.active, 1);
        // Only blank tabs: nothing to save.
        let mut blank = BrowserState::new();
        blank.open_tab(NEW_TAB_URL, None);
        assert_eq!(blank.snapshot(), None);
        assert_eq!(BrowserState::new().snapshot(), None);
    }

    #[test]
    fn a_blank_active_tab_leaves_the_front_to_the_nearest_saved_one() {
        let mut state = BrowserState::new();
        state.open_tab("https://a.test/", None);
        state.open_tab(NEW_TAB_URL, None); // active, not saved
        let snapshot = state.snapshot().expect("snapshot");
        assert_eq!((snapshot.tabs.len(), snapshot.active), (1, 0));
    }

    #[test]
    fn an_out_of_range_active_index_is_clamped_and_an_empty_window_is_nothing() {
        let snapshot = WindowSnapshot {
            tabs: vec![
                saved("https://a.test/", false),
                saved("https://b.test/", false),
            ],
            active: 99,
        };
        let state = BrowserState::from_snapshot(&snapshot).expect("restored");
        assert_eq!(
            state.active_tab().map(|t| t.url.as_str()),
            Some("https://b.test/")
        );
        assert!(BrowserState::from_snapshot(&WindowSnapshot {
            tabs: vec![],
            active: 0
        })
        .is_none());
    }

    #[test]
    fn pinned_tabs_are_put_first_even_if_the_data_is_out_of_order() {
        let snapshot = WindowSnapshot {
            tabs: vec![
                saved("https://a.test/", false),
                saved("https://b.test/", true),
                saved("https://c.test/", true),
            ],
            active: 0,
        };
        let state = BrowserState::from_snapshot(&snapshot).expect("restored");
        assert_eq!(
            urls(&state),
            ["https://b.test/", "https://c.test/", "https://a.test/"]
        );
        assert_eq!(
            state.active_tab().map(|t| t.url.as_str()),
            Some("https://a.test/")
        );
    }

    #[test]
    fn bad_zoom_values_fall_back_to_the_default() {
        for zoom in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let mut tab = saved("https://a.test/", false);
            tab.zoom = zoom;
            let state = BrowserState::from_snapshot(&WindowSnapshot {
                tabs: vec![tab],
                active: 0,
            })
            .expect("restored");
            assert_eq!(state.tabs[0].zoom, DEFAULT_ZOOM, "{zoom}");
        }
    }

    #[test]
    fn json_that_is_not_a_session_is_nothing() {
        assert!(SessionSnapshot::from_json("").is_none());
        assert!(SessionSnapshot::from_json("not json").is_none());
        assert!(SessionSnapshot::from_json("{}").is_none());
        assert!(SessionSnapshot::from_json(r#"{"version":1,"windows":[]}"#).is_none());
        assert!(SessionSnapshot::from_json(r#"{"version":1,"windows":[{"tabs":[]}]}"#).is_none());
        // From a newer version: not guessed at.
        assert!(SessionSnapshot::from_json(
            r#"{"version":99,"windows":[{"tabs":[{"url":"https://a.test/"}]}]}"#
        )
        .is_none());
    }

    #[test]
    fn missing_optional_fields_get_defaults_and_empty_windows_are_dropped() {
        let session = SessionSnapshot::from_json(
            r#"{"version":1,"windows":[{"tabs":[]},{"tabs":[{"url":"https://a.test/"}]}]}"#,
        )
        .expect("parsed");
        assert_eq!(session.windows.len(), 1);
        let tab = &session.windows[0].tabs[0];
        assert_eq!((tab.title.as_str(), tab.pinned, tab.zoom), ("", false, 1.0));
        assert_eq!(session.windows[0].active, 0);
    }

    #[test]
    fn ids_are_fresh_after_a_restore() {
        let snapshot = WindowSnapshot {
            tabs: vec![
                saved("https://a.test/", false),
                saved("https://b.test/", false),
            ],
            active: 0,
        };
        let mut state = BrowserState::from_snapshot(&snapshot).expect("restored");
        let new = state.open_tab("https://n.test/", None);
        assert!(state.tabs.iter().filter(|t| t.id == new).count() == 1);
        assert_eq!(new, TabId(2));
    }
}
