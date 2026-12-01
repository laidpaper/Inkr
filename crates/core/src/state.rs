use std::time::Instant;

use crate::{
    events::EngineEvent,
    tab::{ClosedTab, Tab, TabId},
};

/// URL of the page opened when the last tab is closed (a real new-tab page comes later).
pub const NEW_TAB_URL: &str = "about:blank";

/// How many closed tabs `reopen_closed` can bring back.
const CLOSED_STACK_LIMIT: usize = 25;

/// Tab model for one window. All operations are pure (no engine, no UI).
#[derive(Debug, Default)]
pub struct BrowserState {
    /// Display order.
    pub tabs: Vec<Tab>,
    pub active: Option<TabId>,
    /// Most recently closed last.
    pub closed_stack: Vec<ClosedTab>,
    next_id: u64,
}

impl BrowserState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn tab(&self, id: TabId) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn tab_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.active.and_then(|id| self.tab(id))
    }

    pub fn index_of(&self, id: TabId) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    /// Opens a tab and makes it active. It goes right after `after` if that tab exists,
    /// otherwise at the end.
    pub fn open_tab(&mut self, url: &str, after: Option<TabId>) -> TabId {
        let id = TabId(self.next_id);
        self.next_id += 1;
        let at = after
            .and_then(|a| self.index_of(a))
            .map_or(self.tabs.len(), |i| i + 1);
        self.tabs.insert(at, Tab::new(id, url.to_owned()));
        self.active = Some(id);
        id
    }

    /// Closes a tab and returns the tab that is active afterwards.
    ///
    /// If the closed tab was active, the tab to its right becomes active, else the one to its
    /// left. Closing the last tab opens a fresh new-tab page instead of leaving the window
    /// empty. Returns `None` (and changes nothing) if `id` is unknown.
    pub fn close_tab(&mut self, id: TabId) -> Option<TabId> {
        let index = self.index_of(id)?;
        let closed = self.tabs.remove(index);

        if closed.url != NEW_TAB_URL {
            self.closed_stack.push(ClosedTab {
                url: closed.url,
                title: closed.title,
                index,
            });
            if self.closed_stack.len() > CLOSED_STACK_LIMIT {
                self.closed_stack.remove(0);
            }
        }

        if self.tabs.is_empty() {
            return Some(self.open_tab(NEW_TAB_URL, None));
        }
        if self.active == Some(id) {
            // After `remove`, the old right neighbour sits at `index`.
            let next = index.min(self.tabs.len() - 1);
            self.active = Some(self.tabs[next].id);
        }
        self.active
    }

    pub fn activate(&mut self, id: TabId) -> bool {
        match self.tab_mut(id) {
            Some(tab) => {
                tab.last_active = Instant::now();
                self.active = Some(id);
                true
            }
            None => false,
        }
    }

    /// Next tab, wrapping around.
    pub fn activate_next(&mut self) -> Option<TabId> {
        self.activate_relative(1)
    }

    /// Previous tab, wrapping around.
    pub fn activate_prev(&mut self) -> Option<TabId> {
        self.activate_relative(-1)
    }

    fn activate_relative(&mut self, step: isize) -> Option<TabId> {
        let len = self.tabs.len() as isize;
        let current = self.active.and_then(|id| self.index_of(id))? as isize;
        let id = self.tabs[(current + step).rem_euclid(len) as usize].id;
        self.activate(id);
        Some(id)
    }

    /// Activates the tab at zero-based `index`. Out of range does nothing.
    pub fn activate_index(&mut self, index: usize) -> Option<TabId> {
        let id = self.tabs.get(index)?.id;
        self.activate(id);
        Some(id)
    }

    /// Activates the last tab (Ctrl+9).
    pub fn activate_last(&mut self) -> Option<TabId> {
        self.activate_index(self.tabs.len().checked_sub(1)?)
    }

    /// Moves a tab to `to_index` (clamped to the last position). Returns false if unknown.
    pub fn move_tab(&mut self, id: TabId, to_index: usize) -> bool {
        let Some(from) = self.index_of(id) else {
            return false;
        };
        let tab = self.tabs.remove(from);
        self.tabs.insert(to_index.min(self.tabs.len()), tab);
        true
    }

    /// Reopens the most recently closed tab at its old position and activates it.
    pub fn reopen_closed(&mut self) -> Option<TabId> {
        let closed = self.closed_stack.pop()?;
        let id = TabId(self.next_id);
        self.next_id += 1;
        let mut tab = Tab::new(id, closed.url);
        tab.title = closed.title;
        self.tabs.insert(closed.index.min(self.tabs.len()), tab);
        self.active = Some(id);
        Some(id)
    }

    /// Applies an engine event to the tab it belongs to. Events for a tab that no longer exists
    /// (it was closed while the event was in flight) are ignored.
    pub fn apply(&mut self, tab: TabId, event: &EngineEvent) {
        let Some(tab) = self.tab_mut(tab) else {
            return;
        };
        match event {
            // For a "view-source:" page the engine reports the address without the prefix; keep
            // ours, so the address bar and reopen-closed-tab stay on the source view.
            EngineEvent::UrlChanged(url) => {
                if tab.url.strip_prefix("view-source:") != Some(url.as_str()) {
                    tab.url.clone_from(url);
                }
            }
            EngineEvent::TitleChanged(title) => tab.title.clone_from(title),
            EngineEvent::LoadingChanged { loading, .. } => {
                tab.loading = *loading;
                if *loading {
                    // A navigation (including the reload that recovers a crashed page) started.
                    tab.crashed = false;
                }
            }
            EngineEvent::HistoryChanged {
                can_go_back,
                can_go_forward,
            } => {
                tab.can_go_back = *can_go_back;
                tab.can_go_forward = *can_go_forward;
            }
            // Empty bytes mean the page has no favicon (or it could not be fetched): clear it.
            EngineEvent::FaviconChanged(png) => {
                tab.favicon = (!png.is_empty()).then(|| png.clone());
            }
            EngineEvent::ProcessFailed { .. } => {
                tab.crashed = true;
                tab.loading = false;
            }
            EngineEvent::ZoomChanged(factor) => tab.zoom = *factor,
            // Handled by the app, which owns the pages and windows.
            EngineEvent::NewWindowRequested { .. }
            | EngineEvent::CloseRequested
            | EngineEvent::FindResult { .. }
            | EngineEvent::FullscreenChanged(_)
            | EngineEvent::EscapePressed
            | EngineEvent::PageFocused
            | EngineEvent::Shortcut(_)
            | EngineEvent::Failed(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    /// Opens tabs "a", "b", … in order; returns the state and their ids.
    fn with_tabs(n: usize) -> (BrowserState, Vec<TabId>) {
        let mut s = BrowserState::new();
        let ids = (0..n)
            .map(|i| s.open_tab(&format!("https://{}.test", (b'a' + i as u8) as char), None))
            .collect();
        (s, ids)
    }

    fn urls(s: &BrowserState) -> Vec<&str> {
        s.tabs.iter().map(|t| t.url.as_str()).collect()
    }

    #[test]
    fn open_tab_placement_and_activation() {
        // (existing tabs, `after` index, expected order of new tab "z" among a,b,c)
        let cases = [
            (None, vec!["a", "b", "c", "z"]),
            (Some(0), vec!["a", "z", "b", "c"]),
            (Some(1), vec!["a", "b", "z", "c"]),
            (Some(2), vec!["a", "b", "c", "z"]),
        ];
        for (after, expected) in cases {
            let (mut s, ids) = with_tabs(3);
            let z = s.open_tab("https://z.test", after.map(|i| ids[i]));
            let got: Vec<_> = urls(&s)
                .iter()
                .map(|u| u.trim_start_matches("https://").trim_end_matches(".test"))
                .collect();
            assert_eq!(got, expected, "after={after:?}");
            assert_eq!(s.active, Some(z), "new tab becomes active");
        }
    }

    #[test]
    fn open_tab_after_unknown_id_appends() {
        let (mut s, _) = with_tabs(2);
        s.open_tab("https://z.test", Some(TabId(999)));
        assert_eq!(
            s.tabs.last().map(|t| t.url.as_str()),
            Some("https://z.test")
        );
    }

    #[test]
    fn tab_ids_are_never_reused() {
        let (mut s, ids) = with_tabs(2);
        s.close_tab(ids[1]);
        let new = s.open_tab("https://n.test", None);
        assert!(ids.iter().all(|&id| id != new));
    }

    #[test]
    fn close_active_tab_picks_right_then_left() {
        // (tab count, index to activate then close, expected new active index in remaining tabs)
        let cases = [(3, 0, 0), (3, 1, 1), (3, 2, 1), (2, 1, 0), (2, 0, 0)];
        for (n, close_idx, expect_idx) in cases {
            let (mut s, ids) = with_tabs(n);
            s.activate(ids[close_idx]);
            let new_active = s.close_tab(ids[close_idx]);
            assert_eq!(s.tabs.len(), n - 1);
            assert_eq!(
                new_active,
                Some(s.tabs[expect_idx].id),
                "n={n} close={close_idx}"
            );
            assert_eq!(s.active, new_active);
        }
    }

    #[test]
    fn close_inactive_tab_keeps_active() {
        let (mut s, ids) = with_tabs(3);
        s.activate(ids[2]);
        assert_eq!(s.close_tab(ids[0]), Some(ids[2]));
        assert_eq!(s.active, Some(ids[2]));
    }

    #[test]
    fn close_unknown_tab_is_noop() {
        let (mut s, _) = with_tabs(2);
        assert_eq!(s.close_tab(TabId(999)), None);
        assert_eq!(s.tabs.len(), 2);
        assert!(s.closed_stack.is_empty());
    }

    #[test]
    fn closing_last_tab_opens_new_tab_page() {
        let (mut s, ids) = with_tabs(1);
        let new = s.close_tab(ids[0]).expect("replacement tab");
        assert_ne!(new, ids[0]);
        assert_eq!(s.tabs.len(), 1);
        assert_eq!(s.tabs[0].url, NEW_TAB_URL);
        assert_eq!(s.active, Some(new));
    }

    #[test]
    fn closing_new_tab_page_is_not_remembered() {
        let mut s = BrowserState::new();
        let t = s.open_tab(NEW_TAB_URL, None);
        s.open_tab("https://a.test", None);
        s.close_tab(t);
        assert!(s.closed_stack.is_empty());
        assert_eq!(s.reopen_closed(), None);
    }

    #[test]
    fn activate_known_and_unknown() {
        let (mut s, ids) = with_tabs(3);
        assert!(s.activate(ids[0]));
        assert_eq!(s.active, Some(ids[0]));
        assert!(!s.activate(TabId(999)));
        assert_eq!(s.active, Some(ids[0]));
    }

    #[test]
    fn next_and_prev_wrap_around() {
        // (start index, next expected index, prev expected index) over 3 tabs
        let cases = [(0, 1, 2), (1, 2, 0), (2, 0, 1)];
        for (start, next, prev) in cases {
            let (mut s, ids) = with_tabs(3);
            s.activate(ids[start]);
            assert_eq!(s.activate_next(), Some(ids[next]), "next from {start}");
            s.activate(ids[start]);
            assert_eq!(s.activate_prev(), Some(ids[prev]), "prev from {start}");
        }
    }

    #[test]
    fn next_on_single_tab_stays_and_on_empty_is_none() {
        let (mut s, ids) = with_tabs(1);
        assert_eq!(s.activate_next(), Some(ids[0]));
        assert_eq!(BrowserState::new().activate_next(), None);
        assert_eq!(BrowserState::new().activate_prev(), None);
    }

    #[test]
    fn activate_by_index_and_last() {
        let (mut s, ids) = with_tabs(3);
        assert_eq!(s.activate_index(1), Some(ids[1]));
        assert_eq!(s.activate_index(3), None);
        assert_eq!(s.active, Some(ids[1]), "out of range leaves active alone");
        assert_eq!(s.activate_last(), Some(ids[2]));
        assert_eq!(BrowserState::new().activate_last(), None);
    }

    #[test]
    fn move_tab_cases() {
        // (from, to, expected order)
        let cases = [
            (0, 2, "bca"),
            (2, 0, "cab"),
            (1, 1, "abc"),
            (0, 99, "bca"), // clamped to the end
            (2, 1, "acb"),
        ];
        for (from, to, expected) in cases {
            let (mut s, ids) = with_tabs(3);
            assert!(s.move_tab(ids[from], to));
            let got: String = s
                .tabs
                .iter()
                .map(|t| t.url.chars().nth(8).unwrap_or('?'))
                .collect();
            assert_eq!(got, expected, "move {from} -> {to}");
        }
        let (mut s, _) = with_tabs(2);
        assert!(!s.move_tab(TabId(999), 0));
    }

    #[test]
    fn move_tab_does_not_change_active() {
        let (mut s, ids) = with_tabs(3);
        s.activate(ids[1]);
        s.move_tab(ids[1], 0);
        assert_eq!(s.active, Some(ids[1]));
    }

    #[test]
    fn reopen_restores_position_title_and_activates() {
        let (mut s, ids) = with_tabs(3);
        s.tab_mut(ids[1]).expect("tab").title = "Bee".into();
        s.close_tab(ids[1]);
        assert_eq!(urls(&s), ["https://a.test", "https://c.test"]);

        let back = s.reopen_closed().expect("reopened");
        assert_eq!(
            urls(&s),
            ["https://a.test", "https://b.test", "https://c.test"]
        );
        assert_eq!(s.active, Some(back));
        assert_eq!(s.tab(back).map(|t| t.title.as_str()), Some("Bee"));
        assert_eq!(s.reopen_closed(), None, "stack is empty again");
    }

    #[test]
    fn reopen_is_last_in_first_out_and_clamps_index() {
        let (mut s, ids) = with_tabs(3);
        s.close_tab(ids[2]); // index 2
        s.close_tab(ids[0]); // index 0
        s.close_tab(ids[1]); // last remaining -> replaced by new tab page
        let first = s.reopen_closed().expect("b");
        assert_eq!(s.tab(first).map(|t| t.url.as_str()), Some("https://b.test"));
        let second = s.reopen_closed().expect("a");
        assert_eq!(
            s.tab(second).map(|t| t.url.as_str()),
            Some("https://a.test")
        );
        let third = s.reopen_closed().expect("c, index clamped");
        assert_eq!(s.tab(third).map(|t| t.url.as_str()), Some("https://c.test"));
    }

    #[test]
    fn closed_stack_is_capped() {
        let mut s = BrowserState::new();
        for i in 0..(CLOSED_STACK_LIMIT + 5) {
            let id = s.open_tab(&format!("https://{i}.test"), None);
            s.open_tab("https://keep.test", None);
            s.close_tab(id);
        }
        assert_eq!(s.closed_stack.len(), CLOSED_STACK_LIMIT);
        // Oldest entries were dropped.
        assert_eq!(s.closed_stack[0].url, "https://5.test");
    }

    fn loading(loading: bool) -> EngineEvent {
        EngineEvent::LoadingChanged {
            loading,
            success: None,
            http_status: None,
        }
    }

    #[test]
    fn apply_updates_only_the_tagged_tab_even_when_it_is_not_active() {
        let (mut s, ids) = with_tabs(2);
        s.activate(ids[0]);
        // Events for the background tab must not touch the active one.
        s.apply(ids[1], &EngineEvent::TitleChanged("Hello".into()));
        s.apply(ids[1], &loading(true));
        assert_eq!(s.tab(ids[1]).map(|t| t.title.as_str()), Some("Hello"));
        assert_eq!(s.tab(ids[1]).map(|t| t.loading), Some(true));
        assert_eq!(s.tab(ids[0]).map(|t| t.title.as_str()), Some(""));
        assert_eq!(s.tab(ids[0]).map(|t| t.loading), Some(false));
    }

    #[test]
    fn apply_url_and_history_events() {
        let (mut s, ids) = with_tabs(2);
        s.apply(
            ids[1],
            &EngineEvent::UrlChanged("https://new.test/x".into()),
        );
        s.apply(
            ids[1],
            &EngineEvent::HistoryChanged {
                can_go_back: true,
                can_go_forward: false,
            },
        );
        let t = s.tab(ids[1]).expect("tab");
        assert_eq!(t.url, "https://new.test/x");
        assert!(t.can_go_back && !t.can_go_forward);
        let other = s.tab(ids[0]).expect("tab");
        assert_eq!(other.url, "https://a.test");
        assert!(!other.can_go_back);
        // Events with no state effect leave the tab untouched.
        s.apply(ids[1], &EngineEvent::PageFocused);
        s.apply(ids[1], &EngineEvent::FullscreenChanged(true));
        assert_eq!(
            s.tab(ids[1]).map(|t| t.url.as_str()),
            Some("https://new.test/x")
        );
    }

    #[test]
    fn a_source_view_keeps_its_prefix() {
        let mut s = BrowserState::new();
        let id = s.open_tab("view-source:https://a.test/", None);
        let report = |url: &str| EngineEvent::UrlChanged(url.into());
        s.apply(id, &report("https://a.test/"));
        let url = |s: &BrowserState| s.tab(id).map(|t| t.url.clone()).unwrap_or_default();
        assert_eq!(url(&s), "view-source:https://a.test/");
        // Going somewhere else replaces it.
        s.apply(id, &report("https://b.test/"));
        assert_eq!(url(&s), "https://b.test/");
    }

    #[test]
    fn apply_zoom_is_per_tab() {
        let (mut s, ids) = with_tabs(2);
        s.apply(ids[1], &EngineEvent::ZoomChanged(1.25));
        assert_eq!(s.tab(ids[1]).map(|t| t.zoom), Some(1.25));
        assert_eq!(s.tab(ids[0]).map(|t| t.zoom), Some(1.0));
    }

    #[test]
    fn apply_favicon() {
        let (mut s, ids) = with_tabs(2);
        let png: Arc<[u8]> = Arc::from(vec![1u8, 2, 3]);
        s.apply(ids[0], &EngineEvent::FaviconChanged(png.clone()));
        assert_eq!(s.tab(ids[0]).and_then(|t| t.favicon.clone()), Some(png));
        assert!(s.tab(ids[1]).is_some_and(|t| t.favicon.is_none()));
        // A page without a favicon reports empty bytes, which clears the previous one.
        s.apply(ids[0], &EngineEvent::FaviconChanged(Arc::from(Vec::new())));
        assert!(s.tab(ids[0]).is_some_and(|t| t.favicon.is_none()));
    }

    #[test]
    fn crash_marks_the_tab_and_a_new_navigation_clears_it() {
        let (mut s, ids) = with_tabs(2);
        s.apply(ids[0], &loading(true));
        s.apply(
            ids[0],
            &EngineEvent::ProcessFailed {
                kind: "RenderProcessExited".into(),
            },
        );
        let t = s.tab(ids[0]).expect("tab");
        assert!(t.crashed && !t.loading, "crashed tabs stop loading");
        assert!(
            s.tab(ids[1]).is_some_and(|t| !t.crashed),
            "other tabs unaffected"
        );
        // Reload (what the crash page's button does) starts a navigation.
        s.apply(ids[0], &loading(true));
        assert!(s.tab(ids[0]).is_some_and(|t| !t.crashed));
    }

    #[test]
    fn events_for_a_closed_tab_are_ignored() {
        let (mut s, ids) = with_tabs(2);
        s.close_tab(ids[1]);
        s.apply(ids[1], &EngineEvent::TitleChanged("late".into()));
        s.apply(ids[1], &EngineEvent::UrlChanged("https://late.test".into()));
        assert_eq!(s.tabs.len(), 1);
        assert_eq!(s.tab(ids[0]).map(|t| t.title.as_str()), Some(""));
    }

    #[test]
    fn apply_with_no_tabs_is_noop() {
        let mut s = BrowserState::new();
        s.apply(TabId(0), &EngineEvent::TitleChanged("x".into()));
        s.apply(TabId(0), &EngineEvent::Failed("boom".into()));
        assert!(s.tabs.is_empty());
    }
}
