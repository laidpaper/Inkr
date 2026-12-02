//! What "Clear browsing data" is asked to forget.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClearPeriod {
    LastHour,
    LastDay,
    LastWeek,
    AllTime,
}

impl ClearPeriod {
    pub const ALL: [ClearPeriod; 4] = [
        ClearPeriod::LastHour,
        ClearPeriod::LastDay,
        ClearPeriod::LastWeek,
        ClearPeriod::AllTime,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ClearPeriod::LastHour => "Last hour",
            ClearPeriod::LastDay => "Last 24 hours",
            ClearPeriod::LastWeek => "Last 7 days",
            ClearPeriod::AllTime => "All time",
        }
    }

    /// Where the period begins (unix ms), or `None` for everything.
    pub fn start_ms(self, now_ms: i64) -> Option<i64> {
        const HOUR: i64 = 3_600_000;
        let length = match self {
            ClearPeriod::LastHour => HOUR,
            ClearPeriod::LastDay => 24 * HOUR,
            ClearPeriod::LastWeek => 7 * 24 * HOUR,
            ClearPeriod::AllTime => return None,
        };
        Some(now_ms.saturating_sub(length))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClearKinds {
    pub history: bool,
    pub cookies: bool,
    pub cache: bool,
    pub downloads: bool,
}

impl Default for ClearKinds {
    /// History, cookies and cache; the list of downloads is kept unless asked for.
    fn default() -> Self {
        Self {
            history: true,
            cookies: true,
            cache: true,
            downloads: false,
        }
    }
}

impl ClearKinds {
    pub fn any(self) -> bool {
        self.history || self.cookies || self.cache || self.downloads
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClearRequest {
    pub kinds: ClearKinds,
    /// Unix ms; `None`: since ever.
    pub from_ms: Option<i64>,
    /// Unix ms.
    pub to_ms: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods_reach_back_from_now() {
        let now = 1_000_000_000_000;
        assert_eq!(ClearPeriod::LastHour.start_ms(now), Some(now - 3_600_000));
        assert_eq!(ClearPeriod::LastDay.start_ms(now), Some(now - 86_400_000));
        assert_eq!(ClearPeriod::LastWeek.start_ms(now), Some(now - 604_800_000));
        assert_eq!(ClearPeriod::AllTime.start_ms(now), None);
    }

    #[test]
    fn something_has_to_be_chosen() {
        assert!(ClearKinds::default().any());
        let none = ClearKinds {
            history: false,
            cookies: false,
            cache: false,
            downloads: false,
        };
        assert!(!none.any());
    }
}
