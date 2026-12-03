//! The profile's browser extensions on our side (ADR-010): unpacking what the user chose into the
//! profile, and remembering what was added. The engine does the installing.

use std::{
    cell::RefCell,
    fs, io,
    path::{Path, PathBuf},
    rc::Rc,
};

use anyhow::{bail, Context as _, Result};
use gpui::{App, Global};
use inkr_core::{ExtensionOutcome, ExtensionRecord, ExtensionRecords, Manifest};
use inkr_storage::queries;

use crate::{data, shields};

pub const KV_KEY: &str = "extensions";

/// More than any real extension has.
const MOST_FILES: usize = 20_000;
const MOST_BYTES: u64 = 400 * 1024 * 1024;

struct Records(Rc<RefCell<ExtensionRecords>>);

impl Global for Records {}

pub fn init(cx: &mut App) {
    let saved = data::storage(cx)
        .call_blocking(|conn| queries::kv_get(conn, KV_KEY))
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "could not read the extension records");
            None
        });
    let records = saved.map_or_else(Default::default, |json| ExtensionRecords::from_json(&json));
    cx.set_global(Records(Rc::new(RefCell::new(records))));
}

pub fn record(cx: &App, id: &str) -> Option<ExtensionRecord> {
    cx.global::<Records>().0.borrow().get(id).cloned()
}

/// Where the profile's extensions are unpacked.
fn folder() -> Option<PathBuf> {
    data::profile_dir().map(|dir| dir.join("extensions"))
}

/// An extension unpacked and waiting to be added.
#[derive(Debug, Clone)]
pub struct Prepared {
    pub path: PathBuf,
    name: String,
    manifest: Manifest,
}

/// Copies the extension the user chose (a folder, or a `.zip` of one) into the profile. Slow: run
/// it off the main thread.
pub fn prepare(source: &Path) -> Result<Prepared> {
    let into = folder().context("no data folder")?;
    let stamp = data::now_ms();
    prepare_into(source, &into, &format!("ext-{stamp}"))
}

fn prepare_into(source: &Path, into: &Path, name: &str) -> Result<Prepared> {
    let path = into.join(name);
    let result = unpack(source, &path).and_then(|()| {
        let root = root_of(&path)?;
        let json =
            fs::read_to_string(root.join("manifest.json")).context("reading manifest.json")?;
        Ok((root, Manifest::parse(&json).map_err(anyhow::Error::msg)?))
    });
    match result {
        Ok((root, manifest)) => Ok(Prepared {
            path: root,
            name: name.to_owned(),
            manifest,
        }),
        Err(e) => {
            let _ = fs::remove_dir_all(&path);
            Err(e)
        }
    }
}

fn unpack(source: &Path, into: &Path) -> Result<()> {
    if source.is_dir() {
        if into.starts_with(source) {
            bail!("that folder holds Inkr's own data");
        }
        copy_folder(source, into, &mut Budget::default())
    } else {
        unzip(source, into)
    }
}

#[derive(Default)]
struct Budget {
    files: usize,
    bytes: u64,
}

impl Budget {
    fn spend(&mut self, bytes: u64) -> Result<()> {
        self.files += 1;
        self.bytes = self.bytes.saturating_add(bytes);
        if self.files > MOST_FILES || self.bytes > MOST_BYTES {
            bail!("too big to be an extension");
        }
        Ok(())
    }
}

fn copy_folder(from: &Path, to: &Path, budget: &mut Budget) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from).context("reading the folder")? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        // Links are left behind: they could point anywhere.
        if kind.is_dir() {
            copy_folder(&entry.path(), &target, budget)?;
        } else if kind.is_file() {
            budget.spend(entry.metadata()?.len())?;
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn unzip(archive: &Path, into: &Path) -> Result<()> {
    let file = fs::File::open(archive).context("opening the file")?;
    let mut zip = zip::ZipArchive::new(file).context("this is not a .zip file")?;
    let mut budget = Budget::default();
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        // `None` for names that would leave the folder.
        let Some(relative) = entry.enclosed_name() else {
            bail!("the archive names a file outside itself");
        };
        let target = into.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&target)?;
        } else if entry.is_file() {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out = fs::File::create(&target)?;
            // The size is what is really written, not what the archive claims.
            let left = MOST_BYTES.saturating_sub(budget.bytes);
            let written = io::copy(&mut io::Read::take(&mut entry, left + 1), &mut out)?;
            budget.spend(written)?;
        }
    }
    Ok(())
}

