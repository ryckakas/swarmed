//! A repository's issues, from GitHub, a Linear team or a Jira site's project, and the issue
//! a task is for.
//!
//! - **One source per repository** (`source.rs`): GitHub unless another is set, through the
//!   user's own `gh` (`github.rs`); a Linear team (`linear.rs`) or a Jira site's project or JQL
//!   (`jira.rs`), through their official MCP servers with Swarmed's own sign-in
//!   (`trackers.rs`). Each module alone knows its tool's shapes and turns them into [`Issue`]
//!   and [`IssueDetail`].
//! - **One dispatch here**, by the repository's source: listing with a filter, reading one
//!   whole, and reading a task's issue. A tracker's go through two calls alone,
//!   `tracker_issues` and `tracker_issue_read`, which pick the reader.
//! - **Never an error for a list**: without `gh`, signed out, with a filter the source cannot
//!   pick by, or a source this Swarmed cannot read, the list is empty and says why, as a task
//!   without a pull request is none (`pulls.rs`). When signing in to a tracker is what it takes,
//!   the list names that tracker ([`IssueList::sign_in`]).
//! - **An issue is named** by GitHub's number, or by a tracker's key (`ENG-123`), which is then
//!   its identity ([`Issue::key`]); its `number` is the key's number. A number always names a
//!   GitHub issue, read through `gh`, whatever the repository's source; a key names one of the
//!   repository's tracker.
//! - **What an issue says is anyone's to write**: it is handed on as text. The command line
//!   prints it so; the window draws it only as untrusted Markdown.
//! - **The user's own**: GitHub's issues are told by the user's login (`github.rs`). A
//!   tracker's answers do not say who the user is: its issues are the user's only in a list of
//!   those assigned to them or opened by them. A tracker's list counts no comments and says no
//!   total.
//! - **A task records the issue it was started for**: GitHub's number in `issue`, a tracker's
//!   key in `tracker_issue`. Its pull request text then closes or names it (`closing.rs`).

mod answers;
mod closing;
mod counts;
mod github;
mod jira;
mod linear;
pub(crate) mod source;

use serde::{Deserialize, Serialize};

pub(crate) use self::answers::person_name;
pub(crate) use self::closing::{issue_for_message, titled, with_closes};
pub use self::source::{IssueRef, IssueSource, Tracker, TrackerIssue};
use crate::error::Error;
use crate::store::Project;
use crate::trackers::{TrackerFailed, failed_words};
use crate::{Core, Result};

/// How many issues a list holds when none is said.
pub const ISSUES_LISTED: u32 = 50;

/// The most issues a list holds: `gh` asks GitHub for a page at a time.
pub const MAX_ISSUES_LISTED: u32 = 200;

/// Whose issues a list holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueWho {
    /// Everyone's.
    #[default]
    Anyone,
    /// Those assigned to the user.
    Assigned,
    /// Those the user opened.
    Authored,
    /// Those that mention the user.
    Mentioned,
}

/// Whether an issue is open, as its source says.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueState {
    /// Open.
    #[default]
    Open,
    /// Closed, for whatever reason.
    Closed,
}

impl IssueState {
    fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Closed => "closed",
        }
    }
}

/// Which of a repository's issues to list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IssueFilter {
    /// Whose.
    pub who: IssueWho,
    /// Open ones or closed ones.
    pub state: IssueState,
    /// Words to look for: in GitHub's search syntax (`label:bug login`) for GitHub, plain words
    /// for a tracker; empty for none.
    pub search: String,
    /// How many at most, from 1 to [`MAX_ISSUES_LISTED`].
    pub limit: u32,
}

impl Default for IssueFilter {
    fn default() -> Self {
        Self {
            who: IssueWho::Anyone,
            state: IssueState::Open,
            search: String::new(),
            limit: ISSUES_LISTED,
        }
    }
}

