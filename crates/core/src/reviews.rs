//! Reviewing a repository's pull requests, other people's included, as the user's own `gh`
//! reports them: three lists, one pull request read whole, a review sent in one call, replies
//! to its threads, GitHub's own Viewed marks, and a task to work on one.
//!
//! - **Everything through the user's `gh`, in the repository**: Swarmed holds no token, and
//!   nothing is checked out to read a pull request. Without `gh`, in a repository not on
//!   GitHub or with `gh` signed out, a list is empty and says why ([`ReviewList::unavailable`]),
//!   as a repository's issues are (`issues.rs`); anything else is refused in `gh`'s words.
//! - **The pull request's own repository**: every `gh api` call names the repository the pull
//!   request's address names, and its host, never `gh`'s `{owner}` and `{repo}`, which may be
//!   another remote's (`repository.rs`).
//! - **What a pull request says is anyone's to write**: its title, description, conversation
//!   and threads are handed on as text, never as HTML, as an issue's are.
//! - **One head throughout.** A pull request is read with `gh pr view`, one GraphQL query for
//!   its threads and files (only GraphQL says whether a thread is resolved or outdated, and the
//!   same query reads the Viewed marks), and `gh pr diff`; its head is asked again after, and
//!   if it moved meanwhile everything is read once more. A review names the head it was
//!   written on (`commit_id`), and is not sent when the head moved since: GitHub would pin its
//!   comments to the old commit ([`ReviewSent::HeadMoved`]).
//! - **A list is the fifty latest changed**: each is asked of GitHub's search, sorted by when
//!   each pull request changed (`sort:updated-desc`). Without a search, `gh` lists the newest
//!   opened, and a list left out older pull requests that changed since. What comes back is
//!   sorted by `updatedAt` here all the same: search orders by its own record of when each
//!   changed, which can trail `updatedAt` a little.
//! - **A list counts its checks** (`counts.rs`): read check by check for fifty pull requests,
//!   GitHub stops the query before it answers, so a list is asked for without checks, then
//!   for GitHub's counts of each head's checks, cancelled runs left out. When only the counts
//!   fail, the pull requests are listed all the same ([`ReviewList::checks_unread`]).
//! - **A hundred at a time**: only the first hundred threads and files are read, and
//!   [`PullUnderReview::cut`] says when there are more. A diff GitHub refuses as too large is
//!   said in `gh`'s words ([`PullUnderReview::diff_refused`]); nothing is fetched instead.
//! - **This records nothing.** None of it goes through `pull_take_in`, which is for a task's
//!   own pull request and its follower (`following.rs`): nothing here is stored, and nothing
//!   asks `gh` but the user, on a timer or otherwise.
//! - **Work on a pull request** is a task on its branch (`checkout.rs`); one whose worktree is
//!   on that branch already is named instead ([`ReviewWork::task`]).

mod checkout;
mod counts;
mod parse;
mod repository;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub(crate) use checkout::{PullHead, fork_branch_fetched};
use parse::THREADS_QUERY;
pub(crate) use repository::GitHubRepo;

use crate::agent_setup::find_program;
use crate::error::Error;
use crate::merging::gh_words;
use crate::pulls::{GhFailed, PullState, ask_gh, ask_gh_with_input};
use crate::{Core, Result};

/// How many pull requests a list holds.
pub const REVIEWS_LISTED: u32 = 50;

/// What `gh pr list` is asked for.
///
/// Never `statusCheckRollup`, which GitHub cannot answer for a list in time (`counts.rs`); the
/// address names the repository the checks are counted in.
const LIST_FIELDS: &str = "number,title,author,headRefName,baseRefName,isDraft,reviewDecision,\
                           updatedAt,url";

/// Why there is no `gh` to ask.
const NO_GH: &str = "the GitHub CLI `gh` is not installed: https://cli.github.com";

/// Which of a repository's open pull requests a list holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PullListKind {
    /// Those whose review is asked of the user.
    Requested,
    /// Those the user opened.
    Mine,
    /// Every open one.
    Open,
}

