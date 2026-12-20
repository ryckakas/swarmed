//! Making a group's task: its folder, and a task of each member in it, all or none.
//!
//! Each member is prepared as a task in its repository is (`Core::task_prepared`): its
//! environment, account and configuration read, the repository fetched, its base worked out.
//! Then one name is claimed in all of them at once, free in the group and in every member
//! (`Core::name_for_group_task`). Then the folder is made, and every member's worktree in it,
//! each on a new branch by its own pattern from its own base. Only once every worktree is
//! there are the rows written, together under one lock ([`Store::group_task_insert`]): the
//! group's task, in the group's free slot, and each member's, in its repository's. A worktree
//! that cannot be made, or rows that cannot be written, leave nothing: every worktree made goes
//! with its branch, the folder goes, and no row is written.
//!
//! A branch to start from (`from`) is each member's own branch of that name: each member's new
//! branch starts from it, so a stack across repositories goes on as one, and a member that has
//! none refuses the whole, as anything else that cannot be prepared does, naming its
//! repository ([`Error::InMember`]). What a group's task cannot take yet is refused before
//! anything is made ([`Error::NotForGroup`]): an existing branch, a commit to start at, a pull
//! request, an issue, or an environment or account by name. Each member takes its
//! repository's default environment and account, or the choice of none, which means the same
//! in every one; the group's task has neither, and its sessions run on the main account, as a
//! chat's do.
//!
//! [`Store::group_task_insert`]: crate::store::Store::group_task_insert

use std::path::{Path, PathBuf};

use super::setting_up::{GroupSetup, MemberSetup};
use crate::Core;
use crate::accounts::AccountChoice;
use crate::environments::EnvironmentChoice;
use crate::error::{Error, Result};
use crate::hooks::OutputSink;
use crate::store::{NewTask, Project, Task};
use crate::tasks::{Checkout, Made, NewTaskOptions, Prepared, discard_added};

/// A member's worktree just added, at its path, on its branch.
type Added = (PathBuf, Checkout);

impl Core {
    /// Makes group `group`'s task `name` with its members, as [`Core::task_new`] makes a
    /// task, and begins their setups: the group's own and each member's.
    pub(crate) async fn group_task_begun(
        &self,
        group: &str,
        name: &str,
        options: &NewTaskOptions<'_>,
        sink: OutputSink<'_>,
    ) -> Result<GroupSetup> {
        let (task, members) = self.group_task_made(group, name, options, sink).await?;
        let run = self.setup_begin(&task)?;
        let begun = |made: Made| {
            let run = self.setup_begin(&made.task)?;
            Ok(MemberSetup::Made(made, run))
        };
        let members = members.into_iter().map(begun).collect::<Result<_>>()?;
        Ok(GroupSetup::new(task, run, members))
    }

    /// Makes group `group`'s task `name` and a task of each member in its folder, and writes
    /// them down, all or none. Setting them up is left to the caller.
    async fn group_task_made(
        &self,
        group: &str,
        name: &str,
        options: &NewTaskOptions<'_>,
        sink: OutputSink<'_>,
    ) -> Result<(Task, Vec<Made>)> {
        refuse_for_group(options)?;
        let group = self.project(group)?;
        let repositories = self.store().group_members(group.id)?;
        let mut members = Vec::with_capacity(repositories.len());
        for repository in repositories {
            let label = repository.name.clone();
            let said = |line: &str| sink(&format!("{label}: {line}"));
            let prepared = self.task_prepared(repository, options, &said).await;
            members.push(prepared.map_err(|error| super::in_repository(&label, error))?);
        }
        // After every fetch, so that a branch just pushed from elsewhere counts too.
        let claim = self
            .name_for_group_task(&group, &members, name, options.free_name)
            .await?;
        let name = &claim.name;
        let folder = self.paths.worktree(&group.name, name);
        let added = self
            .members_added((&group, &folder), &members, name, options, sink)
            .await?;
        let own = own_row(&group, name, &folder);
        let rows = members.iter().zip(&added);
        let rows = rows
            .map(|(member, (worktree, checkout))| member.row(name, worktree, checkout, options));
        let written = self.store().group_task_insert(own, rows.collect());
        let (task, tasks) = match written {
            Ok(written) => written,
            Err(error) => {
                discard_all(&members, &added, &folder).await;
                return Err(error);
            }
        };
        drop(claim);
        let made = members.into_iter().zip(tasks);
        Ok((task, made.map(|(member, task)| member.made(task)).collect()))
    }

