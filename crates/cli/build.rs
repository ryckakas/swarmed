//! Builds the window's files into the command, for `swarmed serve` (`src/serve.rs`).
//!
//! Inside the repository, whose root holds `package.json` and `ui/`, every file under `ui/dist`
//! (what `pnpm build` leaves there) goes into `$OUT_DIR/ui.rs`, as a table of paths and their
//! bytes, `include_bytes!` of each, sorted so that the same files build the same command.
//! Files whose name starts with a dot are not the UI's, and are left out. Anywhere else, as a
//! crate from crates.io builds, the table is empty, and `serve` says how to get a command that
//! has the files. So it is, with a warning, where a file's path is not UTF-8, which
//! `include_bytes!` cannot be given: the command builds all the same. No dependency is needed
//! for it.

use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

fn main() -> io::Result<()> {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let root = manifest.join("..").join("..");
    let mut cargo = io::stdout().lock();
    writeln!(cargo, "cargo::rerun-if-changed=build.rs")?;
    let mut files = Vec::new();
    if root.join("package.json").is_file() && root.join("ui").is_dir() {
        let ui = root.join("ui");
        let dist = ui.join("dist");
        // Before the UI is built, any change under `ui/` may be the build that makes `dist`.
        let watched = if dist.is_dir() { &dist } else { &ui };
        writeln!(cargo, "cargo::rerun-if-changed={}", watched.display())?;
        if dist.is_dir() {
            listed(&dist, "", &mut files)?;
        }
    }
    files.sort();
    if let Some((_, path)) = files.iter().find(|(_, path)| path.to_str().is_none()) {
        writeln!(
            cargo,
            "cargo::warning=The window's files are not built into swarmed, so swarmed serve \
             serves nothing: {} is not UTF-8.",
            path.display()
        )?;
        files.clear();
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap_or_default());
    fs::write(out.join("ui.rs"), table(&files)?)
}

/// Adds the files under `folder` to `files`, each as its path under the UI's root (`under`,
/// joined by `/`) and its absolute path.
fn listed(folder: &Path, under: &str, files: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str().filter(|name| !name.starts_with('.')) else {
            continue;
        };
        let served = if under.is_empty() {
            name.to_string()
        } else {
            format!("{under}/{name}")
        };
        let kind = entry.file_type()?;
        if kind.is_dir() {
            listed(&entry.path(), &served, files)?;
        } else if kind.is_file() {
            files.push((served, fs::canonicalize(entry.path())?));
        }
    }
    Ok(())
}

/// The Rust source of the table: `static FILES: &[(&str, &[u8])]`, sorted by path. Every path
/// is UTF-8 by then.
fn table(files: &[(String, PathBuf)]) -> io::Result<String> {
    let mut source = String::from("static FILES: &[(&str, &[u8])] = &[\n");
    for (served, path) in files {
        let path = path.to_string_lossy();
        // Debug-quoted: a Rust string literal, whatever the path holds.
        writeln!(source, "    ({served:?}, include_bytes!({path:?})),")
            .map_err(io::Error::other)?;
    }
    source.push_str("];\n");
    Ok(source)
}
