//! A group's task's pull requests together (step 2 of #713): each member's pull request links
//! its siblings', and news of each reaches the group's task's sessions.
//!
//! A member task is an ordinary task of its repository, so its commit, push and pull request go
//! as any task's do (`publish.rs`), by that repository's own git and `gh`, following the branch
//! its worktree is on, and every reading of its pull request goes through `pull_take_in`. What
//! this adds:
//!
//! - **A draft links its siblings** ([`with_siblings`]): `task_pull_draft` and
//!   `task_pull_message`, after a task's issue is named, end a member's description with a
//!   block, a line [`SIBLINGS`] then a `- <url>` line for each sibling (every other member of
//!   its group's task) with a pull request kept (`pull_kept`), open or merged, in the group's
//!   order. Nothing is asked of the network for it: the panel read them already. An address the
//!   description holds already is not added again, and with no sibling's to link there is no
//!   block. A closed one is left out: it is no part of the change any more.
//! - **Opening one links it from the others** ([`Core::task_pull_link_siblings`]), when the
//!   user asks, as the window's box does by default and the command line unless
//!   `--no-link-siblings`: each sibling's pull request is read on demand (`task_pull`), and each
//!   one open has its description read (`gh pr view <url> --json body`) in its own worktree and,
//!   if it does not link the new one yet, written back with a line added to its block, or with
//!   the block added ([`linked_body`]), by `gh pr edit <url> --body-file -`, so that the
//!   description is never on a command line, where `ps` shows it. A description is whoever
//!   wrote it's: it is read only to add the line, never kept, logged or handed to an agent. An
//!   edit that fails is that sibling's [`LinkOutcome::Failed`], with `gh`'s words, never the
//!   call's error: the pull request is open by then. A merged or closed sibling is not edited.
//!   Linking reads a description and then writes it whole, as GitHub has no way to add a line
//!   alone: two members' pull requests opened at the same moment, each linked from a third's,
//!   can lose one of the two lines there, the last to write winning.
//! - **News reaches the group's task's sessions** (`Store::session_for_news`): a member's pull
//!   request news goes to the session the user wrote to last among the member task's and its
//!   group's task's open sessions, else the latest of them; so do the news its setting sends to
//!   the agent by itself (`pull_fixes.rs`). A session of the group's task ending a turn wakes
//!   each member's repository for the follower (`wake_pulls_of`), as a task's wakes its own.
//! - **Told which worktree** ([`FixIn`]): what is sent about a member's failure, by the user or
//!   by itself, to a session of the group's task asks for the fix in that repository's worktree
//!   by its folder, `api/`, which is where that session finds it; a member's own session is
//!   told this worktree, as any task's. Where it is not known which session it goes to, or it
//!   goes to another task's, it names the repository's worktree without a folder, which is true
//!   from anywhere.
//! - **Notices name the repository** (`notices.rs`): news in a group's task's session is said
//!   as `login api#12`, the repository being the member whose kept pull request it is
//!   ([`Core::news_repository`]), else the one its address names.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::Core;
use crate::agent_setup::find_program;
use crate::error::{Error, Result};
use crate::publish::PullDraft;
use crate::pulls::{GhFailed, Pull, PullState, ask_gh, ask_gh_with_input};
use crate::store::{Project, Task};

/// The line that begins the block of a member's pull request's description that links its
/// siblings' pull requests, one `- <url>` line each after it. The window and the command line
/// write it and recognise it alike.
pub(crate) const SIBLINGS: &str = "Part of one change across repositories, with:";

/// How linking a member's new pull request from a sibling's description went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkOutcome {
    /// Its description links it now.
    Linked,
    /// Its description linked it already, and was left as it was.
    Already,
    /// It could not be read or edited: [`SiblingLink::why`] says why.
    Failed,
}

/// A sibling's open pull request, and how linking a member's new one from it went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SiblingLink {
    /// The sibling's repository, by name.
    pub repository: String,
    /// Its pull request's number.
    pub number: u64,
    /// Its pull request's address.
    pub url: String,
    /// How it went.
    pub outcome: LinkOutcome,
    /// For one that failed, `gh`'s words.
    pub why: Option<String>,
}

