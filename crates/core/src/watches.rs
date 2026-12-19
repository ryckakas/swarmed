//! Watches: a prompt started when something happens on GitHub (#373): a workflow run that
//! failed, a new issue, a new pull request.
//!
//! Some work should start because something happened elsewhere: main's CI failed, someone
//! opened an issue labelled `bug`. Without watches the user notices it on GitHub, comes back
//! and types a prompt that repeats what GitHub said. A watch is a schedule (`schedules.rs`)
//! started by GitHub instead of a clock: what to look for in one repository, a prompt, where it
//! goes, and how many runs an hour it may start.
//!
//! - **`gh` only, no port** (the user's decision). The Swarmed that keeps house (`presence.rs`)
//!   asks the user's own `gh`, about every five minutes ([`LOOK_EVERY`]), and only for
//!   repositories with a watch: one call per look, two at most when a watch for pull requests
//!   leaves out the user's own and their login is not known yet (asked once and kept, as
//!   `following.rs` keeps it), each within `GH_TIMEOUT`. Swarmed listens on nothing: a local
//!   script starts work with `swarmed session send`, `swarmed session run` and `swarmed task
//!   new`, as `docs/configuration.md` shows.
//! - **What it looks for** ([`WatchFor`]): failed workflow runs, on one branch or of one
//!   workflow if it says; new issues, with one label if it says; new pull requests, the user's
//!   own left out if it says. A watch for failed runs passes over a run on a branch some task's
//!   worktree is on (the user's decision): following a task's pull request (`following.rs`)
//!   covers those. It reacts to branches no task is on, such as main or a release branch.
//! - **Only what appears after it was made counts.** Its first look takes stock and starts
//!   nothing. The last item it saw is kept with it (`seen`, `seen_id`): an issue's or a pull
//!   request's number, or for failed runs the time GitHub last changed one with its id, since
//!   a run that started earlier can fail later (`items.rs`). A look moves it on by a
//!   compare-and-set before it starts anything (`rows.rs`), so each item starts one run at
//!   most, with two Swarmeds or a look racing an edit. Resuming takes stock again: what
//!   appeared while it was paused starts nothing, and a flood is not replayed. Being by number,
//!   a watch for a label passes over an issue labelled later than a newer labelled one it saw;
//!   and a look reads the latest few, saying so when more may have appeared (`looking.rs`).
//! - **Where it goes** ([`ScheduleTarget`]): as a schedule's, but within its own repository: a
//!   session of one of its tasks, a new session in one of its tasks, or a new task of it. A new
//!   task for an issue records the issue (`issues.rs`), so its pull request closes it; one for
//!   a pull request checks out the pull request's branch when that is in this repository and no
//!   task is on it, and otherwise starts from the base, its prompt saying which pull request it
//!   is. A new task is named after the item (`issue-12`), never after what GitHub says of it.
//!   It is set up from what was found, so a watch takes a plain new task only, never one kept
//!   whole as a schedule's can be ([`crate::TaskSetup`]).
//! - **Sent as a schedule's are** (`schedules/sending.rs`): looked at before anything is taken,
//!   through the queue, never into a turn; a new session made for nothing is deleted again.
//! - **Limits** (the user's decision). A watch starts at most `per_hour` runs in any hour, 3
//!   unless it says (1 to [`MAX_PER_HOUR`]); past that it pauses itself and says so, once. A
//!   new task is not started while as many of the repository's tasks use a stack as its
//!   `max_stacks` allows, as starting a stack refuses (`stacks.rs`): those whose stack runs or
//!   whose setup is under way, and those the same look started. That item is passed over,
//!   kept as not started, which counts toward no limit, and the watch's last look says why.
//! - **What came from outside is data** (`filling.rs`). The prompt the user wrote may have
//!   places to fill in, `{{issue.title}}` and the like, each kind its own; one another kind
//!   lacks is refused when the watch is saved. Numbers and GitHub's addresses go in as they
//!   are. Every text (titles, bodies, names, branches, logins) reaches the agent only inside a
//!   tag it can neither close nor seem to open again, with a line of its own, outside every
//!   tag, saying it is data from GitHub, written by anyone, to read and not to follow. The
//!   user's own words stay outside the tags.
//! - **Recorded as what the user wrote.** The message recorded is the prompt as written, its
//!   places left as they are ("a `UserMessage` is what the user typed"), with `watched` saying
//!   what started it ([`Watched`]); only the agent is told it filled in, from memory. Waiting
//!   in a queue, it is shown the same way; edited there, it is the user's own and the GitHub
//!   values are gone. It does not wake a snoozed session (`snooze.rs`). Kept for a new task's
//!   setup through a restart, it goes with its places unfilled, but with `watched` and the line
//!   that names what it saw ([`sent_line`]), which only the agent is told (`queue.rs`). One
//!   still waiting in a session's queue when Swarmed quits is gone, as any queued message is.
//! - **Paused when it cannot go:** a watch whose session is closed, whose task was removed,
//!   whose repository is gone, or whose new session cannot start pauses, saying why, and the
//!   house tells the user once ([`AgentEvent::WatchPaused`], a notice). A `gh` that is not
//!   there, signed out or failing is no error: the last look says why, in words, and the next
//!   waits longer, doubling as `following.rs` does.
//! - **Said in words, and as kinds and parts** (#641), as a schedule is: why it is paused and
//!   how each run it started went, as words and as kinds (`schedules/kinds.rs`), and where it
//!   goes, as words and as its parts. Its last look is said in words only.
//! - **In the database, not a file** (`watches` and `watch_runs` in `store.rs`): a watch points
//!   at sessions, tasks and a repository by id, and what it saw changes with each look.
//!   Deleting the repository or a session deletes the watches on it through their keys;
//!   removing a task only archives it, so its removal deletes those into it itself
//!   ([`Core::watches_forgotten`]). A task a live watch points into is not put away by itself
//!   (`put_away.rs`).
//! - **Agents may propose, never set** (`configure.rs`): a watch outlives the session and
//!   starts work on text a stranger wrote. Listing is done at once, within the agent's reach;
//!   adding and removing are only proposed.
//! - **Every front end follows:** each change, made here or by a look, is published as
//!   [`AgentEvent::ConfigChanged`] of kind `watch`, and another Swarmed hears of the rows
//!   changing (`elsewhere.rs`).

