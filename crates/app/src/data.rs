//! The user's data: where it lives on disk, and the database handle every window shares.

use std::path::{Path, PathBuf};

use gpui::{App, Global};
use inkr_core::DEFAULT_PROFILE_ID;
use inkr_storage::Storage;

/// The database, as an app-wide global (`cx.global::<Data>()`).
pub struct Data {
    pub storage: Storage,
}

impl Global for Data {}

/// The database handle of the running app.
pub fn storage(cx: &App) -> Storage {
    cx.global::<Data>().storage.clone()
}

/// `%LOCALAPPDATA%\Inkr`: what the profiles share. A scripted run keeps everything in the folder
/// it names instead, apart from the user's data.
pub fn root() -> Option<PathBuf> {
    #[cfg(any(debug_assertions, feature = "test-hook"))]
    if let Some(dir) = std::env::var_os("INKR_PROFILE_DIR") {
        return Some(dir.into());
    }
    dirs::data_local_dir().map(|dir| dir.join("Inkr"))
}

/// The folder of the profile in use: `%LOCALAPPDATA%\Inkr\Profiles\<id>`. (The default profile of
/// a scripted run is the folder it names itself.)
pub fn profile_dir() -> Option<PathBuf> {
    let id = crate::profile::options().profile;
    let root = root()?;
    if profile_overridden() && id == DEFAULT_PROFILE_ID {
        return Some(root);
    }
    Some(root.join("Profiles").join(id))
}

/// Whether a scripted run chose its own data folder.
pub fn profile_overridden() -> bool {
    cfg!(any(debug_assertions, feature = "test-hook"))
        && std::env::var_os("INKR_PROFILE_DIR").is_some()
}

/// Moves an old data folder into place and starts the database thread. Nothing here waits for the
/// disk beyond a rename: opening the database happens on its own thread.
pub fn init(cx: &mut App) {
    if let Some(root) = dirs::data_local_dir().filter(|_| !profile_overridden()) {
        move_old_profile(&root);
    }
    let storage = match profile_dir() {
        Some(dir) => Storage::open(&dir.join("inkr.db")),
        None => {
            tracing::error!("no %LOCALAPPDATA%: nothing will be remembered");
            Storage::open_in_memory()
        }
    };
    cx.set_global(Data { storage });
}

/// Waits for the database to write what is queued. Called before the app quits.
pub fn flush(cx: &App) {
    if cx.has_global::<Data>() {
        cx.global::<Data>().storage.flush();
    }
}

/// Unix milliseconds now.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// How far the local time is ahead of UTC, in seconds (0 if the system will not say).
pub fn local_offset_secs() -> i32 {
    time::UtcOffset::current_local_offset().map_or(0, |offset| offset.whole_seconds())
}

/// The app used to be called V-Browser and kept its data in `VBrowser`. The first run under the new
/// name moves that folder (profile and logs) instead of leaving it behind.
fn move_old_profile(data_root: &Path) {
    let (old, new) = (data_root.join("VBrowser"), data_root.join("Inkr"));
    if old.is_dir() && !new.exists() {
        match std::fs::rename(&old, &new) {
            Ok(()) => {
                tracing::info!(from = %old.display(), to = %new.display(), "moved the old profile")
            }
            Err(e) => tracing::warn!(error = %e, "could not move the old profile folder"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh directory under the system temp folder, removed at the end of the test.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("inkr-test-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("temp dir");
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_old_profile_folder_moves_once_and_never_over_a_new_one() {
        let root = TempDir::new("profile");
        let (old, new) = (root.0.join("VBrowser"), root.0.join("Inkr"));
        std::fs::create_dir_all(old.join("Profiles")).expect("old");
        std::fs::write(old.join("Profiles").join("marker"), b"1").expect("marker");

        move_old_profile(&root.0);
        assert!(!old.exists() && new.join("Profiles").join("marker").is_file());

        // An old folder that turns up later is left alone: the new one is the real one.
        std::fs::create_dir_all(&old).expect("old again");
        move_old_profile(&root.0);
        assert!(old.is_dir() && new.is_dir());

        // Nothing to move: no error.
        let empty = TempDir::new("empty");
        move_old_profile(&empty.0);
        assert!(!empty.0.join("Inkr").exists());
    }

    #[test]
    fn the_clock_gives_plausible_values() {
        // After 2024 and before 2200, in milliseconds.
        assert!((1_700_000_000_000..7_000_000_000_000).contains(&now_ms()));
        assert!(local_offset_secs().abs() <= 14 * 3600);
    }
}
