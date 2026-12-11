//! Deciding about updates (ADR-014): reading GitHub's "latest release" answer, comparing versions,
//! finding the installer and its checksum, and when to ask again. No I/O here.

use serde::Deserialize;

/// Where the newest release is described. A pre-release (`latest-build`) never shows here.
pub const LATEST_RELEASE_URL: &str = "https://api.github.com/repos/laidpaper/Inkr/releases/latest";

/// The installer's file name in every release.
pub const SETUP_ASSET: &str = "InkrSetup.exe";

/// The checksums' file name in every release.
pub const SUMS_ASSET: &str = "SHA256SUMS";

/// How long after one check the next is due.
pub const CHECK_EVERY_MS: i64 = 24 * 60 * 60 * 1000;

/// A version `major.minor.patch`. Versions with a suffix (`0.2.0-beta`) are not offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    /// `0.1.2` or `v0.1.2`.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let text = text.strip_prefix('v').unwrap_or(text);
        let mut parts = text.split('.').map(|p| p.parse::<u32>().ok());
        let version = Self(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// A release that can be installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    /// The release's page, for people who did not install Inkr with the installer.
    pub page: String,
    pub setup_url: String,
    pub sums_url: String,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct ReleaseJson {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

/// The release GitHub describes in `json`, if it is a finished version with an installer and
/// checksums.
pub fn parse_release(json: &str) -> Result<Release, String> {
    let release: ReleaseJson = serde_json::from_str(json).map_err(|e| e.to_string())?;
    if release.draft || release.prerelease {
        return Err("not a finished release".to_owned());
    }
    let version = Version::parse(&release.tag_name)
        .ok_or_else(|| format!("not a version: {}", release.tag_name))?;
    let url_of = |name: &str| {
        release
            .assets
            .iter()
            .find(|a| a.name == name && a.browser_download_url.starts_with("https://"))
            .map(|a| a.browser_download_url.clone())
            .ok_or_else(|| format!("the release has no {name}"))
    };
    Ok(Release {
        version,
        page: release.html_url.clone(),
        setup_url: url_of(SETUP_ASSET)?,
        sums_url: url_of(SUMS_ASSET)?,
    })
}

/// The SHA-256 (lowercase hex) that `sums` lists for `name`. The lines are `<hex>  <name>`, as
/// `sha256sum` writes them (a `*` before the name, for binary mode, is allowed).
pub fn checksum_for(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.trim().split_once(char::is_whitespace)?;
        let file = file.trim_start().trim_start_matches('*');
        let hash = hash.to_ascii_lowercase();
        (file == name && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
            .then_some(hash)
    })
}

/// Whether it is time to ask again: never asked, a day since the last time, or the clock went back.
pub fn check_due(last_check_ms: Option<i64>, now_ms: i64) -> bool {
    match last_check_ms {
        None => true,
        Some(last) => now_ms < last || now_ms - last >= CHECK_EVERY_MS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASE: &str = r#"{
        "tag_name": "v0.2.0", "draft": false, "prerelease": false,
        "html_url": "https://github.com/laidpaper/Inkr/releases/tag/v0.2.0",
        "assets": [
            {"name": "InkrSetup.exe", "browser_download_url": "https://github.com/x/InkrSetup.exe"},
            {"name": "inkr.exe", "browser_download_url": "https://github.com/x/inkr.exe"},
            {"name": "SHA256SUMS", "browser_download_url": "https://github.com/x/SHA256SUMS"}
        ]
    }"#;

    #[test]
    fn versions_parse_and_compare() {
        assert_eq!(Version::parse("v0.1.2"), Some(Version(0, 1, 2)));
        assert_eq!(Version::parse("1.10.0"), Some(Version(1, 10, 0)));
        assert_eq!(Version::parse("0.2.0-beta"), None);
        assert_eq!(Version::parse("0.2"), None);
        assert_eq!(Version::parse("0.2.0.1"), None);
        assert_eq!(Version::parse("latest-build"), None);
        assert!(Version(0, 10, 0) > Version(0, 9, 9));
        assert!(Version(1, 0, 0) > Version(0, 99, 99));
        assert_eq!(Version(0, 1, 0).to_string(), "0.1.0");
    }

    #[test]
    fn a_release_gives_its_installer_and_checksums() {
        let release = parse_release(RELEASE).expect("release");
        assert_eq!(release.version, Version(0, 2, 0));
        assert_eq!(release.setup_url, "https://github.com/x/InkrSetup.exe");
        assert_eq!(release.sums_url, "https://github.com/x/SHA256SUMS");
        assert!(release.page.ends_with("/v0.2.0"));
    }

    #[test]
    fn unfinished_or_incomplete_releases_are_refused() {
        assert!(
            parse_release(&RELEASE.replace("\"prerelease\": false", "\"prerelease\": true"))
                .is_err()
        );
        assert!(parse_release(&RELEASE.replace("\"draft\": false", "\"draft\": true")).is_err());
        assert!(parse_release(&RELEASE.replace("\"SHA256SUMS\"", "\"other\"")).is_err());
        assert!(parse_release(
            &RELEASE.replace("https://github.com/x/InkrSetup", "http://x/InkrSetup")
        )
        .is_err());
        assert!(parse_release(&RELEASE.replace("v0.2.0\"", "latest-build\"")).is_err());
        assert!(parse_release("<html>").is_err());
    }

    #[test]
    fn checksums_are_found_by_name() {
        let hash = "AB".repeat(32);
        let sums = format!("{}  inkr.exe\n{hash}  InkrSetup.exe\n", "cd".repeat(32));
        assert_eq!(checksum_for(&sums, "InkrSetup.exe"), Some("ab".repeat(32)));
        assert_eq!(
            checksum_for(&format!("{hash} *InkrSetup.exe"), "InkrSetup.exe"),
            Some("ab".repeat(32))
        );
        assert_eq!(checksum_for(&sums, "missing.exe"), None);
        assert_eq!(checksum_for("abc  InkrSetup.exe", "InkrSetup.exe"), None);
    }

    #[test]
    fn a_check_is_due_once_a_day() {
        assert!(check_due(None, 0));
        assert!(!check_due(Some(1_000), 1_000 + CHECK_EVERY_MS - 1));
        assert!(check_due(Some(1_000), 1_000 + CHECK_EVERY_MS));
        assert!(check_due(Some(5_000), 1_000));
    }
}
