//! Browser extensions (ADR-010): what a manifest says, what the engine reports and what Inkr
//! remembers about each one it added.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Extensions the web engine brings itself (PDF viewer, clipboard). They are not the user's to
/// manage.
pub const BUILT_IN_EXTENSIONS: [&str; 2] = [
    "mhjfbmdgcfjbbpaeojofohoefgiehjai",
    "dgiklkfkllikcanfonkcabmbdfmgleag",
];

/// One installed extension, as the engine reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionEntry {
    pub id: String,
    pub name: String,
    pub enabled: bool,
}

/// What to do with the profile's extensions. Each ends with the list as it then is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtensionOp {
    List,
    /// Adds the unpacked extension in this folder.
    Add(PathBuf),
    SetEnabled {
        id: String,
        on: bool,
    },
    Remove(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionOutcome {
    pub entries: Vec<ExtensionEntry>,
    /// The id of the extension an `Add` brought in.
    pub added: Option<String>,
}

/// The parts of a `manifest.json` Inkr cares about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub version: String,
    /// The settings page, relative to the extension's root.
    pub options_page: Option<String>,
    /// Whether it can refuse requests, as an ad blocker does.
    pub blocks_requests: bool,
}

/// A path inside the extension that can safely become part of its address.
fn inner_page(path: &str) -> Option<String> {
    let path = path.trim_start_matches('/');
    let safe = !path.is_empty()
        && !path.contains(':')
        && !path.contains('\\')
        && !path.split('/').any(|part| part == "..");
    safe.then(|| path.to_owned())
}

impl Manifest {
    pub fn parse(json: &str) -> Result<Self, String> {
        let value: serde_json::Value = serde_json::from_str(json.trim_start_matches('\u{feff}'))
            .map_err(|e| format!("manifest.json cannot be read: {e}"))?;
        let text = |key: &str| value.get(key).and_then(|v| v.as_str());
        if !matches!(
            value.get("manifest_version").and_then(|v| v.as_u64()),
            Some(2 | 3)
        ) || text("name").is_none_or(str::is_empty)
        {
            return Err("manifest.json is not an extension's".to_owned());
        }
        let options_page = text("options_page")
            .or_else(|| value.get("options_ui")?.get("page")?.as_str())
            .and_then(inner_page);
        let asks_for = |wanted: &str| {
            value
                .get("permissions")
                .and_then(|p| p.as_array())
                .is_some_and(|p| p.iter().any(|v| v.as_str() == Some(wanted)))
        };
        Ok(Self {
            version: text("version").unwrap_or_default().to_owned(),
            options_page,
            blocks_requests: value.get("declarative_net_request").is_some()
                || asks_for("webRequestBlocking"),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionRecord {
    pub id: String,
    /// The folder Inkr copied it to, inside the profile's extensions folder.
    pub folder: String,
    pub version: String,
    pub options_page: Option<String>,
    pub blocks_requests: bool,
    pub enabled: bool,
}

/// What Inkr remembers about the extensions it added to a profile.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtensionRecords(Vec<ExtensionRecord>);

impl ExtensionRecords {
    pub fn from_json(json: &str) -> Self {
        Self(serde_json::from_str(json).unwrap_or_default())
    }

    pub fn to_json(&self) -> String {
        // Plain strings and flags: this cannot fail.
        serde_json::to_string(&self.0).unwrap_or_default()
    }

    pub fn get(&self, id: &str) -> Option<&ExtensionRecord> {
        self.0.iter().find(|r| r.id == id)
    }

    /// Adds `record`, returning the folder of the one it replaces.
    pub fn insert(&mut self, record: ExtensionRecord) -> Option<String> {
        let old = self
            .0
            .iter()
            .position(|r| r.id == record.id)
            .map(|at| self.0.remove(at).folder)
            .filter(|folder| *folder != record.folder);
        self.0.push(record);
        old
    }

    /// Brings the records in line with what the engine reports. Returns the folders of extensions
    /// that are gone.
    pub fn follow(&mut self, entries: &[ExtensionEntry]) -> Vec<String> {
        let mut gone = Vec::new();
        self.0
            .retain_mut(|record| match entries.iter().find(|e| e.id == record.id) {
                Some(entry) => {
                    record.enabled = entry.enabled;
                    true
                }
                None => {
                    gone.push(record.folder.clone());
                    false
                }
            });
        gone
    }

    /// Whether an enabled extension is doing the blocking.
    pub fn blocker_active(&self) -> bool {
        self.0.iter().any(|r| r.enabled && r.blocks_requests)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifests_say_what_matters() {
        let lite = Manifest::parse(
            "\u{feff}{\"manifest_version\":3,\"name\":\"__MSG_n__\",\"version\":\"1.2\",\
             \"options_page\":\"dashboard.html\",\"declarative_net_request\":{}}",
        )
        .expect("parse");
        assert_eq!(lite.version, "1.2");
        assert_eq!(lite.options_page.as_deref(), Some("dashboard.html"));
        assert!(lite.blocks_requests);
        let old = Manifest::parse(
            r#"{"manifest_version":2,"name":"x","options_ui":{"page":"/ui/o.html"},
                "permissions":["webRequest","webRequestBlocking"]}"#,
        )
        .expect("parse");
        assert_eq!(old.options_page.as_deref(), Some("ui/o.html"));
        assert!(old.blocks_requests);
        let plain = Manifest::parse(
            r#"{"manifest_version":3,"name":"x","options_page":"https://evil.test/"}"#,
        )
        .expect("parse");
        assert_eq!((plain.options_page, plain.blocks_requests), (None, false));
        for bad in [
            "",
            "{}",
            r#"{"manifest_version":1,"name":"x"}"#,
            r#"{"manifest_version":3}"#,
        ] {
            assert!(Manifest::parse(bad).is_err(), "{bad}");
        }
        for page in ["", "../x", "a/../../x", "c:\\x", "javascript:1"] {
            assert_eq!(inner_page(page), None, "{page}");
        }
    }

    fn record(id: &str, folder: &str, blocks: bool) -> ExtensionRecord {
        ExtensionRecord {
            id: id.into(),
            folder: folder.into(),
            version: "1".into(),
            options_page: None,
            blocks_requests: blocks,
            enabled: true,
        }
    }

    fn entry(id: &str, enabled: bool) -> ExtensionEntry {
        ExtensionEntry {
            id: id.into(),
            name: id.into(),
            enabled,
        }
    }

    #[test]
    fn records_follow_the_engine() {
        let mut records = ExtensionRecords::default();
        assert_eq!(records.insert(record("a", "one", true)), None);
        records.insert(record("b", "two", false));
        assert_eq!(
            records.insert(record("a", "three", true)),
            Some("one".into())
        );
        assert!(records.blocker_active());
        assert!(records
            .follow(&[entry("a", false), entry("b", true)])
            .is_empty());
        assert!(!records.blocker_active(), "the blocker is switched off");
        assert_eq!(records.follow(&[entry("b", true)]), ["three"]);
        assert_eq!(records.get("a"), None);
        assert_eq!(ExtensionRecords::from_json(&records.to_json()), records);
        assert_eq!(
            ExtensionRecords::from_json("nonsense"),
            ExtensionRecords::default()
        );
    }
}