/// A pull request's description, as `gh pr view --json body` prints it.
#[derive(Debug, Deserialize)]
struct Described {
    #[serde(default)]
    body: Option<String>,
}

/// Whether `body` holds the address `url` whole: `…/pull/1` is not linked by `…/pull/12`.
fn holds(body: &str, url: &str) -> bool {
    body.match_indices(url).any(|(at, _)| {
        let next = body[at + url.len()..].chars().next();
        !next.is_some_and(|after| after.is_ascii_alphanumeric())
    })
}

/// Where the block of siblings ([`SIBLINGS`]) in `body` ends: the byte after its last line,
/// and whether that line has a line end. `None` when `body` has no block.
fn block_end(body: &str) -> Option<(usize, bool)> {
    let lines: Vec<&str> = body.split_inclusive('\n').collect();
    let head = lines.iter().position(|said| said.trim() == SIBLINGS)?;
    let listed = lines[head + 1..].iter();
    let block = &lines[..=head + listed.take_while(|said| said.starts_with("- ")).count()];
    let end = block.iter().map(|said| said.len()).sum();
    Some((end, block.last().is_some_and(|said| said.ends_with('\n'))))
}

/// `body` linking `url` too: a `- <url>` line added to the end of its block of siblings
/// ([`SIBLINGS`]), or the block added at its end with that one line. `None` when it holds
/// `url` already. What it had is kept as it was, every line end and a last one too; a line
/// added ends as its lines do, `\r\n` as GitHub's own editor writes them, else `\n`.
pub(crate) fn linked_body(body: &str, url: &str) -> Option<String> {
    if holds(body, url) {
        return None;
    }
    let eol = if body.contains("\r\n") { "\r\n" } else { "\n" };
    let line = format!("- {url}");
    let Some((end, ended)) = block_end(body) else {
        let kept = body.trim_end();
        let gap = if kept.is_empty() { "" } else { &eol.repeat(2) };
        let last = if body.ends_with('\n') { eol } else { "" };
        return Some(format!("{kept}{gap}{SIBLINGS}{eol}{line}{last}"));
    };
    let added = if ended {
        format!("{line}{eol}")
    } else {
        format!("{eol}{line}")
    };
    let mut linked = body.to_string();
    linked.insert_str(end, &added);
    Some(linked)
}

/// `body` linking each of `urls` that it does not hold yet, in their order, in one block of
/// siblings at its end ([`linked_body`]); as it is when it holds every one.
pub(crate) fn with_siblings(body: &str, urls: &[String]) -> String {
    urls.iter().fold(body.to_string(), |body, url| {
        linked_body(&body, url).unwrap_or(body)
    })
}

/// How linking from one sibling went, from what reading and editing its description came to.
fn link_said(
    repository: String,
    pull: &Pull,
    went: std::result::Result<bool, GhFailed>,
) -> SiblingLink {
    let (outcome, why) = match went {
        Ok(true) => (LinkOutcome::Linked, None),
        Ok(false) => (LinkOutcome::Already, None),
        Err(GhFailed(said)) => (LinkOutcome::Failed, Some(said)),
    };
    SiblingLink {
        repository,
        number: pull.number,
        url: pull.url.clone(),
        outcome,
        why,
    }
}

/// Links `url` from the description of pull request `sibling`, read and written by `gh` in
/// `dir`: whether it was linked now (`false`: it was already).
async fn link_from(
    gh: &Path,
    dir: &Path,
    sibling: &str,
    url: &str,
) -> std::result::Result<bool, GhFailed> {
    let printed = ask_gh(gh, dir, &["pr", "view", sibling, "--json", "body"]).await?;
    let read: Described =
        serde_json::from_str(&printed).map_err(|error| GhFailed(error.to_string()))?;
    let Some(body) = linked_body(&read.body.unwrap_or_default(), url) else {
        return Ok(false);
    };
    let edit = ["pr", "edit", sibling, "--body-file", "-"];
    ask_gh_with_input(gh, dir, &edit, &body).await?;
    Ok(true)
}