/// The folder holding `manifest.json`: the unpacked one, or its only subfolder.
fn root_of(path: &Path) -> Result<PathBuf> {
    if path.join("manifest.json").is_file() {
        return Ok(path.to_owned());
    }
    let folders: Vec<PathBuf> = fs::read_dir(path)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    match folders.as_slice() {
        [only] if only.join("manifest.json").is_file() => Ok(only.clone()),
        _ => bail!("there is no manifest.json in it"),
    }
}

fn delete_folder(name: &str) {
    // Only ever a direct child of the extensions folder.
    let plain = name.starts_with("ext-") && !name.contains(['/', '\\', '.']);
    if let (true, Some(path)) = (plain, folder().map(|f| f.join(name))) {
        if let Err(e) = fs::remove_dir_all(&path) {
            tracing::debug!(path = %path.display(), error = %e, "extension folder not removed");
        }
    }
}

/// Takes in what the engine reported after an operation: updates the records, removes folders no
/// longer used, and hands the blocking over if an extension does it now.
pub fn settle(cx: &mut App, outcome: &ExtensionOutcome, prepared: Option<Prepared>) {
    let (unused, json, blocker) = {
        let mut records = cx.global::<Records>().0.borrow_mut();
        let mut unused = Vec::new();
        if let (Some(id), Some(prepared)) = (&outcome.added, prepared) {
            let enabled = outcome.entries.iter().any(|e| e.id == *id && e.enabled);
            unused.extend(records.insert(ExtensionRecord {
                id: id.clone(),
                folder: prepared.name,
                version: prepared.manifest.version,
                options_page: prepared.manifest.options_page,
                blocks_requests: prepared.manifest.blocks_requests,
                enabled,
            }));
        }
        unused.extend(records.follow(&outcome.entries));
        (unused, records.to_json(), records.blocker_active())
    };
    unused.iter().for_each(|name| delete_folder(name));
    data::storage(cx).run(move |conn| queries::kv_set(conn, KV_KEY, &json));
    shields::set_extension_blocks(cx, blocker);
}

/// Forgets an unpacked extension the engine would not take.
pub fn discard(prepared: &Prepared) {
    delete_folder(&prepared.name);
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("inkr-ext-test-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("temp dir");
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const MANIFEST: &str = r#"{"manifest_version":3,"name":"t","version":"2"}"#;

    fn zip_with(path: &Path, files: &[(&str, &str)]) {
        let mut zip = zip::ZipWriter::new(fs::File::create(path).expect("zip"));
        for (name, text) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .expect("entry");
            zip.write_all(text.as_bytes()).expect("write");
        }
        zip.finish().expect("finish");
    }

    #[test]
    fn folders_and_archives_are_unpacked() {
        let dir = TempDir::new("unpack");
        let source = dir.0.join("source");
        fs::create_dir_all(source.join("js")).expect("source");
        fs::write(source.join("manifest.json"), MANIFEST).expect("manifest");
        fs::write(source.join("js/a.js"), "1").expect("script");
        let into = dir.0.join("into");
        let copied = prepare_into(&source, &into, "ext-1").expect("folder");
        assert_eq!(copied.manifest.version, "2");
        assert!(copied.path.join("js/a.js").is_file());

        let archive = dir.0.join("a.zip");
        zip_with(
            &archive,
            &[("top/manifest.json", MANIFEST), ("top/b.js", "2")],
        );
        let unzipped = prepare_into(&archive, &into, "ext-2").expect("zip");
        assert_eq!(unzipped.path, into.join("ext-2").join("top"));
    }

    #[test]
    fn what_is_not_an_extension_leaves_nothing_behind() {
        let dir = TempDir::new("bad");
        let into = dir.0.join("into");
        let archive = dir.0.join("escape.zip");
        zip_with(
            &archive,
            &[("manifest.json", MANIFEST), ("../out.txt", "x")],
        );
        assert!(prepare_into(&archive, &into, "ext-1").is_err());
        assert!(!into.join("ext-1").exists() && !into.join("out.txt").exists());

        zip_with(&archive, &[("readme.txt", "x")]);
        assert!(prepare_into(&archive, &into, "ext-2").is_err());
        let text = dir.0.join("plain.txt");
        fs::write(&text, "x").expect("text");
        assert!(prepare_into(&text, &into, "ext-3").is_err());
        assert!(!into.join("ext-2").exists() && !into.join("ext-3").exists());
    }
}