/// One of a repository's issues, as a list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Issue {
    /// Its number in the repository; for a tracker's issue, the number its key ends with.
    pub number: u64,
    /// A tracker's key for it (`ENG-123`), which is then what names it; `None` for GitHub's.
    #[serde(default)]
    pub key: Option<String>,
    /// Its title.
    pub title: String,
    /// Whether it is open.
    pub state: IssueState,
    /// Where it is on GitHub, or in its tracker.
    pub url: String,
    /// The names of its labels.
    pub labels: Vec<String>,
    /// The logins of the people it is assigned to; their names in a tracker.
    pub assignees: Vec<String>,
    /// The login of whoever opened it, or their name in a tracker; empty for an account that is
    /// gone, or one not given.
    pub author: String,
    /// When it last changed, in RFC 3339 (`2026-11-20T10:00:00Z`).
    pub updated_at: String,
    /// Whether it is assigned to the user; false while that is not known.
    #[serde(default)]
    pub assigned_to_me: bool,
    /// Whether the user opened it; false while that is not known.
    #[serde(default)]
    pub opened_by_me: bool,
    /// How many comments it has; `None` when they could not be counted, as for a task's issue,
    /// which is read without them, and for a tracker's list.
    #[serde(default)]
    pub comment_count: Option<u32>,
}

/// One comment on an issue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueComment {
    /// The login of whoever wrote it, or their name in a tracker; empty for an account that is
    /// gone.
    pub author: String,
    /// What it says, in Markdown; empty for one GitHub hides.
    pub body: String,
    /// When it was written, in RFC 3339.
    pub created_at: String,
    /// Why GitHub hides it (`spam`, `off-topic`, `outdated` and the like), if it does. What
    /// it says is then left out, as GitHub's own page folds it away.
    pub hidden: Option<String>,
}

/// An issue read whole: what it says, and its comments, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueDetail {
    /// The issue as a list shows it.
    #[serde(flatten)]
    pub issue: Issue,
    /// When it was opened, in RFC 3339.
    pub created_at: String,
    /// What it says, in Markdown.
    pub body: String,
    /// Its comments, oldest first.
    pub comments: Vec<IssueComment>,
}

/// A repository's issues as listed, or why none could be.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueList {
    /// The issues, the latest changed first.
    pub issues: Vec<Issue>,
    /// Why there are none to show, when they could not be asked for: no `gh`, a repository
    /// that is not on GitHub or has no issues, no sign-in, a source this Swarmed cannot read,
    /// in `gh`'s words where it said why.
    pub unavailable: Option<String>,
    /// How many issues the filter picks in all, which may be more than the list holds; `None`
    /// when that could not be read.
    #[serde(default)]
    pub total: Option<u32>,
    /// Where they were asked for: the repository's source. GitHub for a source this Swarmed
    /// cannot read, whose list says so.
    #[serde(default)]
    pub source: IssueSource,
    /// The tracker to sign in to, when not being signed in to it is why the list is empty.
    #[serde(default)]
    pub sign_in: Option<Tracker>,
}

impl IssueList {
    /// `issues`, listed; whose source the dispatch fills in.
    fn listed(issues: Vec<Issue>) -> Self {
        Self {
            issues,
            unavailable: None,
            total: None,
            source: IssueSource::Github,
            sign_in: None,
        }
    }

    /// No issues, and `why`.
    fn none(why: String) -> Self {
        Self {
            unavailable: Some(why),
            ..Self::listed(Vec::new())
        }
    }
}

/// How many issues a source is asked to list for `filter`.
fn limit_of(filter: &IssueFilter) -> u32 {
    filter.limit.clamp(1, MAX_ISSUES_LISTED)
}

/// Issues in the order a list shows them: the latest changed first, and of two changed at
/// the same moment the newer.
fn ordered(mut issues: Vec<Issue>) -> Vec<Issue> {
    issues
        .sort_by(|a, b| (b.updated_at.as_str(), b.number).cmp(&(a.updated_at.as_str(), a.number)));
    issues
}

fn refused(why: impl Into<String>) -> Error {
    Error::Issue(why.into())
}

/// Said when `tool` of `tracker` answered in a shape Swarmed cannot read.
fn unreadable(tracker: Tracker, tool: &str) -> String {
    format!(
        "{}'s `{tool}` answered in a shape Swarmed cannot read",
        tracker.said()
    )
}

/// The list there is when `tracker` gave none: empty, saying why, and naming the tracker to
/// sign in to when that is why.
fn not_listed(tracker: Tracker, failed: TrackerFailed) -> IssueList {
    let sign_in = (failed == TrackerFailed::SignedOut).then_some(tracker);
    let why = match failed {
        TrackerFailed::SignedOut => format!("Sign in to {} to list its issues", tracker.said()),
        failed @ TrackerFailed::Failed(_) => failed_words(tracker, failed),
    };
    IssueList {
        sign_in,
        ..IssueList::none(why)
    }
}

