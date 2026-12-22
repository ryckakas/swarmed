//! Removing a group's task: every member as a task of its repository goes, then its folder,
//! all of them checked before any is touched.
//!
//! First what refuses the whole, whatever `force` says: a pin on the group's task, on a member
//! or on an open session of either (`pinned.rs`), and a session of any of them whose agent
//! another Swarmed runs. Then every session of the group's task and of each member is ended,
//! as a task's are before its worktree goes. Then, without `force`, each member's worktree is
//! checked as a task's is (uncommitted changes, unpushed commits, a worktree git no longer
//! knows), and so is the folder itself: anything in it beside the members' worktrees, such as
//! an agent's notes, exists nowhere else. The first of these refuses the whole, naming the
//! member's repository; nothing was stopped by then but the sessions, as for a task.
//!
//! Then each member goes as [`Core::task_remove`] takes a task: its setup, stack and browser
//! stopped, `teardown` run (its siblings' ports still among its variables: `tasks_of_group`
//! keeps the removed ones), what still runs in its worktree ended, the worktree taken away,
//! the record archived and what is kept of it forgotten, and its branch deleted if asked. Then
//! the group's task goes as a chat does: its setup, which ends once its members' have, and its
//! browser stopped, what still runs in its folder ended, the folder taken away, the record
//! archived and what is kept of it forgotten, its checkpoints of every member too. What any of
//! them passed over is returned, a member's after its repository's name.
//!
//! Nothing is moved aside inside the group's task's folder, which goes last: each member's
//! worktree, and then the folder, go into the group's own [`REMOVED`] folder beside its tasks'
//! (`tasks.rs`), where the clean-up and the next start find what is left, as they do for a
//! repository's. Each member's repository forgets the worktree (`git worktree prune`).
//!
//! [`REMOVED`]: crate::tasks::REMOVED

use std::path::Path;

use crate::Core;
use crate::error::{Error, Result};
use crate::hooks::OutputSink;
use crate::leftovers;
use crate::store::{Project, Task};
use crate::tasks::{RemoveOptions, WorktreeFound, delete_later, move_aside, removal_checked};

impl Core {
    /// Removes group `group`'s task `task` with every member, as [`Core::task_remove`] removes
    /// a task. Returns what was passed over, a member's after its repository's name.
    pub(crate) async fn group_task_remove(
        &self,
        group: &Project,
        task: &Task,
        options: RemoveOptions,
        sink: OutputSink<'_>,
    ) -> Result<Vec<String>> {
        let members = self.members_of(task)?;
        // Its members' pins too.
        self.task_unpinned(group, task)?;
        self.none_run_elsewhere(&self.kin_session_ids(task.id)?)?;
        self.sessions_ended(task.id).await?;
        for (_, member) in &members {
            self.sessions_ended(member.id).await?;
        }
        let found = members_checked(task, &members, options.force).await?;
        // Its own setup ends once its members' are over: told now that it is a removal, and
        // waited for once they are.
        self.setup_marked_removed(task);
        let mut notes = Vec::new();
        for ((repository, member), found) in members.iter().zip(found) {
            let name = &repository.name;
            let said = |line: &str| sink(&format!("{name}: {line}"));
            let passed = self
                .task_taken(repository, member, found, options.delete_branch, &said)
                .await?;
            notes.extend(passed.into_iter().map(|note| format!("{name}: {note}")));
        }
        notes.extend(self.group_folder_taken(group, task, sink).await?);
        Ok(notes)
    }

    /// Takes group `group`'s task `task` away once its members are gone, as a chat is taken
    /// away (`chats.rs`). Returns what was passed over.
    async fn group_folder_taken(
        &self,
        group: &Project,
        task: &Task,
        sink: OutputSink<'_>,
    ) -> Result<Vec<String>> {
        let mut notes: Vec<String> = self
            .setup_stop_for_removal(task, sink)
            .await
            .into_iter()
            .collect();
        // Stopped now, its profile and devices deleted once the task is gone, as a chat's.
        notes.extend(self.stop_browser(task.id).await);
        notes.extend(self.stop_devices(task.id).await);
        let folder = &task.worktree_path;
        if folder.exists() {
            notes.extend(leftovers::end_in(folder, sink).await);
            match move_aside(folder, task.id) {
                Some(aside) => delete_later(&aside),
                None => tokio::fs::remove_dir_all(folder).await?,
            }
        }
        self.task_archived(task.id)?;
        // At once: what follows may fail, and no key follows an archived task.
        self.schedules_forgotten(task.id)?;
        self.watches_forgotten(task.id)?;
        notes.extend(self.browser_forget(task.id).await);
        notes.extend(self.device_forget(task.id).await);
        self.forget_note(&group.name, &task.name)?;
        self.forget_setup_files(task.id);
        // Its checkpoints of every member's worktree, as a task's go (`tasks.rs`).
        if let Err(error) = self.forget_checkpoints(task.id) {
            notes.push(format!("its checkpoints could not be deleted: {error}"));
        }
        self.sessions_forgotten(task.id)?;
        Ok(notes)
    }
}

