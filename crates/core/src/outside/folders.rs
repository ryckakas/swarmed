//! Where a conversation started outside Swarmed goes, by the folder it ran in ([`Goes`]).
//!
//! [`Folders`] answers for each folder in this order, and asks git about it once:
//!
//! 1. **Gone, left out.** A folder that is not there any more is left out, never offered as a
//!    chat: what the conversation worked on is gone and its tool calls name files that are not
//!    there, and most such folders are removed worktrees, Swarmed's own removed tasks among
//!    them, whose conversations would flood the list.
//! 2. **The system's temporary folder, left out.** Swarmed runs its own one-off Claude Code
//!    there (`publish.rs`, `guides.rs`). It is matched as written and as resolved: macOS's is a
//!    link, and Claude Code records folders with their links followed. A task's worktree there,
//!    and what is in it, is a task's all the same: Swarmed's one-off sessions never run in one,
//!    and a conversation of a task's worktree is moved into it wherever the worktrees are.
//! 3. **A task's worktree itself is moved** into the task ([`Goes::Task`]), as written or
//!    resolved.
//! 4. **Git decides the rest** (`git::repository_of`). A folder git says is in no repository
//!    is a new chat ([`Goes::Chat`]); any other failure of git leaves the folder out with git's
//!    words ([`Found::Unread`]), so that a repository git cannot read now is not taken for none.
//! 5. **A folder inside a task's worktree** is a copy in that task ([`Goes::InTask`]): its work
//!    is there already, so no task is made and nothing copied.
//! 6. **A folder of a repository Swarmed has** is a copy in a new task of it
//!    ([`Goes::NewTask`]): its checkout, a subfolder, or any of its worktrees, Claude Code's
//!    `.claude/worktrees/*` among them. A repository matches when its path, resolved, is the
//!    folder's main worktree or the folder's own top level. The chats' home never does.
//! 7. **Any other repository is added first** ([`Goes::NewRepository`]), by its main worktree;
//!    by the folder's own top level when the main one is bare, which could not be added.
//!
//! A new task for a copy starts where the folder is ([`Start`]): on its branch, which is then
//! the task's base, at its commit.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::Result;
use crate::git::{self, FolderHead, Repository};

/// Where a conversation started outside Swarmed goes when it is taken in, by the folder it ran
/// in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Goes {
    /// It ran in this task's worktree itself, and is moved into the task.
    Task {
        /// The task's repository, by name.
        project: String,
        /// The task, by name.
        task: String,
    },
    /// It ran in a folder inside this task's worktree, and goes on as a copy in the task, where
    /// its work is already.
    InTask {
        /// The task's repository, by name.
        project: String,
        /// The task, by name.
        task: String,
    },
    /// It ran in a folder of this repository, and goes on as a copy in a new task of it.
    NewTask {
        /// The repository, by name.
        project: String,
    },
    /// It ran in a folder of a repository Swarmed does not have, which is added first, and goes
    /// on as a copy in a new task of it.
    NewRepository {
        /// Where the repository to add is: its main worktree.
        repository: PathBuf,
    },
    /// It ran in a folder of no repository, and goes on as a copy in a new chat.
    Chat,
}

/// A repository Swarmed has, as [`Folders`] matches a folder to one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KnownRepository {
    /// Its name.
    pub(crate) name: String,
    /// Where it is (`repo_path`).
    pub(crate) path: PathBuf,
    /// Whether it has no repository, the chats' home or a group, which no folder goes to.
    pub(crate) chats: bool,
}

/// A task's worktree, as [`Folders`] matches a folder to one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KnownWorktree {
    /// The task's repository, by name.
    pub(crate) project: String,
    /// The task, by name.
    pub(crate) task: String,
    /// Where its worktree is.
    pub(crate) path: PathBuf,
}