/// Where an agent is asked to fix what holds a task's pull request back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FixIn {
    /// The worktree its session works in: an ordinary task's, or a member's own session's.
    Here,
    /// A member's worktree, named by its repository.
    Member {
        /// The member's repository, by name.
        repository: String,
        /// Its worktree's folder in the group's task's folder, said to a session of the group's
        /// task, which works there; none where the session is not known to be one.
        folder: Option<String>,
    },
}

impl FixIn {
    /// Where to fix it, as a message says it: `this worktree`, "the `api` repository's
    /// worktree, `api/`", or without a folder "the `api` repository's worktree".
    pub(crate) fn worktree(&self) -> String {
        match self {
            Self::Here => "this worktree".to_string(),
            Self::Member {
                repository,
                folder: Some(folder),
            } => format!("the `{repository}` repository's worktree, `{folder}/`"),
            Self::Member { repository, .. } => format!("the `{repository}` repository's worktree"),
        }
    }

    /// Whose pull request it is, as a message says it: `this task's`, or "the `api`
    /// repository's".
    pub(crate) fn whose(&self) -> String {
        match self {
            Self::Here => "this task's".to_string(),
            Self::Member { repository, .. } => format!("the `{repository}` repository's"),
        }
    }
}

/// The repository a pull request's address names: `api` in `https://github.com/o/api/pull/12`.
fn repository_in(url: &str) -> Option<&str> {
    let parts: Vec<&str> = url.split('/').collect();
    let at = parts.iter().rposition(|part| *part == "pull")?;
    let name = parts.get(at.checked_sub(1)?)?;
    (!name.is_empty()).then_some(*name)
}

impl Core {
    /// The other members of the group's task that `task` is a member of, each with its
    /// repository, in the group's order; none for a task of no group's.
    pub(crate) fn siblings_of(&self, task: &Task) -> Result<Vec<(Project, Task)>> {
        let Some(head) = task.group_task else {
            return Ok(Vec::new());
        };
        let head = self.store().task_by_id(head)?;
        let Some(head) = head.filter(|head| !head.archived) else {
            return Ok(Vec::new());
        };
        let mut members = self.members_of(&head)?;
        members.retain(|(_, member)| member.id != task.id);
        Ok(members)
    }

    /// `draft` of `task`'s pull request ending in the block that links its siblings' pull
    /// requests as kept, open or merged ([`with_siblings`]); as it is for a task of no group's,
    /// or with no sibling's to link. Asks nothing of the network.
    pub(crate) fn siblings_linked(&self, task: &Task, draft: PullDraft) -> Result<PullDraft> {
        let mut urls = Vec::new();
        for (_, sibling) in self.siblings_of(task)? {
            let kept = self.pull_kept(sibling.id)?.map(|seen| seen.pull);
            let part = kept.filter(|pull| pull.state != PullState::Closed);
            urls.extend(part.map(|pull| pull.url));
        }
        Ok(PullDraft {
            body: with_siblings(&draft.body, &urls),
            ..draft
        })
    }

    /// Links member task `name`'s pull request from each of its siblings' open pull requests,
    /// in the group's order, by adding a line to each one's description that does not link it
    /// yet: what the user asks for after opening it. Each sibling's pull request is read now,
    /// as the panel reads it. A sibling whose pull request could not be read, or is merged or
    /// closed, is left out; one whose description could not be read or edited is
    /// [`LinkOutcome::Failed`], with `gh`'s words. Refused for a task of no group's, or one with
    /// no pull request, and without `gh`.
    pub async fn task_pull_link_siblings(
        &self,
        project: &str,
        name: &str,
    ) -> Result<Vec<SiblingLink>> {
        let (_, task) = self.repo_task(project, name)?;
        if task.group_task.is_none() {
            return Err(Error::Pull(format!(
                "`{name}` is in no group, so it has no siblings to link"
            )));
        }
        let own = self.task_pull(project, name).await?;
        let own = own.ok_or_else(|| Error::Pull(format!("`{name}` has no pull request")))?;
        let gh = find_program("gh", &self.tool_dirs)
            .ok_or_else(|| Error::Pull("the GitHub CLI `gh` is not installed".to_string()))?;
        let mut links = Vec::new();
        for sibling in self.siblings_of(&task)? {
            links.extend(self.link_sibling(&gh, sibling, &own.url).await);
        }
        Ok(links)
    }

