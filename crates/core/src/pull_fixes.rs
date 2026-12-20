//! A task's pull request news sent into its session by itself (#702), with the setting on.
//!
//! Following a pull request (`following.rs`) says when checks fail, someone reviews, or the
//! branch conflicts, but acting on it is the user's step. With `Settings::fix_pull_requests`
//! on, the Swarmed that keeps house sends that news to the task's agent itself:
//!
//! - **Off unless the user turns it on, and out of agents' reach** (`configure.rs`): it sends
//!   messages by itself, as `continue_after_limit` does. One setting for every task in every
//!   repository, with a cap per task ([`FIX_LIMITS`], [`FIXES_PER_HOUR`] unless set).
//! - **No timer of its own.** It is a step of the house's follower, after each task's reading
//!   is taken in (`Core::pull_take_in`), for an open pull request. The setting is read once a
//!   round; while it is off, what every task kept of it is forgotten, with no call to `gh`, so
//!   turning it on by any route takes stock.
//! - **Kept with the task, moved before anything is sent** (`state.rs`, `tasks.pull_fixes`):
//!   which failed checks went on which head commit, whether the conflict there is now went, up
//!   to when reviews and comments were taken in, and when each send of the last hour went. A
//!   look replaces it by a compare-and-set, and only the look that wins sends, so each piece
//!   of news goes once, with two Swarmeds, a handover of the house, or a reading another
//!   process took in first: what is sent is decided against the reading kept (`tasks.pull`),
//!   never by who saw the news first.
//! - **What goes:** failed checks, once none of the head's checks runs any more, those not sent
//!   on that head yet, with the tail of each failed job's log and what each reported
//!   (`check_summaries.rs`), at most [`MAX_LOGS`] of each, read only then; a conflict with the
//!   base when it comes, and again after it cleared; and reviews and comments from people with
//!   write access and from GitHub Apps, never the user's own (`remarks.rs`), asked for in one
//!   `gh api graphql` call only when the pull request's `updatedAt` moved past what was taken
//!   in. Whatever is due in one look goes as one message, which the cap counts once.
//! - **The first look takes stock and sends nothing**: with nothing kept, for another pull
//!   request on the branch, and after a resume. What is there then counts as sent.
//! - **Capped.** Past [`Settings::fix_pull_requests_per_hour`](crate::Settings) sends in an
//!   hour, sending pauses for that task, and says so once, as
//!   [`PullChange::FixesPaused`], stored in the session news goes to, which notices word.
//!   [`Core::task_pull_resume`] forgets what the task kept, so what came during the pause is
//!   not replayed; the card's **Send to this session** still sends a current failure or
//!   conflict.
//! - **Through the queue, never into a turn,** into the session news goes to
//!   (`session_for_news`; for a member of a group's task, a session of its group's task's may
//!   be it, and is told which repository's worktree to fix it in: `groups/pulls.rs`), as a
//!   schedule's prompt goes (`schedules/sending.rs`): last in its queue, starting an idle
//!   agent, waiting for a busy one or one another Swarmed runs. With no
//!   open session nothing is sent, nothing is counted, and nothing is sent later for it. A
//!   send that fails (its session closed since, its agent not starting) is not tried again
//!   and not counted, and is said once in that session ([`PullChange::FixNotSent`]). It wakes
//!   no snoozed session (`snooze.rs`).
//! - **Told as data, recorded as Swarmed's** (`told.rs`): the agent alone is told GitHub's
//!   text, every piece inside a data tag it cannot close (`watches/filling.rs`); the
//!   conversation records Swarmed's own line from counts alone, such as `Sent by Swarmed: 2
//!   failed checks and a conflict with its base on pull request #142`, with [`PullFix`] saying
//!   what it was. GitHub's text is never kept, never logged, and never in the window.
//! - **Nothing goes back to GitHub**: the agent is told to push nothing and reply to nothing,
//!   and Swarmed does neither (`publish.rs`), so a fix sets off no new failure by itself.

mod remarks;
mod state;
mod told;