    /// Makes `folder`, group `group`'s task's, then each member's worktree in it, side by
    /// side, in the members' order. One that cannot be made takes every one made before it
    /// with it, and the folder too.
    async fn members_added(
        &self,
        (group, folder): (&Project, &Path),
        members: &[Prepared],
        name: &str,
        options: &NewTaskOptions<'_>,
        sink: OutputSink<'_>,
    ) -> Result<Vec<Added>> {
        tokio::fs::create_dir_all(folder).await?;
        let mut added = Vec::with_capacity(members.len());
        let adding = self.each_added(group, members, name, options, sink, &mut added);
        if let Err(error) = adding.await {
            discard_all(members, &added, folder).await;
            return Err(error);
        }
        Ok(added)
    }

    /// Adds each member's worktree in turn to `added`, until one cannot be made.
    async fn each_added(
        &self,
        group: &Project,
        members: &[Prepared],
        name: &str,
        options: &NewTaskOptions<'_>,
        sink: OutputSink<'_>,
        added: &mut Vec<Added>,
    ) -> Result<()> {
        for member in members {
            let repository = &member.project.name;
            let worktree = self.paths.group_member(&group.name, name, repository);
            let said = |line: &str| sink(&format!("{repository}: {line}"));
            let checkout = self
                .worktree_added(member, name, &worktree, options, &said)
                .await?;
            added.push((worktree, checkout));
        }
        Ok(())
    }
}

/// The group's task's own row: a folder, with no branch, base, environment or account.
fn own_row<'a>(group: &Project, name: &'a str, folder: &'a Path) -> NewTask<'a> {
    NewTask {
        project_id: group.id,
        name,
        branch: "",
        base_ref: "",
        worktree_path: folder,
        slot: 0,
        environment: None,
        branch_made: false,
        issue: None,
        tracker_issue: None,
        fetched_head: None,
        // Its sessions run on the main account, as a chat's do (`accounts.rs`).
        account: None,
        group_task: None,
    }
}

/// Takes away every worktree in `added` with the branch made for it, then `folder`: a group's
/// task that is not written down after all leaves nothing behind.
async fn discard_all(members: &[Prepared], added: &[Added], folder: &Path) {
    for (member, (worktree, checkout)) in members.iter().zip(added) {
        discard_added(&member.project, worktree, checkout).await;
    }
    tokio::fs::remove_dir_all(folder).await.ok();
}

/// Refuses what a group's task cannot take yet ([`Error::NotForGroup`]), saying what.
pub(crate) fn refuse_for_group(options: &NewTaskOptions<'_>) -> Result<()> {
    let asked = [
        (options.existing_branch.is_some(), "an existing branch"),
        (options.at.is_some(), "a commit to start at"),
        (options.pull.is_some(), "a pull request"),
        (options.issue.is_some(), "a GitHub issue"),
        (options.tracker_issue.is_some(), "a Linear or Jira issue"),
        (
            matches!(options.environment, EnvironmentChoice::Named(_)),
            "an environment by name",
        ),
        (
            matches!(options.account, AccountChoice::Named(_)),
            "an account by name",
        ),
    ];
    match asked.into_iter().find(|(asked, _)| *asked) {
        Some((_, what)) => Err(Error::NotForGroup(what)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_group_task_cannot_take_yet_is_refused_by_name() {
        let refused = |options: NewTaskOptions<'_>| match refuse_for_group(&options) {
            Err(Error::NotForGroup(what)) => Some(what),
            _ => None,
        };
        assert_eq!(refused(NewTaskOptions::default()), None);
        let free = NewTaskOptions {
            free_name: true,
            environment: EnvironmentChoice::Own,
            account: AccountChoice::Main,
            ..NewTaskOptions::default()
        };
        assert_eq!(refused(free), None);
        let pull = NewTaskOptions {
            pull: Some(7),
            ..NewTaskOptions::default()
        };
        assert_eq!(refused(pull), Some("a pull request"));
        let named = NewTaskOptions {
            environment: EnvironmentChoice::Named("ci".to_string()),
            ..NewTaskOptions::default()
        };
        assert_eq!(refused(named), Some("an environment by name"));
        let account = NewTaskOptions {
            account: AccountChoice::Named("work".to_string()),
            ..NewTaskOptions::default()
        };
        assert_eq!(refused(account), Some("an account by name"));
    }
}
