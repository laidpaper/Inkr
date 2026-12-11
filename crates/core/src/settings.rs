//! What the user can change on the settings page (ADR-012).

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::lifecycle::Policy;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupChoice {
    /// The tabs of last time.
    #[default]
    Restore,
    NewTab,
    Homepage,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchEngine {
    #[default]
    DuckDuckGo,
    Google,
    Bing,
    Brave,
}

impl SearchEngine {
    pub const ALL: [SearchEngine; 4] = [
        SearchEngine::DuckDuckGo,
        SearchEngine::Google,
        SearchEngine::Bing,
        SearchEngine::Brave,
    ];

    pub fn name(self) -> &'static str {
        match self {
            SearchEngine::DuckDuckGo => "DuckDuckGo",
            SearchEngine::Google => "Google",
            SearchEngine::Bing => "Bing",
            SearchEngine::Brave => "Brave",
        }
    }

    /// The address of a search; `{}` stands for the encoded query.
    pub fn template(self) -> &'static str {
        match self {
            SearchEngine::DuckDuckGo => crate::url_input::DEFAULT_SEARCH_TEMPLATE,
            SearchEngine::Google => "https://www.google.com/search?q={}",
            SearchEngine::Bing => "https://www.bing.com/search?q={}",
            SearchEngine::Brave => "https://search.brave.com/search?q={}",
        }
    }
}

/// The steps the settings page offers.
pub const SUSPEND_SECONDS: [u32; 5] = [15, 30, 60, 300, 900];
pub const DISCARD_MINUTES: [u32; 5] = [5, 15, 30, 60, 240];
pub const LIVE_TABS: [u32; 5] = [5, 10, 20, 40, 100];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub startup: StartupChoice,
    pub search_engine: SearchEngine,
    /// Empty: the new-tab page.
    pub homepage: String,
    pub theme: ThemeChoice,
    pub suspend_after_secs: u32,
    pub discard_after_mins: u32,
    pub max_live_tabs: u32,
    /// `None`: the system's Downloads folder.
    pub download_folder: Option<String>,
    /// Filter lists the user switched off, by name.
    pub lists_off: Vec<String>,
    /// Whether the engine draws with the graphics card (ADR-013). `None` until the first start
    /// decides it from the graphics card; applied when the browser starts.
    pub graphics_acceleration: Option<bool>,
    /// Ask GitHub once a day for a newer release, download it and install it at a restart
    /// (ADR-014). On unless the user turns it off.
    pub check_for_updates: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let policy = Policy::default();
        Self {
            startup: StartupChoice::default(),
            search_engine: SearchEngine::default(),
            homepage: String::new(),
            theme: ThemeChoice::default(),
            suspend_after_secs: policy.suspend_after.as_secs() as u32,
            discard_after_mins: (policy.discard_after.as_secs() / 60) as u32,
            max_live_tabs: policy.max_live as u32,
            download_folder: None,
            lists_off: Vec::new(),
            graphics_acceleration: None,
            check_for_updates: true,
        }
    }
}

impl Settings {
    /// Damaged text gives the defaults.
    pub fn from_json(json: &str) -> Self {
        serde_json::from_str(json).unwrap_or_default()
    }

    pub fn to_json(&self) -> String {
        // Plain values: this cannot fail.
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The tab lifecycle these settings ask for. Values from a damaged or hand-edited file are
    /// kept within reason.
    pub fn policy(&self) -> Policy {
        Policy {
            suspend_after: Duration::from_secs(u64::from(self.suspend_after_secs.max(5))),
            discard_after: Duration::from_secs(u64::from(self.discard_after_mins.max(1)) * 60),
            max_live: self.max_live_tabs.max(1) as usize,
            ..Policy::default()
        }
    }
}

/// The value after (or before) `current` among `steps`.
pub fn next_step(steps: &[u32], current: u32, up: bool) -> u32 {
    let found = if up {
        steps.iter().copied().find(|&s| s > current)
    } else {
        steps.iter().rev().copied().find(|&s| s < current)
    };
    found.unwrap_or(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_unknown_and_damaged_values_give_defaults() {
        assert_eq!(Settings::from_json("garbage"), Settings::default());
        let some = Settings::from_json(r#"{"theme":"dark","new_thing":1}"#);
        assert_eq!(some.theme, ThemeChoice::Dark);
        assert_eq!(some.search_engine, SearchEngine::DuckDuckGo);
        assert_eq!(
            some.graphics_acceleration, None,
            "older files: not decided yet"
        );
        let mut changed = Settings {
            startup: StartupChoice::Homepage,
            homepage: "https://a.test/".into(),
            lists_off: vec!["easyprivacy".into()],
            graphics_acceleration: Some(false),
            ..Settings::default()
        };
        assert_eq!(Settings::from_json(&changed.to_json()), changed);
        changed.max_live_tabs = 0;
        changed.suspend_after_secs = 0;
        assert_eq!(changed.policy().max_live, 1);
        assert_eq!(changed.policy().suspend_after, Duration::from_secs(5));
    }

    #[test]
    fn the_defaults_are_the_lifecycle_defaults() {
        assert_eq!(Settings::default().policy(), Policy::default());
    }

    #[test]
    fn steps_move_one_at_a_time_and_stop_at_the_ends() {
        assert_eq!(next_step(&LIVE_TABS, 10, true), 20);
        assert_eq!(next_step(&LIVE_TABS, 10, false), 5);
        assert_eq!(next_step(&LIVE_TABS, 5, false), 5);
        assert_eq!(next_step(&LIVE_TABS, 100, true), 100);
        assert_eq!(next_step(&LIVE_TABS, 12, true), 20);
    }

    #[test]
    fn every_search_engine_has_a_place_for_the_query() {
        for engine in SearchEngine::ALL {
            assert!(engine.template().contains("{}"), "{}", engine.name());
            assert!(engine.template().starts_with("https://"));
        }
    }
}
