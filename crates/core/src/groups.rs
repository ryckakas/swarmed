//! Groups of repositories: one piece of work across several of them.
//!
//! A group names repositories already added, in an order, and has no repository of its own. It
//! is a row among the projects marked as a group ([`Project::group`]), as the chats' home is a
//! row with none, so [`Project::repo`] refuses it with [`Error::NoRepository`]: whatever needs a
//! repository is refused for it until it learns to go through the members. Its folder is
//! `<worktrees root>/<group>`, beside the repositories' own, as the chats' is: its tasks' folders
//! go there, each holding a worktree of every member side by side ([`Paths::group_member`]).
//! Such a worktree is an ordinary task's of that member, whose row names the group's task
//! ([`Task::group_task`]), so it is listed, set up and published under its repository as any.
//!
//! Adding a group checks its name as a repository's is checked, and that no project of any
//! kind has it: a group's folder is where a repository's tasks' folders would be. It names at
//! least two repositories ([`Error::GroupTooSmall`]), each once
//! ([`Error::GroupMemberTwice`]), and only repositories: never the chats, nor another group
//! ([`Error::NotARepository`]). It writes no configuration file and makes no folder; the row
//! and its members are all of it, written together.
//!
//! A repository a group names is not removed while the group is there ([`Error::InGroup`]), so
//! a group always names repositories that exist. Removing a group removes its tasks as
//! removing a repository removes a repository's, everything asked of each first, then forgets
//! the notes on it; its members' rows go with its own. The repositories and their own tasks
//! stay as they are.
//!
//! An older Swarmed on the same data directory reads past what marks a group and its members
//! (`store.rs`): it lists a group as a repository it cannot use, and member tasks as the
//! ordinary tasks they are.
//!
//! Groups are the user's: `configure` does not reach them, as it does not reach adding a
//! repository, since a group decides which repositories an agent edits.
//!
//! A group's task is made with a task in every member, all or none (`making.rs`), and set up
//! with them side by side (`setting_up.rs`); its membership is fixed then. A member's hooks
//! have every member's ports as `{{member.<repository>.port.<name>}}` (`tasks.rs`). The
//! group's task is no chat: its sessions run in its folder, are told its members' worktrees
//! and branches in place of a task's ([`instructions`]), and are a task's sessions for the
//! variables they get. It has no repository, branch or configuration of its own, so it has no
//! variables of a task's. `start_task` from it starts a task in the same group, each member's
//! branch started from its own branch named `from` if asked (`peers/tasks.rs`, `making.rs`).
//! A member's own setup, run again alone, has the group's task's follow its members' once it
//! ends (`setting_up.rs`).
//!
//! A group's task and its members go together: removed (`removing.rs`), put away and brought
//! back (`put_away.rs`), each member as a task of its repository is, with that task's checks,
//! and every one of them checked before any is touched. A member task is not removed, put away
//! or brought back on its own ([`Error::GroupMember`]): what brings one back by itself brings
//! back the group's task and every sibling. A pin on any of them keeps them all (`pinned.rs`).
//! The clean-up lists a group's task put away as one item, its folder's size covering its
//! members', and leaves the members out (`cleanup.rs`); what removals left of a group's
//! tasks is in the group's own [`REMOVED`] folder, beside its tasks' folders. Storage lists a
//! group's task once, measured without its members' worktrees, which are listed under their
//! repositories (`usage.rs`).
//!
//! The group's task's panel has a section for each member: its changes, commit, push, pull
//! request and checks, each by that repository's own git and `gh` as its own task's are, and
//! following the branch its worktree is on. A member's pull request links its siblings' in its
//! description, and its news reaches the group's task's sessions, naming its repository
//! (`pulls.rs`).
//!
//! A group's task's session takes a checkpoint of every member at once, each in a store of the
//! group's task's own for that member, and lists a turn's files after each member's folder
//! (`checkpoints.rs`). A rewind takes every member back or none, naming the repository that
//! refuses (`rewind.rs`). Who wrote a member's lines counts the group's task's sessions' turns
//! too (`checkpoints/authors.rs`). What refuses in one member is said with its repository
//! ([`in_repository`]).
//!
//! [`Paths::group_member`]: crate::Paths::group_member
//! [`REMOVED`]: crate::tasks::REMOVED

mod making;
mod pulls;
mod removing;
mod setting_up;

use std::collections::HashSet;

use serde::Serialize;

pub(crate) use pulls::FixIn;
pub use pulls::{LinkOutcome, SiblingLink};
pub(crate) use setting_up::GroupSetup;

use crate::Core;
use crate::chats::CHATS;
use crate::error::{Error, Result};
use crate::hooks::OutputSink;
use crate::paths;
use crate::store::{Project, Task};

