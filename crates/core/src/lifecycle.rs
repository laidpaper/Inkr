//! Which background tabs to suspend or discard, and when (plan/phases/P4-performance.md).
//!
//! ```text
//!             activate                     hidden > 30 s              hidden > 15 min
//!  (new) ──▶  Live(visible) ◀──────▶ Live(hidden) ──────────▶ Suspended ──────────▶ Discarded
//! ```
//!
//! [`plan`] is a pure function of the tabs and the clock, so the rules are tested without a browser.

use std::time::{Duration, Instant};

use crate::tab::{Tab, TabId, TabLifecycle};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Policy {
    /// A hidden tab is suspended after this long.
    pub suspend_after: Duration,
    /// A hidden tab loses its page entirely after this long.
    pub discard_after: Duration,
    /// More tabs than this with a page (live or suspended): the least recently used are discarded.
    pub max_live: usize,
    /// Pinned tabs are never suspended or discarded.
    pub keep_pinned: bool,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            suspend_after: Duration::from_secs(30),
            discard_after: Duration::from_secs(15 * 60),
            max_live: 10,
            keep_pinned: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    Suspend,
    Discard,
}

/// Whether a tab may be touched at all. Never the active one, one playing sound, one that is
/// loading or crashed (its page is busy or already unusable), one with a download or a
/// question under way, nor a pinned one if the policy says so.
fn eligible(tab: &Tab, active: Option<TabId>, policy: &Policy) -> bool {
    let protected = active == Some(tab.id)
        || tab.audible
        || tab.loading
        || tab.crashed
        || tab.busy
        || tab.is_internal()
        || (policy.keep_pinned && tab.pinned);
    !protected
}