/// One pull request as a list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewListEntry {
    /// Its number in the repository.
    pub number: u64,
    /// Its title.
    pub title: String,
    /// The login of whoever opened it; empty for an account that is gone.
    pub author: String,
    /// The branch it brings in, as its repository names it.
    pub head: String,
    /// The branch it goes into.
    pub base: String,
    /// Whether it is a draft.
    pub draft: bool,
    /// What its reviewers decided: `approved`, `changes_requested`, `review_required`, or
    /// nothing if no review is asked for.
    pub review: Option<String>,
    /// When it last changed, as GitHub writes it (`2026-11-20T10:00:00Z`).
    pub updated_at: String,
    /// How many of its checks came out each way, cancelled runs left out; `None` when they
    /// could not be counted ([`ReviewList::checks_unread`]).
    pub checks: Option<CheckCounts>,
}

/// How many of a pull request's checks came out each way, as GitHub counts them for a list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckCounts {
    /// Finished well.
    pub passed: u32,
    /// Finished badly: failed, timed out, or needs someone to act.
    pub failed: u32,
    /// Queued or still going.
    pub running: u32,
    /// Left out on purpose, which is neither good nor bad.
    pub skipped: u32,
}

/// A list of a repository's pull requests, or why none could be listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewList {
    /// The pull requests, the latest changed first.
    pub pulls: Vec<ReviewListEntry>,
    /// Why there are none to show, when they could not be asked for: no `gh`, a repository
    /// that is not on GitHub, no sign-in, in `gh`'s words.
    pub unavailable: Option<String>,
    /// Why the pull requests' checks could not be counted, when the pull requests themselves
    /// were listed, in `gh`'s words.
    pub checks_unread: Option<String>,
}

/// Which side of a diff a line is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffSide {
    /// The old side: a line taken out, or one around a change as it was.
    Left,
    /// The new side: a line added, or one around a change as it is.
    Right,
}

/// Whether the user marked a file of a pull request as viewed, on GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileViewed {
    /// Viewed, and not changed since.
    Viewed,
    /// Not viewed.
    Unviewed,
    /// Viewed, then changed by a later commit.
    Dismissed,
}

/// One file a pull request changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewFile {
    /// Its path in the repository.
    pub path: String,
    /// How many lines it adds.
    pub additions: u32,
    /// How many lines it takes out.
    pub deletions: u32,
    /// Whether the user marked it as viewed.
    pub viewed: FileViewed,
}

/// One comment in a thread on a pull request's lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadComment {
    /// Its id in GitHub's REST API, which a reply to its thread names.
    pub id: u64,
    /// The login of whoever wrote it; empty for an account that is gone.
    pub author: String,
    /// What it says, in Markdown.
    pub body: String,
    /// When it was written, as GitHub writes it.
    pub created_at: String,
}

/// A thread of comments on a pull request's lines, or on a whole file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewThread {
    /// Its GraphQL node id.
    pub id: String,
    /// The file it is on.
    pub path: String,
    /// The line it is on in the diff as it is now; none for a thread on a whole file, or one
    /// the line it was on is gone from.
    pub line: Option<u32>,
    /// The first line of the lines it is on, when it is on more than one.
    pub start_line: Option<u32>,
    /// The side of the diff its line is on.
    pub side: DiffSide,
    /// The line it was written on, in the diff as it was then; none for a whole file.
    pub original_line: Option<u32>,
    /// Whether the code it is on changed since.
    pub outdated: bool,
    /// Whether someone marked it as resolved.
    pub resolved: bool,
    /// Whether the user may reply to it.
    pub can_reply: bool,
    /// Its comments, oldest first.
    pub comments: Vec<ThreadComment>,
}

/// A review or a comment in a pull request's conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationItem {
    /// The login of whoever wrote it; empty for an account that is gone.
    pub author: String,
    /// What it says, in Markdown; empty for a review with nothing to say beside its verdict.
    pub body: String,
    /// When it was written or sent, as GitHub writes it.
    pub created_at: String,
    /// A review's state: `approved`, `changes_requested`, `commented` or `dismissed`; nothing
    /// for a plain comment.
    pub verdict: Option<String>,
}

