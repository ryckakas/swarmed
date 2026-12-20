//! A task's files as they lie in its worktree, for the Files tab: listed one folder at a time,
//! for a front end to walk through; one read whole, to show in the window; and one opened in
//! the user's editor. Nothing here changes a file: Swarmed is no editor.
//!
//! A file is read as the Changes tab reads a changed one as it is (`versions.rs`): text cut as
//! a diff is, at a line end; an image as a `data:` address; anything else said by what it is.
//! Where a changed link is said to be one, here a link is followed, as opening it in the editor
//! follows it, and one that leads out of the worktree, or nowhere, is refused (`inside`). A
//! file not there, deleted or renamed by an agent while it is shown, is said to be absent, as
//! a deleted one is in Changes; but only where the nearest part of its path that is there
//! lies inside the worktree, so that nothing is told of what lies beyond a link out.
//!
//! With a file comes whether git ignores it: a comment on one of its lines goes to the agent
//! without the line's text, so that what git keeps out of the repository, such as a `.env`'s
//! secrets, does not go along. What git cannot say counts as ignored.

use std::ffi::OsStr;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::changes::stays_inside;
use crate::error::{Error, Result};
use crate::versions::{self, FileVersion};
use crate::{Core, git, open};

/// The most entries of one folder that are listed. A folder with more says how many are left
/// out: nobody reads further down such a list, and the editor shows all of it.
const MAX_ENTRIES: usize = 1000;

/// One file or folder in a folder of a task's worktree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileEntry {
    /// Its name within its folder.
    pub name: String,
    /// Whether it is a folder that can be listed in turn. A link to a folder is not: it may
    /// lead out of the worktree.
    pub dir: bool,
}

/// What one folder of a task's worktree holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileListing {
    /// Folders first, then files, each by name without regard to case.
    pub entries: Vec<FileEntry>,
    /// How many more there are than are listed.
    pub more: usize,
}

/// One file of a task's worktree, read whole for the Files tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskFile {
    /// What it holds, as a changed file's version is shown.
    pub version: FileVersion,
    /// Whether git ignores it, or cannot say: a comment on one of its lines goes to the agent
    /// without the line's text.
    pub ignored: bool,
}

/// What `folder` holds, without git's own folder.
fn listed(folder: &Path) -> Result<FileListing> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == ".git" {
            continue;
        }
        // Not followed: a link is listed as what it is, not as what it points at.
        let dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
        entries.push(FileEntry { name, dir });
    }
    entries.sort_by_key(|entry| (!entry.dir, entry.name.to_lowercase()));
    let more = entries.len().saturating_sub(MAX_ENTRIES);
    entries.truncate(MAX_ENTRIES);
    Ok(FileListing { entries, more })
}

/// `path` of `worktree` as it really lies on disk, if that is inside the worktree. An empty
/// `path` is the worktree itself.
///
/// How a path is spelt does not say where it leads: a folder in the worktree may be a link
/// to anywhere, put there by whatever was checked out. So every link is followed first, in
/// the worktree's own path too, which may lead through one itself, and only then is it asked
/// whether the one lies inside the other.
pub(crate) fn inside(worktree: &Path, path: &str) -> Result<PathBuf> {
    let outside = || Error::PathOutsideWorktree(path.to_string());
    if !path.is_empty() && !stays_inside(path) {
        return Err(outside());
    }
    let root = worktree.canonicalize()?;
    let real = root.join(path).canonicalize().map_err(|_| outside())?;
    if real.starts_with(&root) {
        Ok(real)
    } else {
        Err(outside())
    }
}

/// The file `path` of `worktree` as it really lies on disk, and what it holds; none and
/// [`FileVersion::Absent`] if nothing is there (`gone`). Refused if `path` is empty, or leads
/// out of the worktree by its wording or a link, or is a link that leads nowhere.
fn read_in(worktree: &Path, path: &str) -> Result<(Option<PathBuf>, FileVersion)> {
    if !stays_inside(path) {
        return Err(Error::PathOutsideWorktree(path.to_string()));
    }
    match inside(worktree, path) {
        Ok(real) => {
            let version = versions::real_file(&real, path)?;
            Ok((Some(real), version))
        }
        Err(_) if gone(worktree, path) => Ok((None, FileVersion::Absent)),
        Err(error) => Err(error),
    }
}

/// Whether nothing is at `at`, as git would see it: a link that leads nowhere is something.
fn nothing_at(at: &Path) -> bool {
    std::fs::symlink_metadata(at)
        .is_err_and(|error| matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory))
}