use std::ops::RangeInclusive;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::account_usage::seconds_now;
use crate::agent::AgentEvent;
use crate::error::Result;
use crate::following::{MAX_LOGS, Seen, failed_log};
use crate::groups::FixIn;
use crate::pulls::{Check, PullState};
use crate::sessions::Origin;
use crate::store::Task;
use crate::{Core, PullChange};

use remarks::{Heard, Remark};
use state::{Before, Due, FixState, Found, Next};
use told::Sending;

pub(crate) use told::conflict_told;

/// How many times in an hour news may be sent into one task unless the settings say.
pub const FIXES_PER_HOUR: u32 = 3;

/// How many times in an hour the settings may let news be sent into one task.
pub const FIX_LIMITS: RangeInclusive<u32> = 1..=20;

/// What of its task's pull request Swarmed sent into a session by itself, counted.
///
/// A message records it ([`AgentEvent::UserMessage`](crate::agent::AgentEvent)), and it goes
/// with the message while it waits in a queue. Recorded as JSON, so its fields are only added,
/// never renamed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PullFix {
    /// The pull request, by its number.
    pub number: u64,
    /// Its address on GitHub.
    pub url: String,
    /// How many failed checks were sent.
    pub checks: u32,
    /// Whether its branch came to conflict with its base.
    pub conflicts: bool,
    /// How many new reviews and comments were sent.
    pub remarks: u32,
}

/// How sending a task's news by itself stands, for its pull request's card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullFixes {
    /// Whether it paused at the cap, until the user resumes it.
    pub paused: bool,
    /// How many times an hour it may send.
    pub per_hour: u32,
    /// How many times it sent in the last hour.
    pub sent_last_hour: u32,
    /// When it last sent, in seconds since 1970, if it did since it last took stock.
    pub last_sent_at: Option<i64>,
}

/// A count as a message records it.
fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Up to when reviews and comments are taken in after a look: `old` moved on to when the pull
/// request last changed and to the latest of those `heard` read, if they were read.
fn heard_after(old: &str, updated_at: &str, heard: Option<&Heard>) -> String {
    let Some(heard) = heard else {
        return old.to_string();
    };
    old.max(updated_at).max(heard.latest.as_str()).to_string()
}

impl Core {
    /// How many times an hour news may be sent into one task by itself, if the user turned
    /// sending by itself on.
    pub(crate) fn fixes_per_hour(&self) -> Result<Option<u32>> {
        let settings = self.settings()?;
        let on = settings.fix_pull_requests;
        Ok(on.then_some(settings.fix_pull_requests_per_hour))
    }

    /// Keeps `new` as what task `task` kept of sending by itself, if `old` is still kept; says
    /// whether it was.
    fn fixes_swap(&self, task: i64, old: Option<&str>, new: &FixState) -> Result<bool> {
        let new = serde_json::to_string(new)?;
        self.store().pull_fixes_swap(task, old, Some(&new))
    }

    /// The step of the house's follower that sends a task's news by itself, `seen` being its
    /// pull request as kept now and `updated_at` when GitHub last saw it change, at most
    /// `per_hour` times an hour. Nothing for a pull request that is not open.
    pub(crate) async fn pull_fix_step(
        &self,
        gh: &Path,
        task: &Task,
        (seen, updated_at): (&Seen, &str),
        per_hour: u32,
    ) -> Result<()> {
        if seen.pull.state != PullState::Open {
            return Ok(());
        }
        let text = self.store().pull_fixes_text(task.id)?;
        let kept = text.as_deref().and_then(state::read);
        let (old, ask) = match state::before(kept, &seen.pull, &seen.head, updated_at) {
            Before::Stock(stock) => {
                return self.fixes_swap(task.id, text.as_deref(), &stock).map(drop);
            }
            Before::Paused => return Ok(()),
            Before::Look { old, remarks } => (old, remarks),
        };
        // A query that fails takes nothing in: it is asked again at the next look, and the
        // rest goes now.
        let heard = if ask {
            self.remarks_heard(gh, task, seen, &old.heard).await.ok()
        } else {
            None
        };
        let session = self.store().session_for_news(task.id)?;
        let found = Found {
            heard: heard_after(&old.heard, updated_at, heard.as_ref()),
            remarks: heard.as_ref().map_or(0, |heard| heard.remarks.len()),
            now: seconds_now(),
            per_hour,
            session: session.is_some(),
        };
        let next = state::next(&old, &seen.pull, &seen.head, &found);
        let remarks = heard.map_or_default(|heard| heard.remarks);
        let decided = (text.as_deref(), next, per_hour);
        self.fix_act(gh, (task, seen), decided, (session, remarks))
            .await
    }