    /// Links `url` from `sibling`'s pull request, read now, if it is open: how that went.
    async fn link_sibling(
        &self,
        gh: &Path,
        (repository, sibling): (Project, Task),
        url: &str,
    ) -> Option<SiblingLink> {
        // One that cannot be read now is not known to be open, and is left as it is.
        let read = self.task_pull(&repository.name, &sibling.name).await;
        let pull = read.ok().flatten();
        let pull = pull.filter(|pull| pull.state == PullState::Open)?;
        let went = link_from(gh, &sibling.worktree_path, &pull.url, url).await;
        Some(link_said(repository.name, &pull, went))
    }

    /// Where the agent of `session` is asked to fix what holds `task`'s pull request back:
    /// this worktree for a task of no group's, and for a member in its own session; in a
    /// session of its group's task, the member's repository's worktree by its folder there;
    /// with no session, or another task's, that worktree by its repository alone.
    pub(crate) fn fix_in(&self, task: &Task, session: Option<i64>) -> Result<FixIn> {
        let Some(group) = task.group_task else {
            return Ok(FixIn::Here);
        };
        // A session that cannot be read now is not known to work anywhere.
        let works = session.and_then(|id| self.session(id).ok().map(|s| s.task_id));
        if works == Some(task.id) {
            return Ok(FixIn::Here);
        }
        let project = self.store().project_by_id(task.project_id)?;
        let repository = project.map_or_default(|project| project.name);
        let folder = (works == Some(group)).then(|| super::folder_of(task, &repository));
        Ok(FixIn::Member { repository, folder })
    }

