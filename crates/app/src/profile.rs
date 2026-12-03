//! The profile this process shows, and starting processes for the others (ADR-008).

use std::{fs::File, path::PathBuf, process::Command, sync::OnceLock};

use gpui::{App, Global};
use inkr_core::{LaunchOptions, ProfileInfo, Profiles};

use crate::data;

static OPTIONS: OnceLock<LaunchOptions> = OnceLock::new();

/// What the command line asked for. Call once, first thing.
pub fn set_options(options: LaunchOptions) {
    let _ = OPTIONS.set(options);
}

pub fn options() -> LaunchOptions {
    OPTIONS.get().cloned().unwrap_or_default()
}

/// Whether this process browses privately: nothing about the pages visited is kept.
pub fn is_private() -> bool {
    OPTIONS.get().is_some_and(|o| o.private)
}

struct Current {
    /// Whether this process restores and saves the profile's session.
    keeps_session: bool,
    /// Held for the life of the process.
    _lock: Option<File>,
}

impl Global for Current {}

/// Takes the profile's lock if this is its first process. Call after [`data::init`], which makes
/// sure the data folder is where it belongs.
pub fn init(cx: &mut App) {
    let lock = if is_private() { None } else { take_lock() };
    cx.set_global(Current {
        keeps_session: lock.is_some(),
        _lock: lock,
    });
    let options = options();
    tracing::info!(
        profile = %options.profile,
        private = options.private,
        keeps_session = cx.global::<Current>().keeps_session,
        "profile"
    );
}

fn take_lock() -> Option<File> {
    let folder = data::profile_dir()?;
    let opened = std::fs::create_dir_all(&folder).and_then(|()| {
        File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(folder.join("inkr.lock"))
    });
    match opened {
        Ok(file) => match file.try_lock() {
            Ok(()) => Some(file),
            Err(e) => {
                tracing::info!(error = %e, "the profile is open in another process already");
                None
            }
        },
        Err(e) => {
            tracing::warn!(error = %e, "could not open the profile's lock file");
            None
        }
    }
}

pub fn keeps_session(cx: &App) -> bool {
    cx.global::<Current>().keeps_session
}

fn list_path() -> Option<PathBuf> {
    data::root().map(|root| root.join("profiles.json"))
}

/// Every profile. Read from disk each time: another process may have added one.
pub fn all() -> Profiles {
    list_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map_or_else(Profiles::default, |json| Profiles::from_json(&json))
}

/// The profile this process shows.
pub fn current() -> ProfileInfo {
    let id = options().profile;
    all().get(&id).cloned().unwrap_or_else(|| ProfileInfo {
        name: id.clone(),
        id,
        color: 0,
    })
}

/// Adds a profile to the list and opens it.
pub fn create_and_open() -> anyhow::Result<()> {
    use anyhow::Context as _;

    let path = list_path().context("no data folder")?;
    let mut profiles = all();
    let added = profiles.add();
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).context("making the data folder")?;
    }
    let temp = path.with_extension("tmp");
    std::fs::write(&temp, profiles.to_json()).context("writing the profile list")?;
    std::fs::rename(&temp, &path).context("replacing the profile list")?;
    spawn(&LaunchOptions {
        profile: added.id,
        ..LaunchOptions::default()
    })
}

/// Starts another process of the browser with `options`.
pub fn spawn(options: &LaunchOptions) -> anyhow::Result<()> {
    use anyhow::Context as _;

    let exe = std::env::current_exe().context("no path to this program")?;
    let mut command = Command::new(exe);
    command.args(options.to_args());
    #[cfg(any(debug_assertions, feature = "test-hook"))]
    crate::test_hook::prepare_child(&mut command, options);
    let child = command.spawn().context("starting another Inkr")?;
    tracing::info!(pid = child.id(), args = ?options.to_args(), "started another process");
    Ok(())
}