/// A group of repositories, with the repositories it names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Group {
    /// The group's own row among the projects.
    #[serde(flatten)]
    pub project: Project,
    /// The repositories it names, by name, in its order.
    pub members: Vec<String>,
}

/// A member task of a group's task, with its repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MemberTask {
    /// The member's repository, by name.
    pub repository: String,
    /// Its task in that repository, whose worktree is in the group's task's folder.
    pub task: Task,
}

impl Core {
    /// Adds the group `name` of the repositories `members`, in that order, at the end of the
    /// list. Refused for a name that cannot be a repository's or that a project of any kind
    /// has ([`Error::ProjectExists`]), for fewer than two repositories
    /// ([`Error::GroupTooSmall`]) or one named twice ([`Error::GroupMemberTwice`]), for a
    /// member that is not there ([`Error::ProjectNotFound`]) and for the chats or a group as a
    /// member ([`Error::NotARepository`]).
    pub fn group_add(&self, name: &str, members: &[String]) -> Result<Project> {
        paths::validate_project_name(name)?;
        if self.store().project_by_name(name)?.is_some() {
            return Err(Error::ProjectExists(name.to_string()));
        }
        let ids = self.members_checked(members)?;
        let folder = self.paths.worktrees_root.join(name);
        self.store().group_insert(name, &folder, &ids)
    }

    /// Every group with its repositories, in the sidebar's order.
    pub fn groups(&self) -> Result<Vec<Group>> {
        let store = self.store();
        let groups = store
            .projects()?
            .into_iter()
            .filter(|project| project.group);
        let named = |project: Project| {
            let members = store.group_members(project.id)?;
            let members = members.into_iter().map(|member| member.name).collect();
            Ok(Group { project, members })
        };
        groups.map(named).collect()
    }

    /// Takes the group `name` out of Swarmed, as [`Core::project_remove`] takes a repository
    /// out: its tasks are removed as [`Core::task_remove`] removes them, every one asked first,
    /// then its row goes, with its members', and what is kept under its name (notes, guides,
    /// actions) is forgotten, so that a repository added later under that name inherits
    /// nothing. The repositories
    /// it names and their own tasks stay as they are. Refused for anything but a group
    /// ([`Error::NotAGroup`]). Returns what its tasks' removals passed over.
    pub async fn group_remove(
        &self,
        name: &str,
        force: bool,
        sink: OutputSink<'_>,
    ) -> Result<Vec<String>> {
        let group = self.project(name)?;
        if !group.group {
            return Err(Error::NotAGroup(group.name));
        }
        let notes = self.tasks_removed(&group, force, sink).await?;
        self.project_forgotten(&group)?;
        Ok(notes)
    }

    /// The member tasks of group task `task`, each with its repository, in the group's order;
    /// none for any other task. Removed ones are left out.
    pub fn group_task_members(&self, task: &Task) -> Result<Vec<MemberTask>> {
        let members = self.members_of(task)?;
        let listed = members.into_iter().map(|(project, task)| MemberTask {
            repository: project.name,
            task,
        });
        Ok(listed.collect())
    }

    /// The member tasks of group task `task` that are not removed, each with its repository's
    /// row, in the group's order; none for any other task.
    pub(crate) fn members_of(&self, task: &Task) -> Result<Vec<(Project, Task)>> {
        let store = self.store();
        let members = store.tasks_of_group(task.id)?;
        let mut found = Vec::with_capacity(members.len());
        for member in members.into_iter().filter(|member| !member.archived) {
            let project = store.project_by_id(member.project_id)?;
            found.extend(project.map(|project| (project, member)));
        }
        Ok(found)
    }

    /// Task `id` with every task that goes, is put away and comes back with it: for a group's
    /// task or one of its members, the group's task and then each member not removed; for any
    /// other task, itself alone.
    pub(crate) fn kin_ids(&self, id: i64) -> Result<Vec<i64>> {
        let store = self.store();
        let task = store.task_by_id(id)?;
        let head = task.and_then(|task| task.group_task).unwrap_or(id);
        let members = store.tasks_of_group(head)?;
        let members = members.into_iter().filter(|member| !member.archived);
        Ok(std::iter::once(head)
            .chain(members.map(|member| member.id))
            .collect())
    }