/// What a folder comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Found {
    /// Where a conversation of it goes.
    Goes(Goes),
    /// Nowhere, and nothing to say: the folder is gone, or in the system's temporary folder.
    LeftOut,
    /// Nowhere, since git could not tell, in its words: one of the listing's problems.
    Unread(String),
}

/// A path as it is written, and with its links followed if it can be.
#[derive(Debug, Clone)]
struct Both {
    written: PathBuf,
    real: Option<PathBuf>,
}

impl Both {
    fn of(path: &Path) -> Self {
        Self {
            written: path.to_path_buf(),
            real: path.canonicalize().ok(),
        }
    }

    /// Whether `other` is this path, as written or resolved.
    fn is(&self, other: &Self) -> bool {
        let resolved = self.real.is_some() && self.real == other.real;
        self.written == other.written || resolved
    }

    /// Whether `other` is this folder or in it, as written or resolved.
    fn holds(&self, other: &Self) -> bool {
        let resolved = match (&self.real, &other.real) {
            (Some(real), Some(other)) => other.starts_with(real),
            _ => false,
        };
        other.written.starts_with(&self.written) || resolved
    }
}

/// Folders matched to where their conversations go, each asked of git once: one for each page
/// of a listing.
#[derive(Debug)]
pub(crate) struct Folders {
    repositories: Vec<(KnownRepository, Both)>,
    worktrees: Vec<(KnownWorktree, Both)>,
    temporary: Both,
    found: HashMap<PathBuf, Found>,
}

impl Folders {
    /// Matches folders to `repositories` and the tasks' `worktrees`.
    pub(crate) fn new(repositories: Vec<KnownRepository>, worktrees: Vec<KnownWorktree>) -> Self {
        Self::with_temporary(repositories, worktrees, &std::env::temp_dir())
    }

    /// As [`Folders::new`], with `temporary` as the system's temporary folder.
    fn with_temporary(
        repositories: Vec<KnownRepository>,
        worktrees: Vec<KnownWorktree>,
        temporary: &Path,
    ) -> Self {
        let repositories = repositories.into_iter().map(|known| {
            let path = Both::of(&known.path);
            (known, path)
        });
        let worktrees = worktrees.into_iter().map(|known| {
            let path = Both::of(&known.path);
            (known, path)
        });
        Self {
            repositories: repositories.collect(),
            worktrees: worktrees.collect(),
            temporary: Both::of(temporary),
            found: HashMap::new(),
        }
    }

    /// What `folder` comes to: asked of git the first time, then remembered.
    pub(crate) async fn found(&mut self, folder: &Path) -> Found {
        if let Some(found) = self.found.get(folder) {
            return found.clone();
        }
        let found = self.find(folder).await;
        self.found.insert(folder.to_path_buf(), found.clone());
        found
    }

    /// What `folder` comes to, by the rules of this module's doc, in their order.
    async fn find(&self, folder: &Path) -> Found {
        if !folder.is_absolute() || !folder.is_dir() {
            return Found::LeftOut;
        }
        let folder = Both::of(folder);
        let in_a_task = self.worktrees.iter().any(|(_, path)| path.holds(&folder));
        if !in_a_task && self.temporary.holds(&folder) {
            return Found::LeftOut;
        }
        if let Some(known) = self.worktree_at(&folder) {
            return Found::Goes(Goes::Task {
                project: known.project.clone(),
                task: known.task.clone(),
            });
        }
        match git::repository_of(&folder.written).await {
            Ok(Some(repository)) => Found::Goes(self.goes_in(&repository)),
            Ok(None) => Found::Goes(Goes::Chat),
            Err(error) => Found::Unread(error.to_string()),
        }
    }