/// One commit of a pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullCommit {
    /// Its id.
    pub oid: String,
    /// The first line of its message.
    pub headline: String,
    /// The login of its first author, or the name for one without a GitHub account.
    pub author: String,
}

/// A pull request read whole for review: what it says, its conversation, its files and
/// threads, and its diff, all of one head.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullUnderReview {
    /// Its number in the repository.
    pub number: u64,
    /// Its title.
    pub title: String,
    /// What it says, in Markdown.
    pub body: String,
    /// The login of whoever opened it; empty for an account that is gone.
    pub author: String,
    /// Where it is on GitHub.
    pub url: String,
    /// Where it stands.
    pub state: PullState,
    /// Whether it is a draft.
    pub draft: bool,
    /// Whether its branch is in another repository, a fork, and so not here.
    pub fork: bool,
    /// Its GraphQL node id.
    pub node_id: String,
    /// The branch it brings in, as its repository names it.
    pub head: String,
    /// The commit its branch was on when it was read, which a review names.
    pub head_oid: String,
    /// The branch it goes into.
    pub base: String,
    /// What its reviewers decided: `approved`, `changes_requested`, `review_required`, or
    /// nothing if no review is asked for.
    pub review: Option<String>,
    /// Its commits, oldest first.
    pub commits: Vec<PullCommit>,
    /// Its reviews and comments, oldest first.
    pub conversation: Vec<ConversationItem>,
    /// The files it changes, the first hundred.
    pub files: Vec<ReviewFile>,
    /// The threads on its lines and files, the first hundred.
    pub threads: Vec<ReviewThread>,
    /// Its whole diff, as `gh pr diff` prints it; empty when refused.
    pub diff: String,
    /// Why GitHub gave no diff, such as one too large, in `gh`'s words.
    pub diff_refused: Option<String>,
    /// What was left out, when it has more than a hundred files or threads.
    pub cut: Option<String>,
}

/// What a review says of a pull request as a whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// Comments, approving nothing.
    Comment,
    /// Approves it.
    Approve,
    /// Asks for changes before it is merged.
    RequestChanges,
}

/// A comment on one line of a pull request's diff, to be sent with a review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineComment {
    /// The file it is on.
    pub path: String,
    /// The line it is on, in the file on its side.
    pub line: u32,
    /// The side of the diff its line is on.
    pub side: DiffSide,
    /// What it says, in Markdown.
    pub body: String,
}

/// A review to send: on the head it was written on, with a verdict, a summary and comments on
/// lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewToSend {
    /// The commit the pull request's branch was on when the files were read.
    pub head_oid: String,
    /// What it says of the pull request as a whole.
    pub verdict: Verdict,
    /// What it says beside its comments on lines; may be empty for an approval, or a comment
    /// with comments on lines.
    pub summary: String,
    /// Its comments on lines.
    pub comments: Vec<LineComment>,
}

/// What came of sending a review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReviewSent {
    /// Sent, and where it is on GitHub.
    Sent {
        /// Where the review is.
        url: String,
    },
    /// Not sent: the pull request's branch moved since its files were read.
    HeadMoved {
        /// The commit it is on now.
        now: String,
    },
}

/// What working on a pull request starts from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewWork {
    /// The branch it brings in, as its repository names it.
    pub head: String,
    /// Whether its branch is in a fork: a task gets a copy of it, which cannot be pushed back.
    pub fork: bool,
    /// The task whose worktree is on its branch now, if one is: work on it goes there.
    pub task: Option<String>,
}

fn refused(why: impl Into<String>) -> Error {
    Error::Review(why.into())
}

/// The user's `gh` and the repository it is asked in.
struct Asking {
    gh: PathBuf,
    repo: PathBuf,
    /// The repository's project.
    project_id: i64,
}

impl Asking {
    /// What `gh` printed when asked `args`, or its refusal in its own words.
    async fn ask(&self, args: &[&str]) -> Result<String> {
        ask_gh(&self.gh, &self.repo, args)
            .await
            .map_err(|GhFailed(said)| refused(gh_words(&said)))
    }

