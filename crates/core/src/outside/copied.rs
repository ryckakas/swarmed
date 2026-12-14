//! Taking in Claude Code's conversation of a folder other than a task's worktree as a copy
//! (`outside.rs` says what a copy is and why).
//!
//! In this order, so that what fails first makes nothing:
//!
//! 1. **The earlier conversation** is read from its transcript.
//! 2. **The folder's uncommitted changes**, for a new task, unless the user leaves them out: read
//!    before anything is made (`changes.rs`), so that changes that cannot be read refuse the
//!    take-in with nothing to take back.
//! 3. **What it goes into is made.** A repository Swarmed lacks is added under its folder's
//!    name, or with `-2`, `-3` and so on after it while that is taken. A new task is branched
//!    where the folder is (`folders::Start`): on the folder's branch, which is the task's base,
//!    at the commit the changes were read on, so that they fit it. It is named after the
//!    conversation (`naming::name_from`, which asks no model), else `from-terminal`, and the
//!    changes are put in its worktree, unstaged. A chat is made and named the same way. A
//!    folder inside a task's worktree goes into that task as it is, with nothing copied: its
//!    work is there already.
//! 4. **The session** is made and filled, holding no id of the agent's until its first start
//!    forks the conversation.
//! 5. **Only then** does a new task's setup begin, going on by itself as a task started from a
//!    prompt does (`starting.rs`): what failed before has no setup to stop.
//!
//! **Nothing half made.** Whatever fails takes back what was made, last first: the session, the
//! task with its branch (made here, at a commit the folder is on, so nothing of it is lost), the
//! chat, the repository added, which Swarmed only forgets. Changes that could not be copied are
//! refused in git's or the filesystem's words, with what to do: leave them out, or commit them
//! first.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::changes::{self, Uncommitted};
use super::folders::{self, Goes, Start};
use super::{Changes, Conversation, CopiedFrom, read_earlier, title_of};
use crate::agent::{AgentEvent, Earlier};
use crate::agents::CLAUDE;
use crate::chats::CHATS;
use crate::error::{Error, Result};
use crate::sessions::Session;
use crate::starting::SetupGoing;
use crate::store::{Project, Task};
use crate::tasks::{Made, NewTaskOptions, RemoveOptions};
use crate::{Core, git, hooks, naming, paths};

/// What a copy's task or chat is called when the conversation gives no name.
const UNNAMED: &str = "from-terminal";

/// How many characters of a folder's name a repository added for a copy keeps, leaving room
/// for a number after it within a name's 64.
const NAME_ROOM: usize = 60;

/// The last number tried after a repository's name that is taken.
const LAST_NUMBER: u32 = 99;

/// What a copy is made of.
struct Copying<'a> {
    conversation: &'a Conversation,
    earlier: &'a Earlier,
    /// The folder's uncommitted changes, to copy into a new task.
    uncommitted: Option<&'a Uncommitted>,
    /// Whether the user left them out.
    left_changes: bool,
}

/// What a copy's take-in made so far, taken back last first if it fails
/// ([`Core::copy_taken_back`]).
#[derive(Default)]
struct Undo {
    /// The repository added, by name.
    repository: Option<String>,
    /// The task or chat made.
    task: Option<MadeTask>,
    /// The session made.
    session: Option<i64>,
}

/// A task or chat a copy's take-in made.
struct MadeTask {
    /// Its repository, or the chats' home, by name.
    project: String,
    /// The task, by name.
    name: String,
    /// The repository and the branch made for it; `None` for a chat.
    branch: Option<(PathBuf, String)>,
}

/// The name a copy's task or chat is given, after its title: lower-case words, else
/// [`UNNAMED`].
fn name_for(title: &str) -> String {
    let name = naming::name_from(title);
    if paths::validate_name(&name).is_ok() {
        name
    } else {
        UNNAMED.to_string()
    }
}

/// The name a repository at `repository` is added under first: its folder's, kept short enough
/// for a number after it.
fn repository_name(repository: &Path) -> String {
    let named: String = paths::name_from_path(repository)
        .chars()
        .take(NAME_ROOM)
        .collect();
    let named = named.trim_end_matches(['-', '_', '.']);
    if named.is_empty() {
        "repository".to_string()
    } else {
        named.to_string()
    }
}