    /// Where a conversation of a folder in `repository` goes.
    fn goes_in(&self, repository: &Repository) -> Goes {
        let top = Both::of(&repository.top);
        if let Some(known) = self.worktree_at(&top) {
            return Goes::InTask {
                project: known.project.clone(),
                task: known.task.clone(),
            };
        }
        let main = Both::of(&repository.main);
        let known = self
            .repository_at(&main)
            .or_else(|| self.repository_at(&top));
        if let Some(known) = known {
            return Goes::NewTask {
                project: known.name.clone(),
            };
        }
        let added = if repository.bare {
            &repository.top
        } else {
            &repository.main
        };
        Goes::NewRepository {
            repository: added.clone(),
        }
    }

    /// The task whose worktree `folder` is.
    fn worktree_at(&self, folder: &Both) -> Option<&KnownWorktree> {
        let at = self.worktrees.iter().find(|(_, path)| path.is(folder));
        at.map(|(known, _)| known)
    }

    /// The repository Swarmed has at `folder`, but the chats' home or a group.
    fn repository_at(&self, folder: &Both) -> Option<&KnownRepository> {
        let mut repositories = self.repositories.iter();
        let at = repositories.find(|(known, path)| !known.chats && path.is(folder));
        at.map(|(known, _)| known)
    }
}

/// Where a new task for a copy from a folder starts, as `NewTaskOptions`'s `from` and `at`
/// take it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Start {
    /// The branch the folder is on, which the task is based on; `None` for the repository's
    /// own base.
    pub(crate) from: Option<String>,
    /// The commit the folder is on, which the task's branch starts at.
    pub(crate) at: Option<String>,
}

impl Start {
    /// Where a task copied from a folder whose `HEAD` is `head` starts: on its branch at its
    /// commit; at its commit from the repository's base when it is on no branch; and as any
    /// task when it has no commit yet, whose branch is no base to start from.
    pub(crate) fn of(head: &FolderHead) -> Self {
        let Some(commit) = &head.commit else {
            return Self::default();
        };
        Self {
            from: head.branch.clone(),
            at: Some(commit.clone()),
        }
    }
}

