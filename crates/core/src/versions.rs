//! A changed file as it was and as it is, for the Changes tab to compare an image three ways and
//! to preview a page or a Markdown file; and any file of a worktree as it is, for the Files tab
//! to show (`files.rs`).
//!
//! A task's file is read as it was at the task's starting point (`changes.rs`), from the
//! repository's objects with `git ls-tree` and `git cat-file`, and as it is in its worktree,
//! through `files::inside`, so that a folder on the way that leads out of the worktree is
//! refused. A turn's is read at either end from its checkpoints (`checkpoints/trees.rs`), in
//! Swarmed's own store and never the repository's, as the turn's diff is. A changed link is said
//! to be one, on every side, as git sees it, and never followed; the Files tab follows one that
//! stays inside the worktree, as opening it in the editor does, and hands `real_file` where it
//! leads.
//!
//! What a version is, its bytes tell, never its name. An image agents read (PNG, JPEG, GIF and
//! WebP, told as `pasted.rs` tells them) or an SVG comes as a `data:` address, the one kind of
//! address the window shows an image from; an SVG is shown as an image, where none of its
//! scripts runs. Text comes cut as a diff is, at a line end. Anything else is said by what it
//! is and its size. Nothing over [`MAX_IMAGE_MB`] is read at all: its size comes from the
//! listing or the file's metadata. Text and anything else say whether they can be opened, so
//! that a front end offers that only where it is done.
//!
//! Opening a version hands it to the system's viewer. The worktree's file is opened where it
//! is. Any other version is on no disk, so its bytes are written to a copy for the user alone
//! in the system's temporary folder, which the system clears: under the file's own name, by
//! which the system picks the viewer, in a folder named by its object, where it is found again
//! the next time. Git writes it there itself, so that nothing of it is held in memory, however
//! large. Only an image or a PDF is opened, told by its name, and only a file's contents: the
//! file comes from a branch, and the system would run a script or a Terminal profile it was
//! handed, and show an SVG in a browser, where its scripts run.

use std::ffi::OsStr;
use std::fs::File;
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};

use crate::changes::{cut, starting_point, stays_inside};
use crate::error::{Error, Result};
use crate::pasted::{self, MAX_IMAGE_BYTES, MAX_IMAGE_MB};
use crate::{Core, checkpoints, files, git, open};

/// Which version of a changed file: as it was, or as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VersionSide {
    /// Where the task's branch started, or where the turn began.
    Old,
    /// In the worktree now, or where the turn ended.
    New,
}

/// One version of a changed file, as a front end shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FileVersion {
    /// There is no file there: it was added, for the old version, or deleted, for the new.
    Absent,
    /// An image a front end shows.
    Image {
        /// The image as a `data:` address: a PNG, JPEG, GIF, WebP or SVG.
        address: String,
        /// Its size, in bytes.
        bytes: u64,
    },
    /// Text, cut as a diff is when it is too long.
    Text {
        /// The text, whole or up to a line end.
        text: String,
        /// Whether it was cut and its end is missing.
        truncated: bool,
        /// The whole file's size, in bytes.
        bytes: u64,
        /// Whether it is opened in the system's viewer when asked: an image or a PDF by its
        /// name, holding a file's contents.
        opens: bool,
    },
    /// Anything else, said by what it is.
    Other {
        /// What it is: "a TIFF image", "a binary file", "a file over 20 MB", "a link", "a
        /// submodule", "a folder".
        what: String,
        /// Its size, in bytes; 0 for a submodule or a folder.
        bytes: u64,
        /// Whether it is opened in the system's viewer when asked: an image or a PDF by its
        /// name, holding a file's contents.
        opens: bool,
    },
}

impl FileVersion {
    /// An image's bytes, decoded from its address, for a front end that writes them out.
    #[must_use]
    pub fn image_bytes(&self) -> Option<Vec<u8>> {
        let Self::Image { address, .. } = self else {
            return None;
        };
        let (_, data) = address.split_once(";base64,")?;
        STANDARD.decode(data).ok()
    }
}

/// The type an SVG image is given in its address.
const SVG: &str = "image/svg+xml";