    /// Does what a look came to, `kept` being what the task kept when it began and `per_hour`
    /// the cap: keeps what it decided, if nothing else was kept meanwhile, and then says a
    /// pause or sends.
    async fn fix_act(
        &self,
        gh: &Path,
        (task, seen): (&Task, &Seen),
        (kept, next, per_hour): (Option<&str>, Next, u32),
        (session, remarks): (Option<i64>, Vec<Remark>),
    ) -> Result<()> {
        match (next, session) {
            // Nothing to keep; and a send is never decided without a session.
            (Next::Same, _) | (Next::Send(..), None) => Ok(()),
            (Next::Keep(new), _) => self.fixes_swap(task.id, kept, &new).map(drop),
            (Next::Pause(new), _) => {
                // Said by the look that wins, once.
                let won = self.fixes_swap(task.id, kept, &new)?;
                let paused = won.then_some(PullChange::FixesPaused { per_hour });
                self.tell_news(task.id, &seen.pull, paused.into_iter().collect())
            }
            (Next::Send(due, new), Some(session)) => {
                let sending = self.sending(gh, task, seen, (due, remarks)).await;
                self.fix_send((task, seen), (kept, new), session, &sending)
            }
        }
    }

    /// Keeps `new`, if `kept` is still what the task kept, and then sends `sending` into
    /// `session`: only the look that wins sends, another Swarmed that won having sent it.
    ///
    /// A send that fails, its session closed or gone since or its agent not starting, stays
    /// kept as sent, so that it is not tried each round, which would read the logs again on a
    /// timer; but it is taken out of what the cap counts, and said once, as
    /// [`PullChange::FixNotSent`] with the error's words, in that session.
    fn fix_send(
        &self,
        (task, seen): (&Task, &Seen),
        (kept, new): (Option<&str>, FixState),
        session: i64,
        sending: &Sending,
    ) -> Result<()> {
        // Worked out before anything is kept: what fails here sends nothing and counts nothing.
        let place = self.fix_in(task, Some(session))?;
        let written = serde_json::to_string(&new)?;
        if !self
            .store()
            .pull_fixes_swap(task.id, kept, Some(&written))?
        {
            return Ok(());
        }
        let Err(error) = self.fix_deliver(session, seen, sending, &place) else {
            return Ok(());
        };
        let mut uncounted = new;
        // The send `next` counted is the last.
        uncounted.sent.pop();
        let uncounted = serde_json::to_string(&uncounted)?;
        // Another Swarmed that kept something else meanwhile keeps it.
        (self.store()).pull_fixes_swap(task.id, Some(&written), Some(&uncounted))?;
        let change = PullChange::FixNotSent {
            why: error.to_string(),
        };
        let event = AgentEvent::PullChanged {
            number: seen.pull.number,
            url: seen.pull.url.clone(),
            change: change.clone(),
        };
        // A session deleted since: said where news goes now, if anywhere.
        let said = self.live.note(&self.store, session, event);
        said.or_else(|_| self.tell_news(task.id, &seen.pull, vec![change]))
    }

    /// The reviews and comments of `seen`'s pull request made after `after` that may be sent,
    /// with the latest time of any it read.
    async fn remarks_heard(
        &self,
        gh: &Path,
        task: &Task,
        seen: &Seen,
        after: &str,
    ) -> Result<Heard> {
        let dir = &task.worktree_path;
        // GitHub says which are the user's own by itself; the login is a second way.
        let me = self.github_login(gh, dir).await.unwrap_or_default();
        let printed = remarks::ask(gh, dir, &seen.pull).await?;
        remarks::heard(&printed, after, &me)
    }

