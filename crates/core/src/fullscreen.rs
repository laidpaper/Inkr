//! Whether a window is fullscreen, and why: the user asked (F11), a page element asked (a video),
//! or both. The window leaves fullscreen only when neither holds.

use crate::tab::TabId;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Fullscreen {
    by_user: bool,
    by_page: Option<TabId>,
}

impl Fullscreen {
    pub fn is_active(&self) -> bool {
        self.by_user || self.by_page.is_some()
    }

    /// F11: enters fullscreen, or leaves it whatever caused it. Returns the tab whose page element
    /// is still fullscreen and must be told to leave.
    #[must_use]
    pub fn toggle(&mut self) -> Option<TabId> {
        if self.is_active() {
            self.exit()
        } else {
            self.by_user = true;
            None
        }
    }

    /// Leaves fullscreen (Escape, or the app needs its toolbar). Returns as [`Self::toggle`].
    #[must_use]
    pub fn exit(&mut self) -> Option<TabId> {
        self.by_user = false;
        self.by_page.take()
    }

    /// The page of `tab` entered or left element fullscreen.
    pub fn page_changed(&mut self, tab: TabId, on: bool) {
        if on {
            self.by_page = Some(tab);
        } else if self.by_page == Some(tab) {
            self.by_page = None;
        }
    }

    /// Another tab became active (or the fullscreen one closed): a page's fullscreen ends with it,
    /// the user's stays. Returns the tab to tell, as [`Self::toggle`].
    #[must_use]
    pub fn tab_changed(&mut self, active: Option<TabId>) -> Option<TabId> {
        if self.by_page == active {
            return None;
        }
        self.by_page.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: TabId = TabId(1);
    const B: TabId = TabId(2);

    #[test]
    fn f11_enters_and_leaves() {
        let mut f = Fullscreen::default();
        assert!(!f.is_active());
        assert_eq!(f.toggle(), None);
        assert!(f.is_active());
        assert_eq!(f.toggle(), None);
        assert!(!f.is_active());
    }

    #[test]
    fn a_page_enters_and_leaves() {
        let mut f = Fullscreen::default();
        f.page_changed(A, true);
        assert!(f.is_active());
        f.page_changed(B, false); // someone else's "left" changes nothing
        assert!(f.is_active());
        f.page_changed(A, false);
        assert!(!f.is_active());
    }

    #[test]
    fn a_page_leaving_restores_the_users_fullscreen() {
        let mut f = Fullscreen::default();
        let _ = f.toggle();
        f.page_changed(A, true);
        f.page_changed(A, false);
        assert!(f.is_active(), "F11 was on before the video");
    }

    #[test]
    fn leaving_by_key_tells_the_page() {
        let mut f = Fullscreen::default();
        f.page_changed(A, true);
        assert_eq!(f.toggle(), Some(A));
        assert!(!f.is_active());
        let _ = f.toggle();
        f.page_changed(B, true);
        assert_eq!(f.exit(), Some(B));
        assert!(!f.is_active(), "both reasons are gone");
    }

    #[test]
    fn switching_tabs_ends_only_the_pages_fullscreen() {
        let mut f = Fullscreen::default();
        f.page_changed(A, true);
        assert_eq!(f.tab_changed(Some(A)), None);
        assert_eq!(f.tab_changed(Some(B)), Some(A));
        assert!(!f.is_active());

        let _ = f.toggle();
        assert_eq!(f.tab_changed(Some(B)), None);
        assert!(f.is_active());
    }
}