/// What is said of bytes that are no text and no image anybody could name.
const BINARY: &str = "a binary file";

/// What git's listings give a link's mode, a submodule's and a folder's.
const LINK: &str = "120000";
const SUBMODULE: &str = "160000";
const FOLDER: &str = "040000";

/// The folder in the system's temporary folder that holds the copies of versions opened.
const COPIES: &str = "swarmed-versions";

/// What the names of the files handed to the system's viewer end with: images and PDFs.
const VIEWED: [&str; 12] = [
    "png", "jpg", "jpeg", "gif", "webp", "pdf", "tif", "tiff", "heic", "heif", "bmp", "avif",
];

/// One entry of a tree, as `git ls-tree -l -z` lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TreeEntry {
    mode: String,
    object: String,
    /// The size of a file's contents, or a link's; nothing for a submodule or a folder.
    bytes: Option<u64>,
}

impl TreeEntry {
    /// What the entry is when it holds no file's contents: a link, a submodule or a folder.
    fn not_a_file(&self) -> Option<&'static str> {
        match self.mode.as_str() {
            LINK => Some("a link"),
            SUBMODULE => Some("a submodule"),
            FOLDER => Some("a folder"),
            _ => None,
        }
    }

    /// Whether the entry, at `path`, is opened in the system's viewer when asked.
    fn opens(&self, path: &str) -> bool {
        self.not_a_file().is_none() && viewable(path)
    }

    /// What the entry at `path` is, if that is said without reading it: anything but a file's
    /// contents small enough to show.
    fn unread(&self, path: &str) -> Option<FileVersion> {
        let bytes = self.bytes.unwrap_or(0);
        if let Some(what) = self.not_a_file() {
            return Some(other(what, bytes, false));
        }
        (bytes > MAX_IMAGE_BYTES as u64).then(|| too_large(bytes, self.opens(path)))
    }

    /// The entry, if it holds a file's contents, which can be opened; otherwise why not.
    fn file(entry: Option<Self>, path: &str) -> Result<Self> {
        let entry =
            entry.ok_or_else(|| not_opened(path, "there is no such file in that version"))?;
        match entry.not_a_file() {
            Some(what) => Err(not_opened(path, &format!("it is {what}, not a file"))),
            None => Ok(entry),
        }
    }
}

/// The entry `git ls-tree -l -z` listed for `path` exactly, out of what it printed: a folder's
/// path written with a slash after it lists what is in the folder, never the folder.
pub(crate) fn entry_in(listed: &[u8], path: &str) -> Option<TreeEntry> {
    listed.split(|byte| *byte == 0).find_map(|record| {
        let tab = record.iter().position(|byte| *byte == b'\t')?;
        let (fields, name) = (&record[..tab], &record[tab + 1..]);
        if name != path.as_bytes() {
            return None;
        }
        let mut fields = std::str::from_utf8(fields).ok()?.split_ascii_whitespace();
        let (mode, _kind, object) = (fields.next()?, fields.next()?, fields.next()?);
        let bytes = fields.next()?.parse().ok();
        let object = object
            .chars()
            .all(|c| c.is_ascii_hexdigit())
            .then_some(object)?;
        Some(TreeEntry {
            mode: mode.to_string(),
            object: object.to_string(),
            bytes,
        })
    })
}

fn other(what: &str, bytes: u64, opens: bool) -> FileVersion {
    FileVersion::Other {
        what: what.to_string(),
        bytes,
        opens,
    }
}

fn too_large(bytes: u64, opens: bool) -> FileVersion {
    other(&format!("a file over {MAX_IMAGE_MB} MB"), bytes, opens)
}

/// What `bytes` are, as a version shows them: told by the bytes themselves. `opens` says
/// whether the file they are is opened when asked.
fn classified(bytes: Vec<u8>, opens: bool) -> FileVersion {
    let size = bytes.len() as u64;
    let image = |mime: &str, bytes: &[u8]| FileVersion::Image {
        address: pasted::data_address(mime, bytes),
        bytes: size,
    };
    if let Ok(format) = pasted::format_of(&bytes) {
        return image(format.mime(), &bytes);
    }
    match String::from_utf8(bytes) {
        Ok(text) if is_svg(&text) => image(SVG, text.as_bytes()),
        Ok(text) if !text.contains('\0') => {
            let shown = cut(text);
            FileVersion::Text {
                text: shown.text,
                truncated: shown.truncated,
                bytes: size,
                opens,
            }
        }
        Ok(text) => binary(text.as_bytes(), opens),
        Err(error) => binary(error.as_bytes(), opens),
    }
}