    /// What is sent of `due`, with `remarks`: the failed checks' logs and summaries read now,
    /// for at most [`MAX_LOGS`] of them each.
    async fn sending(
        &self,
        gh: &Path,
        task: &Task,
        seen: &Seen,
        (due, remarks): (Due, Vec<Remark>),
    ) -> Sending {
        let dir = &task.worktree_path;
        let failed = state::failed_checks(&seen.pull).into_iter();
        let mut checks: Vec<Check> = failed
            .filter(|check| due.checks.contains(&state::key(check)))
            .cloned()
            .collect();
        let pull_request = (seen.pull.number, seen.pull.url.as_str());
        // What could not be read is left out, and the rest is sent.
        crate::check_summaries::summaries_read(gh, dir, pull_request, &mut checks)
            .await
            .ok();
        let mut logs = Vec::with_capacity(MAX_LOGS);
        for check in checks.iter().take(MAX_LOGS) {
            logs.push(failed_log(gh, dir, check).await);
        }
        let logs = logs.into_iter().chain(std::iter::repeat(None));
        Sending {
            checks: checks.into_iter().zip(logs).collect(),
            conflicts: due.conflicts,
            remarks,
        }
    }

    /// Sends `sending` into session `id` through its queue: the agent is told it, asked to fix
    /// it in the worktree `place` says, and Swarmed's own line is recorded.
    fn fix_deliver(&self, id: i64, seen: &Seen, sending: &Sending, place: &FixIn) -> Result<()> {
        let fix = PullFix {
            number: seen.pull.number,
            url: seen.pull.url.clone(),
            checks: count(sending.checks.len()),
            conflicts: sending.conflicts,
            remarks: count(sending.remarks.len()),
        };
        let recorded = told::recorded(&fix);
        let origin = Origin {
            filled: Some(told::told(&seen.pull, &seen.head, sending, place)),
            pull_fix: Some(fix),
            ..Origin::default()
        };
        self.deliver_into(id, &recorded, origin).map(drop)
    }

    /// How sending a task's pull request news by itself stands: whether it paused at the cap,
    /// and how much it sent. None while the setting is off, and while nothing is kept for the
    /// task: before the house's first look at its pull request, and after a resume.
    pub fn task_pull_fixes(&self, project: &str, name: &str) -> Result<Option<PullFixes>> {
        let (_, task) = self.repo_task(project, name)?;
        let Some(per_hour) = self.fixes_per_hour()? else {
            return Ok(None);
        };
        let text = self.store().pull_fixes_text(task.id)?;
        let Some(kept) = text.as_deref().and_then(state::read) else {
            return Ok(None);
        };
        let (last_hour, last_sent_at) = state::sends(&kept, seconds_now());
        Ok(Some(PullFixes {
            paused: kept.paused_at.is_some(),
            per_hour,
            sent_last_hour: count(last_hour),
            last_sent_at,
        }))
    }

    /// Resumes sending a task's pull request news by itself, paused at the cap: what the task
    /// kept is forgotten, so the house's next look takes stock and what came during the pause
    /// is not sent. Said once, as [`PullChange::FixesResumed`], in the session news goes to.
    /// Nothing for a task that is not paused. Gives how it stands then.
    pub fn task_pull_resume(&self, project: &str, name: &str) -> Result<Option<PullFixes>> {
        let (_, task) = self.repo_task(project, name)?;
        let text = self.store().pull_fixes_text(task.id)?;
        let kept = text.as_deref().and_then(state::read);
        let paused = kept.is_some_and(|kept| kept.paused_at.is_some());
        let resumed = paused
            && self
                .store()
                .pull_fixes_swap(task.id, text.as_deref(), None)?;
        if resumed && let Some(seen) = self.pull_kept(task.id)? {
            self.tell_news(task.id, &seen.pull, vec![PullChange::FixesResumed])?;
        }
        self.task_pull_fixes(project, name)
    }
}