/// Whether nothing is at `path` of `worktree`, said only where the nearest part of the path
/// that is there leads inside the worktree: a folder, or a file where a folder was. Through a
/// link out, or one that leads nowhere, it is not said, so that whether something is there
/// tells nothing of what lies outside.
fn gone(worktree: &Path, path: &str) -> bool {
    let full = worktree.join(path);
    if !nothing_at(&full) {
        return false;
    }
    let Some(there) = full.ancestors().find(|at| !nothing_at(at)) else {
        return false;
    };
    match (worktree.canonicalize(), there.canonicalize()) {
        (Ok(root), Ok(there)) => there.starts_with(root),
        _ => false,
    }
}

/// Whether git ignores the file at `real`, or cannot say.
///
/// Asked in the file's own folder by its own name, not of the project's repository
/// (`Project::repo()`): in a group the file is in a member's repository, in a chat in none, and
/// a link may lead into another; each answers for itself. What git cannot say counts as
/// ignored, so that the line's text stays out.
async fn ignored(real: &Path) -> bool {
    let name = real.file_name().and_then(OsStr::to_str);
    let (Some(dir), Some(name)) = (real.parent(), name) else {
        return true;
    };
    git::check_ignore(dir, name).await.unwrap_or(true)
}

impl Core {
    /// What the folder `dir` of a task's worktree holds; the worktree itself for an empty
    /// `dir`. `dir` is relative to the worktree and has to stay inside it.
    pub fn task_files(&self, project: &str, task: &str, dir: &str) -> Result<FileListing> {
        let (_, task) = self.task(project, task)?;
        listed(&inside(&task.worktree_path, dir)?)
    }

    /// The file `path` of a task's worktree, read whole to show, with whether git ignores it.
    ///
    /// Text comes cut as a diff is, an image as a `data:` address, anything else said by what
    /// it is, as [`Core::task_change_version`] gives a changed file as it is; nothing over
    /// [`MAX_IMAGE_MB`](crate::MAX_IMAGE_MB) is read. A link inside the worktree is
    /// followed. A file not there, deleted or renamed meanwhile, is [`FileVersion::Absent`]. An
    /// empty path, one out of the worktree by its wording or a link, or a link that leads
    /// nowhere, is [`Error::PathOutsideWorktree`].
    pub async fn task_file(&self, project: &str, task: &str, path: &str) -> Result<TaskFile> {
        let (_, task) = self.task(project, task)?;
        let (real, version) = read_in(&task.worktree_path, path)?;
        // Nothing is there to ask git about, and what git cannot say counts as ignored.
        let ignored = match real {
            Some(real) => ignored(&real).await,
            None => true,
        };
        Ok(TaskFile { version, ignored })
    }