/// `bytes` that are no text and no image shown, said as the image they are if anybody could
/// name it.
fn binary(bytes: &[u8], opens: bool) -> FileVersion {
    let what = pasted::named(bytes).unwrap_or(BINARY);
    other(what, bytes.len() as u64, opens)
}

/// Whether `text` is an SVG image: past a byte order mark, blanks, an XML declaration,
/// comments and a doctype, it opens an `<svg` element.
fn is_svg(text: &str) -> bool {
    let mut rest = text.strip_prefix('\u{feff}').unwrap_or(text);
    loop {
        rest = rest.trim_start_matches([' ', '\t', '\r', '\n']);
        let past = past_between(rest, "<?", "?>")
            .or_else(|| past_between(rest, "<!--", "-->"))
            .or_else(|| past_doctype(rest));
        match past {
            Some(after) => rest = after,
            None => break,
        }
    }
    rest.strip_prefix("<svg")
        .is_some_and(|after| after.starts_with([' ', '\t', '\r', '\n', '>', '/']))
}

/// What follows `text`'s opening `start` and the first `end` after it.
fn past_between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let inside = text.strip_prefix(start)?;
    let at = inside.find(end)?;
    Some(&inside[at + end.len()..])
}

/// What follows the doctype `text` opens with, its internal subset in brackets too.
fn past_doctype(text: &str) -> Option<&str> {
    let rest = text.strip_prefix("<!DOCTYPE")?;
    let close = rest.find('>')?;
    let end = match rest.find('[') {
        Some(open) if open < close => {
            let subset = open + rest[open..].find(']')?;
            subset + rest[subset..].find('>')?
        }
        _ => close,
    };
    Some(&rest[end + 1..])
}

/// What is at `path` of `worktree`, if anything, as git sees it: a link is one, never followed.
/// A folder that is now a file where one was is as good as none. Nothing is there.
fn on_disk(worktree: &Path, path: &str) -> Result<Option<std::fs::Metadata>> {
    match std::fs::symlink_metadata(worktree.join(path)) {
        Ok(found) => Ok(Some(found)),
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            Ok(None)
        }
        Err(error) => Err(error.into()),
    }
}

/// The file `path` of `worktree` as it is now: none if it is not there, a link said to be one,
/// and refused if a folder on the way leads out of the worktree.
fn in_worktree(worktree: &Path, path: &str) -> Result<FileVersion> {
    let Some(found) = on_disk(worktree, path)? else {
        return Ok(FileVersion::Absent);
    };
    if found.is_symlink() {
        return Ok(other("a link", found.len(), false));
    }
    real_file(&files::inside(worktree, path)?, path)
}

/// The file at `real`, whose links are all followed already (`files::inside`), as a version
/// shows it: a folder, a submodule, a special file and one too large to read said by what they
/// are, anything else told by its bytes. `path` is its path in the worktree, whose name says
/// whether it opens.
pub(crate) fn real_file(real: &Path, path: &str) -> Result<FileVersion> {
    let found = std::fs::metadata(real)?;
    if found.is_dir() {
        let what = if real.join(".git").exists() {
            "a submodule"
        } else {
            "a folder"
        };
        return Ok(other(what, 0, false));
    }
    if !found.is_file() {
        return Ok(other("a special file", 0, false));
    }
    let opens = viewable(path);
    if found.len() > MAX_IMAGE_BYTES as u64 {
        return Ok(too_large(found.len(), opens));
    }
    Ok(classified(std::fs::read(real)?, opens))
}

