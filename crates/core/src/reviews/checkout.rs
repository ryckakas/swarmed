//! A task for a pull request (`NewTaskOptions::pull`): made on its branch, after the fetch every
//! new task starts with.
//!
//! - **From this repository**, its branch is checked out as an existing branch is: git makes
//!   the local branch from `origin/<head>`. The task did not make it, and keeps it.
//! - **From a fork** (the user's decision), its head is fetched into a branch of the task's
//!   own, `pr-<n>` or the first of `pr-<n>-2`, `pr-<n>-3` and so on that is free:
//!   `git fetch origin pull/<n>/head:refs/heads/<branch>`. No remote is added and the
//!   repository's configuration is left as it is, so the task cannot push back to the
//!   contributor's branch; front ends say so. The task made that branch, which a removal may
//!   then delete under the usual rule, and a task that could not be made takes it with it.
//! - **Its base** is the branch the pull request goes into, as on `origin`, when that is known
//!   here, so that its changes are the pull request's; otherwise the repository's base.
//!
//! The task records nothing new: its pull request is matched by the branch its worktree is on,
//! as any task's is, which a fork's `pr-<n>` matches none of.

use std::path::Path;

use crate::error::{Error, Result};
use crate::git;

/// What a task for a pull request is made on, as `gh` reported it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PullHead {
    /// The pull request's number.
    pub(crate) number: u64,
    /// The branch it brings in, as its own repository names it.
    pub(crate) head: String,
    /// The branch it goes into.
    pub(crate) base: String,
    /// Whether its branch is in a fork.
    pub(crate) fork: bool,
}

impl PullHead {
    /// The base of a task made on it: the branch it goes into, as on `origin`, when that is
    /// known here.
    pub(crate) async fn base_here(&self, repo: &Path) -> Option<String> {
        if self.base.is_empty() {
            return None;
        }
        let on_origin = format!("origin/{}", self.base);
        git::is_ref(repo, &format!("refs/remotes/{on_origin}"))
            .await
            .then_some(on_origin)
    }
}

/// The branch a task for pull request `number` from a fork is on, unless that was taken.
pub(crate) fn fork_branch(number: u64) -> String {
    format!("pr-{number}")
}

/// Fetches the head of pull request `number`, from a fork, into a new branch of its own:
/// `pr-<n>`, or the first of `pr-<n>-2` to `pr-<n>-99` that is neither here nor on a remote.
/// Returns the branch.
pub(crate) async fn fork_branch_fetched(repo: &Path, number: u64) -> Result<String> {
    let taken = git::branch_names(repo).await?;
    let first = fork_branch(number);
    let free = std::iter::once(first.clone())
        .chain((2..100).map(|more| format!("{first}-{more}")))
        .find(|branch| !taken.contains(branch));
    let branch = free.ok_or_else(|| {
        Error::Review(format!(
            "no branch from {first} to {first}-99 is free for pull request #{number}"
        ))
    })?;
    git::fetch_into(repo, "origin", &format!("pull/{number}/head"), &branch).await?;
    Ok(branch)
}
