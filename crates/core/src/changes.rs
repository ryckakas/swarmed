//! What a task has changed: the files that differ from where its branch started, and their diffs.
//!
//! With a diff, a task's or one turn's (`checkpoints.rs`), comes whether git ignores its file
//! now. A file ignored all along is in no diff, but two can hold the lines of one ignored since:
//! a turn's from before it was, and the whole task's, of a file the base tracked and the branch
//! stopped tracking. A comment on such a line goes to the agent without the line's text, as one
//! on a line of an ignored file in the Files tab does (`files.rs`).

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use rustix::fs::{Mode, OFlags};
use serde::Serialize;

use crate::error::{Error, Result};
use crate::{Core, files, git};

/// Diffs longer than this are cut off; nobody reads more, and the UI stays quick.
pub(crate) const MAX_DIFF_BYTES: usize = 400_000;
/// New files larger than this are listed without counting their lines, and no more than this is
/// read of one for its diff.
const MAX_COUNTED_BYTES: u64 = 1_000_000;

/// How a file differs from the task's starting point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    /// The file is new, whether git tracks it yet or not.
    Added,
    /// The file existed and has different content.
    Modified,
    /// The file is gone.
    Deleted,
}

/// One changed file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileChange {
    /// The path, relative to the worktree.
    pub path: String,
    /// How it changed.
    pub kind: ChangeKind,
    /// Lines added; `None` for a binary or very large file.
    pub added: Option<u32>,
    /// Lines removed; `None` for a binary or very large file.
    pub removed: Option<u32>,
}

/// One file's changes as a unified diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileDiff {
    /// The diff, in git's unified format.
    pub text: String,
    /// Whether the diff was too long and its end is missing.
    pub truncated: bool,
    /// Whether git ignores the file now, or cannot say: a comment on one of its lines goes to
    /// the agent without the line's text, as for [`TaskFile::ignored`](crate::TaskFile::ignored).
    /// A diff can hold such a file's lines where git did not ignore it at the time: when a turn
    /// ran, or where the branch started, which tracked it.
    pub ignored: bool,
}

impl FileDiff {
    /// `text`, the diff of the file at `path` in `worktree`, as a front end gets it.
    ///
    /// Git is asked in the worktree's own folder, not the file's: a diff may be of a file whose
    /// folder is gone. What it cannot say, such as of a path beyond a link, counts as ignored,
    /// so that the lines' text stays out.
    pub(crate) async fn of(worktree: &Path, path: &str, text: String) -> Self {
        let (text, truncated) = cut(text);
        let ignored = git::check_ignore(worktree, path).await.unwrap_or(true);
        Self {
            text,
            truncated,
            ignored,
        }
    }
}

impl Core {
    /// The files a task has changed since its branch left its base: committed, staged, unstaged
    /// and new files alike, sorted by path.
    pub async fn task_changes(&self, project: &str, task: &str) -> Result<Vec<FileChange>> {
        let (_, task) = self.repo_task(project, task)?;
        let worktree = &task.worktree_path;
        let base = starting_point(worktree, &task.base_ref).await;
        let kinds = git::git(
            worktree,
            &["diff", "--no-renames", "--name-status", "-z", &base],
        )
        .await?;
        let counts = git::git(
            worktree,
            &["diff", "--no-renames", "--numstat", "-z", &base],
        )
        .await?;
        let mut files = tracked_changes(&kinds, &counts);
        for path in untracked(worktree).await? {
            let lines = line_count(&worktree.join(&path));
            files.insert(path, (ChangeKind::Added, lines.map(|added| (added, 0))));
        }
        Ok(files.into_iter().map(file_change).collect())
    }

    /// One changed file's diff against the task's starting point.
    pub async fn task_diff(&self, project: &str, task: &str, path: &str) -> Result<FileDiff> {
        let (_, task) = self.repo_task(project, task)?;
        let worktree = &task.worktree_path;
        if !stays_inside(path) {
            return Err(Error::PathOutsideWorktree(path.to_string()));
        }
        let text = if untracked(worktree).await?.iter().any(|p| p == path) {
            new_file_diff(worktree, path)
        } else {
            let base = starting_point(worktree, &task.base_ref).await;
            // A blank line of context keeps its space, whatever the user's git says: front ends
            // count a diff's lines by their first character.
            let diff = [
                "-c",
                "diff.suppressBlankEmpty=false",
                "diff",
                "--no-renames",
            ];
            let [file, but] = only(path);
            let args = [&diff[..], &git::OWN_DIFF, &[&base, "--", &file, &but]].concat();
            git::git(worktree, &args).await?
        };
        Ok(FileDiff::of(worktree, path, text).await)
    }
}

