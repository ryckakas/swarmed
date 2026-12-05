//! A task for a pull request (`NewTaskOptions::pull`): made on its branch, after the fetch every
//! new task starts with.
//!
//! - **The pull request's own repository**: its branches are fetched from the git remote
//!   whose address is that repository (`repository.rs`), or `origin` when none is, and that
//!   remote is fetched too, since a plain fetch may skip it.
//! - **From this repository**, its branch is checked out as an existing branch is. A local
//!   branch of that name that is only behind the pull request's head is moved up to it first;
//!   one that has commits of its own is kept, and that is said, so that nothing of it is lost.
//!   Without one, the local branch is made from the remote's, tracking it, as git does by
//!   itself. The task did not make it, and keeps it.
//! - **From a fork** (the user's decision), its head is fetched into a branch of the task's
//!   own, `pr-<n>` or the first of `pr-<n>-2`, `pr-<n>-3` and so on that is free:
//!   `git fetch <remote> pull/<n>/head:refs/heads/<branch>`. No remote is added and the
//!   repository's configuration is left as it is, so the task cannot push back to the
//!   contributor's branch; front ends say so. The task made that branch and records the commit
//!   fetched into it (`fetched_head`): the branch has no upstream, so a removal counts as the
//!   task's own only the commits after that one. An untouched task is removed without force and
//!   its branch deleted with it; one with commits of its own keeps them as any task does. A task
//!   that could not be made takes the branch with it.
//! - **Its base** is the branch the pull request goes into, on that remote, when that is known
//!   here, so that its changes are the pull request's; otherwise the repository's base.
//!
//! The task records nothing else: its pull request is matched by the branch its worktree is on,
//! as any task's is, which a fork's `pr-<n>` matches none of.

use std::path::Path;

use super::repository::GitHubRepo;
use crate::error::{Error, Result};
use crate::git;
use crate::hooks::OutputSink;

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
    /// The git remote of the repository it is in.
    pub(crate) remote: String,
}

/// The remote among `remotes` (name, address) whose address is `repo`, or `origin` when none
/// is, nor is the repository known.
pub(crate) fn remote_for(remotes: &[(String, String)], repo: Option<&GitHubRepo>) -> String {
    repo.and_then(|repo| remotes.iter().find(|(_, address)| repo.is_at(address)))
        .map_or_else(|| "origin".to_string(), |(name, _)| name.clone())
}

impl PullHead {
    /// The base of a task made on it: the branch it goes into, on its remote, when that is
    /// known here.
    pub(crate) async fn base_here(&self, repo: &Path) -> Option<String> {
        if self.base.is_empty() {
            return None;
        }
        let on_remote = format!("{}/{}", self.remote, self.base);
        git::is_ref(repo, &format!("refs/remotes/{on_remote}"))
            .await
            .then_some(on_remote)
    }

    /// Readies the local branch of a pull request from this repository for a task: moves one
    /// that is only behind the pull request's head up to it, and keeps one that is not, saying
    /// so. The remote branch for the worktree to track when there is no local one.
    pub(crate) async fn ready_branch(
        &self,
        repo: &Path,
        sink: OutputSink<'_>,
    ) -> Result<Option<String>> {
        let remote = format!("{}/{}", self.remote, self.head);
        if !git::is_ref(repo, &format!("refs/remotes/{remote}")).await {
            // Nothing fetched to go by: the branch as it is here, or git says why there is none.
            return Ok(None);
        }
        if !git::local_branch_exists(repo, &self.head).await {
            return Ok(Some(remote));
        }
        let local = format!("refs/heads/{}", self.head);
        let (here, there) = (
            git::commit_of(repo, &local).await?,
            git::commit_of(repo, &remote).await?,
        );
        if here == there {
            return Ok(None);
        }
        if git::is_ancestor(repo, &here, &there).await {
            sink(&format!(
                "moving the local branch {} up to the pull request's head",
                self.head
            ));
            // Refused for a branch a worktree has checked out, which then cannot be added
            // anyway: git says so as the worktree is added.
            git::branch_move(repo, &self.head, &remote).await.ok();
        } else {
            sink(&format!(
                "the local branch {} differs from the pull request's head: the task uses the \
                 local one",
                self.head
            ));
        }
        Ok(None)
    }
}

/// The branch a task for pull request `number` from a fork is on, unless that was taken.
pub(crate) fn fork_branch(number: u64) -> String {
    format!("pr-{number}")
}

/// Whether `branch` is one a task for pull request `number` from a fork is on: `pr-<n>`, or
/// `pr-<n>-<k>` when that was taken.
pub(crate) fn is_fork_branch(branch: &str, number: u64) -> bool {
    let first = fork_branch(number);
    branch == first
        || branch
            .strip_prefix(&first)
            .and_then(|rest| rest.strip_prefix('-'))
            .is_some_and(|more| !more.is_empty() && more.bytes().all(|b| b.is_ascii_digit()))
}

/// Fetches the head of pull request `pull`, from a fork, into a new branch of its own:
/// `pr-<n>`, or the first of `pr-<n>-2` to `pr-<n>-99` that is neither here nor on a remote.
/// Returns the branch and the commit fetched into it.
pub(crate) async fn fork_branch_fetched(repo: &Path, pull: &PullHead) -> Result<(String, String)> {
    let number = pull.number;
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
    let what = format!("pull/{number}/head");
    git::fetch_into(repo, &pull.remote, &what, &branch).await?;
    let fetched = git::commit_of(repo, &format!("refs/heads/{branch}")).await?;
    Ok((branch, fetched))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_forks_branch_is_known_by_its_number_whatever_was_free() {
        assert!(is_fork_branch("pr-7", 7));
        assert!(is_fork_branch("pr-7-2", 7));
        assert!(is_fork_branch("pr-7-12", 7));
        assert!(!is_fork_branch("pr-70", 7));
        assert!(!is_fork_branch("pr-7-", 7));
        assert!(!is_fork_branch("pr-7-x", 7));
        assert!(!is_fork_branch("pr-7-2-3", 7));
        assert!(!is_fork_branch("feature", 7));
    }

    #[test]
    fn the_remote_is_the_one_whose_address_is_the_pull_requests_repository() {
        let remotes: Vec<(String, String)> = [
            ("origin", "git@github.com:me/shop.git"),
            ("upstream", "https://github.com/acme/shop.git"),
        ]
        .map(|(name, address)| (name.to_string(), address.to_string()))
        .into();
        let acme = GitHubRepo::of_pull_url("https://github.com/acme/shop/pull/1");
        assert_eq!(remote_for(&remotes, acme.as_ref()), "upstream");
        let mine = GitHubRepo::of_pull_url("https://github.com/me/shop/pull/1");
        assert_eq!(remote_for(&remotes, mine.as_ref()), "origin");
        // None of them, or not known: `origin`.
        let other = GitHubRepo::of_pull_url("https://github.com/else/shop/pull/1");
        assert_eq!(remote_for(&remotes, other.as_ref()), "origin");
        assert_eq!(remote_for(&remotes, None), "origin");
    }
}