/// The transitions to apply now, oldest-neglected first. `last_active` of a tab is when it was last
/// in front, so `now - last_active` is how long it has been hidden.
pub fn plan(
    tabs: &[Tab],
    active: Option<TabId>,
    now: Instant,
    policy: &Policy,
) -> Vec<(TabId, Transition)> {
    let hidden_for = |tab: &Tab| now.saturating_duration_since(tab.last_active);
    let mut out: Vec<(TabId, Transition)> = Vec::new();
    let mut discarded: Vec<TabId> = Vec::new();

    // Too old: discard.
    for tab in tabs.iter().filter(|t| eligible(t, active, policy)) {
        if tab.lifecycle != TabLifecycle::Discarded && hidden_for(tab) >= policy.discard_after {
            discarded.push(tab.id);
        }
    }

    // Too many pages: discard the least recently used of the rest, never the active one.
    let with_page = |t: &&Tab| t.lifecycle != TabLifecycle::Discarded && !discarded.contains(&t.id);
    let count = tabs.iter().filter(with_page).count();
    if count > policy.max_live {
        let mut lru: Vec<&Tab> = tabs
            .iter()
            .filter(with_page)
            .filter(|t| eligible(t, active, policy))
            .collect();
        lru.sort_by_key(|t| t.last_active);
        discarded.extend(lru.iter().take(count - policy.max_live).map(|t| t.id));
    }

    // Hidden a while: suspend (what is about to be discarded needs no suspending first).
    for tab in tabs.iter().filter(|t| eligible(t, active, policy)) {
        if discarded.contains(&tab.id) {
            continue;
        }
        if tab.lifecycle == TabLifecycle::Live && hidden_for(tab) >= policy.suspend_after {
            out.push((tab.id, Transition::Suspend));
        }
    }
    out.extend(discarded.into_iter().map(|id| (id, Transition::Discard)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::BrowserState;

    const S: fn(u64) -> Duration = Duration::from_secs;

    /// Tabs "0".."n" hidden for the given number of seconds each; the last one is active. The clock
    /// starts far ahead of the real one, so that "hidden for an hour" can be subtracted from it.
    fn tabs(hidden_secs: &[u64]) -> (Vec<Tab>, Instant) {
        let now = Instant::now() + S(1_000_000);
        let mut state = BrowserState::new();
        for i in 0..hidden_secs.len() {
            state.open_tab(&format!("https://{i}.test"), None);
        }
        // After opening them all: opening a tab stamps the one it hides.
        for (tab, secs) in state.tabs.iter_mut().zip(hidden_secs) {
            tab.last_active = now - S(*secs);
        }
        (state.tabs, now)
    }

    fn ids(plan: &[(TabId, Transition)], transition: Transition) -> Vec<u64> {
        plan.iter()
            .filter(|(_, t)| *t == transition)
            .map(|(id, _)| id.0)
            .collect()
    }

    #[test]
    fn hidden_tabs_are_suspended_then_discarded_by_age() {
        // hidden for: 10 s (stay), 40 s (suspend), 20 min (discard); the last tab is active.
        let (tabs, now) = tabs(&[10, 40, 1200, 0]);
        let active = tabs.last().map(|t| t.id);
        let plan = plan(&tabs, active, now, &Policy::default());
        assert_eq!(ids(&plan, Transition::Suspend), [1]);
        assert_eq!(ids(&plan, Transition::Discard), [2]);
    }

    #[test]
    fn the_thresholds_are_inclusive_and_exact() {
        let (tabs, now) = tabs(&[29, 30, 899, 900, 0]);
        let active = tabs.last().map(|t| t.id);
        let plan = plan(&tabs, active, now, &Policy::default());
        assert_eq!(ids(&plan, Transition::Suspend), [1, 2]);
        assert_eq!(ids(&plan, Transition::Discard), [3]);
    }

    #[test]
    fn already_suspended_tabs_are_not_suspended_again_but_still_age_out() {
        let (mut tabs, now) = tabs(&[60, 1000, 0]);
        tabs[0].lifecycle = TabLifecycle::Suspended;
        tabs[1].lifecycle = TabLifecycle::Suspended;
        let active = tabs.last().map(|t| t.id);
        let plan = plan(&tabs, active, now, &Policy::default());
        assert!(ids(&plan, Transition::Suspend).is_empty());
        assert_eq!(ids(&plan, Transition::Discard), [1]);
    }

    #[test]
    fn discarded_tabs_are_left_alone() {
        let (mut tabs, now) = tabs(&[5000, 0]);
        tabs[0].lifecycle = TabLifecycle::Discarded;
        let plan = plan(&tabs, tabs.last().map(|t| t.id), now, &Policy::default());
        assert!(plan.is_empty());
    }

    #[test]
    fn what_must_never_be_touched() {
        let (mut tabs, now) = tabs(&[5000, 5000, 5000, 5000, 5000, 5000, 0]);
        tabs[0].audible = true;
        tabs[1].pinned = true;
        tabs[2].loading = true;
        tabs[3].crashed = true;
        tabs[5].busy = true;
        // tab 4 is the only ordinary one; tab 6 is active.
        let active = tabs.last().map(|t| t.id);
        let plan = plan(&tabs, active, now, &Policy::default());
        assert_eq!(ids(&plan, Transition::Discard), [4]);
        // Pinned tabs are fair game if the policy says so.
        let policy = Policy {
            keep_pinned: false,
            ..Policy::default()
        };
        let plan = super::plan(&tabs, active, now, &policy);
        assert_eq!(ids(&plan, Transition::Discard), [1, 4]);
        // The active tab never, however old.
        let plan = super::plan(&tabs, Some(tabs[4].id), now, &Policy::default());
        assert!(!ids(&plan, Transition::Discard).contains(&4));
    }

    #[test]
    fn beyond_the_cap_the_least_recently_used_go_first() {
        // 6 tabs, cap 4, all hidden only 5 s: the two oldest are discarded, the active spared.
        let (tabs, now) = tabs(&[50, 20, 40, 10, 30, 0]);
        let policy = Policy {
            max_live: 4,
            suspend_after: S(1000),
            ..Policy::default()
        };
        let active = tabs.last().map(|t| t.id);
        let plan = plan(&tabs, active, now, &policy);
        assert_eq!(ids(&plan, Transition::Discard), [0, 2]);
        assert!(ids(&plan, Transition::Suspend).is_empty());
    }

    #[test]
    fn the_cap_counts_pages_not_tabs_and_protected_tabs_stay_even_over_it() {
        let (mut tabs, now) = tabs(&[50, 40, 30, 20, 0]);
        tabs[0].lifecycle = TabLifecycle::Discarded; // no page: not counted
        tabs[1].audible = true; // protected
        let policy = Policy {
            max_live: 2,
            suspend_after: S(1000),
            ..Policy::default()
        };
        let active = tabs.last().map(|t| t.id);
        let plan = plan(&tabs, active, now, &policy);
        // 4 pages (1,2,3,4) against a cap of 2: two must go, but 1 is protected and 4 is active.
        assert_eq!(ids(&plan, Transition::Discard), [2, 3]);
    }

    #[test]
    fn a_tab_about_to_be_discarded_is_not_also_suspended() {
        let (tabs, now) = tabs(&[2000, 0]);
        let plan = plan(&tabs, tabs.last().map(|t| t.id), now, &Policy::default());
        assert_eq!(plan, [(tabs[0].id, Transition::Discard)]);
    }

    #[test]
    fn nothing_to_do_for_a_fresh_window() {
        let (tabs, now) = tabs(&[0]);
        assert!(plan(&tabs, tabs.first().map(|t| t.id), now, &Policy::default()).is_empty());
        assert!(plan(&[], None, now, &Policy::default()).is_empty());
    }
}
