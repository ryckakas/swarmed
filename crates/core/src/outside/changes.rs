//! A folder's uncommitted changes, copied into the worktree of the task a conversation from it
//! is taken into as a copy ([`read`], then [`apply`]).
//!
//! - **Read before anything is made**, from the folder's top level, so that a folder whose
//!   changes cannot be read refuses the take-in before a task is there to take back.
//! - **By git.** What is tracked goes as one binary patch from the commit the folder is on
//!   (`git::diff_binary`), pinned to the commit read with it, so that a commit made meanwhile
//!   cannot leave the patch on another; it is applied with `git apply`, and the copy lands
//!   unstaged. A submodule moved to another commit or changed inside is refused as it is read:
//!   `git apply` would pass over its change without a word. What git neither tracks nor ignores is copied file by file
//!   (`git::untracked_z`). A folder with no commit yet has no patch: every file it would
//!   commit is copied.
//! - **As files, never through a link.** A regular file is copied with its permissions, a link
//!   is made again as a link, and anything else is skipped, as is a path that would leave the
//!   worktree, by its wording or through a link there.
//! - **The original folder is only read**: no `git add`, no stash, nothing that writes, the
//!   index a `git diff` would refresh included (`git::READ_ONLY`). A test holds its status and
//!   every file, `.git`'s too, to the byte, with a file touched but not changed among them.
//! - **A failure says git's or the filesystem's words**, and the caller takes the take-in back.

use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use crate::error::{Error, Result};
use crate::git::{self, FolderHead};

/// A folder's uncommitted changes, as [`read`] found them.
///
/// No `Debug`: the patch may hold what the user would not have logged, such as an `.env`'s.
pub(crate) struct Uncommitted {
    /// The top level of the folder's worktree, which paths are relative to.
    pub(crate) top: PathBuf,
    /// Where its `HEAD` was; the patch is from that commit.
    pub(crate) head: FolderHead,
    /// The changes to tracked files, staged or not, as a binary patch; empty when there are
    /// none, or no commit yet.
    pub(crate) patch: Vec<u8>,
    /// The files to copy as they are, relative to `top`: those git neither tracks nor ignores,
    /// and with no commit yet, the tracked ones too.
    pub(crate) untracked: Vec<PathBuf>,
}

/// The uncommitted changes of the worktree that holds `folder`, read and nothing else.
pub(crate) async fn read(folder: &Path) -> Result<Uncommitted> {
    let Some(repository) = git::repository_of(folder).await? else {
        return Err(Error::NotARepo(folder.to_path_buf()));
    };
    let top = repository.top;
    let head = git::head_of(&top).await?;
    let (patch, untracked) = match &head.commit {
        Some(commit) => {
            refuse_submodules(&top, commit).await?;
            let patch = git::diff_binary(&top, commit).await?;
            (patch, git::untracked_z(&top, false).await?)
        }
        None => (Vec::new(), git::untracked_z(&top, true).await?),
    };
    Ok(Uncommitted {
        top,
        head,
        patch,
        untracked,
    })
}

/// Refuses the changes of the worktree at `top` since `commit` if a submodule is among them:
/// `git apply` passes over a submodule's change without a word, so the copy would lack it.
async fn refuse_submodules(top: &Path, commit: &str) -> Result<()> {
    let changed = git::submodules_changed(top, commit).await?;
    let Some(first) = changed.first() else {
        return Ok(());
    };
    Err(Error::TakeIn(format!(
        "the submodule {} changed, which a copy cannot carry",
        first.display()
    )))
}

/// Puts `changes` into the worktree at `worktree`, which starts at the commit they are from:
/// the patch applied, unstaged, then the files copied.
pub(crate) async fn apply(worktree: &Path, changes: &Uncommitted) -> Result<()> {
    git::apply_patch(worktree, changes.patch.clone()).await?;
    let top = changes.top.clone();
    let into = worktree.to_path_buf();
    let paths = changes.untracked.clone();
    let copying = tokio::task::spawn_blocking(move || copy_all(&top, &into, &paths));
    let stopped = |_| Error::TakeIn("the untracked files could not be copied".to_string());
    copying.await.map_err(stopped)?
}

/// Copies each of `paths` from `top` into `worktree`.
fn copy_all(top: &Path, worktree: &Path, paths: &[PathBuf]) -> Result<()> {
    let inside = worktree
        .canonicalize()
        .map_err(|error| not_copied(worktree, &error))?;
    for path in paths.iter().filter(|path| stays_inside(path)) {
        let copied = copy_one(&top.join(path), &inside.join(path), &inside);
        copied.map_err(|error| not_copied(path, &error))?;
    }
    Ok(())
}

