//! Updates (ADR-014): once a day, while the setting is on, ask GitHub for the newest release. If it
//! is newer, an installed Inkr downloads its installer in the background, checks it against the
//! release's `SHA256SUMS` and offers "Restart to update"; a copy that was not installed (a plain
//! `inkr.exe`) only says that a new version is out and links to it.
//!
//! What is downloaded lives in `%LOCALAPPDATA%\Inkr\updates`: `InkrSetup-<version>.exe` once it
//! has passed the check (a `.part` file before), and `checked`, the time of the last question.
//! Nothing is sent but the requests themselves.

use std::{
    io::Read as _,
    path::{Path, PathBuf},
    time::Duration,
};

use futures::channel::oneshot;
use gpui::{App, AppContext as _, Entity, Global};
use inkr_core::update::{self, Release, Version};
use sha2::{Digest as _, Sha256};

use crate::{app_windows, data, session, settings};

/// The largest installer accepted.
const MAX_SETUP_BYTES: u64 = 64 * 1024 * 1024;
/// The largest answer accepted for the release description and the checksums.
const MAX_TEXT_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Offer {
    None,
    /// Downloaded and checked: installing needs only a restart.
    Ready {
        version: Version,
        installer: PathBuf,
    },
    /// A newer version exists, but this copy was not installed with the installer.
    Available {
        version: Version,
        page: String,
    },
}

pub struct Model {
    pub offer: Offer,
    /// The notice was closed: it stays away for this run.
    pub dismissed: bool,
}

struct Handle(Entity<Model>);

impl Global for Handle {}

pub fn model(cx: &App) -> Entity<Model> {
    cx.global::<Handle>().0.clone()
}

fn current() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version(0, 0, 0))
}

fn folder() -> Option<PathBuf> {
    data::root().map(|root| root.join("updates"))
}

/// Where the installer puts Inkr; only such a copy updates itself.
fn installed() -> bool {
    let (Ok(exe), Some(local)) = (std::env::current_exe(), dirs::data_local_dir()) else {
        return false;
    };
    let expected = local.join("Programs").join("Inkr");
    exe.parent().is_some_and(|dir| {
        dir.to_string_lossy()
            .eq_ignore_ascii_case(&expected.to_string_lossy())
    })
}

/// Whether this run may ask at all. Debug builds and scripted runs do not, unless a test names
/// its own release description with `INKR_UPDATE_URL`.
fn release_url() -> Option<String> {
    #[cfg(any(debug_assertions, feature = "test-hook"))]
    {
        if let Ok(url) = std::env::var("INKR_UPDATE_URL") {
            return Some(url);
        }
        if cfg!(debug_assertions) || crate::test_hook::active() {
            return None;
        }
    }
    Some(update::LATEST_RELEASE_URL.to_owned())
}

/// Sets up the model, offers an installer downloaded earlier, and starts the daily check if it is
/// due. Call once, after [`settings::init`].
pub fn init(cx: &mut App) {
    let offer = folder()
        .and_then(|f| ready_installer(&f, current()))
        .map_or(Offer::None, |(version, installer)| Offer::Ready {
            version,
            installer,
        });
    if let Offer::Ready { version, .. } = &offer {
        tracing::info!(%version, "an update is ready to install");
    }
    let model = cx.new(|_| Model {
        offer,
        dismissed: false,
    });
    cx.set_global(Handle(model));
    check_if_due(cx);
}

/// The newest checked installer in `folder` newer than `current`; older ones are deleted.
fn ready_installer(folder: &Path, current: Version) -> Option<(Version, PathBuf)> {
    let entries = std::fs::read_dir(folder).ok()?;
    let mut newest: Option<(Version, PathBuf)> = None;
    for path in entries.flatten().map(|e| e.path()) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        let version = name
            .as_deref()
            .and_then(|n| n.strip_prefix("InkrSetup-")?.strip_suffix(".exe"))
            .and_then(Version::parse);
        let Some(version) = version else {
            if name.is_some_and(|n| n.ends_with(".part")) {
                let _ = std::fs::remove_file(&path);
            }
            continue;
        };
        if version <= current || newest.as_ref().is_some_and(|(v, _)| *v >= version) {
            let _ = std::fs::remove_file(&path);
            continue;
        }
        if let Some((_, older)) = newest.replace((version, path)) {
            let _ = std::fs::remove_file(older);
        }
    }
    newest
}