pub(crate) fn file_change(
    (path, (kind, counts)): (String, (ChangeKind, Option<(u32, u32)>)),
) -> FileChange {
    FileChange {
        path,
        kind,
        added: counts.map(|(added, _)| added),
        removed: counts.map(|(_, removed)| removed),
    }
}

/// Whether a path from a front end names something in the worktree and nothing above it.
pub(crate) fn stays_inside(path: &str) -> bool {
    let mut components = Path::new(path).components();
    !path.is_empty() && components.all(|part| matches!(part, Component::Normal(_)))
}

/// The file at `path`, and nothing else, as git is told which of a diff's files to show.
///
/// The first of the two takes the path as it is written: as a pattern, `[id].txt` would bring
/// `i.txt` too. The second looks superfluous and is not: a path stands for everything under it as
/// well. Where a file took the place of a folder of its name, its diff would bring the lines of the
/// folder's files, those of a `.env` git ignores among them, as if they were its own.
pub(crate) fn only(path: &str) -> [String; 2] {
    [
        format!(":(literal){path}"),
        format!(":(exclude,literal){path}/"),
    ]
}

/// The commit the task's branch started from. If the base is gone, only uncommitted work shows.
pub(crate) async fn starting_point(worktree: &Path, base_ref: &str) -> String {
    let merge_base = git::git(worktree, &["merge-base", "HEAD", base_ref]).await;
    merge_base.unwrap_or_else(|_| "HEAD".to_string())
}

/// The files in `worktree` that git neither tracks nor ignores.
pub(crate) async fn untracked(worktree: &Path) -> Result<Vec<String>> {
    let listed = git::git(
        worktree,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )
    .await?;
    Ok(nul_separated(&listed).map(String::from).collect())
}

/// The parts of what git printed with `-z`: names as they are, whatever is in them, where
/// a listing by lines puts any unusual name in quotes with its bytes spelt out.
pub(crate) fn nul_separated(text: &str) -> impl Iterator<Item = &str> {
    text.split('\0').filter(|part| !part.is_empty())
}

pub(crate) type Tracked = BTreeMap<String, (ChangeKind, Option<(u32, u32)>)>;

/// Joins git's two views of the same changes: `--name-status -z` (`M\0path\0…`) and
/// `--numstat -z` (`added\tremoved\tpath\0…`, with `-` for a binary file's counts).
pub(crate) fn tracked_changes(kinds: &str, counts: &str) -> Tracked {
    let mut files = Tracked::new();
    let mut parts = nul_separated(kinds);
    while let (Some(status), Some(path)) = (parts.next(), parts.next()) {
        let kind = match status.chars().next() {
            Some('A') => ChangeKind::Added,
            Some('D') => ChangeKind::Deleted,
            _ => ChangeKind::Modified,
        };
        files.insert(path.to_string(), (kind, None));
    }
    for line in nul_separated(counts) {
        let mut fields = line.splitn(3, '\t');
        let added = fields.next().and_then(|n| n.parse().ok());
        let removed = fields.next().and_then(|n| n.parse().ok());
        let entry = fields.next().and_then(|path| files.get_mut(path));
        if let Some(entry) = entry {
            entry.1 = added.zip(removed);
        }
    }
    files
}

/// The number of lines in a text file of reasonable size. A link is not read through: what
/// it points at may be anywhere on the machine, and is no part of the task's work.
fn line_count(file: &Path) -> Option<u32> {
    let found = std::fs::symlink_metadata(file).ok()?;
    if !found.is_file() || found.len() > MAX_COUNTED_BYTES {
        return None;
    }
    let text = String::from_utf8(std::fs::read(file).ok()?).ok()?;
    u32::try_from(text.lines().count()).ok()
}

/// Where `path` of `worktree` lies on disk, links on the way to it followed but not one at its
/// end; nothing if that is outside the worktree, or its folder is not there.
fn lies_at(worktree: &Path, path: &str) -> Option<PathBuf> {
    let path = Path::new(path);
    let folder = files::inside(worktree, path.parent()?.to_str()?).ok()?;
    Some(folder.join(path.file_name()?))
}