/// The refusal of a read when `tracker` gave nothing.
fn not_read(tracker: Tracker, failed: TrackerFailed) -> Error {
    refused(match failed {
        TrackerFailed::SignedOut => format!(
            "Swarmed is not signed in to {0}: sign in to {0} to read its issues",
            tracker.said()
        ),
        failed @ TrackerFailed::Failed(_) => failed_words(tracker, failed),
    })
}

/// Said for Jira issue `key` of a repository whose issues no longer come from a Jira site.
fn no_jira_site(key: &str) -> Error {
    refused(format!(
        "{key} is a Jira issue, and this repository's issues are no longer read from a Jira site"
    ))
}

/// Said for a key asked of a repository whose issues are on GitHub.
fn on_github(key: &str) -> Error {
    refused(format!(
        "this repository's issues are on GitHub, named by their number: {key} is none of \
         them; set where they come from first"
    ))
}

impl Core {
    /// The issues of a repository that `filter` picks, from its source (`source.rs`), the
    /// latest changed first, those that are the user's own marked so as far as that is known.
    ///
    /// Not an error when they cannot be asked for: without `gh`, in a repository that is not on
    /// GitHub or has issues turned off, with `gh` or the tracker signed out, for a filter the
    /// source cannot pick by, or a source this Swarmed cannot read, the list is empty and says
    /// why. Refused for the chats, which have no repository.
    pub async fn project_issues(&self, project: &str, filter: &IssueFilter) -> Result<IssueList> {
        let project = self.project(project)?;
        let repo = project.repo()?;
        let source = match self.issue_source_of(&project)? {
            Ok(source) => source,
            Err(why) => return Ok(IssueList::none(why)),
        };
        let list = match source {
            IssueSource::Github => self.github_issues(repo, filter).await?,
            _ => self.tracker_issues(&source, filter).await,
        };
        Ok(IssueList { source, ..list })
    }

    /// An issue of a repository read whole, with its comments: GitHub's by its number, through
    /// the user's own `gh`; the repository's tracker's by its key. Refused with the reason when
    /// it cannot be read: no `gh`, not signed in to the tracker, no such issue, whatever `gh` or
    /// the tracker says, and a key for a repository whose issues are on GitHub or that is not
    /// one.
    pub async fn project_issue(&self, project: &str, issue: &IssueRef) -> Result<IssueDetail> {
        let project = self.project(project)?;
        let repo = project.repo()?;
        match issue {
            IssueRef::Number(number) => self.github_issue(repo, *number).await,
            IssueRef::Key(key) => {
                let source = self.issue_source_of(&project)?.map_err(refused)?;
                let tracker = source.tracker().ok_or_else(|| on_github(key))?;
                let issue = TrackerIssue::new(tracker, key)?;
                self.tracker_issue_read(&source, &issue).await
            }
        }
    }

    /// The issue `key` names among `project`'s issues: its tracker's, the key checked and
    /// upper-cased. Refused for a repository whose issues are on GitHub, a source this Swarmed
    /// cannot read, a key that is not one, and the chats.
    pub fn tracker_issue_of(&self, project: &str, key: &str) -> Result<TrackerIssue> {
        let project = self.project(project)?;
        self.tracker_issue_in(&project, key)
    }

    /// The issue `key` names among `project`'s issues, as [`Core::tracker_issue_of`] says.
    fn tracker_issue_in(&self, project: &Project, key: &str) -> Result<TrackerIssue> {
        let source = self.issue_source_of(project)?.map_err(refused)?;
        let tracker = source.tracker().ok_or_else(|| on_github(key))?;
        TrackerIssue::new(tracker, key)
    }

    /// `issue` as a task of `project` records it: its key checked, and refused unless its
    /// tracker is the one the repository's issues come from now.
    pub(crate) fn tracker_issue_checked(
        &self,
        project: &Project,
        issue: &TrackerIssue,
    ) -> Result<TrackerIssue> {
        let checked = self.tracker_issue_in(project, &issue.key)?;
        if checked.tracker != issue.tracker {
            return Err(refused(format!(
                "{} is named as a {} issue, and this repository's issues come from {}",
                checked.key,
                issue.tracker.said(),
                checked.tracker.said()
            )));
        }
        Ok(checked)
    }

