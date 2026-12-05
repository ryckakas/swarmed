//! Where guides are kept: one file per pull request, `guides/<project>/<number>.json` in the
//! data directory, for the user alone, and gone with the repository.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::Guide;
use crate::pasted::private_folder;
use crate::{Core, Result};

/// How many files this process has begun to write here, which numbers each write's own.
static WRITES: AtomicU64 = AtomicU64::new(0);

/// Puts `text` in `folder/name`, in place of what is there, for the user alone. It is written
/// to a file of its own beside it first, named for this process and this write, then renamed
/// over it: what is there stays whole until the new text is, and two writes at once, from two
/// windows or a window and the command line, each rename a whole file of their own. A write
/// that fails takes its file away again.
fn replace_privately(folder: &Path, name: &str, text: &[u8]) -> Result<()> {
    let write = WRITES.fetch_add(1, Ordering::Relaxed);
    let new = folder.join(format!("{name}.{}-{write}.new", std::process::id()));
    let written =
        write_new(&new, text).and_then(|()| Ok(std::fs::rename(&new, folder.join(name))?));
    if written.is_err() {
        std::fs::remove_file(&new).ok();
    }
    written
}

/// Writes `text` to a new file at `path`, for the user alone; refused if one is there.
fn write_new(path: &Path, text: &[u8]) -> Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true).mode(0o600);
    let mut file = options.open(path)?;
    file.write_all(text)?;
    file.sync_all()?;
    Ok(())
}

impl Core {
    /// The file the guide to pull request `number` of `project` is kept in.
    fn guide_file(&self, project: &str, number: u64) -> PathBuf {
        self.paths.guides(project).join(format!("{number}.json"))
    }

    /// The guide kept for pull request `number` of `project`; none when there is none, or
    /// what is there cannot be read as one, as one an older or newer Swarmed broke.
    pub(super) fn kept_guide(&self, project: &str, number: u64) -> Option<Guide> {
        let text = std::fs::read_to_string(self.guide_file(project, number)).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// Keeps `guide` for pull request `guide.number` of `project`, in place of the one kept
    /// before ([`replace_privately`]). Its folders are the user's alone, and so is the file.
    pub(super) fn keep_guide(&self, project: &str, guide: &Guide) -> Result<()> {
        let folder = self.paths.guides(project);
        private_folder(&folder)?;
        let text = serde_json::to_string_pretty(guide)?;
        replace_privately(&folder, &format!("{}.json", guide.number), text.as_bytes())
    }

    /// Removes every guide kept for `project`, as it is removed.
    pub(crate) fn forget_guides(&self, project: &str) -> Result<()> {
        match std::fs::remove_dir_all(self.paths.guides(project)) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn writes_at_once_each_leave_a_whole_file_and_nothing_beside_it() {
        let folder = tempfile::tempdir().expect("temp dir");
        let texts: Vec<Vec<u8>> = (b'a'..=b'h').map(|c| vec![c; 300_000]).collect();
        // All started before any is waited for, so that they write at once.
        let mut writing = Vec::new();
        for text in texts.clone() {
            let folder = folder.path().to_path_buf();
            let write = move || replace_privately(&folder, "12.json", &text);
            writing.push(std::thread::spawn(write));
        }
        for written in writing {
            written.join().expect("ends").expect("writes");
        }
        let kept = std::fs::read(folder.path().join("12.json")).expect("kept");
        assert!(texts.contains(&kept), "one write's text, whole");
        let names: Vec<String> = std::fs::read_dir(folder.path())
            .expect("lists")
            .map(|entry| {
                entry
                    .expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(names, ["12.json"]);
        let mode = std::fs::metadata(folder.path().join("12.json"))
            .expect("there")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn a_write_that_fails_leaves_nothing_of_its_own() {
        let folder = tempfile::tempdir().expect("temp dir");
        // A folder where the file goes: the rename over it fails.
        std::fs::create_dir(folder.path().join("12.json")).expect("makes");
        std::fs::write(folder.path().join("12.json").join("inside"), "x").expect("writes");
        assert!(replace_privately(folder.path(), "12.json", b"{}").is_err());
        let names: Vec<String> = std::fs::read_dir(folder.path())
            .expect("lists")
            .map(|entry| {
                entry
                    .expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(names, ["12.json"]);
    }
}
