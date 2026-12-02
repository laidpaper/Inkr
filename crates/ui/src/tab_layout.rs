//! Where each tab goes in the strip, and which of them are worth drawing. Pure arithmetic, so the
//! strip can build only the tabs that are on screen however many there are.

use std::ops::Range;

use crate::theme::metrics;

/// Positions along the strip, in logical px, for tabs in display order.
#[derive(Debug, Clone, PartialEq)]
pub struct TabLayout {
    /// Left edge of each tab.
    pub starts: Vec<f32>,
    /// Width of each tab.
    pub widths: Vec<f32>,
    /// Width of all tabs together.
    pub total: f32,
}

/// Pinned tabs are narrow; the others share what is left, between the minimum and maximum width.
/// `available` is the width the tabs may use before the strip has to scroll.
pub fn layout(pinned: &[bool], available: f32) -> TabLayout {
    let pinned_count = pinned.iter().filter(|p| **p).count();
    let others = pinned.len() - pinned_count;
    let pinned_total = pinned_count as f32 * metrics::TAB_PINNED_WIDTH;
    let width = if others == 0 {
        metrics::TAB_MAX_WIDTH
    } else {
        ((available - pinned_total) / others as f32)
            .clamp(metrics::TAB_MIN_WIDTH, metrics::TAB_MAX_WIDTH)
    };

    let mut starts = Vec::with_capacity(pinned.len());
    let mut widths = Vec::with_capacity(pinned.len());
    let mut x = 0.0;
    for &is_pinned in pinned {
        let w = if is_pinned {
            metrics::TAB_PINNED_WIDTH
        } else {
            width
        };
        starts.push(x);
        widths.push(w);
        x += w;
    }
    TabLayout {
        starts,
        widths,
        total: x,
    }
}

impl TabLayout {
    /// The tabs to build for a viewport `viewport` wide whose left edge is `scroll_left` into the
    /// strip, plus `margin` tabs on each side so a scroll between frames never shows a gap.
    pub fn visible(&self, scroll_left: f32, viewport: f32, margin: usize) -> Range<usize> {
        let count = self.starts.len();
        let right = scroll_left + viewport;
        // First tab whose right edge is past the left edge of the viewport.
        let first = self
            .starts
            .iter()
            .zip(&self.widths)
            .position(|(start, width)| start + width > scroll_left)
            .unwrap_or(count);
        // First tab that starts at or beyond the right edge.
        let end = self
            .starts
            .iter()
            .position(|start| *start >= right)
            .unwrap_or(count);
        first.saturating_sub(margin)..(end + margin).min(count)
    }

    /// The scroll position (left edge) that shows tab `index` completely, moving as little as
    /// possible from `scroll_left`.
    pub fn reveal(&self, index: usize, scroll_left: f32, viewport: f32) -> f32 {
        let (Some(start), Some(width)) = (self.starts.get(index), self.widths.get(index)) else {
            return scroll_left;
        };
        let max = (self.total - viewport).max(0.0);
        let wanted = if *start < scroll_left {
            *start
        } else if start + width > scroll_left + viewport {
            start + width - viewport
        } else {
            scroll_left
        };
        wanted.clamp(0.0, max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(n: usize) -> Vec<bool> {
        vec![false; n]
    }

    #[test]
    fn few_tabs_get_the_full_width_and_many_share_the_room() {
        let few = layout(&plain(3), 1000.0);
        assert_eq!(few.widths, [232.0; 3]);
        assert_eq!(few.total, 696.0);
        // 10 tabs in 1000 px: 100 each.
        assert_eq!(layout(&plain(10), 1000.0).widths[0], 100.0);
        // 100 tabs: never narrower than the minimum, so the strip scrolls.
        let many = layout(&plain(100), 1000.0);
        assert_eq!(many.widths[0], 72.0);
        assert_eq!(many.total, 7200.0);
    }

    #[test]
    fn pinned_tabs_are_narrow_and_take_their_room_first() {
        let l = layout(&[true, true, false, false], 1000.0);
        assert_eq!(l.widths, [44.0, 44.0, 232.0, 232.0]);
        assert_eq!(l.starts, [0.0, 44.0, 88.0, 320.0]);
        // 4 unpinned in (1000 - 88): 228 each.
        let l = layout(&[true, true, false, false, false, false], 1000.0);
        assert_eq!(l.widths[2], 228.0);
        // Only pinned tabs.
        assert_eq!(layout(&[true], 1000.0).total, 44.0);
        assert_eq!(layout(&[], 1000.0).total, 0.0);
    }

    #[test]
    fn only_the_tabs_in_view_plus_a_margin_are_built() {
        let l = layout(&plain(200), 1000.0); // 72 each, 14400 total
        assert_eq!(l.visible(0.0, 1000.0, 0), 0..14); // 14 * 72 = 1008 >= 1000
        assert_eq!(l.visible(0.0, 1000.0, 2), 0..16);
        // Scrolled to 720: tab 10 starts at the left edge.
        assert_eq!(l.visible(720.0, 1000.0, 0), 10..24);
        // A partly hidden tab at the left still counts.
        assert_eq!(l.visible(730.0, 1000.0, 0).start, 10);
        // At the far end the range stops at the last tab.
        assert_eq!(l.visible(14400.0 - 1000.0, 1000.0, 3).end, 200);
        assert!(layout(&[], 1000.0).visible(0.0, 1000.0, 3).is_empty());
        // Everything fits: everything is built.
        assert_eq!(layout(&plain(3), 1000.0).visible(0.0, 1000.0, 0), 0..3);
    }

    #[test]
    fn the_range_is_small_however_many_tabs_there_are() {
        for n in [50, 200, 1000, 5000] {
            let l = layout(&plain(n), 1000.0);
            let r = l.visible(l.total / 2.0, 1000.0, 3);
            assert!(r.len() <= 14 + 1 + 6, "{n} tabs: {r:?}");
        }
    }

    #[test]
    fn revealing_a_tab_moves_the_strip_as_little_as_it_must() {
        let l = layout(&plain(100), 1000.0); // 72 each
                                             // Already inside: stay.
        assert_eq!(l.reveal(5, 0.0, 1000.0), 0.0);
        // Off to the right: bring its right edge to the viewport's.
        assert_eq!(l.reveal(20, 0.0, 1000.0), 21.0 * 72.0 - 1000.0);
        // Off to the left: bring its left edge to the viewport's.
        assert_eq!(l.reveal(2, 2000.0, 1000.0), 144.0);
        // Never beyond the ends.
        assert_eq!(l.reveal(99, 0.0, 1000.0), 7200.0 - 1000.0);
        assert_eq!(l.reveal(0, 5000.0, 1000.0), 0.0);
        // An unknown tab changes nothing.
        assert_eq!(l.reveal(500, 123.0, 1000.0), 123.0);
        // Nothing to scroll when everything fits.
        assert_eq!(layout(&plain(3), 1000.0).reveal(2, 50.0, 1000.0), 0.0);
    }
}