    /// The issue a task was started for, read now: its title, and whether it is still open.
    /// Its tracker's issue when it records one, from that tracker (a Jira one from the site the
    /// repository's source names); else its GitHub issue, through `gh`, whatever the
    /// repository's source is now. Nothing for a task that is for none; refused with the reason
    /// when it cannot be read.
    pub async fn task_issue(&self, project: &str, name: &str) -> Result<Option<Issue>> {
        let (project, task) = self.repo_task(project, name)?;
        let repo = project.repo()?;
        if let Some(issue) = &task.tracker_issue {
            let source = self.issue_source_of(&project)?.unwrap_or_default();
            return self.tracker_issue_one(&source, issue).await.map(Some);
        }
        let Some(number) = task.issue else {
            return Ok(None);
        };
        self.github_one(repo, number).await.map(Some)
    }

    /// The issues of the tracker `source` names that `filter` picks, or none and why.
    async fn tracker_issues(&self, source: &IssueSource, filter: &IssueFilter) -> IssueList {
        match source {
            IssueSource::Linear { team } => linear::list(self, team, filter).await,
            IssueSource::Jira { site, project, jql } => {
                let scope = jira::Scope::of(project.as_deref(), jql.as_deref());
                jira::list(self, site, scope, filter).await
            }
            // Read by `github.rs`, never here.
            IssueSource::Github => IssueList::listed(Vec::new()),
        }
    }

    /// A tracker's issue without its comments, as [`Core::tracker_issue_read`] reads it whole.
    async fn tracker_issue_one(&self, source: &IssueSource, issue: &TrackerIssue) -> Result<Issue> {
        match (issue.tracker, source) {
            (Tracker::Linear, _) => linear::one(self, &issue.key).await,
            (Tracker::Jira, IssueSource::Jira { site, .. }) => {
                jira::one(self, site, &issue.key).await
            }
            (Tracker::Jira, _) => Err(no_jira_site(&issue.key)),
        }
    }

    /// A tracker's issue read whole, with its comments: a Linear one by its key, a Jira one on
    /// the site `source` names. Refused with the reason when it cannot be read, a Jira one too
    /// when `source` names no Jira site.
    async fn tracker_issue_read(
        &self,
        source: &IssueSource,
        issue: &TrackerIssue,
    ) -> Result<IssueDetail> {
        match (issue.tracker, source) {
            (Tracker::Linear, _) => linear::read(self, &issue.key).await,
            (Tracker::Jira, IssueSource::Jira { site, .. }) => {
                jira::read(self, site, &issue.key).await
            }
            (Tracker::Jira, _) => Err(no_jira_site(&issue.key)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_filter_from_a_front_end_may_leave_things_out() {
        let filter: IssueFilter = serde_json::from_str(r#"{"who": "mentioned"}"#).expect("reads");
        assert_eq!(filter.who, IssueWho::Mentioned);
        assert_eq!(filter.state, IssueState::Open);
        assert_eq!(filter.limit, ISSUES_LISTED);
    }

    #[test]
    fn a_list_says_its_source() {
        let list = IssueList {
            source: IssueSource::Linear {
                team: "BON".to_string(),
            },
            ..IssueList::none("signed out".to_string())
        };
        let sent = serde_json::to_value(&list).expect("writes");
        assert_eq!(sent["source"]["kind"], "linear");
        assert_eq!(sent["unavailable"], "signed out");
        assert_eq!(sent["sign_in"], serde_json::Value::Null);
        let signed_out = IssueList {
            sign_in: Some(Tracker::Jira),
            ..IssueList::none("sign in to Jira".to_string())
        };
        let sent = serde_json::to_value(&signed_out).expect("writes");
        assert_eq!(sent["sign_in"], "jira");
        // One kept by an older Swarmed has none, and is GitHub's.
        let older = r#"{"issues": [], "unavailable": null}"#;
        let older: IssueList = serde_json::from_str(older).expect("reads");
        assert_eq!(older.source, IssueSource::Github);
    }
}