/// Where a new task for a copy from `folder` starts, by where its `HEAD` is now.
pub(crate) async fn start_of(folder: &Path) -> Result<Start> {
    Ok(Start::of(&git::head_of(folder).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `git <args>` in `dir` as a user with a name would, and says what it printed.
    fn git(dir: &Path, args: &[&str]) -> String {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(args)
            .output()
            .expect("git runs");
        assert!(output.status.success(), "git {args:?} failed");
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }

    /// A repository at `path`, with one commit on `main`.
    fn repository(path: &Path) -> PathBuf {
        std::fs::create_dir_all(path).expect("test setup");
        git(path, &["init", "--quiet", "--initial-branch", "main"]);
        git(path, &["commit", "--quiet", "--allow-empty", "-m", "first"]);
        path.canonicalize().expect("test setup")
    }

    /// A folder at `path`, made with its parents.
    fn folder(path: &Path) -> PathBuf {
        std::fs::create_dir_all(path).expect("test setup");
        path.to_path_buf()
    }

    /// Folders matched to the repository `demo` at `repo`, with its task `one` at `task`, and
    /// the chats' home at `chats`; `temporary` stands for the system's temporary folder.
    fn folders(repo: &Path, task: &Path, chats: &Path, temporary: &Path) -> Folders {
        let known = |name: &str, path: &Path, chats: bool| KnownRepository {
            name: name.to_string(),
            path: path.to_path_buf(),
            chats,
        };
        let worktree = KnownWorktree {
            project: "demo".to_string(),
            task: "one".to_string(),
            path: task.to_path_buf(),
        };
        let repositories = vec![known("demo", repo, false), known(".chats", chats, true)];
        Folders::with_temporary(repositories, vec![worktree], temporary)
    }

    /// A linked worktree of `repo` at `path`, on the new branch `branch`.
    fn worktree_add(repo: &Path, path: &Path, branch: &str) {
        let path = path.to_string_lossy();
        git(repo, &["worktree", "add", "--quiet", "-b", branch, &path]);
    }

    /// What each of `paths` comes to.
    async fn all_found(folders: &mut Folders, paths: &[&Path]) -> Vec<Found> {
        let mut found = Vec::with_capacity(paths.len());
        for path in paths {
            found.push(folders.found(path).await);
        }
        found
    }

    fn new_task() -> Found {
        Found::Goes(Goes::NewTask {
            project: "demo".to_string(),
        })
    }

    fn added(repository: &Path) -> Found {
        Found::Goes(Goes::NewRepository {
            repository: repository.to_path_buf(),
        })
    }

    #[tokio::test]
    async fn every_folder_of_a_repository_swarmed_has_goes_to_a_new_task_of_it() {
        let dir = tempfile::tempdir().expect("test setup");
        let root = dir.path().canonicalize().expect("test setup");
        let repo = repository(&root.join("demo"));
        let sub = folder(&repo.join("src/deep"));
        let linked = root.join("elsewhere");
        let claude = repo.join(".claude/worktrees/x");
        worktree_add(&repo, &linked, "linked");
        worktree_add(&repo, &claude, "x");
        let claude_sub = folder(&claude.join("inside"));
        let chats = folder(&root.join("chats"));
        let mut folders = folders(&repo, &root.join("tasks/one"), &chats, &root.join("tmp"));

        let paths = [&repo, &sub, &linked, &claude, &claude_sub].map(PathBuf::as_path);
        assert_eq!(all_found(&mut folders, &paths).await, vec![new_task(); 5]);
    }

    #[tokio::test]
    async fn a_tasks_worktree_is_moved_and_a_folder_in_it_copied_there() {
        let dir = tempfile::tempdir().expect("test setup");
        let root = dir.path().canonicalize().expect("test setup");
        let repo = repository(&root.join("demo"));
        let task = root.join("tasks/one");
        worktree_add(&repo, &task, "one");
        let inside = folder(&task.join("src"));
        let chats = folder(&root.join("chats"));
        let mut folders = folders(&repo, &task, &chats, &root.join("tmp"));
        let (project, name) = ("demo".to_string(), "one".to_string());

        let moved = Goes::Task {
            project: project.clone(),
            task: name.clone(),
        };
        assert_eq!(folders.found(&task).await, Found::Goes(moved));
        let copied = Goes::InTask {
            project,
            task: name,
        };
        assert_eq!(folders.found(&inside).await, Found::Goes(copied));
    }

    #[tokio::test]
    async fn a_repository_swarmed_lacks_is_added_by_its_main_worktree() {
        let dir = tempfile::tempdir().expect("test setup");
        let root = dir.path().canonicalize().expect("test setup");
        let repo = repository(&root.join("demo"));
        let other = repository(&root.join("other"));
        let linked = root.join("other-linked");
        worktree_add(&other, &linked, "side");
        // A chats' home in a repository matches nothing.
        let chats = repository(&root.join("chats"));
        let mut folders = folders(&repo, &root.join("tasks/one"), &chats, &root.join("tmp"));

        let paths = [&other, &linked, &chats].map(PathBuf::as_path);
        let wanted = [added(&other), added(&other), added(&chats)];
        assert_eq!(all_found(&mut folders, &paths).await, wanted);
    }

    #[tokio::test]
    async fn a_folder_of_no_repository_is_a_chat_and_gone_or_temporary_ones_are_left_out() {
        let dir = tempfile::tempdir().expect("test setup");
        let root = dir.path().canonicalize().expect("test setup");
        let repo = repository(&root.join("demo"));
        let plain = folder(&root.join("plain"));
        let temporary = folder(&root.join("tmp"));
        // Left out before git is asked, a repository too.
        let in_temporary = repository(&temporary.join("scratch"));
        let chats = folder(&root.join("chats"));
        let mut folders = folders(&repo, &root.join("tasks/one"), &chats, &temporary);

        assert_eq!(folders.found(&plain).await, Found::Goes(Goes::Chat));
        assert_eq!(folders.found(&root.join("gone")).await, Found::LeftOut);
        assert_eq!(folders.found(&in_temporary).await, Found::LeftOut);
        assert_eq!(folders.found(Path::new("relative")).await, Found::LeftOut);
    }

    #[tokio::test]
    async fn a_temporary_folder_behind_a_link_is_left_out_as_written_and_as_resolved() {
        let dir = tempfile::tempdir().expect("test setup");
        let root = dir.path().canonicalize().expect("test setup");
        let real = folder(&root.join("private/tmp"));
        let linked = root.join("tmp");
        std::os::unix::fs::symlink(&real, &linked).expect("test setup");
        let scratch = folder(&real.join("scratch"));
        let chats = folder(&root.join("chats"));
        let mut folders = folders(&root.join("demo"), &root.join("one"), &chats, &linked);

        assert_eq!(folders.found(&scratch).await, Found::LeftOut);
        assert_eq!(folders.found(&linked.join("scratch")).await, Found::LeftOut);
    }

    #[tokio::test]
    async fn a_tasks_worktree_in_the_temporary_folder_is_still_the_tasks() {
        let dir = tempfile::tempdir().expect("test setup");
        let root = dir.path().canonicalize().expect("test setup");
        let temporary = folder(&root.join("tmp"));
        let repo = repository(&temporary.join("demo"));
        let task = temporary.join("tasks/one");
        worktree_add(&repo, &task, "one");
        let inside = folder(&task.join("src"));
        let chats = folder(&root.join("chats"));
        let mut folders = folders(&repo, &task, &chats, &temporary);
        let (project, name) = ("demo".to_string(), "one".to_string());

        let moved = Goes::Task {
            project: project.clone(),
            task: name.clone(),
        };
        assert_eq!(folders.found(&task).await, Found::Goes(moved));
        let copied = Goes::InTask {
            project,
            task: name,
        };
        assert_eq!(folders.found(&inside).await, Found::Goes(copied));
        // The repository's own checkout there is no task's, and is left out.
        assert_eq!(folders.found(&repo).await, Found::LeftOut);
    }

    #[tokio::test]
    async fn a_repository_git_cannot_read_is_left_out_with_its_words_and_asked_once() {
        let dir = tempfile::tempdir().expect("test setup");
        let root = dir.path().canonicalize().expect("test setup");
        let repo = repository(&root.join("demo"));
        let broken = repository(&root.join("broken"));
        std::fs::write(broken.join(".git/config"), "[[[").expect("test setup");
        let chats = folder(&root.join("chats"));
        let mut folders = folders(&repo, &root.join("tasks/one"), &chats, &root.join("tmp"));

        let found = folders.found(&broken).await;
        let said = matches!(&found, Found::Unread(why) if why.contains("config"));
        assert!(said, "{found:?}");
        // Remembered: once known, a folder is not asked about again.
        assert_eq!(folders.found(&repo).await, new_task());
        std::fs::remove_dir_all(&repo).expect("test setup");
        assert_eq!(folders.found(&repo).await, new_task());
    }

    #[tokio::test]
    async fn a_new_task_starts_on_the_folders_branch_at_its_commit() {
        let dir = tempfile::tempdir().expect("test setup");
        let repo = dir.path();
        git(repo, &["init", "--quiet", "--initial-branch", "main"]);
        assert_eq!(start_of(repo).await.expect("reads"), Start::default());

        git(repo, &["commit", "--quiet", "--allow-empty", "-m", "first"]);
        let commit = Some(git(repo, &["rev-parse", "HEAD"]));
        let on_main = Start {
            from: Some("main".to_string()),
            at: commit.clone(),
        };
        assert_eq!(start_of(repo).await.expect("reads"), on_main);

        git(repo, &["switch", "--quiet", "--detach"]);
        let detached = Start {
            from: None,
            at: commit,
        };
        assert_eq!(start_of(repo).await.expect("reads"), detached);
    }
}
