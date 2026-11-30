//! Custom server plugins can register MCPs at runtime, outside the configuration documents.
//! Check the user's native config directory before opening a server and check additional
//! directory/document sources reported by OpenCode before giving it a prompt.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;

pub(super) fn declared(doc: &Value) -> bool {
    ["plugin", "plugins"]
        .iter()
        .filter_map(|key| doc.get(key))
        .any(|value| {
            // OpenCode also accepts removal operations, which cannot add a server plugin.
            value.as_array().is_none_or(|entries| {
                entries
                    .iter()
                    .any(|entry| !entry.as_str().is_some_and(|name| name.starts_with('-')))
            })
        })
}

pub(super) fn check_directory(dir: &Path) -> io::Result<()> {
    for name in ["plugin", "plugins"] {
        let entries = match fs::read_dir(dir.join(name)) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        for entry in entries {
            check_entry(&entry?.path())?;
        }
    }
    Ok(())
}

pub(super) fn check_global(
    dir: &Path,
    explicit: Option<PathBuf>,
    root: Option<&Path>,
) -> Option<()> {
    if !super::outside_workspace(dir, root) {
        return None;
    }
    check_directory(dir).ok()?;
    let files = [dir.join("opencode.json"), dir.join("opencode.jsonc")];
    for file in files.into_iter().chain(explicit) {
        check_file(&file, root)?;
    }
    Some(())
}

fn check_entry(path: &Path) -> io::Result<()> {
    // The native source scanner includes package directories and .js or .ts files,
    // including symlinks to those entries. Other files are not plugin entry points.
    let kind = fs::metadata(path)?;
    let script = path
        .extension()
        .is_some_and(|ext| ext == "js" || ext == "ts");
    if kind.is_dir() || kind.is_file() && script {
        return Err(io::ErrorKind::Unsupported.into());
    }
    Ok(())
}

fn check_file(file: &Path, root: Option<&Path>) -> Option<()> {
    let path = match file.canonicalize() {
        Ok(path) => path,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Some(()),
        Err(_) => return None,
    };
    if !super::outside_workspace(&path, root) {
        return None;
    }
    let doc = super::project::read_document(&path).ok()??;
    (!declared(&doc)).then_some(())
}
