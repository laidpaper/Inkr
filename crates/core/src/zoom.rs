//! Page zoom: the fixed steps the zoom commands move through, as in other browsers. Factors are
//! relative to 100% (`1.0`).
//!
//! TODO(P5): remember the zoom per site; for now it lives and dies with the tab.

pub const DEFAULT_ZOOM: f64 = 1.0;

pub const ZOOM_STEPS: [f64; 17] = [
    0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0, 5.0,
];

/// Factors closer than this count as the same step (the engine reports rounded floating point).
const SAME: f64 = 0.001;

/// The next step above `current`; the largest step if there is none.
pub fn zoom_in(current: f64) -> f64 {
    ZOOM_STEPS
        .into_iter()
        .find(|step| *step > current + SAME)
        .unwrap_or(ZOOM_STEPS[ZOOM_STEPS.len() - 1])
}

/// The next step below `current`; the smallest step if there is none.
pub fn zoom_out(current: f64) -> f64 {
    ZOOM_STEPS
        .into_iter()
        .rev()
        .find(|step| *step < current - SAME)
        .unwrap_or(ZOOM_STEPS[0])
}

/// The factor as a whole percentage, for display.
pub fn zoom_percent(factor: f64) -> u32 {
    (factor * 100.0).round().max(0.0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_up_and_down() {
        // (current, expected after zoom in, expected after zoom out)
        let cases = [
            (1.0, 1.1, 0.9),
            (1.1, 1.25, 1.0),
            // Between steps (Ctrl+wheel or pinch): go to the neighbouring step.
            (1.05, 1.1, 1.0),
            (0.95, 1.0, 0.9),
            // The ends stay put.
            (5.0, 5.0, 4.0),
            (0.25, 0.33, 0.25),
            // Rounding noise does not count as being between steps.
            (1.100_000_1, 1.25, 1.0),
            (1.099_999_9, 1.25, 1.0),
            // Out of range.
            (9.0, 5.0, 5.0),
            (0.1, 0.25, 0.25),
        ];
        for (current, up, down) in cases {
            assert_eq!(zoom_in(current), up, "in from {current}");
            assert_eq!(zoom_out(current), down, "out from {current}");
        }
    }

    #[test]
    fn steps_are_ascending_and_include_the_default() {
        assert!(ZOOM_STEPS.windows(2).all(|w| w[0] < w[1]));
        assert!(ZOOM_STEPS.contains(&DEFAULT_ZOOM));
    }

    #[test]
    fn percentages() {
        for (factor, percent) in [(1.0, 100), (0.33, 33), (1.099_999_9, 110), (5.0, 500)] {
            assert_eq!(zoom_percent(factor), percent, "{factor}");
        }
    }
}