    /// What `gh` printed when asked `args` with `input` on its standard input.
    async fn ask_with(&self, args: &[&str], input: &str) -> Result<String> {
        ask_gh_with_input(&self.gh, &self.repo, args, input)
            .await
            .map_err(|GhFailed(said)| refused(gh_words(&said)))
    }

    /// What `gh pr view` printed of pull request `number`, asked for `fields`.
    async fn view(&self, number: u64, fields: &str) -> Result<String> {
        let number = number.to_string();
        self.ask(&["pr", "view", &number, "--json", fields]).await
    }

    /// What `gh api` printed when asked `args`, on the host of `repo`, with `input` on its
    /// standard input if there is any.
    async fn api(&self, repo: &GitHubRepo, args: &[&str], input: Option<&str>) -> Result<String> {
        let host = repo.hostname_args();
        let mut all = vec!["api"];
        all.extend(host.iter().map(String::as_str));
        all.extend(args);
        match input {
            Some(input) => self.ask_with(&all, input).await,
            None => self.ask(&all).await,
        }
    }

    /// Counts the checks of `pulls`, all of them in `repo`, in one query; why they could not
    /// be counted, if they could not.
    async fn count_checks(
        &self,
        repo: Option<GitHubRepo>,
        pulls: &mut [ReviewListEntry],
    ) -> std::result::Result<(), String> {
        if pulls.is_empty() {
            return Ok(());
        }
        let repo = repo.ok_or("`gh` named no repository for the pull requests")?;
        let numbers: Vec<u64> = pulls.iter().map(|pull| pull.number).collect();
        let owner = format!("owner={}", repo.owner);
        let name = format!("name={}", repo.name);
        let query = format!("query={}", counts::query(&numbers));
        let graphql = ["graphql", "-f", &owner, "-f", &name, "-f", &query];
        let answer = self.api(&repo, &graphql, None).await;
        let counted = counts::counted(&answer.map_err(|why| why.to_string())?)
            .map_err(|why| format!("GitHub's counts could not be read: {why}"))?;
        for pull in pulls {
            pull.checks = counted.get(&pull.number).copied();
        }
        Ok(())
    }

    /// The commit pull request `number`'s branch is on now, and the repository it is in.
    async fn head(&self, number: u64) -> Result<(String, GitHubRepo)> {
        let head = parse::head(&self.view(number, "headRefOid,url").await?)?;
        Ok((head.head_ref_oid, pinned(&head.url)?))
    }

    /// Pull request `number` read whole, and whether its head stayed where it was throughout.
    async fn read(&self, number: u64) -> Result<(PullUnderReview, bool)> {
        let view = parse::view(&self.view(number, parse::VIEW_FIELDS).await?)?;
        let repo = pinned(&view.url)?;
        let owner = format!("owner={}", repo.owner);
        let name = format!("name={}", repo.name);
        let n = format!("number={number}");
        let query = format!("query={THREADS_QUERY}");
        let graphql = ["graphql", "-f", &owner, "-f", &name, "-F", &n, "-f", &query];
        let threads = parse::threads(&self.api(&repo, &graphql, None).await?)?;
        let number_arg = number.to_string();
        let (diff, diff_refused) = match self
            .ask(&["pr", "diff", &number_arg, "--color=never"])
            .await
        {
            Ok(diff) => (diff, None),
            Err(Error::Review(why)) => (String::new(), Some(why)),
            Err(other) => return Err(other),
        };
        let (now, _) = self.head(number).await?;
        let steady = view.head_ref_oid == threads.head && threads.head == now;
        let beside = parse::Beside {
            threads,
            diff,
            diff_refused,
        };
        Ok((parse::under_review(view, beside), steady))
    }
}

/// The repository a pull request's address names, or a refusal saying `gh` gave none.
fn pinned(url: &str) -> Result<GitHubRepo> {
    GitHubRepo::of_pull_url(url).ok_or_else(|| {
        refused(format!(
            "`gh` named no repository for the pull request, only the address `{url}`"
        ))
    })
}