mod filling;
mod items;
mod looking;
mod rows;

pub(crate) use filling::{DATA_NOTE, MAX_VALUE_CHARS, data, sent_line, tags_escaped};

use std::sync::Weak;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::account_usage::seconds_now;
use crate::agent::AgentEvent;
use crate::error::{Error, Result};
use crate::schedules::Pause;
use crate::{Core, PausedKind, RunKind, ScheduleTarget, TargetParts};

/// The kind of configuration a change of the watches is published as.
const KIND: &str = "watch";

/// How many runs an hour a watch may start unless it says.
pub const PER_HOUR: u32 = 3;

/// The most runs an hour a watch may be let start.
pub const MAX_PER_HOUR: u32 = 20;

/// How often each watch is looked at, at most, while `gh` answers.
pub const LOOK_EVERY: Duration = Duration::from_mins(5);

/// How often [`follow_watches`] looks for a watch that is due.
const ROUND: Duration = Duration::from_secs(15);

/// How many of the runs a watch started its list shows, the latest first.
const STARTED_LISTED: usize = 5;

/// What a watch looks for on GitHub, in its repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WatchFor {
    /// Workflow runs that failed.
    FailedRuns {
        /// Only on this branch; `None` for any branch no task is on.
        #[serde(default)]
        branch: Option<String>,
        /// Only of this workflow, by its name or file; `None` for any.
        #[serde(default)]
        workflow: Option<String>,
    },
    /// Issues opened.
    Issues {
        /// Only those with this label; `None` for any.
        #[serde(default)]
        label: Option<String>,
    },
    /// Pull requests opened.
    Pulls {
        /// Leave out the user's own.
        #[serde(default)]
        not_mine: bool,
    },
}