/// What the commit `commit` holds at `path` in the repository of `worktree`.
async fn listed_at(worktree: &Path, commit: &str, path: &str) -> Result<Option<TreeEntry>> {
    let args = [
        "--literal-pathspecs",
        "ls-tree",
        "-l",
        "-z",
        commit,
        "--",
        path,
    ];
    let listed = git::git_bytes(worktree, &args, None).await?;
    Ok(entry_in(&listed, path))
}

/// The contents of the file kept as `object` in the repository of `worktree`.
async fn blob_at(worktree: &Path, object: &str) -> Result<Vec<u8>> {
    git::git_bytes(worktree, &["cat-file", "blob", object], None).await
}

fn not_opened(path: &str, reason: &str) -> Error {
    Error::OpenFailed {
        what: path.to_string(),
        reason: reason.to_string(),
    }
}

/// `path`, refused unless it stays inside the worktree.
fn inside_or_refused(path: &str) -> Result<()> {
    if stays_inside(path) {
        Ok(())
    } else {
        Err(Error::PathOutsideWorktree(path.to_string()))
    }
}

/// The file's own name of `path`, if it stays inside the worktree and names an image or a PDF,
/// which the system's viewer shows; anything else is refused.
fn viewed_name(path: &str) -> Result<String> {
    inside_or_refused(path)?;
    let name = Path::new(path).file_name().and_then(OsStr::to_str);
    let extension = name
        .and_then(|name| Path::new(name).extension())
        .and_then(OsStr::to_str)
        .map(str::to_ascii_lowercase);
    match (name, extension) {
        (Some(name), Some(extension)) if VIEWED.contains(&extension.as_str()) => {
            Ok(name.to_string())
        }
        _ => Err(not_opened(
            path,
            "only an image or a PDF is opened in the system's viewer",
        )),
    }
}

/// Whether `path` names a file the system's viewer is handed.
fn viewable(path: &str) -> bool {
    viewed_name(path).is_ok()
}

/// The folder for the copies of versions opened, in the system's temporary folder: made for
/// the user alone, and refused if it is open to anybody else, as one another user put there
/// first would be.
fn copies_root() -> Result<PathBuf> {
    let root = std::env::temp_dir().join(COPIES);
    private_root(&root)?;
    Ok(root)
}

fn private_root(root: &Path) -> Result<()> {
    pasted::private_folder(root)?;
    let found = std::fs::symlink_metadata(root)?;
    let for_others = found.permissions().mode() & 0o077;
    if found.is_dir() && for_others == 0 {
        return Ok(());
    }
    Err(not_opened(
        &root.display().to_string(),
        "the folder for copies is not the user's alone",
    ))
}

/// A copy of a version to open.
#[derive(Debug)]
enum Copy {
    /// There already, whole: written before, or being written by another Swarmed now.
    There(PathBuf),
    /// Still to be written, into the file made for it.
    ToWrite(PathBuf, File),
}