    /// Opens the file `path` of a task's worktree in the user's editor, in the window of the
    /// worktree where the editor has such a thing.
    pub fn task_open_file(&self, project: &str, task: &str, path: &str) -> Result<()> {
        let (_, task) = self.task(project, task)?;
        if path.is_empty() {
            return Err(Error::PathOutsideWorktree(path.to_string()));
        }
        // Refused too if it is not there, or is a link to somewhere else.
        inside(&task.worktree_path, path)?;
        let file = task.worktree_path.join(path);
        open::file_in_editor(&self.settings()?.editor, &task.worktree_path, &file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::changes::MAX_DIFF_BYTES;

    #[test]
    fn a_folder_lists_folders_first_and_leaves_gits_own_out() {
        let dir = tempfile::tempdir().expect("temp dir");
        for folder in [".git", "src", "Docs"] {
            std::fs::create_dir(dir.path().join(folder)).expect("dir");
        }
        for file in ["b.txt", "A.md", ".env"] {
            std::fs::write(dir.path().join(file), "").expect("writes");
        }
        let listing = listed(dir.path()).expect("lists");
        let shown: Vec<(&str, bool)> = listing
            .entries
            .iter()
            .map(|entry| (entry.name.as_str(), entry.dir))
            .collect();
        assert_eq!(
            shown,
            [
                ("Docs", true),
                ("src", true),
                (".env", false),
                ("A.md", false),
                ("b.txt", false)
            ]
        );
        assert_eq!(listing.more, 0);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_folder_is_not_one_to_walk_into() {
        let dir = tempfile::tempdir().expect("temp dir");
        let outside = tempfile::tempdir().expect("temp dir");
        std::os::unix::fs::symlink(outside.path(), dir.path().join("elsewhere")).expect("links");
        let listing = listed(dir.path()).expect("lists");
        assert_eq!(listing.entries.len(), 1);
        assert!(!listing.entries[0].dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_path_through_a_link_out_of_the_worktree_is_refused() {
        // A temporary folder is reached through a link itself on a Mac, as `/tmp` is.
        let worktree = tempfile::tempdir().expect("temp dir");
        let outside = tempfile::tempdir().expect("temp dir");
        std::fs::write(outside.path().join("secret.txt"), "").expect("writes");
        std::fs::create_dir(worktree.path().join("src")).expect("dir");
        std::fs::write(worktree.path().join("src/a.rs"), "").expect("writes");
        let link = |from: &Path, name: &str| {
            std::os::unix::fs::symlink(from, worktree.path().join(name)).expect("links");
        };
        link(outside.path(), "elsewhere");
        link(&outside.path().join("secret.txt"), "secret.txt");
        link(&worktree.path().join("src"), "also-src");

        let refused = |path: &str| {
            matches!(
                inside(worktree.path(), path),
                Err(Error::PathOutsideWorktree(_))
            )
        };
        assert!(refused("elsewhere"));
        assert!(refused("elsewhere/secret.txt"));
        assert!(refused("secret.txt"));
        assert!(refused("../anything"));
        assert!(refused("src/missing.rs"));
        // What is in the worktree is found, by a link within it too.
        for path in ["", "src", "src/a.rs", "also-src/a.rs"] {
            assert!(inside(worktree.path(), path).is_ok(), "{path:?}");
        }
    }

    #[test]
    fn a_folder_with_too_much_says_how_much_is_left_out() {
        let dir = tempfile::tempdir().expect("temp dir");
        for number in 0..MAX_ENTRIES + 3 {
            std::fs::write(dir.path().join(format!("f{number}")), "").expect("writes");
        }
        let listing = listed(dir.path()).expect("lists");
        assert_eq!((listing.entries.len(), listing.more), (MAX_ENTRIES, 3));
    }

    #[cfg(unix)]
    #[test]
    fn a_file_is_read_only_inside_the_worktree_and_through_a_link_within_it() {
        let worktree = tempfile::tempdir().expect("temp dir");
        let outside = tempfile::tempdir().expect("temp dir");
        std::fs::write(outside.path().join("secret.txt"), "x").expect("writes");
        std::fs::create_dir(worktree.path().join("src")).expect("dir");
        std::fs::write(worktree.path().join("src/a.rs"), "fn a() {}\n").expect("writes");
        let link = |to: &Path, name: &str| {
            std::os::unix::fs::symlink(to, worktree.path().join(name)).expect("links");
        };
        link(outside.path(), "elsewhere");
        link(&outside.path().join("secret.txt"), "secret.txt");
        link(&worktree.path().join("src/a.rs"), "a.rs");
        link(&worktree.path().join("src/gone.rs"), "dangling");

        // An absolute path is refused by its wording, even to a file in the worktree.
        let absolute = worktree.path().join("src/a.rs").display().to_string();
        let paths = ["", "../x", "src/../src/a.rs", absolute.as_str()];
        // Through a link out, whether a file is there or not is never told.
        let links = [
            "elsewhere/secret.txt",
            "elsewhere/no.txt",
            "secret.txt",
            "dangling",
        ];
        for refused in paths.into_iter().chain(links) {
            let read = read_in(worktree.path(), refused);
            let out = matches!(read, Err(Error::PathOutsideWorktree(_)));
            assert!(out, "{refused}: {read:?}");
        }
        // Nothing there, in a folder of the worktree, gone with its folder, or past a file.
        for missing in ["src/missing.rs", "gone/x.rs", "src/a.rs/x"] {
            let read = read_in(worktree.path(), missing).expect("reads");
            assert_eq!(read, (None, FileVersion::Absent), "{missing}");
        }
        // A link within the worktree is followed, to the file it leads to.
        let (real, version) = read_in(worktree.path(), "a.rs").expect("reads");
        let file = worktree.path().join("src/a.rs");
        assert_eq!(real, Some(file.canonicalize().expect("there")));
        let text = FileVersion::Text {
            text: "fn a() {}\n".to_string(),
            truncated: false,
            bytes: 10,
            opens: false,
        };
        assert_eq!(version, text);
    }

    #[test]
    fn a_file_is_said_as_what_its_bytes_are() {
        let worktree = tempfile::tempdir().expect("temp dir");
        std::fs::create_dir(worktree.path().join("docs")).expect("dir");
        std::fs::write(worktree.path().join("tool"), [0xff, 0xfe, 0]).expect("writes");
        let line = "a line of text\n";
        let long = line.repeat(MAX_DIFF_BYTES / line.len() + 10);
        std::fs::write(worktree.path().join("long.txt"), &long).expect("writes");
        let read = |path: &str| read_in(worktree.path(), path).expect("reads").1;
        let other = |what: &str, bytes: u64| FileVersion::Other {
            what: what.to_string(),
            bytes,
            opens: false,
        };

        assert_eq!(read("tool"), other("a binary file", 3));
        assert_eq!(read("docs"), other("a folder", 0));
        let FileVersion::Text {
            text,
            truncated,
            bytes,
            ..
        } = read("long.txt")
        else {
            panic!("not text");
        };
        assert!(truncated && text.len() <= MAX_DIFF_BYTES && text.ends_with(line));
        assert_eq!(bytes, long.len() as u64);
    }
}