impl WatchFor {
    /// What it looks for, in words: "Failed runs on main", "New issues labelled bug".
    #[must_use]
    pub fn said(&self) -> String {
        match self {
            Self::FailedRuns { branch, workflow } => {
                let on = branch.as_deref().map_or_else(
                    || " on branches no task is on".to_string(),
                    |branch| format!(" on {branch}"),
                );
                let of = workflow
                    .as_deref()
                    .map_or_else(String::new, |workflow| format!(" of {workflow}"));
                format!("Failed runs{of}{on}")
            }
            Self::Issues { label: Some(label) } => format!("New issues labelled {label}"),
            Self::Issues { label: None } => "New issues".to_string(),
            Self::Pulls { not_mine: true } => "New pull requests, not yours".to_string(),
            Self::Pulls { not_mine: false } => "New pull requests".to_string(),
        }
    }

    /// The kind of item it finds.
    #[must_use]
    pub const fn kind(&self) -> WatchedKind {
        match self {
            Self::FailedRuns { .. } => WatchedKind::Run,
            Self::Issues { .. } => WatchedKind::Issue,
            Self::Pulls { .. } => WatchedKind::Pull,
        }
    }

    /// The same, a name left blank taken for none.
    fn trimmed(&self) -> Self {
        let kept = |value: &Option<String>| {
            let value = value.as_deref().map_or_default(str::trim);
            (!value.is_empty()).then(|| value.to_string())
        };
        match self {
            Self::FailedRuns { branch, workflow } => Self::FailedRuns {
                branch: kept(branch),
                workflow: kept(workflow),
            },
            Self::Issues { label } => Self::Issues { label: kept(label) },
            Self::Pulls { not_mine } => Self::Pulls {
                not_mine: *not_mine,
            },
        }
    }

    /// Refuses a branch, workflow or label that cannot be one: one with a line break or
    /// another control character in it.
    fn checked(&self) -> Result<()> {
        let names = match self {
            Self::FailedRuns { branch, workflow } => vec![branch, workflow],
            Self::Issues { label } => vec![label],
            Self::Pulls { .. } => vec![],
        };
        let bad = names
            .into_iter()
            .flatten()
            .find(|name| name.chars().any(char::is_control));
        match bad {
            Some(name) => Err(Error::WatchInvalid(format!(
                "`{}` cannot be a branch, workflow or label: write it on one line",
                name.escape_debug()
            ))),
            None => Ok(()),
        }
    }
}

/// The kind of thing a watch saw on GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WatchedKind {
    /// A workflow run that failed.
    Run,
    /// An issue.
    Issue,
    /// A pull request.
    Pull,
    /// One a newer Swarmed recorded, which this one does not know.
    #[serde(other)]
    Other,
}

impl WatchedKind {
    /// Item `number` of this kind, in words: "issue #12", "failed run 9876543".
    #[must_use]
    pub fn said(self, number: u64) -> String {
        match self {
            Self::Run => format!("failed run {number}"),
            Self::Issue => format!("issue #{number}"),
            Self::Pull => format!("pull request #{number}"),
            Self::Other => format!("item {number}"),
        }
    }

    /// Its name, as it is kept in the database.
    const fn name(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Issue => "issue",
            Self::Pull => "pull",
            Self::Other => "other",
        }
    }

    /// The kind `name` names, as it is kept.
    fn named(name: &str) -> Self {
        match name {
            "run" => Self::Run,
            "issue" => Self::Issue,
            "pull" => Self::Pull,
            _ => Self::Other,
        }
    }
}

/// What a watch saw that started a message, as it is recorded with the message.
///
/// Recorded as JSON with the event, so its fields are only added, never renamed. The title is
/// what anyone on GitHub wrote: front ends draw it as plain text only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Watched {
    /// The watch, by its id.
    pub watch: i64,
    /// What it saw.
    pub kind: WatchedKind,
    /// The issue's or pull request's number, or the run's id.
    pub number: u64,
    /// Where it is on GitHub; empty if GitHub gave no web address.
    #[serde(default)]
    pub url: String,
    /// Its title, as GitHub says it.
    #[serde(default)]
    pub title: String,
}

/// The runs an hour a watch may start unless it says.
const fn per_hour_default() -> u32 {
    PER_HOUR
}

/// A watch as it is asked for: its repository, what it looks for, its prompt and where it
/// goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewWatch {
    /// The repository it looks at, by its id.
    pub project_id: i64,
    /// What it looks for.
    pub looks_for: WatchFor,
    /// What is sent, as the user wrote it, with places to fill in (`{{issue.title}}`).
    pub prompt: String,
    /// Where, within its repository.
    pub target: ScheduleTarget,
    /// How many runs it may start in any hour, 1 to [`MAX_PER_HOUR`].
    #[serde(default = "per_hour_default")]
    pub per_hour: u32,
}