fn last_check(folder: &Path) -> Option<i64> {
    std::fs::read_to_string(folder.join("checked"))
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// Asks for the newest release if the setting is on and a day has passed.
pub fn check_if_due(cx: &mut App) {
    if !settings::get(cx).check_for_updates {
        return;
    }
    let (Some(url), Some(folder)) = (release_url(), folder()) else {
        return;
    };
    if !matches!(model(cx).read(cx).offer, Offer::None) {
        return;
    }
    let now = data::now_ms();
    if !update::check_due(last_check(&folder), now) {
        return;
    }
    check(url, folder, now, cx);
}

/// "Check now" in the settings: asks whatever the time of the last check.
pub fn check_now(cx: &mut App) {
    let (Some(url), Some(folder)) = (release_url(), folder()) else {
        tracing::info!("this build does not check for updates");
        return;
    };
    check(url, folder, data::now_ms(), cx);
}

fn check(url: String, folder: PathBuf, now: i64, cx: &mut App) {
    let install = installed();
    let (tx, rx) = oneshot::channel();
    // Blocking network work, on a thread of its own so that nothing waits for it.
    let spawned = std::thread::Builder::new()
        .name("update".into())
        .spawn(move || {
            let _ = tx.send(look_for_update(&url, &folder, now, install));
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "could not start the update check");
        return;
    }
    cx.spawn(async move |cx| {
        let offer = match rx.await {
            Ok(Ok(offer)) => offer,
            Ok(Err(e)) => {
                tracing::info!(error = %e, "update check failed");
                return;
            }
            Err(_) => return,
        };
        let _ = cx.update(|cx| {
            model(cx).update(cx, |m, cx| {
                if m.offer != offer && offer != Offer::None {
                    m.offer = offer;
                    m.dismissed = false;
                    cx.notify();
                }
            })
        });
    })
    .detach();
}

/// The update thread's work: ask, compare, and for an installed copy download and check.
fn look_for_update(url: &str, folder: &Path, now: i64, install: bool) -> Result<Offer, String> {
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let _ = std::fs::write(folder.join("checked"), now.to_string());
    let json = String::from_utf8(get(url, MAX_TEXT_BYTES)?).map_err(|e| e.to_string())?;
    let release = update::parse_release(&json)?;
    let current = current();
    tracing::info!(newest = %release.version, %current, "update check");
    if release.version <= current {
        return Ok(Offer::None);
    }
    if !install {
        return Ok(Offer::Available {
            version: release.version,
            page: release.page,
        });
    }
    let installer = download(&release, folder)?;
    Ok(Offer::Ready {
        version: release.version,
        installer,
    })
}

/// Downloads the release's installer and keeps it only if its SHA-256 is the listed one.
fn download(release: &Release, folder: &Path) -> Result<PathBuf, String> {
    let sums =
        String::from_utf8(get(&release.sums_url, MAX_TEXT_BYTES)?).map_err(|e| e.to_string())?;
    let expected = update::checksum_for(&sums, update::SETUP_ASSET)
        .ok_or("the checksums do not list the installer")?;
    let bytes = get(&release.setup_url, MAX_SETUP_BYTES)?;
    let actual = hex(&Sha256::digest(&bytes));
    if actual != expected {
        return Err(format!(
            "the installer's checksum is {actual}, not {expected}"
        ));
    }
    let path = folder.join(format!("InkrSetup-{}.exe", release.version));
    let part = path.with_extension("exe.part");
    std::fs::write(&part, &bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&part, &path).map_err(|e| e.to_string())?;
    tracing::info!(path = %path.display(), "update downloaded and checked");
    Ok(path)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Fetches `url` with Windows' own TLS (like the filter lists, ADR-007), at most `limit` bytes.
fn get(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(300)))
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into();
    let mut response = agent
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > limit {
        return Err(format!("{url} is larger than {limit} bytes"));
    }
    Ok(bytes)
}

/// The notice was closed.
pub fn dismiss(cx: &mut App) {
    model(cx).update(cx, |m, cx| {
        m.dismissed = true;
        cx.notify();
    });
}

/// Saves the session, starts the installer quietly (it starts Inkr again when it is done) and
/// closes every window.
pub fn restart_to_update(cx: &mut App) {
    let Offer::Ready { installer, version } = model(cx).read(cx).offer.clone() else {
        return;
    };
    if !installer.is_file() {
        tracing::warn!(path = %installer.display(), "the downloaded installer is gone");
        model(cx).update(cx, |m, cx| {
            m.offer = Offer::None;
            cx.notify();
        });
        return;
    }
    // Every window is kept for the next start, not only the last to close.
    session::model(cx).update(cx, |s, cx| s.save_all(cx));
    data::flush(cx);
    let started = std::process::Command::new(&installer)
        .args([
            "/VERYSILENT",
            "/SUPPRESSMSGBOXES",
            "/NORESTART",
            "/update=1",
        ])
        .spawn();
    if let Err(e) = started {
        tracing::warn!(error = %e, "could not start the installer");
        return;
    }
    tracing::info!(%version, "restarting to update");
    for handle in app_windows::browser_windows(cx) {
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_newest_installer_newer_than_this_version_is_kept() {
        let folder = std::env::temp_dir().join(format!("inkr-update-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("folder");
        for name in [
            "InkrSetup-0.1.0.exe",
            "InkrSetup-0.2.0.exe",
            "InkrSetup-0.3.0.exe",
            "InkrSetup-0.4.0.exe.part",
            "checked",
        ] {
            std::fs::write(folder.join(name), "x").expect("file");
        }
        let found = ready_installer(&folder, Version(0, 1, 0));
        assert_eq!(
            found,
            Some((Version(0, 3, 0), folder.join("InkrSetup-0.3.0.exe")))
        );
        let mut left: Vec<String> = std::fs::read_dir(&folder)
            .expect("read")
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left, ["InkrSetup-0.3.0.exe", "checked"]);
        assert_eq!(ready_installer(&folder, Version(0, 3, 0)), None);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn hex_is_lowercase() {
        assert_eq!(hex(&[0x00, 0xab, 0xff]), "00abff");
    }
}