/// Copies `from` to `to` in the worktree `inside`, resolved, if it is a file or a link.
fn copy_one(from: &Path, to: &Path, inside: &Path) -> std::io::Result<()> {
    let kind = match from.symlink_metadata() {
        Ok(metadata) => metadata.file_type(),
        // Gone since it was listed, or tracked and deleted with no commit yet: nothing to copy.
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    if !(kind.is_file() || kind.is_symlink()) || !lands_inside(to, inside) {
        return Ok(());
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // Never written through: what is there already, a link included, is replaced.
    if to.symlink_metadata().is_ok_and(|there| !there.is_dir()) {
        std::fs::remove_file(to)?;
    }
    if kind.is_symlink() {
        std::os::unix::fs::symlink(std::fs::read_link(from)?, to)
    } else {
        std::fs::copy(from, to).map(drop)
    }
}

/// Whether `path`, relative, stays where it is put by its wording: no root, no `..`.
fn stays_inside(path: &Path) -> bool {
    let mut components = path.components().peekable();
    components.peek().is_some() && components.all(|part| matches!(part, Component::Normal(_)))
}

/// Whether `to` lands in the worktree `inside`, resolved, once the links of the folders above
/// it that are there already are followed.
fn lands_inside(to: &Path, inside: &Path) -> bool {
    let mut above = to.ancestors().skip(1);
    let there = above.find(|folder| folder.symlink_metadata().is_ok());
    let real = there.and_then(|folder| folder.canonicalize().ok());
    real.is_some_and(|real| real.starts_with(inside))
}

/// Why `path` could not be copied, in the filesystem's words.
fn not_copied(path: &Path, error: &std::io::Error) -> Error {
    Error::TakeIn(format!("{} could not be copied: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    /// Runs `git <args>` in `dir` as a user with a name would, and says what it printed.
    fn git(dir: &Path, args: &[&str]) -> Vec<u8> {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(args)
            .output()
            .expect("git runs");
        assert!(output.status.success(), "git {args:?} failed");
        output.stdout
    }

    /// What a file holds: its bytes, or where it links to, and whether it is executable.
    #[derive(Debug, PartialEq, Eq)]
    enum Held {
        File(Vec<u8>, bool),
        Link(PathBuf),
    }

    /// Every file under `dir`, by its path there, but what is in `.git` unless `with_git`.
    fn files(dir: &Path, with_git: bool) -> BTreeMap<PathBuf, Held> {
        let mut found = BTreeMap::new();
        walk(dir, dir, with_git, &mut found);
        found
    }

    /// Adds every file under `folder` to `found`, by its path in `dir`.
    fn walk(dir: &Path, folder: &Path, with_git: bool, found: &mut BTreeMap<PathBuf, Held>) {
        let entries = std::fs::read_dir(folder).expect("reads");
        for entry in entries.map(|entry| entry.expect("reads").path()) {
            add(dir, &entry, with_git, found);
        }
    }

    /// Adds `entry` to `found`, by its path in `dir`, or what is in it if it is a folder.
    fn add(dir: &Path, entry: &Path, with_git: bool, found: &mut BTreeMap<PathBuf, Held>) {
        let at = entry.strip_prefix(dir).expect("inside").to_path_buf();
        let metadata = entry.symlink_metadata().expect("reads");
        if !metadata.is_dir() {
            found.insert(at, held(entry, &metadata));
        } else if with_git || at != Path::new(".git") {
            walk(dir, entry, with_git, found);
        }
    }

    /// What the file at `path` holds.
    fn held(path: &Path, metadata: &std::fs::Metadata) -> Held {
        if metadata.is_symlink() {
            return Held::Link(std::fs::read_link(path).expect("reads"));
        }
        let executable = metadata.permissions().mode() & 0o111 != 0;
        Held::File(std::fs::read(path).expect("reads"), executable)
    }

    /// A repository at `path` on `main`, holding `files` in its first commit.
    fn repository(path: &Path, files: &[(&str, &[u8])]) {
        std::fs::create_dir_all(path).expect("test setup");
        git(path, &["init", "--quiet", "--initial-branch", "main"]);
        for (file, bytes) in files {
            std::fs::write(path.join(file), bytes).expect("test setup");
        }
        git(path, &["add", "."]);
        git(path, &["commit", "--quiet", "-m", "first"]);
    }

    /// A worktree to copy into: a clone of `source`, at the commit it is on.
    fn clone_of(source: &Path, into: &Path) {
        let (from, to) = (source.to_string_lossy(), into.to_string_lossy());
        git(source, &["clone", "--quiet", "--no-local", &from, &to]);
    }

    /// The source's status and its every file, `.git` included, to hold them to the byte. The
    /// status is asked so that it writes nothing itself, such as the index it refreshes.
    fn state(source: &Path) -> (Vec<u8>, BTreeMap<PathBuf, Held>) {
        let args = ["--no-optional-locks", "status", "--porcelain=v2", "-z"];
        let status = git(source, &args);
        (status, files(source, true))
    }

    const BINARY: &[u8] = b"\x00\x01\x02binary\xff\xfe";

    /// A source with a change of each kind: modified, staged, deleted, binary, made
    /// executable, an untracked file, link and nested folder, an ignored file, a file touched
    /// but not changed, and a change in the middle of a file, with no context asked of a diff.
    fn changed_source(source: &Path) {
        let committed: &[(&str, &[u8])] = &[
            ("modified.txt", b"one\ntwo\n"),
            ("staged.txt", b"before\n"),
            ("deleted.txt", b"bye\n"),
            ("image.bin", BINARY),
            ("run.sh", b"echo hi\n"),
            (".gitignore", b"*.log\n"),
            ("touched.txt", b"same\n"),
            ("middle.txt", b"1\n2\n3\n4\n5\n6\n7\n8\n9\n"),
        ];
        repository(source, committed);
        // A patch with no lines of context around a change is one `git apply` refuses.
        git(source, &["config", "diff.context", "0"]);
        std::fs::write(source.join("middle.txt"), b"1\n2\n3\n4\nfive\n6\n7\n8\n9\n")
            .expect("test setup");
        // Written again as it was, later: changed by its time alone, which a `git diff` that may
        // write would refresh in the index.
        std::fs::write(source.join("touched.txt"), b"same\n").expect("test setup");
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
        let touched = std::fs::File::options()
            .write(true)
            .open(source.join("touched.txt"));
        touched
            .expect("test setup")
            .set_modified(later)
            .expect("test setup");
        std::fs::write(source.join("modified.txt"), b"one\nTWO\nthree\n").expect("test setup");
        std::fs::write(source.join("staged.txt"), b"after\n").expect("test setup");
        git(source, &["add", "staged.txt"]);
        std::fs::remove_file(source.join("deleted.txt")).expect("test setup");
        std::fs::write(source.join("image.bin"), b"\x00\x09other\xff").expect("test setup");
        let executable = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(source.join("run.sh"), executable).expect("test setup");
        std::fs::write(source.join("new.txt"), b"new\n").expect("test setup");
        std::os::unix::fs::symlink("modified.txt", source.join("link")).expect("test setup");
        std::fs::create_dir_all(source.join("deep/er")).expect("test setup");
        std::fs::write(source.join("deep/er/file.txt"), b"deep\n").expect("test setup");
        std::fs::write(source.join("noise.log"), b"ignored\n").expect("test setup");
    }

    #[tokio::test]
    async fn every_kind_of_change_is_copied_unstaged_and_the_source_only_read() {
        let dir = tempfile::tempdir().expect("test setup");
        let (source, worktree) = (dir.path().join("source"), dir.path().join("worktree"));
        changed_source(&source);
        clone_of(&source, &worktree);
        let before = state(&source);

        let changes = read(&source.join("deep")).await.expect("reads");
        apply(&worktree, &changes).await.expect("applies");

        // `.git` with the rest: the index a `git diff` would refresh for the file touched.
        assert_eq!(state(&source), before, "the source is only read");
        let mut wanted = files(&source, false);
        wanted.remove(Path::new("noise.log"));
        assert_eq!(files(&worktree, false), wanted);
        let staged = git(&worktree, &["diff", "--cached", "--name-only"]);
        assert!(staged.is_empty(), "nothing is staged");
    }

    #[tokio::test]
    async fn a_folder_with_no_commit_yet_has_every_file_copied() {
        let dir = tempfile::tempdir().expect("test setup");
        let (source, worktree) = (dir.path().join("source"), dir.path().join("worktree"));
        std::fs::create_dir_all(source.join("sub")).expect("test setup");
        git(&source, &["init", "--quiet", "--initial-branch", "main"]);
        std::fs::write(source.join(".gitignore"), b"*.log\n").expect("test setup");
        std::fs::write(source.join("added.txt"), b"added\n").expect("test setup");
        git(&source, &["add", "."]);
        std::fs::write(source.join("sub/untracked.txt"), b"loose\n").expect("test setup");
        std::fs::write(source.join("noise.log"), b"ignored\n").expect("test setup");
        std::fs::create_dir_all(&worktree).expect("test setup");
        let before = state(&source);

        let changes = read(&source).await.expect("reads");
        assert!(changes.patch.is_empty() && changes.head.commit.is_none());
        apply(&worktree, &changes).await.expect("applies");

        assert_eq!(state(&source), before, "the source is only read");
        let mut wanted = files(&source, false);
        wanted.remove(Path::new("noise.log"));
        assert_eq!(files(&worktree, false), wanted);
    }

    #[tokio::test]
    async fn a_file_that_cannot_be_read_fails_the_copy_in_the_filesystems_words() {
        let dir = tempfile::tempdir().expect("test setup");
        let (source, worktree) = (dir.path().join("source"), dir.path().join("worktree"));
        repository(&source, &[("kept.txt", b"kept\n")]);
        clone_of(&source, &worktree);
        let secret = source.join("secret.txt");
        std::fs::write(&secret, b"secret\n").expect("test setup");
        std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o000))
            .expect("test setup");
        // Whoever reads every file anyway, as root does, has nothing to fail on.
        let readable = std::fs::read(&secret).is_ok();

        let changes = read(&source).await.expect("reads");
        let failed = apply(&worktree, &changes).await;

        let said = matches!(&failed, Err(Error::TakeIn(why)) if why.contains("secret.txt"));
        assert!(readable || said, "{failed:?}");
    }

    #[tokio::test]
    async fn a_submodule_moved_or_changed_inside_refuses_the_copy_as_it_is_read() {
        let dir = tempfile::tempdir().expect("test setup");
        let (lib, source) = (dir.path().join("lib"), dir.path().join("source"));
        repository(&lib, &[("a.txt", b"a\n")]);
        repository(&source, &[("r.txt", b"r\n")]);
        let from = lib.to_string_lossy();
        let allowed = ["-c", "protocol.file.allow=always"];
        let added = [&allowed[..], &["submodule", "add", "--quiet", &from, "lib"]].concat();
        git(&source, &added);
        git(&source, &["commit", "--quiet", "-m", "sub"]);
        let inside = source.join("lib");
        std::fs::write(inside.join("b.txt"), b"b\n").expect("test setup");
        git(&inside, &["add", "b.txt"]);
        git(&inside, &["commit", "--quiet", "-m", "moved"]);
        let before = state(&source);

        let moved = read(&source).await.err().map(|error| error.to_string());
        let said = moved.as_deref().unwrap_or_default();
        assert_eq!(said, "the submodule lib changed, which a copy cannot carry");
        assert_eq!(state(&source), before, "the source is only read");

        // Back on its commit, with a file changed inside.
        git(&inside, &["reset", "--quiet", "--hard", "HEAD~1"]);
        std::fs::write(inside.join("a.txt"), b"changed\n").expect("test setup");
        assert!(read(&source).await.is_err(), "a change inside counts");
        // A file it does not track does not.
        git(&inside, &["checkout", "--quiet", "a.txt"]);
        std::fs::write(inside.join("loose.txt"), b"loose\n").expect("test setup");
        assert!(read(&source).await.is_ok());
    }

    #[test]
    fn a_path_that_would_leave_the_worktree_stays_out() {
        for kept in ["a", "a/b.txt", "deep/er/file"] {
            assert!(stays_inside(Path::new(kept)), "{kept}");
        }
        for left in ["", "/etc/passwd", "../out", "a/../../out", "a/.."] {
            assert!(!stays_inside(Path::new(left)), "{left}");
        }
    }

    #[test]
    fn a_path_through_a_link_out_of_the_worktree_stays_out() {
        let dir = tempfile::tempdir().expect("test setup");
        let root = dir.path().canonicalize().expect("test setup");
        let (inside, outside) = (root.join("worktree"), root.join("outside"));
        std::fs::create_dir_all(&inside).expect("test setup");
        std::fs::create_dir_all(&outside).expect("test setup");
        std::os::unix::fs::symlink(&outside, inside.join("away")).expect("test setup");

        assert!(lands_inside(&inside.join("new/deep/file"), &inside));
        assert!(!lands_inside(&inside.join("away/file"), &inside));
        assert!(!lands_inside(&inside.join("away/new/file"), &inside));
    }
}