/// Why a folder's uncommitted changes could not be copied, `error` in git's or the
/// filesystem's words, and what to do instead.
fn not_copied(error: &Error) -> Error {
    Error::TakeIn(format!(
        "the folder's uncommitted changes could not be copied: {error}. Leave them out, or \
         commit them first, and take the conversation in again"
    ))
}

impl Core {
    /// Takes in Claude Code's `conversation` as a copy, with the folder's uncommitted changes
    /// as `changes` says for a new task, and returns its session with the new task's setup,
    /// which goes on by itself. Whatever fails takes back what was made.
    pub(super) async fn take_in_copy(
        self: &Arc<Self>,
        conversation: Conversation,
        changes: Changes,
    ) -> Result<(Session, SetupGoing)> {
        let earlier = read_earlier(conversation.path.clone()).await?;
        let new_task = matches!(
            conversation.goes,
            Goes::NewTask { .. } | Goes::NewRepository { .. }
        );
        let uncommitted = if new_task && changes == Changes::Copied {
            let read = changes::read(&conversation.listed.cwd).await;
            Some(read.map_err(|error| not_copied(&error))?)
        } else {
            None
        };
        let copy = Copying {
            conversation: &conversation,
            earlier: &earlier,
            uncommitted: uncommitted.as_ref(),
            left_changes: new_task && changes == Changes::LeftOut,
        };
        let mut undo = Undo::default();
        let copied = self.copied(&copy, &mut undo).await;
        if copied.is_err() {
            self.copy_taken_back(undo).await;
        }
        copied
    }

    /// Makes `copy`, noting in `undo` what it made as it goes.
    async fn copied(
        self: &Arc<Self>,
        copy: &Copying<'_>,
        undo: &mut Undo,
    ) -> Result<(Session, SetupGoing)> {
        let listed = &copy.conversation.listed;
        let title = title_of(listed, copy.earlier);
        let (task, made) = self.copied_into(copy, &name_for(&title), undo).await?;
        let from = CopiedFrom {
            folder: listed.cwd.clone(),
            left_changes: copy.left_changes,
        };
        let id = (CLAUDE, listed.id.as_str());
        let session = self.taken_into(&task, id, title, copy.earlier, Some(&from))?;
        undo.session = Some(session.id);
        let session = self.session(session.id)?;
        let going = match made {
            Some(made) => self.set_up_in_background(made)?,
            None => SetupGoing::done(task),
        };
        // Front ends learn of a session, task or repository this process made only when told.
        self.live.publish_apart(AgentEvent::TreeChanged);
        Ok((session, going))
    }

    /// The task or chat `copy` goes into, made for it if it is new, named `name`; with what
    /// setting up a new task needs.
    async fn copied_into(
        &self,
        copy: &Copying<'_>,
        name: &str,
        undo: &mut Undo,
    ) -> Result<(Task, Option<Made>)> {
        let made = match &copy.conversation.goes {
            Goes::NewRepository { repository } => {
                let project = self.project_added(repository).await?;
                undo.repository = Some(project.name.clone());
                self.copy_task(&project.name, name, copy, undo).await?
            }
            Goes::NewTask { project } => self.copy_task(project, name, copy, undo).await?,
            Goes::Chat => return Ok((self.copy_chat(name, undo).await?, None)),
            Goes::InTask { project, task } => return Ok((self.task(project, task)?.1, None)),
            Goes::Task { .. } => {
                let said = "a conversation of a task's worktree is moved, not copied";
                return Err(Error::TakeIn(said.to_string()));
            }
        };
        Ok((made.task.clone(), Some(made)))
    }

    /// Adds the repository at `repository` for a copy, under the first free name of its
    /// folder's, then with `-2`, `-3` and so on.
    async fn project_added(&self, repository: &Path) -> Result<Project> {
        let base = repository_name(repository);
        let numbered = (2..=LAST_NUMBER).map(|number| format!("{base}-{number}"));
        let names = std::iter::once(base.clone()).chain(numbered);
        let added = added_as(self, repository, names).await;
        added.unwrap_or_else(|| {
            Err(Error::TakeIn(format!(
                "no name from {base} to {base}-{LAST_NUMBER} is free for the repository {}",
                repository.display()
            )))
        })
    }