/// Whether a worktree on `branch` is on pull request `number`'s branch `head`: for one from a
/// fork, on a branch a task fetched it into, `pr-<n>` or `pr-<n>-<k>`, which no other
/// repository's branch of the same name is.
fn on_pulls_branch(branch: &str, number: u64, head: &str, fork: bool) -> bool {
    if fork {
        checkout::is_fork_branch(branch, number)
    } else {
        branch == head
    }
}

/// What `gh` is asked to list the pull requests of `kind`: the latest changed, through
/// GitHub's search sorted by when each changed. Without a search, `gh` would list the newest
/// opened instead.
fn list_args(kind: PullListKind) -> Vec<String> {
    let limit = REVIEWS_LISTED.to_string();
    let mut args: Vec<String> = ["pr", "list", "--json", LIST_FIELDS, "--limit", &limit]
        .map(String::from)
        .into();
    let who = match kind {
        PullListKind::Requested => "review-requested:@me ",
        PullListKind::Mine => "author:@me ",
        PullListKind::Open => "",
    };
    // In one piece, so that it is never taken for more than one argument.
    args.push(format!("--search={who}sort:updated-desc"));
    args
}

/// Why `review` cannot be sent as it is, if it cannot: GitHub wants words with a request for
/// changes, and something with a comment.
fn unsendable(review: &ReviewToSend) -> Option<&'static str> {
    let summary = review.summary.trim();
    if review.head_oid.trim().is_empty() {
        return Some("a review names the commit it was written on, and this one names none");
    }
    if review
        .comments
        .iter()
        .any(|comment| comment.body.trim().is_empty() || comment.line == 0)
    {
        return Some("a comment on a line says nothing, or is on no line");
    }
    match review.verdict {
        Verdict::RequestChanges if summary.is_empty() => {
            Some("asking for changes needs a summary that says which")
        }
        Verdict::Comment if summary.is_empty() && review.comments.is_empty() => {
            Some("a comment needs a summary or a comment on a line")
        }
        _ => None,
    }
}

impl Core {
    /// The user's `gh` and the repository of `project`, to ask it in; refused for the chats,
    /// and without `gh`.
    fn review_asking(&self, project: &str) -> Result<Asking> {
        let project = self.project(project)?;
        let repo = project.repo()?.to_path_buf();
        let gh = find_program("gh", &self.tool_dirs).ok_or_else(|| refused(NO_GH))?;
        Ok(Asking {
            gh,
            repo,
            project_id: project.id,
        })
    }

    /// A repository's open pull requests of `kind`, through the user's own `gh`, the latest
    /// changed first.
    ///
    /// Not an error when they cannot be asked for: without `gh`, in a repository that is not
    /// on GitHub, or with `gh` signed out, the list is empty and says why, in `gh`'s words.
    /// Refused for the chats, which have no repository.
    pub async fn project_review_list(
        &self,
        project: &str,
        kind: PullListKind,
    ) -> Result<ReviewList> {
        let project = self.project(project)?;
        let repo = project.repo()?;
        let none = |why: String| ReviewList {
            pulls: Vec::new(),
            unavailable: Some(why),
            checks_unread: None,
        };
        let Some(gh) = find_program("gh", &self.tool_dirs) else {
            return Ok(none(NO_GH.to_string()));
        };
        let args = list_args(kind);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let printed = match ask_gh(&gh, repo, &args).await {
            Ok(printed) => printed,
            Err(GhFailed(said)) => return Ok(none(gh_words(&said))),
        };
        let (mut pulls, pinned) = parse::listed(&printed)?;
        let asking = Asking {
            gh,
            repo: repo.to_path_buf(),
            project_id: project.id,
        };
        let checks_unread = asking.count_checks(pinned, &mut pulls).await.err();
        Ok(ReviewList {
            pulls,
            unavailable: None,
            checks_unread,
        })
    }

    /// Pull request `number` of a repository read whole for review: what it says, its
    /// conversation, its files with their Viewed marks, its threads and its diff, all of one
    /// head. Nothing is checked out. Refused, in `gh`'s words, when it cannot be read.
    pub async fn project_review_pull(&self, project: &str, number: u64) -> Result<PullUnderReview> {
        let asking = self.review_asking(project)?;
        let (pull, steady) = asking.read(number).await?;
        if steady {
            return Ok(pull);
        }
        // Moved while it was read: read once more, so that what is shown is of one head. A
        // branch that moves again meanwhile is caught when a review is sent.
        Ok(asking.read(number).await?.0)
    }

