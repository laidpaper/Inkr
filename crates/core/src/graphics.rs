//! Graphics acceleration of the engine (ADR-013, issue #4): whether it starts on for a graphics
//! card, and when repeated crashes of the engine's GPU process turn it off.

/// The Chromium switch passed to WebView2 when acceleration is off.
pub const NO_ACCELERATION_ARGUMENTS: &str = "--disable-gpu";

/// Name fragments of graphics cards whose drivers are known to freeze a monitor while WebView2
/// draws with the GPU (multiplane overlays, Panel Self Refresh): Intel's 9th-generation graphics,
/// HD 5xx and UHD / HD / Iris 6xx. Matched against the adapter's name without regard to case or
/// to the (R) and (TM) marks Windows puts in it.
const PROBLEM_CARDS: [&str; 6] = [
    "hd graphics 5",
    "hd graphics 6",
    "uhd graphics 6",
    "iris graphics 5",
    "iris graphics 6",
    "iris plus graphics 6",
];

/// Whether acceleration starts on, given the names of the machine's graphics adapters (software
/// adapters left out). Off if any of them is a known-problem Intel card: on a laptop with two
/// graphics cards, the Intel one usually drives the screens even when the other draws.
pub fn acceleration_by_default(adapters: &[String]) -> bool {
    !adapters.iter().any(|name| is_problem_card(name))
}

fn is_problem_card(name: &str) -> bool {
    let name = name
        .to_ascii_lowercase()
        .replace("(r)", "")
        .replace("(tm)", "");
    name.contains("intel") && PROBLEM_CARDS.iter().any(|card| name.contains(card))
}

/// Exits of the GPU process that, within [`CRASH_WINDOW_MS`], turn acceleration off.
pub const CRASHES_TO_TURN_OFF: usize = 3;
/// How far back crashes count.
pub const CRASH_WINDOW_MS: u64 = 10 * 60 * 1000;
/// Reports this close to the previous one are the same exit seen by another page.
const SAME_CRASH_MS: u64 = 2_000;

/// Counts exits of the engine's GPU process. Every page of a window hears about the same exit,
/// so reports close together count once.
#[derive(Debug, Default, Clone)]
pub struct GpuCrashWatch {
    /// When each counted exit happened (ms), oldest first.
    exits: Vec<u64>,
}

impl GpuCrashWatch {
    /// Records an exit reported at `now_ms`; true once there have been enough of them, close
    /// enough together, that acceleration should be turned off.
    pub fn record(&mut self, now_ms: u64) -> bool {
        if self
            .exits
            .last()
            .is_some_and(|&last| now_ms.saturating_sub(last) < SAME_CRASH_MS)
        {
            return false;
        }
        self.exits.push(now_ms);
        self.exits
            .retain(|&at| now_ms.saturating_sub(at) <= CRASH_WINDOW_MS);
        self.exits.len() >= CRASHES_TO_TURN_OFF
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn known_problem_intel_cards_start_without_acceleration() {
        for card in [
            "Intel(R) UHD Graphics 630",
            "Intel(R) UHD Graphics 620",
            "Intel(R) HD Graphics 530",
            "Intel(R) HD Graphics 620",
            "Intel(R) Iris(R) Plus Graphics 655",
            "intel uhd graphics 630",
        ] {
            assert!(!acceleration_by_default(&names(&[card])), "{card}");
        }
    }

    #[test]
    fn other_cards_start_with_acceleration() {
        for card in [
            "NVIDIA GeForce RTX 3060",
            "AMD Radeon RX 6700 XT",
            "Intel(R) Iris(R) Xe Graphics",
            "Intel(R) UHD Graphics 770",
            "Intel(R) Arc(TM) A770 Graphics",
        ] {
            assert!(acceleration_by_default(&names(&[card])), "{card}");
        }
        assert!(
            acceleration_by_default(&[]),
            "no adapter found: keep the default"
        );
    }

    #[test]
    fn one_problem_card_among_several_is_enough() {
        let laptop = names(&["NVIDIA GeForce GTX 1050", "Intel(R) UHD Graphics 630"]);
        assert!(!acceleration_by_default(&laptop));
    }

    #[test]
    fn three_crashes_within_ten_minutes_turn_acceleration_off() {
        let mut watch = GpuCrashWatch::default();
        assert!(!watch.record(0));
        assert!(!watch.record(60_000));
        assert!(watch.record(120_000));
    }

    #[test]
    fn crashes_spread_out_do_not() {
        let mut watch = GpuCrashWatch::default();
        assert!(!watch.record(0));
        assert!(!watch.record(CRASH_WINDOW_MS / 2));
        // The first has dropped out by now.
        assert!(!watch.record(CRASH_WINDOW_MS + 1_000));
        assert!(watch.record(CRASH_WINDOW_MS + 60_000));
    }

    #[test]
    fn one_exit_heard_by_many_pages_counts_once() {
        let mut watch = GpuCrashWatch::default();
        for page in 0..10 {
            assert!(!watch.record(page * 10));
        }
        assert!(!watch.record(5_000));
        assert!(watch.record(10_000));
    }
}
