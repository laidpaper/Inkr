//! Downloads: what is known about one, how its progress is told, and how it is named on disk.

use std::path::{Path, PathBuf};

/// The number the engine gives a download; unique in this process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DownloadId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadState {
    Running,
    Paused,
    Completed,
    Cancelled,
    /// Stopped by an error (network, disk, security).
    Interrupted,
}

impl DownloadState {
    /// Whether bytes may still arrive without the user starting it again.
    pub fn is_active(self) -> bool {
        matches!(self, DownloadState::Running | DownloadState::Paused)
    }

    /// The word kept in the database.
    pub fn as_str(self) -> &'static str {
        match self {
            DownloadState::Running => "running",
            DownloadState::Paused => "paused",
            DownloadState::Completed => "completed",
            DownloadState::Cancelled => "cancelled",
            DownloadState::Interrupted => "interrupted",
        }
    }

    pub fn from_stored(word: &str) -> Self {
        match word {
            "running" => DownloadState::Running,
            "paused" => DownloadState::Paused,
            "completed" => DownloadState::Completed,
            "cancelled" => DownloadState::Cancelled,
            _ => DownloadState::Interrupted,
        }
    }
}

/// What the engine reports about a download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadEvent {
    /// A download wants to start. Nothing is written until the app answers with a path (or
    /// cancels).
    Starting {
        url: String,
        /// Where the engine would put it; only its file name matters.
        suggested_path: PathBuf,
        total: Option<u64>,
    },
    Progress {
        received: u64,
        total: Option<u64>,
        /// Seconds until it is expected to finish.
        seconds_left: Option<u64>,
    },
    State {
        state: DownloadState,
        received: u64,
        /// Whether an interrupted download can be taken up again.
        can_resume: bool,
    },
}

/// One download, as shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadItem {
    /// Names the download in the list and the database; unlike [`DownloadId`] it stays across runs.
    pub key: i64,
    /// Set while the engine knows the download.
    pub engine: Option<DownloadId>,
    pub url: String,
    pub path: PathBuf,
    pub total: Option<u64>,
    pub received: u64,
    pub seconds_left: Option<u64>,
    pub state: DownloadState,
    pub can_resume: bool,
    /// Unix ms.
    pub started_at: i64,
}

impl DownloadItem {
    pub fn file_name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.url.clone())
    }

    /// Takes in a report; returns whether the state changed.
    pub fn apply(&mut self, event: &DownloadEvent) -> bool {
        match event {
            DownloadEvent::Starting { .. } => false,
            DownloadEvent::Progress {
                received,
                total,
                seconds_left,
            } => {
                self.received = *received;
                self.total = total.or(self.total);
                self.seconds_left = *seconds_left;
                false
            }
            DownloadEvent::State {
                state,
                received,
                can_resume,
            } => {
                let changed = self.state != *state;
                self.state = *state;
                self.received = (*received).max(if *state == DownloadState::Completed {
                    self.received
                } else {
                    0
                });
                self.can_resume = *can_resume;
                if *state != DownloadState::Running {
                    self.seconds_left = None;
                }
                if *state == DownloadState::Completed {
                    self.total = Some(self.received);
                }
                changed
            }
        }
    }

    /// Done part, `0.0..=1.0`; `None` when the size is not known.
    pub fn fraction(&self) -> Option<f32> {
        let total = self.total.filter(|t| *t > 0)?;
        Some((self.received as f64 / total as f64).min(1.0) as f32)
    }

    /// One line saying how it is doing: `"12.0 MB of 100 MB · 8 s left"`.
    pub fn status(&self) -> String {
        let amount = match self.total {
            Some(total) => format!("{} of {}", format_bytes(self.received), format_bytes(total)),
            None => format_bytes(self.received),
        };
        match self.state {
            DownloadState::Running => match self.seconds_left {
                Some(s) => format!("{amount} · {} left", format_duration(s)),
                None => amount,
            },
            DownloadState::Paused => format!("Paused · {amount}"),
            DownloadState::Completed => format_bytes(self.received),
            DownloadState::Cancelled => "Cancelled".to_owned(),
            DownloadState::Interrupted => format!("Failed · {amount}"),
        }
    }
}

/// Seconds since 1970 of an ISO 8601 UTC time as WebView2 writes it (`2026-12-03T10:00:05.123Z`).
pub fn utc_seconds(iso: &str) -> Option<i64> {
    let (date, time) = iso.trim().strip_suffix('Z')?.split_once('T')?;
    let mut date = date.splitn(3, '-').map(str::parse::<i64>);
    let (year, month, day) = (date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?);
    let mut time = time
        .split('.')
        .next()?
        .splitn(3, ':')
        .map(str::parse::<i64>);
    let (hour, minute, second) = (time.next()?.ok()?, time.next()?.ok()?, time.next()?.ok()?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let days = crate::days_from_civil(year, month as u32, day as u32);
    Some(days * 86_400 + hour * 3600 + minute * 60 + second)
}

/// What the user asks of a download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadControl {
    Pause,
    Resume,
    Cancel,
}