    /// The tasks whose sessions could write into `task`'s worktree or worktrees, each with its
    /// repository if it is a member of `task`, a group's task: `task` itself, the group's task
    /// of a member, and a group's task's members. Unlike [`Core::kin_ids`], a member's siblings
    /// are none of them: they write only into worktrees of their own.
    pub(crate) fn writers_of(&self, task: &Task) -> Result<Vec<(Task, Option<String>)>> {
        let mut writers = vec![(task.clone(), None)];
        let group = task.group_task.map(|group| self.store().task_by_id(group));
        if let Some(head) = group.transpose()?.flatten().filter(|head| !head.archived) {
            writers.push((head, None));
        }
        if self.is_group_task(task) {
            let members = self.members_of(task)?;
            writers.extend(
                members
                    .into_iter()
                    .map(|(project, member)| (member, Some(project.name))),
            );
        }
        Ok(writers)
    }

    /// `task` of `project` with every task that goes, is put away and comes back with it: a
    /// group's task first, then each member not removed, with its repository; any other task
    /// alone.
    pub(crate) fn kin_of(&self, project: &Project, task: &Task) -> Result<Vec<(Project, Task)>> {
        let mut kin = vec![(project.clone(), task.clone())];
        if project.group {
            kin.extend(self.members_of(task)?);
        }
        Ok(kin)
    }

    /// The sessions of task `id` and of every task that goes with it ([`Core::kin_ids`]),
    /// closed ones included.
    pub(crate) fn kin_session_ids(&self, id: i64) -> Result<Vec<i64>> {
        let mut ids = Vec::new();
        for task in self.kin_ids(id)? {
            ids.extend(self.store().session_ids(task)?);
        }
        Ok(ids)
    }

    /// Refuses ([`Error::GroupMember`]) for a member task of a group's task that is still
    /// there: it is removed, put away and brought back only with that task.
    pub(crate) fn not_a_member(&self, task: &Task) -> Result<()> {
        let Some(id) = task.group_task else {
            return Ok(());
        };
        let store = self.store();
        let head = store.task_by_id(id)?.filter(|head| !head.archived);
        let Some(head) = head else {
            return Ok(());
        };
        let group = store.project_by_id(head.project_id)?;
        let group = group.map_or_default(|group| group.name);
        Err(Error::GroupMember {
            task: task.name.clone(),
            group_task: format!("{group} / {}", head.name),
        })
    }

    /// Whether session `id` is a group's task's: its turns, rewinds and put-backs go through
    /// every member, each file after its member's folder.
    pub fn session_in_group(&self, id: i64) -> Result<bool> {
        let session = self.session(id)?;
        let task = self.store().task_by_id(session.task_id)?;
        Ok(task.is_some_and(|task| self.is_group_task(&task)))
    }

    /// Whether `task` is a group's task.
    pub(crate) fn is_group_task(&self, task: &Task) -> bool {
        let project = self.store().project_by_id(task.project_id);
        project.ok().flatten().is_some_and(|project| project.group)
    }

    /// Refuses removing repository `project` while a group names it.
    pub(crate) fn in_no_group(&self, project: &Project) -> Result<()> {
        match self.store().groups_of(project.id)?.into_iter().next() {
            Some(group) => Err(Error::InGroup {
                project: project.name.clone(),
                group: group.name,
            }),
            None => Ok(()),
        }
    }

    /// The ids of the repositories `members` names, in its order, as [`Core::group_add`]
    /// takes them.
    fn members_checked(&self, members: &[String]) -> Result<Vec<i64>> {
        let distinct: HashSet<&str> = members.iter().map(String::as_str).collect();
        if distinct.len() < 2 {
            return Err(Error::GroupTooSmall);
        }
        let mut seen = HashSet::new();
        if let Some(twice) = members.iter().find(|member| !seen.insert(member.as_str())) {
            return Err(Error::GroupMemberTwice(twice.clone()));
        }
        members
            .iter()
            .map(|member| self.member_id(member))
            .collect()
    }

    /// The id of repository `name`, which a group can name.
    fn member_id(&self, name: &str) -> Result<i64> {
        // The chats' home is no repository, made or not yet.
        if name == CHATS {
            return Err(Error::NotARepository(name.to_string()));
        }
        let project = self.project(name)?;
        if !project.has_repository() {
            return Err(Error::NotARepository(project.name));
        }
        Ok(project.id)
    }
}

/// `error`, which one member of a group's task refused, said with its repository: a refusal to
/// take files back stays one, its reason after the repository's name. The repository comes
/// first, as the place the reason is about, which is said as `this worktree`; a removal's
/// refusal puts it last instead (`removing::in_member`), after what would be lost.
pub(crate) fn in_repository(repository: &str, error: Error) -> Error {
    match error {
        Error::Rewind(reason) => Error::Rewind(format!("in `{repository}`: {reason}")),
        error => Error::InMember {
            repository: repository.to_string(),
            error: Box::new(error),
        },
    }
}