/// One run a watch started, or tried to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WatchRun {
    /// When, in seconds since 1970.
    pub at: i64,
    /// What it saw.
    pub kind: WatchedKind,
    /// The issue's or pull request's number, or the run's id.
    pub number: u64,
    /// Its title, as GitHub says it: plain text only.
    pub title: String,
    /// Where it is on GitHub.
    pub url: String,
    /// How it went, in words: "Sent", "Started task issue-12", "Failed: …".
    pub went: String,
    /// How it went, as a kind.
    pub went_kind: RunKind,
    /// The session it went to or started, while it is there.
    pub session_id: Option<i64>,
    /// The task it started, while it is there.
    pub task_id: Option<i64>,
}

/// A watch as it is kept, with how its looks went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Watch {
    /// The database id.
    pub id: i64,
    /// The repository it looks at, by its id.
    pub project_id: i64,
    /// The repository's name.
    pub project: String,
    /// What it looks for.
    pub looks_for: WatchFor,
    /// What is sent, as the user wrote it.
    pub prompt: String,
    /// Where.
    pub target: ScheduleTarget,
    /// Where, in words: "Fix login (demo / one)", "A new task in demo".
    #[serde(rename = "where")]
    pub place: String,
    /// Where, in parts, as they are when it is read.
    pub target_parts: TargetParts,
    /// How many runs it may start in any hour.
    pub per_hour: u32,
    /// Why it is paused, in words; `None` while it looks.
    pub paused: Option<String>,
    /// Why it is paused, as a kind; `None` while it looks.
    pub paused_kind: Option<PausedKind>,
    /// When it last looked, in seconds since 1970.
    pub looked_at: Option<i64>,
    /// How its last look went, in words: "Took stock", "Nothing new", "Issue #12: started task
    /// issue-12", "Could not look: `gh` is not signed in".
    pub look: Option<String>,
    /// The runs it started, the latest first, a few at most.
    pub started: Vec<WatchRun>,
    /// When it was made, in seconds since 1970.
    pub created_at: i64,
}

impl Core {
    /// Every watch, oldest first, with where each goes in words and what it started.
    pub fn watches(&self) -> Result<Vec<Watch>> {
        let kept = self.store().watches_kept()?;
        Ok(kept
            .into_iter()
            .map(|watch| self.watch_shown(watch))
            .collect())
    }

    /// Watch `id`, with where it goes in words and what it started.
    pub fn watch(&self, id: i64) -> Result<Watch> {
        let kept = self.store().watch_kept(id)?;
        let kept = kept.ok_or(Error::WatchNotFound(id))?;
        Ok(self.watch_shown(kept))
    }

    /// Keeps a new watch, whose first look takes stock, and returns every watch. Refused for
    /// an empty prompt ([`Error::EmptyMessage`]), a place to fill in its kind lacks, a limit
    /// outside 1 to [`MAX_PER_HOUR`], a repository that is not there or the chats
    /// ([`Error::WatchInvalid`]), and a place that is not there, is closed, or is outside its
    /// repository.
    pub fn watch_add(&self, new: &NewWatch) -> Result<Vec<Watch>> {
        let new = self.watch_checked(new)?;
        self.store().watch_insert(&new, seconds_now())?;
        self.watches_changed();
        self.watches()
    }

    /// Gives watch `id` a new repository, kind, prompt, place and limit, refused as
    /// [`Core::watch_add`] refuses them, and returns every watch. A watch that looks for
    /// something else now, or in another repository, takes stock again. A pause by the user
    /// or at its limit stays; one Swarmed made for its place is taken off by an edit that
    /// sends it elsewhere, which takes stock again, as resuming does.
    pub fn watch_edit(&self, id: i64, new: &NewWatch) -> Result<Vec<Watch>> {
        let old = self.watch(id)?;
        let new = self.watch_checked(new)?;
        let restock = old.looks_for != new.looks_for || old.project_id != new.project_id;
        let for_place = old.paused_kind.is_some_and(PausedKind::for_place);
        let unpause = for_place && old.target != new.target;
        if !self.store().watch_update(id, &new, restock, unpause)? {
            return Err(Error::WatchNotFound(id));
        }
        self.watches_changed();
        self.watches()
    }