    /// The repository pull request `url` is of, for news of it in a session of `task`: for a
    /// group's task, the member whose kept pull request it is, else the repository its address
    /// names; none for any other task, whose news is of its own pull request.
    pub(crate) fn news_repository(&self, task: &Task, url: &str) -> Result<Option<String>> {
        if !self.is_group_task(task) {
            return Ok(None);
        }
        // A kept reading that cannot be read leaves the address to say it.
        let ours = |member: &Task| {
            let kept = self.pull_kept(member.id).ok().flatten();
            kept.is_some_and(|seen| seen.pull.url == url)
        };
        let members = self.members_of(task)?;
        let found = members.into_iter().find(|(_, member)| ours(member));
        let named = found.map(|(project, _)| project.name);
        Ok(named.or_else(|| repository_in(url).map(str::to_string)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const API: &str = "https://github.com/o/api/pull/12";
    const WEB: &str = "https://github.com/o/web/pull/7";

    #[test]
    fn a_body_gets_the_block_once_and_a_line_more_for_each_sibling() {
        let linked = linked_body("Fixes the login.", API).expect("not linked yet");
        assert_eq!(
            linked,
            format!("Fixes the login.\n\n{SIBLINGS}\n- {API}"),
            "{linked}"
        );
        // A second sibling goes into the same block, not a block of its own.
        let both = linked_body(&linked, WEB).expect("not linked yet");
        assert_eq!(
            both,
            format!("Fixes the login.\n\n{SIBLINGS}\n- {API}\n- {WEB}")
        );
        assert_eq!(both.matches(SIBLINGS).count(), 1);
        // Linked already: left as it is.
        assert_eq!(linked_body(&both, API), None);
        // An empty description is the block alone.
        assert_eq!(
            linked_body("", WEB).as_deref(),
            Some(format!("{SIBLINGS}\n- {WEB}").as_str())
        );
    }

    #[test]
    fn a_block_written_above_other_text_keeps_its_place_and_its_line_ends() {
        let body = format!("Why.\r\n\r\n{SIBLINGS}\r\n- {API}\r\n\r\nThanks!");
        let linked = linked_body(&body, WEB).expect("not linked yet");
        assert_eq!(
            linked,
            format!("Why.\r\n\r\n{SIBLINGS}\r\n- {API}\r\n- {WEB}\r\n\r\nThanks!")
        );
    }

    #[test]
    fn a_descriptions_last_line_end_and_every_other_stay_as_they_were() {
        assert_eq!(
            linked_body("Fixes the login.\n", API),
            Some(format!("Fixes the login.\n\n{SIBLINGS}\n- {API}\n"))
        );
        assert_eq!(
            linked_body("Why.\r\n", API),
            Some(format!("Why.\r\n\r\n{SIBLINGS}\r\n- {API}\r\n"))
        );
        assert_eq!(
            linked_body(&format!("{SIBLINGS}\n- {API}\n"), WEB),
            Some(format!("{SIBLINGS}\n- {API}\n- {WEB}\n"))
        );
        // Line ends of two kinds stay each as it was; the line added ends as GitHub's editor's.
        let mixed = format!("Why.\n{SIBLINGS}\r\n- {API}\r\nThanks.\n");
        assert_eq!(
            linked_body(&mixed, WEB),
            Some(format!(
                "Why.\n{SIBLINGS}\r\n- {API}\r\n- {WEB}\r\nThanks.\n"
            ))
        );
    }

    #[test]
    fn an_address_is_linked_only_whole() {
        let one = "https://github.com/o/api/pull/1";
        // `…/pull/12` holds `…/pull/1` as text, but does not link it.
        let body = format!("{SIBLINGS}\n- {API}");
        assert!(linked_body(&body, one).is_some());
        // Its files page, or the address in a link of Markdown's, links it.
        assert_eq!(linked_body(&format!("See {API}/files"), API), None);
        assert_eq!(linked_body(&format!("[api]({API})"), API), None);
    }

    #[test]
    fn a_draft_links_each_sibling_not_linked_yet_in_their_order() {
        let urls = [API.to_string(), WEB.to_string()];
        assert_eq!(
            with_siblings("- feat: one\n- fix: two\n", &urls),
            format!("- feat: one\n- fix: two\n\n{SIBLINGS}\n- {API}\n- {WEB}\n")
        );
        // One the description names already is not linked again; none to link, no block.
        let named = format!("Goes with {WEB}.");
        assert_eq!(
            with_siblings(&named, &urls),
            format!("Goes with {WEB}.\n\n{SIBLINGS}\n- {API}")
        );
        assert_eq!(with_siblings("Why.", &[]), "Why.");
        assert_eq!(with_siblings(&named, &[WEB.to_string()]), named);
    }

    #[test]
    fn the_place_to_fix_names_a_members_repository_and_folder() {
        let member = FixIn::Member {
            repository: "api".to_string(),
            folder: Some("api".to_string()),
        };
        assert_eq!(member.worktree(), "the `api` repository's worktree, `api/`");
        assert_eq!(member.whose(), "the `api` repository's");
        // Where the session is not known to be the group's task's, the folder is left out.
        let anywhere = FixIn::Member {
            repository: "api".to_string(),
            folder: None,
        };
        assert_eq!(anywhere.worktree(), "the `api` repository's worktree");
        assert_eq!(anywhere.whose(), "the `api` repository's");
        assert_eq!(FixIn::Here.worktree(), "this worktree");
        assert_eq!(FixIn::Here.whose(), "this task's");
    }

    #[test]
    fn a_pull_requests_repository_is_read_from_its_address() {
        assert_eq!(repository_in(API), Some("api"));
        assert_eq!(
            repository_in("https://github.com/o/r/pull/142/files"),
            Some("r")
        );
        assert_eq!(repository_in("https://example.com/7"), None);
        assert_eq!(repository_in("pull/7"), None);
    }
}
