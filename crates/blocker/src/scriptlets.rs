//! uBlock Origin's scriptlets (ADR-009): its JavaScript modules, downloaded from one pinned
//! release. Turning them into the file the matcher reads needs a JavaScript engine, so the browser
//! does that by loading [`PAGE`] from the folder they are kept in.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use crate::lists;

/// The uBlock Origin release the scriptlets come from. Their code changes only with this line.
pub const UBLOCK_TAG: &str = "1.77.4";

/// The module that registers every scriptlet, relative to uBlock's `src/js/`.
const ENTRY: &str = "resources/scriptlets.js";

/// The page that reads the modules and reports them.
pub const PAGE: &str = "extract.html";

const PAGE_HTML: &str = "<!doctype html><meta charset=utf-8><script type=module \
                         src=extract.js></script>";
const PAGE_SCRIPT: &str = include_str!("extract.js");

/// More modules, or bigger ones, than uBlock's scriptlets have.
const MOST_MODULES: usize = 120;
const LARGEST_MODULE: usize = 1 << 20;

/// Where one release's modules are kept.
pub fn modules_dir(filters: &Path) -> PathBuf {
    filters.join("ubo").join(UBLOCK_TAG)
}

/// The converted file for the same release.
pub fn resources_path(filters: &Path) -> PathBuf {
    filters.join(format!("resources-{UBLOCK_TAG}.json"))
}

/// Written last: the folder holds every module.
fn done_mark(dir: &Path) -> PathBuf {
    dir.join("complete")
}

/// The folder to convert, if the modules are there and have not been converted yet.
pub fn waiting_for_conversion(filters: &Path) -> Option<PathBuf> {
    let dir = modules_dir(filters);
    (done_mark(&dir).is_file() && !resources_path(filters).is_file()).then_some(dir)
}

/// The paths a module imports, as written.
fn imports(source: &str) -> Vec<&str> {
    source
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            // `import './a.js';`, `import { a } from './a.js';` and the last line of a long one.
            let rest = line
                .strip_prefix("import ")
                .map(|rest| rest.split_once(" from ").map_or(rest, |(_, path)| path))
                .or_else(|| line.strip_prefix("} from "))
                .or_else(|| {
                    line.strip_prefix("export ")?
                        .split_once(" from ")
                        .map(|p| p.1)
                })?
                .trim_start();
            let quote = rest.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
            rest[1..].split(quote).next()
        })
        .collect()
}

/// The module `path` names from `from`, both relative to `src/js/`. `None` for anything that is not
/// a relative `.js` file inside that folder.
fn resolve(from: &str, path: &str) -> Option<String> {
    if !(path.starts_with("./") || path.starts_with("../")) || !path.ends_with(".js") {
        return None;
    }
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for part in path.split('/') {
        match part {
            "." => {}
            ".." => {
                parts.pop()?;
            }
            name if !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')) =>
            {
                parts.push(name)
            }
            _ => return None,
        }
    }
    Some(parts.join("/"))
}

/// Downloads the modules that are missing, following imports from the entry module. Blocks.
pub fn download(filters: &Path) -> Result<(), String> {
    download_with(filters, |path| {
        lists::fetch(&format!(
            "https://raw.githubusercontent.com/gorhill/uBlock/{UBLOCK_TAG}/src/js/{path}"
        ))
    })
}

fn download_with(
    filters: &Path,
    fetch: impl Fn(&str) -> Result<String, String>,
) -> Result<(), String> {
    let dir = modules_dir(filters);
    if done_mark(&dir).is_file() {
        return Ok(());
    }
    let write = |path: &Path, data: &str| -> Result<(), String> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        lists::write_atomically(path, data.as_bytes()).map_err(|e| e.to_string())
    };
    let mut wanted = vec![ENTRY.to_owned()];
    let mut seen = BTreeSet::new();
    while let Some(module) = wanted.pop() {
        if !seen.insert(module.clone()) {
            continue;
        }
        if seen.len() > MOST_MODULES {
            return Err("too many modules".to_owned());
        }
        let source = fetch(&module)?;
        if source.len() > LARGEST_MODULE || source.trim_start().starts_with('<') {
            return Err(format!("{module} is not a module"));
        }
        for path in imports(&source) {
            wanted.push(resolve(&module, path).ok_or_else(|| format!("{module} imports {path}"))?);
        }
        write(&dir.join("js").join(&module), &source)?;
    }
    write(&dir.join(PAGE), PAGE_HTML)?;
    write(&dir.join("extract.js"), PAGE_SCRIPT)?;
    write(&done_mark(&dir), UBLOCK_TAG)?;
    tracing::info!(
        modules = seen.len(),
        tag = UBLOCK_TAG,
        "scriptlet modules downloaded"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worker::tests::TempDir;

    #[test]
    fn imports_are_read_in_every_shape() {
        let source = "import './a.js';\nimport { b } from \"./b.js\";\nimport {\n    c,\n    d,\n\
                      } from '../c.js';\nexport { e } from './e.js';\nconst x = 'import ./no.js';\n\
                      // import './comment.js';\nexport const f = 1;";
        assert_eq!(imports(source), ["./a.js", "./b.js", "../c.js", "./e.js"]);
    }

    #[test]
    fn imports_cannot_leave_the_folder_or_the_web_server_path() {
        assert_eq!(
            resolve("resources/a.js", "./b.js").as_deref(),
            Some("resources/b.js")
        );
        assert_eq!(
            resolve("resources/a.js", "../c.js").as_deref(),
            Some("c.js")
        );
        for bad in [
            "../../x.js",
            "/etc/x.js",
            "https://evil.test/x.js",
            "x.js",
            "./x.json",
            "./a?b.js",
            "./a\\..\\b.js",
        ] {
            assert_eq!(resolve("resources/a.js", bad), None, "{bad}");
        }
    }

    #[test]
    fn the_modules_are_followed_from_the_entry_and_marked_complete() {
        let dir = TempDir::new("modules");
        let fetch = |path: &str| -> Result<String, String> {
            match path {
                "resources/scriptlets.js" => {
                    Ok("import './base.js';\nimport '../shared.js';".into())
                }
                "resources/base.js" => Ok("import './scriptlets.js';".into()),
                "shared.js" => Ok("export const a = 1;".into()),
                other => Err(format!("unexpected {other}")),
            }
        };
        assert_eq!(waiting_for_conversion(&dir.0), None);
        download_with(&dir.0, fetch).expect("download");
        let folder = waiting_for_conversion(&dir.0).expect("waiting");
        for file in ["js/resources/base.js", "js/shared.js", PAGE, "extract.js"] {
            assert!(folder.join(file).is_file(), "{file}");
        }
        // Nothing is fetched twice, and a converted release waits for nothing.
        download_with(&dir.0, |_| Err("no".into())).expect("already there");
        std::fs::write(resources_path(&dir.0), "[]").expect("write");
        assert_eq!(waiting_for_conversion(&dir.0), None);
    }

    #[test]
    fn a_failed_download_is_not_marked_complete() {
        let dir = TempDir::new("failed");
        assert!(download_with(&dir.0, |_| Ok("<html>".into())).is_err());
        assert!(download_with(&dir.0, |_| Err("offline".into())).is_err());
        assert_eq!(waiting_for_conversion(&dir.0), None);
    }
}