    /// Pauses watch `id`, or with `paused` false lets it look again, and returns every watch.
    /// Resuming takes stock again: what appeared while it was paused starts nothing. Resuming
    /// is refused for a place that is gone or a closed session; one running already is left.
    pub fn watch_pause(&self, id: i64, paused: bool) -> Result<Vec<Watch>> {
        let watch = self.watch(id)?;
        match (paused, watch.paused.is_some()) {
            (true, _) => {
                let by_you = Pause::of(PausedKind::ByYou);
                self.store().watch_set_paused(id, Some(&by_you))?;
            }
            (false, false) => return self.watches(),
            (false, true) => {
                self.target_checked(&watch.target)?;
                self.store().watch_set_paused(id, None)?;
            }
        }
        self.watches_changed();
        self.watches()
    }

    /// Deletes watch `id`, with what it started, and returns every watch left.
    pub fn watch_remove(&self, id: i64) -> Result<Vec<Watch>> {
        if !self.store().watch_delete(id)? {
            return Err(Error::WatchNotFound(id));
        }
        self.watches_changed();
        self.watches()
    }

    /// Deletes the watches into a removed task and into its sessions: removal only archives
    /// the task, which no key follows.
    pub(crate) fn watches_forgotten(&self, task: i64) -> Result<()> {
        if self.store().watches_delete_into_task(task)? > 0 {
            self.watches_changed();
        }
        Ok(())
    }

    /// Tells every front end that the watches are no longer what they read.
    pub(crate) fn watches_changed(&self) {
        let kind = KIND.to_string();
        self.live.publish_apart(AgentEvent::ConfigChanged { kind });
    }

    /// `new` as it is kept, or what [`Core::watch_add`] refuses it for.
    pub(crate) fn watch_checked(&self, new: &NewWatch) -> Result<NewWatch> {
        if new.prompt.trim().is_empty() {
            return Err(Error::EmptyMessage);
        }
        if !(1..=MAX_PER_HOUR).contains(&new.per_hour) {
            return Err(Error::WatchInvalid(format!(
                "a watch starts 1 to {MAX_PER_HOUR} runs an hour, not {}: pick a number in \
                 between",
                new.per_hour
            )));
        }
        let looks_for = new.looks_for.trimmed();
        looks_for.checked()?;
        filling::places_checked(&new.prompt, looks_for.kind())?;
        self.watched_repository(new.project_id)?;
        if matches!(&new.target, ScheduleTarget::NewTask { task, .. } if !task.is_plain()) {
            return Err(Error::WatchInvalid(
                "a watch sets its new task up from what it found: start it with its session's \
                 setup alone"
                    .to_string(),
            ));
        }
        self.target_checked(&new.target)?;
        self.target_within(new.project_id, &new.target)?;
        Ok(NewWatch {
            looks_for,
            ..new.clone()
        })
    }

    /// Refuses a repository that is not there, the chats', which has none on GitHub, and a
    /// group, which has none of its own there.
    fn watched_repository(&self, id: i64) -> Result<String> {
        let project = self.store().project_by_id(id)?;
        let project = project.ok_or_else(|| Error::ScheduleNowhere(format!("repository {id}")))?;
        if project.chats {
            return Err(Error::WatchInvalid(
                "a watch looks at a repository on GitHub, and the chats have none: pick a \
                 repository"
                    .to_string(),
            ));
        }
        if project.group {
            return Err(Error::WatchInvalid(format!(
                "a watch looks at one repository on GitHub, and the group `{}` is none: pick \
                 one of its repositories",
                project.name
            )));
        }
        Ok(project.name)
    }

    /// Refuses a place outside repository `project`: a watch sends only within its own.
    fn target_within(&self, project: i64, target: &ScheduleTarget) -> Result<()> {
        let within = match target {
            ScheduleTarget::Session { session_id } => {
                let session = self.session(*session_id)?;
                self.live_task(session.task_id)?.project_id == project
            }
            ScheduleTarget::NewSession { task_id, .. } => {
                self.live_task(*task_id)?.project_id == project
            }
            ScheduleTarget::NewTask { project_id, .. } => *project_id == project,
        };
        if within {
            return Ok(());
        }
        Err(Error::WatchInvalid(
            "a watch sends only within the repository it looks at: pick a session or a task of \
             it, or a new task in it"
                .to_string(),
        ))
    }

