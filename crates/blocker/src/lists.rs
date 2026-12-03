//! The filter lists: where they come from, where they are kept, and when they are fetched again.

use std::{
    io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

/// Lists are fetched again after this long.
pub const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);

/// A list larger than this is not a filter list.
const MAX_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    /// Downloaded into the filters folder and refreshed weekly.
    Url(String),
    /// Read where it is (scripted tests).
    File(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListSource {
    /// The file name in the filters folder, without extension.
    pub name: String,
    pub location: Location,
}

impl ListSource {
    /// Where the list's text is read from.
    pub fn path(&self, dir: &Path) -> PathBuf {
        match &self.location {
            Location::Url(_) => dir.join(format!("{}.txt", self.name)),
            Location::File(path) => path.clone(),
        }
    }

    /// Whether the list has to be fetched: missing, or older than [`MAX_AGE`] at `now`.
    pub fn is_stale(&self, dir: &Path, now: SystemTime) -> bool {
        match &self.location {
            Location::File(_) => false,
            Location::Url(_) => modified(&self.path(dir))
                // A file dated in the future (clock changed) counts as fresh.
                .is_none_or(|at| now.duration_since(at).is_ok_and(|age| age > MAX_AGE)),
        }
    }
}

/// EasyList, EasyPrivacy, and uBlock's own two lists (most scriptlet rules are in those).
pub fn default_sources() -> Vec<ListSource> {
    [
        ("easylist", "https://easylist.to/easylist/easylist.txt"),
        (
            "easyprivacy",
            "https://easylist.to/easylist/easyprivacy.txt",
        ),
        (
            "ublock-filters",
            "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters.txt",
        ),
        (
            "ublock-quick-fixes",
            "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/quick-fixes.txt",
        ),
    ]
    .into_iter()
    .map(|(name, url)| ListSource {
        name: name.to_owned(),
        location: Location::Url(url.to_owned()),
    })
    .collect()
}

pub fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Writes `data` to `path` so that a reader never sees half a file.
pub fn write_atomically(path: &Path, data: &[u8]) -> io::Result<()> {
    // Named per process: several processes may share the filters folder (ADR-008).
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&temp, data)?;
    std::fs::rename(&temp, path)
}

/// Whether downloaded text can be a filter list (and not, say, a captive portal's page).
fn looks_like_a_list(text: &str) -> bool {
    let start = text.trim_start_matches('\u{feff}').trim_start();
    !start.is_empty() && !start.starts_with('<')
}

/// Fetches the filter list at `url`. Blocks.
pub fn download(url: &str) -> Result<String, String> {
    let text = fetch(url)?;
    if looks_like_a_list(&text) {
        Ok(text)
    } else {
        Err("the answer is not a filter list".to_owned())
    }
}

/// Fetches the text at `url`. Blocks.
pub fn fetch(url: &str) -> Result<String, String> {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into();
    let mut response = agent.get(url).call().map_err(|e| e.to_string())?;
    response
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_string()
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worker::tests::TempDir;

    #[test]
    fn a_list_is_stale_when_missing_or_a_week_old() {
        let dir = TempDir::new("stale");
        let list = &default_sources()[0];
        let now = SystemTime::now();
        assert!(list.is_stale(&dir.0, now));
        std::fs::write(list.path(&dir.0), "||a.test^").expect("write");
        assert!(!list.is_stale(&dir.0, now));
        assert!(list.is_stale(&dir.0, now + MAX_AGE + Duration::from_secs(60)));
        assert!(!list.is_stale(&dir.0, now - Duration::from_secs(3600)));
        let local = ListSource {
            name: "local".into(),
            location: Location::File(dir.0.join("missing.txt")),
        };
        assert!(!local.is_stale(&dir.0, now));
    }

    #[test]
    fn a_web_page_is_not_a_filter_list() {
        assert!(looks_like_a_list("[Adblock Plus 2.0]\n! x\n"));
        assert!(looks_like_a_list("\u{feff}! title"));
        assert!(!looks_like_a_list("  <!DOCTYPE html>"));
        assert!(!looks_like_a_list("\n "));
    }
}