/// `"512 B"`, `"1.5 KB"`, `"100 MB"`.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1023.95 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if value < 99.95 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.0} {}", UNITS[unit])
    }
}

fn format_duration(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{seconds} s"),
        60..3600 => format!("{} min", seconds / 60),
        _ => format!("{} h {} min", seconds / 3600, (seconds % 3600) / 60),
    }
}

/// A path in `folder` for a file called `name` that `taken` does not claim: `name.ext`,
/// `name (1).ext`, `name (2).ext`, …
pub fn free_path(folder: &Path, name: &str, taken: impl Fn(&Path) -> bool) -> PathBuf {
    let name = if name.trim().is_empty() {
        "download"
    } else {
        name
    };
    let first = folder.join(name);
    if !taken(&first) {
        return first;
    }
    // A leading dot is part of the name, not the start of an extension.
    let (stem, extension) = match name.rfind('.') {
        Some(at) if at > 0 => name.split_at(at),
        _ => (name, ""),
    };
    (1..10_000)
        .map(|n| folder.join(format!("{stem} ({n}){extension}")))
        .find(|path| !taken(path))
        .unwrap_or(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item() -> DownloadItem {
        DownloadItem {
            key: 1,
            engine: Some(DownloadId(1)),
            url: "https://a.test/f.zip".into(),
            path: PathBuf::from("dl").join("f.zip"),
            total: Some(1000),
            received: 0,
            seconds_left: None,
            state: DownloadState::Running,
            can_resume: false,
            started_at: 0,
        }
    }

    #[test]
    fn taken_names_get_a_number_before_the_extension() {
        let folder = Path::new("dl");
        let taken = ["a.pdf", "a (1).pdf", "noext", ".env", "x.tar.gz"].map(|n| folder.join(n));
        let free = |name: &str| free_path(folder, name, |p| taken.contains(&p.to_path_buf()));
        assert_eq!(free("b.pdf"), folder.join("b.pdf"));
        assert_eq!(free("a.pdf"), folder.join("a (2).pdf"));
        assert_eq!(free("noext"), folder.join("noext (1)"));
        assert_eq!(free(".env"), folder.join(".env (1)"));
        assert_eq!(free("x.tar.gz"), folder.join("x.tar (1).gz"));
        assert_eq!(free(""), folder.join("download"));
    }

    #[test]
    fn sizes_are_told_in_a_fitting_unit() {
        for (bytes, text) in [
            (0, "0 B"),
            (1023, "1023 B"),
            (1024, "1.0 KB"),
            (1536, "1.5 KB"),
            (100 * 1024 * 1024, "100 MB"),
            (1_048_575, "1.0 MB"),
            (3 * 1024 * 1024 * 1024, "3.0 GB"),
        ] {
            assert_eq!(format_bytes(bytes), text, "{bytes}");
        }
    }

    #[test]
    fn reports_change_what_is_shown() {
        let mut it = item();
        it.apply(&DownloadEvent::Progress {
            received: 500,
            total: None,
            seconds_left: Some(90),
        });
        assert_eq!(it.fraction(), Some(0.5));
        assert_eq!(it.status(), "500 B of 1000 B · 1 min left");
        assert!(it.apply(&DownloadEvent::State {
            state: DownloadState::Paused,
            received: 500,
            can_resume: true,
        }));
        assert_eq!(it.status(), "Paused · 500 B of 1000 B");
        assert!(it.state.is_active());
        it.apply(&DownloadEvent::State {
            state: DownloadState::Completed,
            received: 1000,
            can_resume: false,
        });
        assert_eq!((it.status().as_str(), it.fraction()), ("1000 B", Some(1.0)));
        assert!(!it.state.is_active());
    }

    #[test]
    fn states_survive_the_database() {
        for state in [
            DownloadState::Running,
            DownloadState::Paused,
            DownloadState::Completed,
            DownloadState::Cancelled,
            DownloadState::Interrupted,
        ] {
            assert_eq!(DownloadState::from_stored(state.as_str()), state);
        }
        assert_eq!(DownloadState::from_stored("?"), DownloadState::Interrupted);
    }

    #[test]
    fn end_times_are_read() {
        assert_eq!(utc_seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(utc_seconds("1970-01-02T01:02:03.456Z"), Some(90_123));
        for bad in ["", "soon", "1970-13-01T00:00:00Z", "1970-01-01T00:00:00"] {
            assert_eq!(utc_seconds(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_file_is_called_by_its_name() {
        assert_eq!(item().file_name(), "f.zip");
    }
}