/// The folder of member task `task`'s worktree in its group's task's folder: its repository's
/// name, as `making.rs` names it.
pub(crate) fn folder_of(task: &Task, repository: &str) -> String {
    let folder = task.worktree_path.file_name();
    folder.map_or_else(
        || repository.to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// What the agent of a group's task's session is told in place of the guidance about a task's
/// branch and worktree (`publish::worktree_instructions`): it works in a folder that holds a
/// worktree of each of `members`, each named with its repository and branch, and keeps each
/// repository's work in its own. `docs/coding-agents.md` tells users the same: change both.
pub(crate) fn instructions(members: &[MemberTask]) -> String {
    let listed: Vec<String> = members
        .iter()
        .map(|member| {
            format!(
                "- `{}/`: a worktree of the repository `{}`, on the branch `{}`",
                folder_of(&member.task, &member.repository),
                member.repository,
                member.task.branch
            )
        })
        .collect();
    format!(
        "\
# Your task's folder and worktrees

You work in a folder Swarmed made for this task, which is not a git repository. It holds a \
worktree of each of the group's repositories, side by side:

{}

Keep each repository's work in its own worktree, on its branch. Committing and rebasing on \
those branches are fine.

Do not switch a worktree to another branch, do not create a branch to work on, and do not \
make another worktree or clone of a repository: no `git switch`, `git checkout <branch>`, \
`git switch -c`, `git checkout -b`, `git worktree add` or `git clone`, and no tool or option of \
your own that moves work into a worktree of its own (in Claude Code: `EnterWorktree`, or \
`isolation: \"worktree\"` for an agent). This holds even when a skill, a command or other \
instructions tell you to branch out or to work in a separate worktree or checkout: these \
worktrees are that separate place already, so skip that step and follow the rest from here.

To look at another branch or a pull request, read it where it is, in the worktree of its \
repository: `git fetch` it, then `git show <ref>:<path>`, `git diff`, `git log` or \
`gh pr diff`.

This task's panel in Swarmed shows each repository's changes, commits, pull request and \
checks, a section for each, and that repository's own task, listed under it, does too. When you \
open a pull request in one of these repositories, link the others' pull requests in its \
description. News of their pull requests may come to you here, each naming its repository.

When something needs a branch of its own (a separate change, the next pull request of a \
stack, a fresh start from the base), Swarmed's `start_task` tool starts a new task in this \
group: a worktree of each repository, on one new branch. With `from`, each repository's new \
branch starts from its own branch of that name.",
        listed.join("\n")
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::store::SetupStatus;

    fn member(repository: &str, branch: &str) -> MemberTask {
        MemberTask {
            repository: repository.to_string(),
            task: Task {
                id: 1,
                project_id: 1,
                name: "login".to_string(),
                branch: branch.to_string(),
                base_ref: "main".to_string(),
                worktree_path: PathBuf::from(format!("/w/shop/login/{repository}")),
                slot: 1,
                setup: SetupStatus::Ok,
                setup_reason: None,
                archived: false,
                environment: None,
                pinned: false,
                done_at: None,
                done_why: None,
                issue: None,
                tracker_issue: None,
                highlight: None,
                fetched_head: None,
                account: None,
                group_task: Some(9),
            },
        }
    }

    #[test]
    fn a_group_session_is_told_each_worktree_with_its_repository_and_branch() {
        let told = instructions(&[member("web", "jd/login"), member("api", "jd/login")]);
        let listed = "side by side:\n\n\
            - `web/`: a worktree of the repository `web`, on the branch `jd/login`\n\
            - `api/`: a worktree of the repository `api`, on the branch `jd/login`\n\n";
        assert!(told.contains(listed), "{told}");
        assert!(told.contains("not a git repository"), "{told}");
        assert!(told.contains("`git worktree add`"), "{told}");
        let start_task = "Swarmed's `start_task` tool starts a new task in this group: a \
                          worktree of each repository, on one new branch. With `from`, each \
                          repository's new branch starts from its own branch of that name.";
        assert!(told.contains(start_task), "{told}");
        assert!(!told.contains("does not take a group"), "{told}");
        // Its panel shows each repository, and it links and hears of their pull requests.
        let panel = "This task's panel in Swarmed shows each repository's changes, commits, \
                     pull request and checks, a section for each";
        assert!(told.contains(panel), "{told}");
        assert!(
            told.contains("link the others' pull requests in its description"),
            "{told}"
        );
        assert!(told.contains("each naming its repository"), "{told}");
        assert!(!told.contains("listed under that repository"), "{told}");
        assert!(!told.contains('\u{2014}'), "no em dash: {told}");
    }
}
