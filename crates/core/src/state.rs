use std::time::Instant;

use crate::{
    events::EngineEvent,
    tab::{ClosedTab, Tab, TabId, TabLifecycle},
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

    /// How many tabs are pinned. They always come first.
    pub fn pinned_count(&self) -> usize {
        self.tabs.iter().filter(|t| t.pinned).count()
    }

    /// The nearest position to `index` where a tab of this kind may go, in a strip that does not
    /// currently contain it: pinned tabs among the pinned ones, others after them.
    fn slot_for(&self, pinned: bool, index: usize) -> usize {
        let boundary = self.pinned_count();
        if pinned {
            index.min(boundary)
        } else {
            index.clamp(boundary, self.tabs.len())
        }
    }

    fn next_tab_id(&mut self) -> TabId {
        let id = TabId(self.next_id);
        self.next_id += 1;
        id
    }

    /// Opens a tab and makes it active. It goes right after `after` if that tab exists,
    /// otherwise at the end, but never among the pinned tabs.
    pub fn open_tab(&mut self, url: &str, after: Option<TabId>) -> TabId {
        let id = self.next_tab_id();
        let at = after
            .and_then(|a| self.index_of(a))
            .map_or(self.tabs.len(), |i| i + 1);
        let at = self.slot_for(false, at);
        self.tabs.insert(at, Tab::new(id, url.to_owned()));
        self.make_active(id);
        id
    }

    /// Adds a tab that has no page yet (a restored one): only its address and title are known. It
    /// is not activated and costs nothing until it is.
    pub fn open_discarded(&mut self, url: &str, title: &str, after: Option<TabId>) -> TabId {
        let id = self.next_tab_id();
        let at = after
            .and_then(|a| self.index_of(a))
            .map_or(self.tabs.len(), |i| i + 1);
        let at = self.slot_for(false, at);
        let mut tab = Tab::new(id, url.to_owned());
        tab.title = title.to_owned();
        tab.lifecycle = TabLifecycle::Discarded;
        self.tabs.insert(at, tab);
        id
    }

    /// Gives a discarded tab a page again (it was activated). Returns whether it was discarded.
    pub fn wake(&mut self, id: TabId) -> bool {
        match self.tab_mut(id) {
            Some(tab) if tab.lifecycle == TabLifecycle::Discarded => {
                tab.lifecycle = TabLifecycle::Live;
                true
            }
            _ => false,
        }
    }

    /// Drops the page of a background tab, keeping what is shown of it (address, title, icon).
    pub fn discard(&mut self, id: TabId) {
        if self.active == Some(id) {
            return;
        }
        if let Some(tab) = self.tab_mut(id) {
            tab.lifecycle = TabLifecycle::Discarded;
            tab.loading = false;
            tab.audible = false;
            tab.can_go_back = false;
            tab.can_go_forward = false;
        }
    }

    /// Opens a tab behind the current one: after its `opener` and the tabs already opened from
    /// it, so several links keep their order. The active tab does not change.
    pub fn open_background(&mut self, url: &str, opener: TabId) -> TabId {
        let id = self.next_tab_id();
        let at = self.index_of(opener).map_or(self.tabs.len(), |index| {
            let siblings = self.tabs[index + 1..]
                .iter()
                .take_while(|t| t.opener == Some(opener))
                .count();
            index + 1 + siblings
        });
        let at = self.slot_for(false, at);
        let mut tab = Tab::new(id, url.to_owned());
        tab.opener = Some(opener);
        self.tabs.insert(at, tab);
        id
    }

    /// Opens a copy of a tab right after it (pinned if it is) and makes the copy active.
    pub fn duplicate(&mut self, id: TabId) -> Option<TabId> {
        let index = self.index_of(id)?;
        let original = &self.tabs[index];
        let (url, title, pinned) = (
            original.url.clone(),
            original.title.clone(),
            original.pinned,
        );
        let new = self.next_tab_id();
        let mut tab = Tab::new(new, url);
        tab.title = title;
        tab.pinned = pinned;
        self.tabs.insert(index + 1, tab);
        self.make_active(new);
        Some(new)
    }

    /// Pins a tab (to the end of the pinned group) or unpins it (to the start of the others).
    /// Returns false if nothing changed.
    pub fn set_pinned(&mut self, id: TabId, pinned: bool) -> bool {
        let Some(index) = self.index_of(id) else {
            return false;
        };
        if self.tabs[index].pinned == pinned {
            return false;
        }
        let mut tab = self.tabs.remove(index);
        tab.pinned = pinned;
        // The boundary between the groups is where both kinds of newcomer go.
        let at = self.pinned_count();
        self.tabs.insert(at, tab);
        true
    }

    /// The unpinned tabs that "Close other tabs" would close.
    pub fn others_of(&self, id: TabId) -> Vec<TabId> {
        self.tabs
            .iter()
            .filter(|t| t.id != id && !t.pinned)
            .map(|t| t.id)
            .collect()
    }

    /// The unpinned tabs that "Close tabs to the right" would close.
    pub fn right_of(&self, id: TabId) -> Vec<TabId> {
        let Some(index) = self.index_of(id) else {
            return Vec::new();
        };
        self.tabs[index + 1..]
            .iter()
            .filter(|t| !t.pinned)
            .map(|t| t.id)
            .collect()
    }

    /// Closes several tabs at once, keeping `keep` open and making it active if the active tab was
    /// among them. Closed right to left, so reopening them one by one restores the order.
    pub fn close_many(&mut self, ids: &[TabId], keep: TabId) {
        if self.index_of(keep).is_none() {
            return;
        }
        if self.active.is_some_and(|a| ids.contains(&a)) {
            self.activate(keep);
        }
        for &id in ids.iter().rev() {
            if id != keep {
                self.close_tab(id);
            }
        }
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
                pinned: closed.pinned,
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
            let id = self.tabs[next].id;
            self.make_active(id);
        }
        self.active
    }

    pub fn activate(&mut self, id: TabId) -> bool {
        if self.tab(id).is_none() {
            return false;
        }
        self.make_active(id);
        true
    }

    /// Makes `id` the active tab, noting when the previous one went to the background: the
    /// lifecycle manager counts how long a tab has been hidden from that.
    fn make_active(&mut self, id: TabId) {
        let now = Instant::now();
        if let Some(previous) = self.active.filter(|p| *p != id) {
            if let Some(tab) = self.tab_mut(previous) {
                tab.last_active = now;
            }
        }
        if let Some(tab) = self.tab_mut(id) {
            tab.last_active = now;
        }
        self.active = Some(id);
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

    /// Moves a tab to `to_index`, clamped to its own group (pinned or not). Returns whether the
    /// order changed.
    pub fn move_tab(&mut self, id: TabId, to_index: usize) -> bool {
        let Some(from) = self.index_of(id) else {
            return false;
        };
        let tab = self.tabs.remove(from);
        let to = self.slot_for(tab.pinned, to_index);
        self.tabs.insert(to, tab);
        to != from
    }

    /// Reopens the most recently closed tab at its old position and activates it.
    pub fn reopen_closed(&mut self) -> Option<TabId> {
        let closed = self.closed_stack.pop()?;
        let id = self.next_tab_id();
        let mut tab = Tab::new(id, closed.url);
        tab.title = closed.title;
        tab.pinned = closed.pinned;
        let at = self.slot_for(closed.pinned, closed.index);
        self.tabs.insert(at, tab);
        self.make_active(id);
        Some(id)
    }

    /// Applies an engine event to the tab it belongs to. Events for a tab that no longer exists
    /// (it was closed while the event was in flight) are ignored.
    /// Drops what Ctrl+Shift+T could bring back (the history was cleared).
    pub fn forget_closed_tabs(&mut self) {
        self.closed_stack.clear();
    }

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
            // Only a page that has one can be suspended or resumed.
            EngineEvent::Suspended(on) => match (tab.lifecycle, *on) {
                (TabLifecycle::Live, true) => tab.lifecycle = TabLifecycle::Suspended,
                (TabLifecycle::Suspended, false) => tab.lifecycle = TabLifecycle::Live,
                _ => {}
            },
            EngineEvent::AudibleChanged(audible) => tab.audible = *audible,
            EngineEvent::MutedChanged(muted) => tab.muted = *muted,
            EngineEvent::ZoomChanged(factor) => tab.zoom = *factor,
            EngineEvent::BlockedCountChanged(count) => tab.blocked = *count,
            // Handled by the app, which owns the pages and windows.
            EngineEvent::GpuProcessExited
            | EngineEvent::NewWindowRequested { .. }
            | EngineEvent::Download { .. }
            | EngineEvent::PermissionRequested { .. }
            | EngineEvent::CertificateError { .. }
            | EngineEvent::AuthRequested { .. }
            | EngineEvent::BrowsingDataCleared { .. }
            | EngineEvent::ModulesRead(_)
            | EngineEvent::Extensions(_)
            | EngineEvent::CloseRequested
            | EngineEvent::OpenLinkInNewTab(_)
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
            assert_eq!(
                s.move_tab(ids[from], to),
                expected != "abc",
                "{from} -> {to}"
            );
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

    /// The tabs as letters, pinned ones in capitals.
    fn strip(s: &BrowserState) -> String {
        s.tabs
            .iter()
            .map(|t| {
                let c = t.url.chars().nth(8).unwrap_or('?');
                if t.pinned {
                    c.to_ascii_uppercase()
                } else {
                    c
                }
            })
            .collect()
    }

    #[test]
    fn pinning_moves_a_tab_to_the_boundary() {
        // (pin in this order, then unpin these, expected strip)
        let cases: [(&[usize], &[usize], &str); 5] = [
            (&[2], &[], "Cabd"),
            (&[2, 0], &[], "CAbd"),
            (&[0], &[0], "abcd"),
            (&[1, 3], &[1], "Dbac"),
            (&[1, 1], &[], "Bacd"),
        ];
        for (pin, unpin, expected) in cases {
            let (mut s, ids) = with_tabs(4);
            for &i in pin {
                s.set_pinned(ids[i], true);
            }
            for &i in unpin {
                s.set_pinned(ids[i], false);
            }
            assert_eq!(strip(&s), expected, "pin {pin:?} unpin {unpin:?}");
        }
    }

    #[test]
    fn nothing_moves_across_the_pinned_boundary() {
        let (mut s, ids) = with_tabs(4);
        s.set_pinned(ids[0], true);
        s.set_pinned(ids[1], true);
        assert!(!s.move_tab(ids[2], 0), "already first of the unpinned");
        assert!(s.move_tab(ids[3], 0));
        assert_eq!(strip(&s), "ABdc");
        assert!(s.move_tab(ids[0], 3));
        assert_eq!(strip(&s), "BAdc");
        // A new tab asked for after a pinned one goes after all of them.
        s.open_tab("https://n.test", Some(ids[1]));
        assert_eq!(strip(&s), "BAndc");
    }

    #[test]
    fn reopening_a_pinned_tab_pins_it_again_among_the_pinned() {
        let (mut s, ids) = with_tabs(4);
        s.set_pinned(ids[0], true);
        s.set_pinned(ids[1], true);
        s.close_tab(ids[1]);
        s.reopen_closed();
        assert_eq!(strip(&s), "ABcd");
        // An unpinned tab remembered at position 0 cannot return among the pinned.
        let (mut s, ids) = with_tabs(3);
        s.close_tab(ids[0]);
        s.set_pinned(ids[2], true);
        s.reopen_closed();
        assert_eq!(strip(&s), "Cab");
    }

    #[test]
    fn background_tabs_queue_up_after_their_opener() {
        let (mut s, ids) = with_tabs(3);
        s.activate(ids[0]);
        s.open_background("https://x.test", ids[0]);
        s.open_background("https://y.test", ids[0]);
        assert_eq!(strip(&s), "axybc");
        assert_eq!(s.active, Some(ids[0]), "stays where you were");
        // From a pinned tab: after the pinned group.
        s.set_pinned(ids[0], true);
        s.set_pinned(ids[1], true);
        s.open_background("https://z.test", ids[0]);
        assert_eq!(strip(&s), "ABzxyc");
    }

    #[test]
    fn duplicate_goes_next_to_the_original() {
        let (mut s, ids) = with_tabs(3);
        s.set_pinned(ids[0], true);
        s.tab_mut(ids[1]).expect("tab").title = "Bee".into();
        let copy = s.duplicate(ids[1]).expect("copy");
        assert_eq!(strip(&s), "Abbc");
        assert_eq!(s.active, Some(copy));
        assert_eq!(s.tab(copy).map(|t| t.title.as_str()), Some("Bee"));
        s.duplicate(ids[0]);
        assert_eq!(strip(&s), "AAbbc");
        assert_eq!(s.duplicate(TabId(999)), None);
    }

    #[test]
    fn close_others_and_to_the_right_spare_pinned_tabs() {
        let (mut s, ids) = with_tabs(5);
        s.set_pinned(ids[0], true);
        assert_eq!(s.others_of(ids[2]), [ids[1], ids[3], ids[4]]);
        assert_eq!(s.right_of(ids[2]), [ids[3], ids[4]]);
        assert_eq!(s.right_of(ids[0]), [ids[1], ids[2], ids[3], ids[4]]);
        assert!(s.right_of(ids[4]).is_empty());

        s.activate(ids[4]);
        let others = s.others_of(ids[2]);
        s.close_many(&others, ids[2]);
        assert_eq!(strip(&s), "Ac");
        assert_eq!(s.active, Some(ids[2]), "the kept tab takes over");
        // Reopening one by one brings back the original order.
        for _ in 0..3 {
            s.reopen_closed();
        }
        assert_eq!(strip(&s), "Abcde");
    }

    #[test]
    fn close_many_leaves_an_unaffected_active_tab() {
        let (mut s, ids) = with_tabs(4);
        s.activate(ids[0]);
        s.close_many(&s.right_of(ids[1]), ids[1]);
        assert_eq!(strip(&s), "ab");
        assert_eq!(s.active, Some(ids[0]));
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
    fn a_tab_is_stamped_when_it_goes_to_the_background() {
        let (mut s, ids) = with_tabs(2);
        let long_ago = Instant::now() - std::time::Duration::from_millis(1);
        for tab in &mut s.tabs {
            tab.last_active = long_ago;
        }
        // Tab 1 is in front; switching to tab 0 stamps both.
        s.activate(ids[0]);
        assert!(s.tab(ids[1]).is_some_and(|t| t.last_active > long_ago));
        assert!(s.tab(ids[0]).is_some_and(|t| t.last_active > long_ago));
        // Opening a tab stamps the one it hides.
        for tab in &mut s.tabs {
            tab.last_active = long_ago;
        }
        s.open_tab("https://n.test", None);
        assert!(s.tab(ids[0]).is_some_and(|t| t.last_active > long_ago));
        assert!(s.tab(ids[1]).is_some_and(|t| t.last_active == long_ago));
    }

    #[test]
    fn discarded_tabs_keep_what_is_shown_and_wake_up_on_activation() {
        let mut s = BrowserState::new();
        let a = s.open_tab("https://a.test", None);
        let b = s.open_discarded("https://b.test", "Bee", Some(a));
        assert_eq!(s.active, Some(a), "restoring does not switch tabs");
        let tab = s.tab(b).expect("tab");
        assert_eq!(
            (tab.lifecycle, tab.title.as_str()),
            (TabLifecycle::Discarded, "Bee")
        );
        assert_eq!(s.index_of(b), Some(1));
        // The front tab cannot be discarded; a background one can, and keeps its address.
        s.discard(a);
        assert_eq!(s.tab(a).map(|t| t.lifecycle), Some(TabLifecycle::Live));
        s.activate(b);
        assert!(!s.wake(a), "a live tab is not woken");
        s.discard(a);
        s.tab_mut(a).expect("tab").audible = true;
        s.discard(a);
        let tab = s.tab(a).expect("tab");
        assert_eq!(tab.lifecycle, TabLifecycle::Discarded);
        assert!(!tab.audible && tab.url == "https://a.test");
    }

    #[test]
    fn suspending_follows_the_engine_and_only_for_pages_that_exist() {
        let (mut s, ids) = with_tabs(1);
        s.apply(ids[0], &EngineEvent::Suspended(true));
        assert_eq!(
            s.tab(ids[0]).map(|t| t.lifecycle),
            Some(TabLifecycle::Suspended)
        );
        s.apply(ids[0], &EngineEvent::Suspended(false));
        assert_eq!(s.tab(ids[0]).map(|t| t.lifecycle), Some(TabLifecycle::Live));
        // A late event for a page that was discarded in the meantime changes nothing.
        s.tab_mut(ids[0]).expect("tab").lifecycle = TabLifecycle::Discarded;
        s.apply(ids[0], &EngineEvent::Suspended(true));
        assert_eq!(
            s.tab(ids[0]).map(|t| t.lifecycle),
            Some(TabLifecycle::Discarded)
        );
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
