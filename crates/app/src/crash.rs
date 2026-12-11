//! What is left behind when the browser dies: a panic writes a small report to
//! `%LOCALAPPDATA%\Inkr\crashes` before the process ends (release builds abort on panic), and any
//! other crash (an access violation in a library) a minidump (`inkr_engine::install_crash_dumps`,
//! P9 9.6). Nothing is ever sent anywhere.

use std::{
    backtrace::Backtrace,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

/// One report per process: a panic often brings a second one with it on the way out.
static REPORTED: AtomicBool = AtomicBool::new(false);

use crate::data;

/// Reports kept; older ones are deleted.
const KEPT: usize = 20;

/// `%LOCALAPPDATA%\Inkr\crashes`.
pub fn folder() -> Option<PathBuf> {
    data::root().map(|root| root.join("crashes"))
}

/// The files in `folder` with this extension, oldest first (the names carry the time).
fn files(folder: &Path, extension: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == extension))
        .collect();
    found.sort();
    found
}

/// Deletes the oldest files with this extension beyond `keep`.
fn prune_to(folder: &Path, extension: &str, keep: usize) {
    for old in files(folder, extension).iter().rev().skip(keep) {
        let _ = fs::remove_file(old);
    }
}

/// Deletes the oldest reports beyond [`KEPT`] - 1, making room for one more.
fn prune(folder: &Path) {
    prune_to(folder, "txt", KEPT - 1);
}

fn write(folder: &Path, text: &str) {
    if fs::create_dir_all(folder).is_err() {
        return;
    }
    prune(folder);
    let name = format!("crash-{:015}-{}.txt", data::now_ms(), std::process::id());
    let _ = fs::write(folder.join(name), text);
}

/// Installs the reporters: the panic hook here and the engine's minidump writer. The usual panic
/// handling (printing the message) still happens.
pub fn install() {
    if let Some(folder) = folder() {
        // Dumps are larger than reports (a few MB each), so fewer are kept; one more fits.
        prune_to(&folder, "dmp", KEPT / 2 - 1);
        if let Some(newest) = files(&folder, "dmp").last() {
            tracing::info!(dump = %newest.display(), "newest crash dump");
        }
        inkr_engine::install_crash_dumps(&folder);
    }
    // A way to check the dump writer: debug builds crash on purpose when asked to.
    #[cfg(debug_assertions)]
    {
        if std::env::var("INKR_CRASH").is_ok_and(|v| v == "access-violation") {
            inkr_engine::crash_for_test();
        }
    }

    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        // Nothing here may panic again.
        if let Some(folder) = folder().filter(|_| !REPORTED.swap(true, Ordering::Relaxed)) {
            let thread = std::thread::current();
            let report = format!(
                "Inkr {version}\nthread: {thread}\n{panic}\n\n{backtrace}\n",
                version = env!("CARGO_PKG_VERSION"),
                thread = thread.name().unwrap_or("unnamed"),
                backtrace = Backtrace::force_capture(),
            );
            write(&folder, &report);
        }
        tracing::error!("panic: {panic}");
        usual(panic);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_newest_reports_are_kept() {
        let folder = std::env::temp_dir().join(format!("inkr-crash-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).expect("folder");
        for n in 0..30 {
            fs::write(folder.join(format!("crash-{n:03}.txt")), "x").expect("report");
        }
        write(&folder, "newest");
        let mut names: Vec<String> = fs::read_dir(&folder)
            .expect("read")
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names.len(), KEPT);
        assert!(!names.contains(&"crash-000.txt".to_owned()));
        assert!(names.contains(&"crash-029.txt".to_owned()));
        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn dumps_are_pruned_apart_from_reports() {
        let folder = std::env::temp_dir().join(format!("inkr-dump-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).expect("folder");
        for n in 0..15 {
            fs::write(folder.join(format!("crash-{n:03}.dmp")), "x").expect("dump");
            fs::write(folder.join(format!("crash-{n:03}.txt")), "x").expect("report");
        }
        prune_to(&folder, "dmp", 9);
        let dumps = files(&folder, "dmp");
        assert_eq!(dumps.len(), 9);
        assert!(dumps[0].ends_with("crash-006.dmp"));
        assert_eq!(files(&folder, "txt").len(), 15);
        let _ = fs::remove_dir_all(&folder);
    }
}
