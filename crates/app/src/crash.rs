//! What is left behind when the browser dies: a panic writes a small report to
//! `%LOCALAPPDATA%\Inkr\crashes` before the process ends (release builds abort on panic).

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

fn folder() -> Option<PathBuf> {
    data::root().map(|root| root.join("crashes"))
}

/// Deletes the oldest reports beyond [`KEPT`] - 1, making room for one more.
fn prune(folder: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let mut reports: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "txt"))
        .collect();
    // The names carry the time, so the oldest sort first.
    reports.sort();
    for old in reports.iter().rev().skip(KEPT - 1) {
        let _ = fs::remove_file(old);
    }
}

fn write(folder: &Path, text: &str) {
    if fs::create_dir_all(folder).is_err() {
        return;
    }
    prune(folder);
    let name = format!("crash-{:015}-{}.txt", data::now_ms(), std::process::id());
    let _ = fs::write(folder.join(name), text);
}

/// Installs the reporter. The usual handling (printing the message) still happens.
pub fn install() {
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
}
