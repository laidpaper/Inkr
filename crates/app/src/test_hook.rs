//! A seam for the smoke scripts, **debug builds only**. Shortcuts with Ctrl/Alt/Shift cannot be
//! tested by posting window messages (modifiers are read from the real keyboard), and the scripts
//! must never inject real input. So when `INKR_TEST_COMMANDS` names a file, each keystroke
//! written to it (one per line, in the shortcut table's spelling, e.g. `ctrl-f`) runs exactly as
//! if a focused page had forwarded it. A driven run also never resizes the window for fullscreen,
//! which would cover the user's screen.

use std::{path::PathBuf, time::Duration};

use gpui::{App, Entity};
use inkr_core::{LifecyclePolicy, ShortcutKey};

use crate::{app_windows, browser_window::BrowserWindow};

const ENV: &str = "INKR_TEST_COMMANDS";

/// Whether a script is driving this run.
pub fn active() -> bool {
    std::env::var_os(ENV).is_some()
}

pub fn start(cx: &mut App) {
    let Some(path) = std::env::var_os(ENV).map(PathBuf::from) else {
        return;
    };
    tracing::warn!(path = %path.display(), "test hook active");
    cx.spawn(async move |cx| {
        let mut done = 0;
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            // Only complete lines, so a half-written one waits for the next round.
            let complete = text.rfind('\n').map_or("", |end| &text[..end]);
            for line in complete.lines().skip(done) {
                done += 1;
                let stroke = line.trim().to_owned();
                if cx.update(|cx| run(&stroke, cx)).is_err() {
                    return;
                }
            }
        }
    })
    .detach();
}

/// What a line asks for.
enum Command {
    Key(ShortcutKey),
    /// `restore <url>`: a tab that has no page until it is activated, as a restored one will be.
    Restore(String),
    /// `dump`: write what the window and the database hold to the log, for the scripts to read.
    Dump,
    /// `open <url>`: a background tab, as a link opened from the active tab would be.
    OpenInBackground(String),
    /// `go <url>`: the active tab navigates, as after Enter in the address bar. For tests of
    /// other things than typing, which a desktop nobody looks at sometimes garbles.
    Go(String),
    /// `ext <path>`: adds the extension at `path`, as after choosing it in the file dialog.
    AddExtension(String),
    /// `panic`: dies as a bug would, to check what is left behind.
    Panic,
    /// `key <keystroke>`: any keystroke, sent to the window as typed (`key shift-delete`). The
    /// modifiers cannot be posted as messages: GPUI reads them from the real keyboard.
    Typed(gpui::Keystroke),
}

fn parse(text: &str) -> Option<Command> {
    if text == "panic" {
        return Some(Command::Panic);
    }
    if text == "dump" {
        return Some(Command::Dump);
    }
    if let Some(path) = text.strip_prefix("ext ") {
        return Some(Command::AddExtension(path.trim().to_owned()));
    }
    if let Some(url) = text.strip_prefix("go ") {
        return Some(Command::Go(url.trim().to_owned()));
    }
    if let Some(url) = text.strip_prefix("restore ") {
        return Some(Command::Restore(url.trim().to_owned()));
    }
    if let Some(stroke) = text.strip_prefix("key ") {
        return gpui::Keystroke::parse(stroke.trim())
            .ok()
            .map(Command::Typed);
    }
    match text.strip_prefix("open ") {
        Some(url) => Some(Command::OpenInBackground(url.trim().to_owned())),
        None => ShortcutKey::from_stroke(text).map(Command::Key),
    }
}