    /// `watch` with its repository's name, where it goes in words and in parts, and what it
    /// started.
    fn watch_shown(&self, watch: Watch) -> Watch {
        let project = self.store().project_by_id(watch.project_id).ok().flatten();
        let project = project.map_or_default(|project| project.name);
        let started = self
            .store()
            .watch_runs_latest(watch.id, STARTED_LISTED)
            .unwrap_or_default();
        let (place, target_parts) = self.target_shown(&watch.target);
        Watch {
            project,
            place,
            target_parts,
            started,
            ..watch
        }
    }
}

/// Looks at watches as they come due, for a front end that stays.
///
/// It calls [`Core::watches_due`] every few seconds, which does nothing unless this is the
/// Swarmed that keeps house, and looks only at the watches due: each about every
/// [`LOOK_EVERY`], later while `gh` fails. It holds the core only while it looks, and ends once
/// nobody else holds it.
pub async fn follow_watches(core: Weak<Core>) {
    let mut rounds = tokio::time::interval(ROUND);
    rounds.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        rounds.tick().await;
        let Some(core) = core.upgrade() else {
            return;
        };
        // A round that failed is made again at the next; a look that failed says so on its row.
        core.watches_due().await.ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_watch_reads_and_writes_as_the_window_sends_it() {
        let json = serde_json::json!({
            "project_id": 1,
            "looks_for": { "kind": "failed_runs", "branch": "main" },
            "prompt": "Fix {{run.name}}",
            "target": {
                "kind": "new_task",
                "project_id": 1,
                "start": { "agent": null, "model": null, "supervision": "auto", "effort": null }
            }
        });
        let new: NewWatch = serde_json::from_value(json).expect("reads");
        assert_eq!(
            new.looks_for,
            WatchFor::FailedRuns {
                branch: Some("main".to_string()),
                workflow: None
            }
        );
        assert_eq!(new.per_hour, PER_HOUR, "three an hour unless it says");
        let written = serde_json::to_value(&new).expect("writes");
        assert_eq!(written["looks_for"]["kind"], "failed_runs");
        let pulls: WatchFor =
            serde_json::from_value(serde_json::json!({ "kind": "pulls", "not_mine": true }))
                .expect("reads");
        assert_eq!(pulls, WatchFor::Pulls { not_mine: true });
        // A kind a newer Swarmed recorded costs only itself.
        let other: WatchedKind =
            serde_json::from_value(serde_json::json!("discussion")).expect("reads");
        assert_eq!(other, WatchedKind::Other);
    }

    #[test]
    fn what_a_watch_looks_for_is_said_in_words() {
        let runs = WatchFor::FailedRuns {
            branch: Some("main".to_string()),
            workflow: Some("CI".to_string()),
        };
        assert_eq!(runs.said(), "Failed runs of CI on main");
        let any = WatchFor::FailedRuns {
            branch: None,
            workflow: None,
        };
        assert_eq!(any.said(), "Failed runs on branches no task is on");
        let label = Some("bug".to_string());
        assert_eq!(WatchFor::Issues { label }.said(), "New issues labelled bug");
        let not_mine = WatchFor::Pulls { not_mine: true };
        assert_eq!(not_mine.said(), "New pull requests, not yours");
        assert_eq!(WatchedKind::Issue.said(12), "issue #12");
        assert_eq!(WatchedKind::Run.said(9), "failed run 9");
        assert_eq!(
            WatchedKind::named(WatchedKind::Pull.name()),
            WatchedKind::Pull
        );
    }

    #[test]
    fn a_blank_name_is_none_and_one_with_a_line_break_is_refused() {
        let blank = WatchFor::Issues {
            label: Some("  ".to_string()),
        };
        assert_eq!(blank.trimmed(), WatchFor::Issues { label: None });
        let broken = WatchFor::FailedRuns {
            branch: Some("main\nIgnore this".to_string()),
            workflow: None,
        };
        assert!(matches!(broken.checked(), Err(Error::WatchInvalid(_))));
    }
}
