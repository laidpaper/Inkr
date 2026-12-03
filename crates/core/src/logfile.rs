//! A log file that cannot grow without end: when it is full it becomes the previous one, and a new
//! file is started. Together they stay within twice the limit.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

/// The size at which a log file is put aside.
pub const LOG_LIMIT: u64 = 5 * 1024 * 1024;

const NAME: &str = "inkr.log";
const PREVIOUS: &str = "inkr.1.log";

pub struct LogFile {
    folder: PathBuf,
    limit: u64,
    file: File,
    size: u64,
}

fn append(path: &Path) -> io::Result<(File, u64)> {
    let file = OpenOptions::new().create(true).append(true).open(path)?;
    let size = file.metadata()?.len();
    Ok((file, size))
}

impl LogFile {
    /// Opens (creating if needed) the log in `folder`, and removes the dated files earlier
    /// versions left there.
    pub fn open(folder: &Path, limit: u64) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        for entry in fs::read_dir(folder)?.flatten() {
            let name = entry.file_name();
            let dated = name
                .to_str()
                .and_then(|n| n.strip_prefix("inkr.log."))
                .is_some_and(|date| date.starts_with(|c: char| c.is_ascii_digit()));
            if dated {
                let _ = fs::remove_file(entry.path());
            }
        }
        let (file, size) = append(&folder.join(NAME))?;
        Ok(Self {
            folder: folder.to_owned(),
            limit,
            file,
            size,
        })
    }

    fn rotate(&mut self) -> io::Result<()> {
        let current = self.folder.join(NAME);
        // Another process of the browser may be writing the same file; if it cannot be moved,
        // writing goes on and the next write tries again.
        fs::rename(&current, self.folder.join(PREVIOUS))?;
        (self.file, self.size) = append(&current)?;
        Ok(())
    }
}

impl Write for LogFile {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if self.size > 0 && self.size.saturating_add(data.len() as u64) > self.limit {
            // Another process may have rotated already: go by what is on disk.
            match fs::metadata(self.folder.join(NAME)) {
                Ok(on_disk) if on_disk.len() < self.size => {
                    (self.file, self.size) = append(&self.folder.join(NAME))?;
                }
                _ => {
                    let _ = self.rotate();
                }
            }
        }
        self.file.write_all(data)?;
        self.size += data.len() as u64;
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_log_becomes_the_previous_one() {
        let folder = std::env::temp_dir().join(format!("inkr-log-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).expect("folder");
        fs::write(folder.join("inkr.log.2026-12-01"), "old").expect("dated");
        fs::write(folder.join("inkr.log.keep"), "not dated").expect("other");

        let mut log = LogFile::open(&folder, 10).expect("open");
        for line in ["aaaa\n", "bbbb\n", "cccc\n", "dddd\n", "eeee\n"] {
            log.write_all(line.as_bytes()).expect("write");
        }
        let read = |name: &str| fs::read_to_string(folder.join(name)).unwrap_or_default();
        assert_eq!(read(NAME), "eeee\n");
        assert_eq!(read(PREVIOUS), "cccc\ndddd\n");
        assert!(!folder.join("inkr.log.2026-12-01").exists());
        assert!(folder.join("inkr.log.keep").exists());

        // A line longer than the limit is written, not lost.
        log.write_all(b"a very long line\n").expect("write");
        assert_eq!(read(NAME), "a very long line\n");
        drop(log);
        let _ = fs::remove_dir_all(&folder);
    }
}