/// Runs a line: `ctrl-t` in the newest browser window, or `1:ctrl-t` in the oldest (2 the next,
/// and so on). Either may be `open <url>` instead of a keystroke.
fn run(line: &str, cx: &mut App) {
    // A leading "<n>:" picks the window (a URL has a colon too).
    let (window, stroke) = match line
        .split_once(':')
        .filter(|(n, _)| n.bytes().all(|b| b.is_ascii_digit()))
    {
        Some((number, stroke)) => (number.parse::<usize>().ok(), stroke),
        None => (None, line),
    };
    let Some(command) = parse(stroke) else {
        tracing::warn!(%stroke, "test hook: unknown command");
        return;
    };
    let windows = app_windows::browser_windows(cx);
    let chosen = match window {
        Some(number) => windows.get(number.saturating_sub(1)),
        None => windows.last(),
    };
    let Some(&handle) = chosen else {
        return;
    };
    let result = handle.update(cx, |root, window, cx| {
        // Typed keys go through the window to whatever has focus, which may update the view:
        // not from inside an update of it.
        let command = match command {
            Command::Typed(keystroke) => {
                tracing::debug!(%stroke, "test hook");
                window.dispatch_keystroke(keystroke, cx);
                return;
            }
            other => other,
        };
        let view: Result<Entity<BrowserWindow>, _> = root.view().clone().downcast();
        if let Ok(view) = view {
            tracing::debug!(%stroke, "test hook");
            view.update(cx, |this, cx| match command {
                Command::Key(key) => this.run_shortcut(key, window, cx),
                Command::OpenInBackground(url) => this.open_in_background(&url, window, cx),
                Command::Restore(url) => this.restore_tab(&url, cx),
                Command::Go(url) => this.navigate_active(url, window, cx),
                Command::AddExtension(path) => this.add_extension(path.into(), window, cx),
                Command::Dump => this.dump_state(window, cx),
                Command::Panic => panic!("test hook: a deliberate panic"),
                Command::Typed(_) => {}
            });
        }
    });
    if let Err(e) = result {
        tracing::warn!(error = %e, "test hook: window gone");
    }
}

/// `INKR_LIFECYCLE=tick=1,suspend=5,discard=20,max=4`: shorter rules for scripted runs.
pub fn override_policy(policy: &mut LifecyclePolicy) {
    let seconds = |name: &str| setting(name).map(Duration::from_secs);
    if let Some(d) = seconds("suspend") {
        policy.suspend_after = d;
    }
    if let Some(d) = seconds("discard") {
        policy.discard_after = d;
    }
    if let Some(max) = setting("max") {
        policy.max_live = max as usize;
    }
}

pub fn lifecycle_tick() -> Option<Duration> {
    setting("tick").map(Duration::from_secs)
}

fn setting(name: &str) -> Option<u64> {
    let text = std::env::var("INKR_LIFECYCLE").ok()?;
    text.split(',')
        .filter_map(|part| part.split_once('='))
        .find(|(key, _)| key.trim() == name)
        .and_then(|(_, value)| value.trim().parse().ok())
}

/// Another process of a scripted run gets a command file and a log of its own, named after what it
/// shows (`<commands>.<profile>[.private]`, plus `.log`), so the script can drive it separately.
pub fn prepare_child(command: &mut std::process::Command, options: &inkr_core::LaunchOptions) {
    let Some(path) = std::env::var_os(ENV) else {
        return;
    };
    let mut commands = path;
    commands.push(format!(
        ".{}{}",
        options.profile,
        if options.private { ".private" } else { "" }
    ));
    let mut log = commands.clone();
    log.push(".log");
    command.env(ENV, &commands);
    let _ = std::fs::write(&commands, "");
    match std::fs::File::create(&log) {
        Ok(file) => {
            command.stdout(file);
        }
        Err(e) => tracing::warn!(error = %e, "test hook: no log for the new process"),
    }
}

/// `INKR_FILTER_LISTS`: filter list files (separated by `;`) for a scripted run, which downloads
/// nothing. Without it nothing is blocked. The word `default` asks for the shipped lists, downloaded
/// as a normal run would (only `scripts/filters-real.ps1` does).
pub fn filter_lists() -> Vec<inkr_blocker::ListSource> {
    let Some(value) = std::env::var_os("INKR_FILTER_LISTS") else {
        return Vec::new();
    };
    if wants_default_lists() {
        return inkr_blocker::default_sources();
    }
    std::env::split_paths(&value)
        .enumerate()
        .map(|(index, path)| inkr_blocker::ListSource {
            name: format!("local{index}"),
            location: inkr_blocker::Location::File(path),
        })
        .collect()
}

/// Whether the run asked for what a normal one downloads.
pub fn wants_default_lists() -> bool {
    std::env::var_os("INKR_FILTER_LISTS").is_some_and(|v| v == "default")
}

/// `INKR_SCRIPTLETS`: a resources file for the scriptlet rules of a scripted run.
pub fn scriptlet_resources() -> Option<PathBuf> {
    std::env::var_os("INKR_SCRIPTLETS").map(PathBuf::from)
}

/// `INKR_NO_FILTER=1`: requests are not even looked at, to measure what looking costs.
pub fn filtering_off() -> bool {
    std::env::var_os("INKR_NO_FILTER").is_some()
}

/// `INKR_BROWSER_ARGS`: switches to try on the engine, to measure what they do.
pub fn browser_arguments() -> Option<String> {
    std::env::var("INKR_BROWSER_ARGS")
        .ok()
        .filter(|a| !a.is_empty())
}
