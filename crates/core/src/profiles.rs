//! Profiles and how a run is told which one to show (ADR-008).

use serde::{Deserialize, Serialize};

/// The profile that always exists.
pub const DEFAULT_PROFILE_ID: &str = "Default";

/// How many colors profiles cycle through.
pub const PROFILE_COLORS: u8 = 6;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileInfo {
    /// The name of the profile's folder; never changes.
    pub id: String,
    pub name: String,
    pub color: u8,
}

impl ProfileInfo {
    fn default_profile() -> Self {
        Self {
            id: DEFAULT_PROFILE_ID.to_owned(),
            name: DEFAULT_PROFILE_ID.to_owned(),
            color: 0,
        }
    }
}

/// Every profile, the default one first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profiles(Vec<ProfileInfo>);

impl Default for Profiles {
    fn default() -> Self {
        Self::from_list(Vec::new())
    }
}

/// Whether `id` can safely name a folder.
pub fn is_profile_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

impl Profiles {
    /// Cleans a list up: unusable and repeated ids are dropped, the default profile is first.
    fn from_list(list: Vec<ProfileInfo>) -> Self {
        let mut clean: Vec<ProfileInfo> = Vec::with_capacity(list.len() + 1);
        for profile in list {
            let seen = clean.iter().any(|p| p.id.eq_ignore_ascii_case(&profile.id));
            if is_profile_id(&profile.id) && !seen {
                clean.push(profile);
            }
        }
        match clean.iter().position(|p| p.id == DEFAULT_PROFILE_ID) {
            Some(at) => clean[..=at].rotate_right(1),
            None => clean.insert(0, ProfileInfo::default_profile()),
        }
        Self(clean)
    }

    /// Reads the list; damaged text gives just the default profile.
    pub fn from_json(json: &str) -> Self {
        Self::from_list(serde_json::from_str(json).unwrap_or_default())
    }

    pub fn to_json(&self) -> String {
        // Plain strings and numbers: this cannot fail.
        serde_json::to_string_pretty(&self.0).unwrap_or_default()
    }

    pub fn all(&self) -> &[ProfileInfo] {
        &self.0
    }

    pub fn get(&self, id: &str) -> Option<&ProfileInfo> {
        self.0.iter().find(|p| p.id == id)
    }

    /// Adds a profile with the next free number and the next color.
    pub fn add(&mut self) -> ProfileInfo {
        let mut number = 2;
        while self
            .0
            .iter()
            .any(|p| p.id.eq_ignore_ascii_case(&format!("profile-{number}")))
        {
            number += 1;
        }
        let profile = ProfileInfo {
            id: format!("profile-{number}"),
            name: format!("Profile {number}"),
            color: (self.0.len() % usize::from(PROFILE_COLORS)) as u8,
        };
        self.0.push(profile.clone());
        profile
    }
}

/// What the command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchOptions {
    pub profile: String,
    pub private: bool,
    /// What else was named: addresses or files to open.
    pub targets: Vec<String>,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            profile: DEFAULT_PROFILE_ID.to_owned(),
            private: false,
            targets: Vec::new(),
        }
    }
}

impl LaunchOptions {
    /// Reads `--profile <id>`, `--private` and what else is named; other switches, and an unusable
    /// id, are ignored.
    pub fn from_args(args: impl IntoIterator<Item = String>) -> Self {
        let mut options = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--private" => options.private = true,
                "--profile" => {
                    if let Some(id) = args.next().filter(|id| is_profile_id(id)) {
                        options.profile = id;
                    }
                }
                other if !other.starts_with('-') => options.targets.push(arg),
                _ => {}
            }
        }
        options
    }

    pub fn to_args(&self) -> Vec<String> {
        let mut args = vec!["--profile".to_owned(), self.profile.clone()];
        if self.private {
            args.push("--private".to_owned());
        }
        args
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(profiles: &Profiles) -> Vec<&str> {
        profiles.all().iter().map(|p| p.id.as_str()).collect()
    }

    #[test]
    fn the_default_profile_is_always_first() {
        assert_eq!(ids(&Profiles::default()), ["Default"]);
        assert_eq!(ids(&Profiles::from_json("not json")), ["Default"]);
        let json = r#"[{"id":"a","name":"A","color":1},{"id":"Default","name":"Home","color":0},
            {"id":"../x","name":"bad","color":0},{"id":"A","name":"again","color":0}]"#;
        let profiles = Profiles::from_json(json);
        assert_eq!(ids(&profiles), ["Default", "a"]);
        assert_eq!(
            profiles.get("Default").map(|p| p.name.as_str()),
            Some("Home")
        );
    }

    #[test]
    fn added_profiles_get_free_ids_and_survive_a_round_trip() {
        let mut profiles = Profiles::default();
        let second = profiles.add();
        assert_eq!(
            (second.id.as_str(), second.name.as_str(), second.color),
            ("profile-2", "Profile 2", 1)
        );
        assert_eq!(profiles.add().id, "profile-3");
        assert_eq!(Profiles::from_json(&profiles.to_json()), profiles);
        for _ in 0..10 {
            assert!(profiles.add().color < PROFILE_COLORS);
        }
    }

    #[test]
    fn launch_options_come_from_the_command_line() {
        let parse = |args: &[&str]| LaunchOptions::from_args(args.iter().map(|a| a.to_string()));
        assert_eq!(parse(&[]), LaunchOptions::default());
        let options = parse(&["--private", "--profile", "profile-2", "--what"]);
        assert_eq!(
            (options.profile.as_str(), options.private),
            ("profile-2", true)
        );
        assert_eq!(LaunchOptions::from_args(options.to_args()), options);
        assert_eq!(
            parse(&["https://a.test/", "--private", "page.html"]).targets,
            ["https://a.test/", "page.html"]
        );
        assert_eq!(parse(&["--profile", "..\\evil"]).profile, "Default");
        assert_eq!(parse(&["--profile"]).profile, "Default");
    }

    #[test]
    fn ids_that_could_leave_the_folder_are_refused() {
        for bad in ["", "a/b", "a\\b", "..", "c:", "a b", &"x".repeat(65)] {
            assert!(!is_profile_id(bad), "{bad:?}");
        }
        assert!(is_profile_id("Default") && is_profile_id("profile-2_x"));
    }
}