/// The copy of `entry` named `name` under `root`: there already, whole, or a file made for
/// the user alone to write it into. One only part written, by a Swarmed that stopped, goes.
fn copy_of(root: &Path, entry: &TreeEntry, name: &str) -> Result<Copy> {
    let folder = root.join(&entry.object);
    pasted::private_folder(&folder)?;
    let copy = folder.join(name);
    match std::fs::symlink_metadata(&copy) {
        Ok(found) if found.is_file() && Some(found.len()) == entry.bytes => {
            return Ok(Copy::There(copy));
        }
        Ok(_) => std::fs::remove_file(&copy)?,
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(match pasted::created(&copy)? {
        Some(file) => Copy::ToWrite(copy, file),
        None => Copy::There(copy),
    })
}

/// `copy`, once `written` says git wrote it whole. A copy only part written goes again.
fn finished(copy: PathBuf, written: Result<()>) -> Result<PathBuf> {
    match written {
        Ok(()) => Ok(copy),
        Err(error) => {
            std::fs::remove_file(&copy).ok();
            Err(error)
        }
    }
}

/// The copy under `root`, named `name`, of what the repository of `worktree` keeps as `entry`:
/// written by git straight into it, unless it is there already.
async fn repository_copy(
    root: &Path,
    worktree: &Path,
    entry: &TreeEntry,
    name: &str,
) -> Result<PathBuf> {
    match copy_of(root, entry, name)? {
        Copy::There(copy) => Ok(copy),
        Copy::ToWrite(copy, file) => {
            let args = ["cat-file", "blob", entry.object.as_str()];
            finished(copy, git::git_into(worktree, &args, file).await)
        }
    }
}

/// The file `path` of `worktree` itself, to open: an image or a PDF there, never a link, and
/// never one a folder on the way to it leads out of the worktree to.
fn viewed_in_worktree(worktree: &Path, path: &str) -> Result<PathBuf> {
    let found = on_disk(worktree, path)?;
    let found = found.ok_or_else(|| not_opened(path, "there is no such file"))?;
    if found.is_symlink() {
        return Err(not_opened(path, "it is a link, not a file"));
    }
    let real = files::inside(worktree, path)?;
    if real.is_file() {
        Ok(real)
    } else {
        Err(not_opened(path, "it is not a file"))
    }
}

/// What tree `tree` of a task's checkpoints holds at `path`, as a version shows it.
fn tree_version(worktree: &Path, store: &Path, tree: &str, path: &str) -> Result<FileVersion> {
    let Some(entry) = checkpoints::entry(worktree, store, tree, path)? else {
        return Ok(FileVersion::Absent);
    };
    if let Some(said) = entry.unread(path) {
        return Ok(said);
    }
    let bytes = checkpoints::blob(worktree, store, &entry.object)?;
    Ok(classified(bytes, entry.opens(path)))
}

/// The copy of what tree `tree` of a task's checkpoints holds at `path`, to open: written by
/// git straight into it, unless it is there already.
fn tree_copy(worktree: &Path, store: &Path, tree: &str, path: &str) -> Result<PathBuf> {
    let name = viewed_name(path)?;
    let entry = TreeEntry::file(checkpoints::entry(worktree, store, tree, path)?, path)?;
    match copy_of(&copies_root()?, &entry, &name)? {
        Copy::There(copy) => Ok(copy),
        Copy::ToWrite(copy, file) => {
            let written = checkpoints::blob_into(worktree, store, &entry.object, file);
            finished(copy, written)
        }
    }
}

impl Core {
    /// A file a task has changed, as it was where the task's branch started, or as it is in
    /// its worktree.
    ///
    /// An image comes as a `data:` address, text cut as a diff is, anything else said by what
    /// it is; nothing over [`MAX_IMAGE_MB`] is read. A file not there is
    /// [`FileVersion::Absent`]. A path out of the worktree, by its wording or a link, is
    /// [`Error::PathOutsideWorktree`].
    pub async fn task_change_version(
        &self,
        project: &str,
        task: &str,
        path: &str,
        side: VersionSide,
    ) -> Result<FileVersion> {
        let (_, task) = self.repo_task(project, task)?;
        inside_or_refused(path)?;
        let worktree = &task.worktree_path;
        if side == VersionSide::New {
            return in_worktree(worktree, path);
        }
        let start = starting_point(worktree, &task.base_ref).await;
        let Some(entry) = listed_at(worktree, &start, path).await? else {
            return Ok(FileVersion::Absent);
        };
        if let Some(said) = entry.unread(path) {
            return Ok(said);
        }
        let bytes = blob_at(worktree, &entry.object).await?;
        Ok(classified(bytes, entry.opens(path)))
    }

    /// Opens a file a task has changed in the system's viewer, as it was where the task's
    /// branch started or as it is in its worktree: an image or a PDF alone.
    ///
    /// The worktree's file is opened where it is; the one from the starting point, as a copy
    /// for the user alone in the system's temporary folder, under its own name.
    pub async fn task_change_open(
        &self,
        project: &str,
        task: &str,
        path: &str,
        side: VersionSide,
    ) -> Result<()> {
        let file = self.task_change_file(project, task, path, side).await?;
        open::in_viewer(&file)
    }

    /// The file [`Core::task_change_open`] hands the viewer: the worktree's own, or a copy of
    /// the one at the starting point, written if it is not there yet.
    async fn task_change_file(
        &self,
        project: &str,
        task: &str,
        path: &str,
        side: VersionSide,
    ) -> Result<PathBuf> {
        let (_, task) = self.repo_task(project, task)?;
        let name = viewed_name(path)?;
        let worktree = &task.worktree_path;
        if side == VersionSide::New {
            return viewed_in_worktree(worktree, path);
        }
        let start = starting_point(worktree, &task.base_ref).await;
        let entry = TreeEntry::file(listed_at(worktree, &start, path).await?, path)?;
        repository_copy(&copies_root()?, worktree, &entry, &name).await
    }

    /// A file turn `message` of session `id` changed, as it was where the turn began or as it
    /// is where it ended, read from the task's checkpoints and never the repository.
    ///
    /// A turn with no end is read up to the worktree as it is now. What comes back is as
    /// [`Core::task_change_version`] gives it.
    pub async fn session_turn_version(
        &self,
        id: i64,
        message: usize,
        path: &str,
        side: VersionSide,
    ) -> Result<FileVersion> {
        inside_or_refused(path)?;
        let path = path.to_string();
        self.turn_tree_read(id, message, side, move |worktree, store, tree| {
            tree_version(worktree, store, tree, &path)
        })
        .await
    }

    /// Opens a file turn `message` of session `id` changed in the system's viewer, as it was
    /// where the turn began or as it is where it ended: an image or a PDF alone, as a copy for
    /// the user alone in the system's temporary folder, under its own name.
    pub async fn session_turn_open(
        &self,
        id: i64,
        message: usize,
        path: &str,
        side: VersionSide,
    ) -> Result<()> {
        let copy = self.session_turn_file(id, message, path, side).await?;
        open::in_viewer(&copy)
    }

    /// The copy [`Core::session_turn_open`] hands the viewer, written if it is not there yet.
    async fn session_turn_file(
        &self,
        id: i64,
        message: usize,
        path: &str,
        side: VersionSide,
    ) -> Result<PathBuf> {
        viewed_name(path)?;
        let path = path.to_string();
        self.turn_tree_read(id, message, side, move |worktree, store, tree| {
            tree_copy(worktree, store, tree, &path)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::process::Command;

    use super::*;
    use crate::changes::MAX_DIFF_BYTES;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

    /// A tree as `git ls-tree -l -z` lists it: a file, a link, a submodule, a folder and two
    /// files too large to read.
    const LISTED: &[u8] =
        b"100644 blob 45b983be36b73c0788dc9cbcb76cbb80fc7bb057       3\ta/b/c d.txt\0\
        120000 blob eda76f7226728b0f13def6ba3452fc35bb8d3961       4\tlink.png\0\
        160000 commit 5e49afb7674c17e12cf48f6266ac328ab85f3846       -\tsub\0\
        040000 tree f5f6061f4282d9da1026d6f293b15e890637cd44       -\ta\0\
        100644 blob 0123456789abcdef0123456789abcdef01234567 99999999\tbig.png\0\
        100644 blob 0123456789abcdef0123456789abcdef01234567 99999999\tbig.bin\0";

    #[test]
    fn an_svg_is_told_by_what_it_opens_with() {
        for svg in [
            "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
            "<svg>",
            "<svg/>",
            "\u{feff}  \n<svg\nwidth=\"1\"></svg>",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- drawn by hand -->\n<svg>",
            "<?xml version=\"1.0\"?><!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \
             \"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\"><svg>",
            "<!DOCTYPE svg [ <!ENTITY a \"<b>\"> ]>\n<svg>",
        ] {
            assert!(is_svg(svg), "{svg:?}");
        }
        for not in [
            "",
            "<svgx>",
            "<html><svg></svg></html>",
            "text <svg>",
            "<!-- never closed <svg>",
            "<?xml version=\"1.0\"?><svgfont>",
            "<SVG>",
        ] {
            assert!(!is_svg(not), "{not:?}");
        }
    }

    #[test]
    fn each_kind_of_file_is_told_by_its_bytes() {
        let png = classified(PNG.to_vec(), true);
        let address = format!("data:image/png;base64,{}", STANDARD.encode(PNG));
        assert_eq!(
            png,
            FileVersion::Image {
                address,
                bytes: PNG.len() as u64
            }
        );
        assert_eq!(png.image_bytes().as_deref(), Some(PNG));

        let svg = classified(
            b"<?xml version=\"1.0\"?>\n<svg width=\"2\"/>".to_vec(),
            false,
        );
        let FileVersion::Image { address, .. } = &svg else {
            panic!("not an image: {svg:?}");
        };
        assert!(
            address.starts_with("data:image/svg+xml;base64,"),
            "{address}"
        );

        let text = classified(b"one\ntwo\n".to_vec(), false);
        let expected = FileVersion::Text {
            text: "one\ntwo\n".to_string(),
            truncated: false,
            bytes: 8,
            opens: false,
        };
        assert_eq!(text, expected);
        assert_eq!(text.image_bytes(), None);

        // Whether it opens is the caller's to say, from the file's name and kind.
        let tiff = classified(b"II*\0rest".to_vec(), true);
        assert_eq!(tiff, other("a TIFF image", 8, true));
        assert_eq!(
            classified(vec![0xff, 0xfe, 0], false),
            other(BINARY, 3, false)
        );
        // Text with a NUL in it is no text a diff shows either.
        assert_eq!(classified(b"a\0b".to_vec(), false), other(BINARY, 3, false));
    }

    #[test]
    fn long_text_is_cut_at_a_line_end_and_its_whole_size_said() {
        let line = "a line of text\n";
        let long = line.repeat(MAX_DIFF_BYTES / line.len() + 10);
        let size = long.len() as u64;
        let FileVersion::Text {
            text,
            truncated,
            bytes,
            ..
        } = classified(long.into_bytes(), false)
        else {
            panic!("not text");
        };
        assert!(truncated && text.len() <= MAX_DIFF_BYTES && text.ends_with(line));
        assert_eq!(bytes, size);
    }

    #[test]
    fn a_tree_entry_is_found_by_its_exact_path_and_said_without_reading() {
        let listed = LISTED;
        let file = entry_in(listed, "a/b/c d.txt").expect("listed");
        assert_eq!(file.object, "45b983be36b73c0788dc9cbcb76cbb80fc7bb057");
        assert_eq!(file.bytes, Some(3));
        assert_eq!(
            (file.unread("a/b/c d.txt"), file.opens("a/b/c d.txt")),
            (None, false)
        );
        let said = |path: &str| entry_in(listed, path).and_then(|entry| entry.unread(path));
        // A link opens nowhere, whatever its name.
        assert_eq!(said("link.png"), Some(other("a link", 4, false)));
        assert_eq!(said("sub"), Some(other("a submodule", 0, false)));
        assert_eq!(said("a"), Some(other("a folder", 0, false)));
        assert_eq!(said("big.png"), Some(too_large(99_999_999, true)));
        assert_eq!(said("big.bin"), Some(too_large(99_999_999, false)));
        assert_eq!(entry_in(listed, "a/b"), None);
        assert_eq!(entry_in(listed, "c d.txt"), None);
        assert_eq!(entry_in(b"", "a"), None);
    }

    #[test]
    fn only_a_tree_entry_holding_a_files_contents_is_opened() {
        let listed = LISTED;
        // Only a file's contents are opened.
        assert!(TreeEntry::file(entry_in(listed, "big.png"), "big.png").is_ok());
        for refused in ["link.png", "sub", "a", "missing"] {
            let entry = TreeEntry::file(entry_in(listed, refused), refused);
            assert!(matches!(entry, Err(Error::OpenFailed { .. })), "{refused}");
        }
    }

    #[test]
    fn only_an_image_or_a_pdf_in_the_worktree_is_handed_to_the_viewer() {
        assert_eq!(viewed_name("docs/Report.PDF").expect("a pdf"), "Report.PDF");
        assert_eq!(viewed_name("logo.png").expect("an image"), "logo.png");
        for refused in [
            "run.command",
            "x.terminal",
            "tool",
            "icon.svg",
            "page.html",
            ".png",
        ] {
            let named = viewed_name(refused);
            assert!(matches!(named, Err(Error::OpenFailed { .. })), "{refused}");
            assert!(!viewable(refused), "{refused}");
        }
        assert!(matches!(
            viewed_name("../x.png"),
            Err(Error::PathOutsideWorktree(_))
        ));
    }

    #[test]
    fn a_copy_to_open_is_for_the_user_alone_under_the_files_own_name() {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = dir.path().join(COPIES);
        private_root(&root).expect("made");
        let entry = TreeEntry {
            mode: "100644".to_string(),
            object: "45b983be36b73c0788dc9cbcb76cbb80fc7bb057".to_string(),
            bytes: Some(PNG.len() as u64),
        };
        let Copy::ToWrite(copy, mut file) = copy_of(&root, &entry, "logo.png").expect("placed")
        else {
            panic!("there already");
        };
        file.write_all(PNG).expect("writes");
        let copy = finished(copy, Ok(())).expect("written");
        assert_eq!(copy, root.join(&entry.object).join("logo.png"));
        let mode = |path: &Path| std::fs::metadata(path).expect("there").permissions().mode();
        assert_eq!(mode(&root) & 0o777, 0o700);
        assert_eq!(mode(&root.join(&entry.object)) & 0o777, 0o700);
        assert_eq!(mode(&copy) & 0o777, 0o600);
        // Found again the next time; one only part written goes, and so does one git failed on.
        let again = copy_of(&root, &entry, "logo.png").expect("placed");
        assert!(
            matches!(again, Copy::There(ref path) if *path == copy),
            "{again:?}"
        );
        std::fs::write(&copy, &PNG[..4]).expect("writes");
        let Copy::ToWrite(copy, _) = copy_of(&root, &entry, "logo.png").expect("placed") else {
            panic!("a part kept");
        };
        assert_eq!(std::fs::metadata(&copy).expect("made again").len(), 0);
        let failed = finished(copy.clone(), Err(Error::EmptyMessage));
        assert!(failed.is_err() && !copy.exists());

        // A folder for copies open to others is refused.
        let open = dir.path().join("open");
        std::fs::create_dir(&open).expect("makes");
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o777)).expect("sets");
        assert!(matches!(private_root(&open), Err(Error::OpenFailed { .. })));
    }

    fn git(dir: &Path, args: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(args)
            .status()
            .expect("runs git");
        assert!(status.success(), "git {args:?}");
    }

    #[tokio::test]
    async fn git_writes_a_committed_file_straight_into_its_copy() {
        let repo = tempfile::tempdir().expect("temp dir");
        git(repo.path(), &["init", "--quiet", "-b", "main"]);
        std::fs::create_dir(repo.path().join("public")).expect("makes");
        std::fs::write(repo.path().join("public/logo.png"), PNG).expect("writes");
        git(repo.path(), &["add", "."]);
        git(repo.path(), &["commit", "--quiet", "-m", "logo"]);
        let listed = listed_at(repo.path(), "HEAD", "public/logo.png").await;
        let entry = listed.expect("lists").expect("there");

        let copies = tempfile::tempdir().expect("temp dir");
        let root = copies.path().join(COPIES);
        private_root(&root).expect("made");
        let copy = repository_copy(&root, repo.path(), &entry, "logo.png")
            .await
            .expect("copied");
        assert_eq!(copy, root.join(&entry.object).join("logo.png"));
        assert_eq!(std::fs::read(&copy).expect("reads"), PNG);
        let mode = std::fs::metadata(&copy)
            .expect("there")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        // The copy there is used again, not written again.
        std::fs::write(&copy, b"\x89PNG\r\n\x1a\n\0\0\0\rIHDX").expect("writes");
        let again = repository_copy(&root, repo.path(), &entry, "logo.png")
            .await
            .expect("copied");
        assert_eq!(
            std::fs::read(&again).expect("reads"),
            b"\x89PNG\r\n\x1a\n\0\0\0\rIHDX"
        );
        // An object git has not got leaves no copy behind.
        let gone = TreeEntry {
            object: "0123456789abcdef0123456789abcdef01234567".to_string(),
            ..entry
        };
        let failed = repository_copy(&root, repo.path(), &gone, "logo.png").await;
        assert!(matches!(failed, Err(Error::Git { .. })), "{failed:?}");
        assert!(!root.join(&gone.object).join("logo.png").exists());
    }
}