/// The text of the file at `file`, no more of it than [`MAX_COUNTED_BYTES`]; nothing if it is a
/// link, no regular file, or no text.
///
/// It is opened once and then asked itself what it is, so that nothing put in its place in
/// between is read. The opening does not wait, as that of a FIFO would, for someone to write.
fn text_at(file: &Path) -> Option<String> {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let opened = File::from(rustix::fs::open(file, flags, Mode::empty()).ok()?);
    let found = opened.metadata().ok()?;
    if !found.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    let mut most = opened.take(MAX_COUNTED_BYTES);
    most.read_to_end(&mut bytes).ok()?;
    let error = match String::from_utf8(bytes) {
        Ok(text) => return Some(text),
        Err(error) => error,
    };
    // The limit may fall within a character, whose beginning is then left out.
    let why = error.utf8_error();
    let halved = found.len() > MAX_COUNTED_BYTES && why.error_len().is_none();
    let mut bytes = error.into_bytes();
    bytes.truncate(why.valid_up_to());
    halved.then(|| String::from_utf8(bytes).ok()).flatten()
}

/// A diff for a file git does not track yet, in the shape git gives an added file. A link is
/// shown as git shows one, by where it points, and never by what is there.
///
/// Nor is anything read through a link above the file that leads out of the worktree
/// ([`lies_at`]). What is left is a folder replaced by such a link in the instant between that
/// look and the opening, which takes something writing in the worktree at that very moment.
///
/// The `@@` line has the number of lines the list of changes gives, wherever it gives one: both
/// go up to [`MAX_COUNTED_BYTES`]. A longer file is not read to its end, and its diff is still
/// said to be truncated, as [`cut`] leaves far less than that of it.
fn new_file_diff(worktree: &Path, path: &str) -> String {
    let header = format!("diff --git a/{path} b/{path}\nnew file\n--- /dev/null\n+++ b/{path}\n");
    let file = lies_at(worktree, path);
    let link = file.as_ref().and_then(|file| std::fs::read_link(file).ok());
    if let Some(target) = link {
        return format!(
            "{header}@@ -0,0 +1 @@\n+{}\n\\ No newline at end of file\n",
            target.display()
        );
    }
    let Some(text) = file.and_then(|file| text_at(&file)) else {
        return format!("{header}Binary file {path} is new\n");
    };
    let lines: Vec<&str> = text.lines().collect();
    let body = lines.iter().fold(String::new(), |mut body, line| {
        body.push('+');
        body.push_str(line);
        body.push('\n');
        body
    });
    format!("{header}@@ -0,0 +1,{} @@\n{body}", lines.len())
}