    /// The commit pull request `number`'s branch is on now.
    pub async fn project_review_head(&self, project: &str, number: u64) -> Result<String> {
        Ok(self.review_asking(project)?.head(number).await?.0)
    }

    /// Sends a review of pull request `number` in one call: its verdict, its summary and its
    /// comments on lines, on the head it was written on.
    ///
    /// Not sent, and [`ReviewSent::HeadMoved`] returned, when the branch moved since: GitHub
    /// would pin the comments to the old commit. Refused before `gh` is asked when a request
    /// for changes has no summary, a comment has neither a summary nor comments on lines, or
    /// a comment on a line says nothing.
    pub async fn project_review_send(
        &self,
        project: &str,
        number: u64,
        review: &ReviewToSend,
    ) -> Result<ReviewSent> {
        if let Some(why) = unsendable(review) {
            return Err(refused(why));
        }
        let asking = self.review_asking(project)?;
        let (now, repo) = asking.head(number).await?;
        if now != review.head_oid {
            return Ok(ReviewSent::HeadMoved { now });
        }
        let endpoint = format!("repos/{}/{}/pulls/{number}/reviews", repo.owner, repo.name);
        let args = ["--method", "POST", &endpoint, "--input", "-"];
        let body = parse::review_body(review)?;
        let printed = asking.api(&repo, &args, Some(&body)).await?;
        Ok(ReviewSent::Sent {
            url: parse::sent_url(&printed)?,
        })
    }

    /// Replies to the thread on pull request `number` that comment `comment_id` is in.
    pub async fn project_review_reply(
        &self,
        project: &str,
        number: u64,
        comment_id: u64,
        body: &str,
    ) -> Result<()> {
        if body.trim().is_empty() {
            return Err(refused("a reply needs something to say"));
        }
        let asking = self.review_asking(project)?;
        let repo = pinned(&parse::head(&asking.view(number, "url").await?)?.url)?;
        let endpoint = format!(
            "repos/{}/{}/pulls/{number}/comments/{comment_id}/replies",
            repo.owner, repo.name
        );
        let args = ["--method", "POST", &endpoint, "--input", "-"];
        asking
            .api(&repo, &args, Some(&parse::reply_body(body)?))
            .await?;
        Ok(())
    }

    /// Marks file `path` of pull request `number` as viewed on GitHub, or takes the mark off,
    /// as its own page does.
    pub async fn project_review_viewed(
        &self,
        project: &str,
        number: u64,
        path: &str,
        viewed: bool,
    ) -> Result<()> {
        let asking = self.review_asking(project)?;
        let head = parse::head(&asking.view(number, "id,url").await?)?;
        let repo = pinned(&head.url)?;
        let mutation = if viewed {
            parse::MARK_VIEWED
        } else {
            parse::UNMARK_VIEWED
        };
        let query = format!("query={mutation}");
        let id = format!("id={}", head.id);
        let path = format!("path={path}");
        // `-f`, never `-F`: a path that starts with `@` is a path, not a file to read.
        let args = ["graphql", "-f", &query, "-f", &id, "-f", &path];
        asking.api(&repo, &args, None).await?;
        Ok(())
    }

    /// What working on pull request `number` starts from: its branch, whether that is in a
    /// fork, and the task whose worktree is on it now, if one is. Reads only: nothing is
    /// fetched or made.
    pub async fn project_review_work(&self, project: &str, number: u64) -> Result<ReviewWork> {
        let asking = self.review_asking(project)?;
        let head = parse::head(&asking.view(number, "headRefName,isCrossRepository").await?)?;
        // A fork's branch is here as the one a task for it fetched it into, `pr-<n>` or
        // `pr-<n>-<k>`, which no other repository's branch of the same name is.
        let fork = head.is_cross_repository;
        let task = self
            .tasks_branches(asking.project_id)
            .await
            .into_iter()
            .find_map(|(task, branch)| {
                on_pulls_branch(&branch, number, &head.head_ref_name, fork).then_some(task)
            });
        Ok(ReviewWork {
            head: head.head_ref_name,
            fork: head.is_cross_repository,
            task,
        })
    }