    /// A new task of repository `project` for `copy`, named `name` or the first free name
    /// after it, branched where the folder is, with its changes put in if they are copied.
    async fn copy_task(
        &self,
        project: &str,
        name: &str,
        copy: &Copying<'_>,
        undo: &mut Undo,
    ) -> Result<Made> {
        // Where the changes were read, if they were, so that the patch fits the commit.
        let start = match copy.uncommitted {
            Some(changes) => Start::of(&changes.head),
            None => folders::start_of(&copy.conversation.listed.cwd).await?,
        };
        let options = NewTaskOptions {
            from: start.from.as_deref(),
            at: start.at.as_deref(),
            free_name: true,
            ..NewTaskOptions::default()
        };
        let made = self
            .task_made(project, name, &options, &hooks::discard)
            .await?;
        undo.task = Some(MadeTask {
            project: project.to_string(),
            name: made.task.name.clone(),
            branch: Some((made.project.repo_path.clone(), made.task.branch.clone())),
        });
        if let Some(changes) = copy.uncommitted {
            let worktree = &made.task.worktree_path;
            let applied = changes::apply(worktree, changes).await;
            applied.map_err(|error| not_copied(&error))?;
        }
        Ok(made)
    }

    /// A new chat for a copy, named `name` or the first free name after it.
    async fn copy_chat(&self, name: &str, undo: &mut Undo) -> Result<Task> {
        let options = NewTaskOptions {
            free_name: true,
            ..NewTaskOptions::default()
        };
        let chat = self.chat_new(name, &options).await?;
        undo.task = Some(MadeTask {
            project: CHATS.to_string(),
            name: chat.name.clone(),
            branch: None,
        });
        Ok(chat)
    }

    /// Begins the setup of `made`, a task just made for a copy, and leaves it going by itself.
    fn set_up_in_background(self: &Arc<Self>, made: Made) -> Result<SetupGoing> {
        let run = self.setup_begin(&made.task)?;
        let core = Arc::clone(self);
        let going =
            tokio::spawn(async move { core.set_up_made(made, &run, None, &hooks::discard).await });
        Ok(SetupGoing::running(going))
    }

    /// Takes back what a copy's take-in made, last first, as far as it can: what cannot be
    /// taken back is passed over, the take-in's own error being what is said.
    async fn copy_taken_back(&self, undo: Undo) {
        if let Some(session) = undo.session {
            self.store().session_delete(session).ok();
        }
        if let Some(task) = undo.task {
            self.task_taken_back(&task).await;
        }
        if let Some(name) = undo.repository {
            self.project_remove(&name, true, &hooks::discard).await.ok();
        }
    }

    /// Removes `task`, made for a copy, with its branch.
    async fn task_taken_back(&self, task: &MadeTask) {
        let options = RemoveOptions {
            force: true,
            delete_branch: true,
        };
        let removed = self.task_remove(&task.project, &task.name, options, &hooks::discard);
        removed.await.ok();
        // A removal keeps a branch whose commits it finds on neither the base nor a remote,
        // such as one made at a detached commit: made here, it holds nothing of its own.
        let Some((repo, branch)) = &task.branch else {
            return;
        };
        if git::local_branch_exists(repo, branch).await {
            git::branch_delete(repo, branch).await.ok();
        }
    }
}

/// The repository at `repository` added to `core` under the first of `names` no repository
/// has; `None` when every one is taken.
async fn added_as(
    core: &Core,
    repository: &Path,
    names: impl Iterator<Item = String>,
) -> Option<Result<Project>> {
    for name in names {
        let added = core.project_add(repository, Some(&name)).await;
        if !matches!(added, Err(Error::ProjectExists(_))) {
            return Some(added);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_is_named_after_its_title_else_from_the_terminal() {
        assert_eq!(name_for("Fix the login form"), "fix-the-login-form");
        assert_eq!(name_for(""), UNNAMED);
        assert_eq!(name_for("¿¡…!?"), UNNAMED);
    }

    #[test]
    fn a_repository_added_is_named_after_its_folder_with_room_for_a_number() {
        assert_eq!(repository_name(Path::new("/code/My App")), "my-app");
        let long = format!("/code/{}", "a".repeat(80));
        assert_eq!(repository_name(Path::new(&long)).len(), NAME_ROOM);
        assert_eq!(repository_name(Path::new("/")), "repository");
        assert!(
            paths::validate_project_name(&format!("{}-99", repository_name(Path::new(&long))))
                .is_ok()
        );
    }
}