/// How each of `members`' worktrees is found, in their order, for group task `task`'s
/// removal. Without `force`, refused for the first that would lose work, said with its
/// repository's name, then for anything in the folder beside the members' worktrees.
async fn members_checked(
    task: &Task,
    members: &[(Project, Task)],
    force: bool,
) -> Result<Vec<WorktreeFound>> {
    let mut found = Vec::with_capacity(members.len());
    for (repository, member) in members {
        let checked = removal_checked(member, force).await;
        found.push(checked.map_err(|error| in_member(error, task, &repository.name))?);
    }
    let folder = &task.worktree_path;
    if !force && holds_beside(folder, members)? {
        return Err(Error::TaskNotClean {
            task: task.name.clone(),
            reason: "files in its folder".to_string(),
        });
    }
    Ok(found)
}

/// `error`, refusing to remove a member, as the refusal of group task `task`'s removal: what
/// would be lost, in the member of repository `repository`. The repository comes after the
/// reason, since the reason says what is lost and the repository where; a refusal to take files
/// back puts it first instead ([`super::in_repository`]), as the place every reason there is
/// about.
fn in_member(error: Error, task: &Task, repository: &str) -> Error {
    match error {
        Error::TaskNotClean { reason, .. } => Error::TaskNotClean {
            task: task.name.clone(),
            reason: format!("{reason}, in `{repository}`"),
        },
        error => error,
    }
}

/// Whether `folder` holds anything beside `members`' worktrees, hidden files included. A
/// folder that is not there holds nothing.
fn holds_beside(folder: &Path, members: &[(Project, Task)]) -> Result<bool> {
    if !folder.exists() {
        return Ok(false);
    }
    let worktree = |path: &Path| {
        members
            .iter()
            .any(|(_, member)| member.worktree_path == path)
    };
    for entry in std::fs::read_dir(folder)? {
        if !worktree(&entry?.path()) {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::store::SetupStatus;

    fn member(folder: &Path, repository: &str) -> (Project, Task) {
        let project = Project {
            id: 1,
            name: repository.to_string(),
            repo_path: PathBuf::from("/r"),
            chats: false,
            group: false,
            pinned: false,
            muted: false,
        };
        let task = Task {
            id: 2,
            project_id: 1,
            name: "login".to_string(),
            branch: "login".to_string(),
            base_ref: "main".to_string(),
            worktree_path: folder.join(repository),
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
        };
        (project, task)
    }

    #[test]
    fn only_what_is_beside_the_members_worktrees_counts_as_held() {
        let dir = tempfile::tempdir().expect("temp dir");
        let folder = dir.path().join("login");
        let members = [member(&folder, "web"), member(&folder, "api")];
        assert!(!holds_beside(&folder, &members).expect("reads"));
        std::fs::create_dir_all(folder.join("web")).expect("makes");
        std::fs::create_dir_all(folder.join("api")).expect("makes");
        assert!(!holds_beside(&folder, &members).expect("reads"));
        std::fs::write(folder.join(".notes.md"), "plan").expect("writes");
        assert!(holds_beside(&folder, &members).expect("reads"));
    }

    #[test]
    fn a_members_refusal_is_the_group_tasks_naming_its_repository() {
        let folder = PathBuf::from("/w/shop/login");
        let (_, task) = member(&folder, "web");
        let refused = Error::TaskNotClean {
            task: "login".to_string(),
            reason: "uncommitted changes".to_string(),
        };
        let said = in_member(refused, &task, "web").to_string();
        assert_eq!(
            said,
            "task `login` has uncommitted changes, in `web`; pass force to remove it anyway"
        );
        let other = in_member(Error::NoRepository, &task, "web");
        assert!(matches!(other, Error::NoRepository));
    }
}