    /// The head and base of pull request `number`, whether it is from a fork, and the git
    /// remote of the repository it is in, for a task to be made on it: refused, in `gh`'s
    /// words, when it cannot be read.
    pub(crate) async fn pull_head(&self, project: &str, number: u64) -> Result<PullHead> {
        let asking = self.review_asking(project)?;
        let fields = "headRefName,baseRefName,isCrossRepository,url";
        let head = parse::head(&asking.view(number, fields).await?)?;
        let remotes = crate::git::remotes(&asking.repo).await?;
        let repo = GitHubRepo::of_pull_url(&head.url);
        Ok(PullHead {
            number,
            head: head.head_ref_name,
            base: head.base_ref_name,
            fork: head.is_cross_repository,
            remote: checkout::remote_for(&remotes, repo.as_ref()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_list_asks_gh_its_own_way() {
        let tail = |kind| list_args(kind)[4..].to_vec();
        assert_eq!(
            tail(PullListKind::Open),
            ["--limit", "50", "--search=sort:updated-desc"]
        );
        assert_eq!(
            tail(PullListKind::Requested),
            [
                "--limit",
                "50",
                "--search=review-requested:@me sort:updated-desc"
            ]
        );
        assert_eq!(
            tail(PullListKind::Mine),
            ["--limit", "50", "--search=author:@me sort:updated-desc"]
        );
        assert_eq!(
            list_args(PullListKind::Open)[..4],
            ["pr", "list", "--json", LIST_FIELDS]
        );
    }

    fn review(verdict: Verdict, summary: &str, comments: usize) -> ReviewToSend {
        ReviewToSend {
            head_oid: "abc".to_string(),
            verdict,
            summary: summary.to_string(),
            comments: (0..comments)
                .map(|at| LineComment {
                    path: "a.rs".to_string(),
                    line: u32::try_from(at).expect("small") + 1,
                    side: DiffSide::Right,
                    body: "why?".to_string(),
                })
                .collect(),
        }
    }

    #[test]
    fn a_review_without_what_github_wants_is_refused() {
        assert!(unsendable(&review(Verdict::RequestChanges, "  ", 2)).is_some());
        assert!(unsendable(&review(Verdict::RequestChanges, "Tests", 0)).is_none());
        assert!(unsendable(&review(Verdict::Comment, "", 0)).is_some());
        assert!(unsendable(&review(Verdict::Comment, "", 1)).is_none());
        assert!(unsendable(&review(Verdict::Comment, "Nice", 0)).is_none());
        assert!(unsendable(&review(Verdict::Approve, "", 0)).is_none());
        let mut blank = review(Verdict::Approve, "", 1);
        blank.comments[0].body = " \n".to_string();
        assert!(unsendable(&blank).is_some());
        let mut headless = review(Verdict::Approve, "", 0);
        headless.head_oid = String::new();
        assert!(unsendable(&headless).is_some());
    }

    #[test]
    fn what_was_sent_is_told_by_its_kind() {
        let sent = ReviewSent::Sent {
            url: "u".to_string(),
        };
        assert_eq!(
            serde_json::to_value(&sent).expect("serialises"),
            serde_json::json!({"kind": "sent", "url": "u"})
        );
        let moved = ReviewSent::HeadMoved {
            now: "def".to_string(),
        };
        assert_eq!(
            serde_json::to_value(&moved).expect("serialises"),
            serde_json::json!({"kind": "head_moved", "now": "def"})
        );
        let review: ReviewToSend = serde_json::from_value(serde_json::json!({
            "head_oid": "abc", "verdict": "request_changes", "summary": "s",
            "comments": [{"path": "a", "line": 3, "side": "left", "body": "b"}]
        }))
        .expect("reads what a front end sends");
        assert_eq!(review.verdict, Verdict::RequestChanges);
        assert_eq!(review.comments[0].side, DiffSide::Left);
    }
}