/// Cuts an overlong diff, or a file's text, at a line end, and says whether it did.
pub(crate) fn cut(text: String) -> (String, bool) {
    if text.len() <= MAX_DIFF_BYTES {
        return (text, false);
    }
    let mut end = MAX_DIFF_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let kept = &text[..end];
    let whole_lines = kept.rfind('\n').map_or(kept, |at| &kept[..=at]);
    (whole_lines.to_string(), true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gits_two_listings_are_joined_by_path() {
        let kinds = "M\0src/a.rs\0A\0new file.txt\0D\0gone.md\0M\0logo.png\0";
        let counts = "3\t1\tsrc/a.rs\x0010\t0\tnew file.txt\x000\t7\tgone.md\x00-\t-\tlogo.png\0";
        let files: Vec<FileChange> = tracked_changes(kinds, counts)
            .into_iter()
            .map(file_change)
            .collect();
        let change = |path: &str, kind, counts: Option<(u32, u32)>| FileChange {
            path: path.to_string(),
            kind,
            added: counts.map(|c| c.0),
            removed: counts.map(|c| c.1),
        };
        assert_eq!(
            files,
            [
                change("gone.md", ChangeKind::Deleted, Some((0, 7))),
                change("logo.png", ChangeKind::Modified, None),
                change("new file.txt", ChangeKind::Added, Some((10, 0))),
                change("src/a.rs", ChangeKind::Modified, Some((3, 1))),
            ]
        );
    }

    #[test]
    fn paths_that_leave_the_worktree_are_refused() {
        assert!(stays_inside("src/a.rs"));
        assert!(!stays_inside("../secrets"));
        assert!(!stays_inside("src/../../secrets"));
        assert!(!stays_inside("/etc/passwd"));
        assert!(!stays_inside(""));
    }

    #[cfg(unix)]
    #[test]
    fn a_new_link_is_shown_by_where_it_points_and_not_by_what_is_there() {
        let outside = tempfile::tempdir().expect("temp dir");
        let secret = outside.path().join("credentials");
        std::fs::write(&secret, "key = hunter2\nmore\n").expect("writes");
        let worktree = tempfile::tempdir().expect("temp dir");
        let link = worktree.path().join("creds");
        std::os::unix::fs::symlink(&secret, &link).expect("links");

        assert_eq!(line_count(&link), None);
        let diff = new_file_diff(worktree.path(), "creds");
        assert!(!diff.contains("hunter2"), "{diff}");
        assert!(diff.contains(&format!("+{}\n", secret.display())), "{diff}");
        // A file of the worktree's own is shown as before.
        std::fs::write(worktree.path().join("own.txt"), "a\nb\n").expect("writes");
        assert_eq!(line_count(&worktree.path().join("own.txt")), Some(2));
        let own = new_file_diff(worktree.path(), "own.txt");
        assert!(own.ends_with("@@ -0,0 +1,2 @@\n+a\n+b\n"), "{own}");
    }

    #[test]
    fn a_new_file_below_a_link_out_gives_nothing_of_what_is_outside() {
        let outside = tempfile::tempdir().expect("temp dir");
        std::fs::write(outside.path().join("credentials"), "key = hunter2\n").expect("writes");
        let link = std::os::unix::fs::symlink::<&str, PathBuf>;
        link("/nowhere/hunter2", outside.path().join("pointer")).expect("links");
        let worktree = tempfile::tempdir().expect("temp dir");
        std::fs::create_dir(worktree.path().join("src")).expect("mkdir");
        let out = outside.path().to_str().expect("a path");
        link(out, worktree.path().join("elsewhere")).expect("links");
        link(out, worktree.path().join("src/deeper")).expect("links");

        // Neither a file's text nor where a link there points.
        for path in [
            "elsewhere/credentials",
            "elsewhere/pointer",
            "src/deeper/credentials",
        ] {
            let diff = new_file_diff(worktree.path(), path);
            assert!(!diff.contains("hunter2"), "{diff}");
            let nothing = format!("+++ b/{path}\nBinary file {path} is new\n");
            assert!(diff.ends_with(&nothing), "{diff}");
        }
    }

    #[test]
    fn a_long_new_file_is_read_up_to_the_limit_and_is_still_text() {
        let worktree = tempfile::tempdir().expect("temp dir");
        let limit = usize::try_from(MAX_COUNTED_BYTES).expect("fits");
        // Three bytes a line: the limit falls within the two of an `é`.
        let line = "é\n";
        assert_eq!(limit % line.len(), 1);
        let long = line.repeat(3 * limit / line.len());
        std::fs::write(worktree.path().join("long.txt"), long).expect("writes");
        let diff = new_file_diff(worktree.path(), "long.txt");
        let lines = limit / line.len();
        assert!(diff.contains(&format!("\n@@ -0,0 +1,{lines} @@\n+é\n")));
        assert_eq!(diff.matches("\n+é").count(), lines);
        let (text, truncated) = cut(diff);
        assert!(truncated && text.ends_with("\n+é\n"));

        // As long as the list still counts, it is read whole, and the two agree.
        let counted = worktree.path().join("counted.txt");
        std::fs::write(&counted, "a\n".repeat(limit / 2)).expect("writes");
        let lines = line_count(&counted).expect("counts");
        let diff = new_file_diff(worktree.path(), "counted.txt");
        assert!(diff.contains(&format!("\n@@ -0,0 +1,{lines} @@\n")));
        // Half a character where the file itself ends is no text.
        std::fs::write(worktree.path().join("half.bin"), b"a\xc3").expect("writes");
        let diff = new_file_diff(worktree.path(), "half.bin");
        assert!(diff.ends_with("Binary file half.bin is new\n"), "{diff}");
    }

    #[test]
    fn a_new_fifo_is_said_at_once_and_never_waited_on() {
        let worktree = tempfile::tempdir().expect("temp dir");
        let made = std::process::Command::new("mkfifo")
            .arg(worktree.path().join("pipe"))
            .status()
            .expect("mkfifo runs");
        assert!(made.success());
        // On a thread of its own: one that waits for a writer would never come back.
        let (told, answer) = std::sync::mpsc::channel();
        let folder = worktree.path().to_path_buf();
        std::thread::spawn(move || told.send(new_file_diff(&folder, "pipe")));
        let diff = answer.recv_timeout(std::time::Duration::from_secs(10));
        let diff = diff.expect("answers at once");
        assert!(diff.ends_with("Binary file pipe is new\n"), "{diff}");
    }

    #[test]
    fn an_overlong_diff_is_cut_at_a_line_end() {
        let line = "+é line\n";
        let long = line.repeat(MAX_DIFF_BYTES / line.len() + 10);
        let (text, truncated) = cut(long);
        assert!(truncated);
        assert!(text.len() <= MAX_DIFF_BYTES);
        assert!(text.ends_with(line));
        let short = "short\n".to_string();
        assert_eq!(cut(short.clone()), (short, false));
    }
}
