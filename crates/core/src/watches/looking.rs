//! A look of a watch: due, looked at before anything is asked, `gh` asked, what is new sorted
//! from what is passed over, what it saw taken, and each new item started within the limits.
//!
//! - **Due** about every [`LOOK_EVERY`] after the last look; after `gh` failed, later, doubling
//!   as `following.rs` waits ([`pull_wait`]), never sooner than the usual pace. A watch never
//!   looked at, just made or resumed, is due at once, and its look takes stock.
//! - **Its place first**, as a schedule's (`schedules/sending.rs`): one closed or gone pauses
//!   it, once, before `gh` is asked; a task another Swarmed sets up leaves it for a later
//!   round.
//! - **Passed over:** an issue or a pull request closed already, a pull request of the user's
//!   when it leaves those out, and a failed run on a branch some task's worktree is on. What
//!   it saw last moves past them all the same. So does what a full page of new items leaves
//!   out: more may have appeared than one look reads, which its line says, and which is kept
//!   once among what it started, counting toward no limit.
//! - **A take that lost** to another Swarmed, a pause or an edit still moves the pace on, so
//!   that the watch is not asked about again at the next round.
//! - **Started one by one**, the oldest first, each counted against its limit for the last
//!   hour as it starts: past the limit the watch pauses, once, and what is left is not
//!   started. A new task while the repository has no room for one more stack, counting the
//!   tasks this look started, is passed over, kept as not started and said in the look's line.

use std::fmt::Write as _;
use std::sync::Arc;
use std::time::Duration;

use super::filling::filled;
use super::items::{self, Item, LISTED, Mark};
use super::rows::{Kept, Taken, Taking};
use super::{LOOK_EVERY, Watch, WatchFor, WatchRun, Watched, WatchedKind};
use crate::account_usage::seconds_now;
use crate::agent::AgentEvent;
use crate::agent_setup::find_program;
use crate::error::Result;
use crate::merging::gh_words;
use crate::pulls::{GhFailed, ask_gh};
use crate::schedules::{Blocked, NewTaskPlan, Pause, Ran, Went, lowered};
use crate::sessions::{Origin, SessionOptions};
use crate::{Core, RunKind, ScheduleTarget, lock, pull_wait};

/// What a look that found `gh` missing says.
const NO_GH: &str = "the GitHub CLI `gh` is not installed: https://cli.github.com";

/// What a look says when `gh` would not say who the user is.
const NO_LOGIN: &str = "`gh` did not say who you are on GitHub: run `gh auth status`";

/// How a look that took stock went.
const TOOK_STOCK: &str = "Took stock: what is there now starts nothing";

/// How a look that found nothing new went.
const NOTHING_NEW: &str = "Nothing new";

/// How many of a look's items its line names; the rest are counted.
const LOOK_NAMES: usize = 3;

/// The most characters of a title kept with what it started.
const TITLE_CHARS: usize = 200;

/// One hour, in seconds: the window a watch's limit counts runs in.
const HOUR: i64 = 3600;

/// How long a watch waits after a look, `failing` looks in a row having failed.
fn wait_after(failing: u32) -> Duration {
    if failing == 0 {
        LOOK_EVERY
    } else {
        pull_wait(None, failing).max(LOOK_EVERY)
    }
}

/// Whether `kept` is to be looked at at `now`.
fn is_due(kept: &Kept, now: i64) -> bool {
    if kept.watch.paused.is_some() {
        return false;
    }
    let Some(at) = kept.watch.looked_at else {
        return true;
    };
    let wait = i64::try_from(wait_after(kept.failing).as_secs()).unwrap_or(i64::MAX);
    now >= at.saturating_add(wait)
}

/// Why `gh` said no, in words for the look's line.
fn gh_said(said: &str) -> String {
    if said.contains("gh auth login") {
        return "`gh` is not signed in: run `gh auth login`".to_string();
    }
    let words = gh_words(said);
    if words.is_empty() {
        "`gh` gave no answer".to_string()
    } else {
        words
    }
}

/// `text` with its first letter in upper case.
fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// What a look read: its items, as a watch takes them, and of the page `gh` gave, before
/// any was left out, how many items it held and the oldest one's mark.
#[derive(Debug, Default)]
struct Listing {
    items: Vec<Item>,
    listed: usize,
    oldest: Option<Mark>,
}

/// What a look saw, sorted.
#[derive(Debug, Default)]
struct Sorted {
    /// What starts, the oldest first.
    new: Vec<Item>,
    /// How many failed runs on tasks' branches were passed over.
    passed: usize,
    /// What the watch saw last, once this look is taken.
    now_seen: Mark,
    /// Whether this look only takes stock.
    stock: bool,
    /// Whether every item of a full page was new: more may have appeared than one look reads,
    /// and those were passed over.
    full: bool,
}

/// What is said, and kept, when more appeared since the last look than one look reads.
fn more_than_listed() -> String {
    format!("Passed over: more appeared since the last look than one look lists ({LISTED})")
}

/// What is kept of an item refused for the repository's stacks.
const NO_ROOM: &str = "Not started: the repository runs as many stacks as it may";

impl Sorted {
    /// How the look went, before anything is started.
    fn said(&self) -> String {
        if self.stock {
            return TOOK_STOCK.to_string();
        }
        let mut said = NOTHING_NEW.to_string();
        if self.passed > 0 {
            // Writing to a `String` cannot fail.
            write!(
                said,
                "; {} failed run(s) on tasks' branches passed over",
                self.passed
            )
            .ok();
        }
        if self.full {
            write!(said, "; {}", lowered(&more_than_listed())).ok();
        }
        said
    }
}

/// One look's starting: the watch, what its take holds, and the tasks it started so far,
/// which count toward the repository's stacks before their setups are under way.
struct Starting<'a> {
    id: i64,
    taken: &'a Taken,
    tasks: Vec<i64>,
}

/// How starting one item went.
enum Outcome {
    /// It went, as said.
    Went(String),
    /// It was not started, why.
    Refused(String),
    /// It could not go, and the watch paused, why.
    Paused(String),
}

impl Outcome {
    /// What the look's line says of it, for the item said as `item`, and whether the items
    /// after it are left: the watch paused.
    fn said(&self, item: &str) -> (String, bool) {
        match self {
            Self::Went(went) => (format!("{item}: {}", lowered(went)), false),
            Self::Refused(why) => (format!("{item}: not started: {why}"), false),
            Self::Paused(why) => (format!("{item}: not sent: {why}"), true),
        }
    }
}

/// What the look's line says of `item` and the `more` items after it, left as the watch
/// paused at its limit for `why`.
fn left_at_limit(item: &str, more: usize, why: &str) -> String {
    let items = if more == 0 {
        item.to_string()
    } else {
        format!("{item} and {more} more")
    };
    format!("{items}: not started: {}", lowered(why))
}

/// The name and the title of a task or a session started for `item`, made of its number
/// only: never of what anyone wrote on GitHub.
fn named(item: &Item) -> (String, String) {
    let n = item.number;
    match item.kind {
        WatchedKind::Run => (format!("failed-run-{n}"), format!("Failed run {n}")),
        WatchedKind::Issue => (format!("issue-{n}"), format!("Issue #{n}")),
        WatchedKind::Pull => (format!("pull-{n}"), format!("Pull request #{n}")),
        WatchedKind::Other => (format!("watched-{n}"), format!("Item {n}")),
    }
}

/// What a message watch `watch` sends for `item` is recorded with.
fn watched_of(watch: i64, item: &Item) -> Watched {
    Watched {
        watch,
        kind: item.kind,
        number: item.number,
        url: item.url.clone(),
        title: item.title.chars().take(TITLE_CHARS).collect(),
    }
}

/// What is kept of what starting `item` came to: `went`, now, with no session or task.
fn run_of(item: &Item, went: &Ran) -> WatchRun {
    WatchRun {
        at: seconds_now(),
        kind: item.kind,
        number: item.number,
        title: item.title.chars().take(TITLE_CHARS).collect(),
        url: item.url.clone(),
        went: went.said.clone(),
        went_kind: went.kind,
        session_id: None,
        task_id: None,
    }
}

/// The look's line: how it went before anything started, then what each item came to, the
/// first few by name.
fn look_said(before: &str, outcomes: &[String]) -> String {
    if outcomes.is_empty() {
        return before.to_string();
    }
    let mut said = outcomes
        .iter()
        .take(LOOK_NAMES)
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    if outcomes.len() > LOOK_NAMES {
        // Writing to a `String` cannot fail.
        write!(said, "; and {} more", outcomes.len() - LOOK_NAMES).ok();
    }
    if before.starts_with(NOTHING_NEW) && before != NOTHING_NEW {
        let passed = before
            .trim_start_matches(NOTHING_NEW)
            .trim_start_matches("; ");
        write!(said, "; {passed}").ok();
    }
    said
}

impl Core {
    /// Looks at every watch that is due, if this is the Swarmed that keeps house, and says
    /// which it looked at: what is new on GitHub since each looked last starts its prompt.
    /// A watch whose task another Swarmed sets up is left for a later round. Must be called
    /// from within a tokio runtime.
    pub async fn watches_due(self: &Arc<Self>) -> Result<Vec<i64>> {
        if lock(&self.house).is_none() {
            return Ok(Vec::new());
        }
        let now = seconds_now();
        let read = self.store().watches_read()?;
        let mut looked = Vec::new();
        for kept in read.into_iter().filter(|kept| is_due(kept, now)) {
            let id = kept.watch.id;
            let did = self.watch_look(kept, now).await?;
            looked.extend(did.then_some(id));
        }
        Ok(looked)
    }

    /// Looks at `kept` at `now`, and says whether it did: one whose task another Swarmed
    /// sets up did not.
    async fn watch_look(self: &Arc<Self>, kept: Kept, now: i64) -> Result<bool> {
        let watch = &kept.watch;
        match self.blocked(&watch.target) {
            Blocked::Waits => return Ok(false),
            Blocked::Pause(pause) => {
                self.watch_paused_for(watch.id, &pause)?;
                return Ok(true);
            }
            Blocked::No => {}
        }
        let listing = match self.watch_read(watch).await {
            Ok(listing) => listing,
            Err(why) => {
                let look = format!("Could not look: {why}");
                self.store().watch_look_failed(watch.id, now, &look)?;
                self.watches_changed();
                return Ok(true);
            }
        };
        let sorted = self.sorted(watch, kept.seen, listing).await;
        let before = sorted.said();
        let taking = Taking {
            project_id: watch.project_id,
            seen: kept.seen,
            looks_for: &kept.looks_for_raw,
            now_seen: sorted.now_seen,
            at: now,
            look: &before,
        };
        let taken = self.store().watch_take(watch.id, &taking)?;
        match taken {
            Some(taken) => self.watch_took(watch, &taken, &sorted, &before).await?,
            // Another Swarmed, a pause or an edit came first: the pace moves on all the same.
            None => self
                .store()
                .watch_look_lost(watch.id, watch.looked_at, now)?,
        }
        self.watches_changed();
        Ok(true)
    }

    /// Starts what `sorted` holds as new as `watch`'s look took it, keeps that more appeared
    /// than one look reads if it did, and writes how the look went, `before` saying how it
    /// went before anything started.
    async fn watch_took(
        self: &Arc<Self>,
        watch: &Watch,
        taken: &Taken,
        sorted: &Sorted,
        before: &str,
    ) -> Result<()> {
        if sorted.full {
            let run = WatchRun {
                at: seconds_now(),
                kind: watch.looks_for.kind(),
                number: 0,
                title: String::new(),
                url: String::new(),
                went: more_than_listed(),
                went_kind: RunKind::PassedOver,
                session_id: None,
                task_id: None,
            };
            self.store().watch_ran(watch.id, &run, false)?;
        }
        let outcomes = self.watch_start_all(watch.id, taken, &sorted.new).await?;
        if outcomes.is_empty() {
            return Ok(());
        }
        self.store()
            .watch_looked(watch.id, &look_said(before, &outcomes))
    }

    /// What `watch` finds on GitHub now, the oldest first, with how full the page was, or why
    /// `gh` could not say.
    async fn watch_read(&self, watch: &Watch) -> std::result::Result<Listing, String> {
        let gh = find_program("gh", &self.tool_dirs).ok_or_else(|| NO_GH.to_string())?;
        let project = self.store().project_by_id(watch.project_id);
        let project = project.ok().flatten().ok_or("its repository is gone")?;
        let repo = project.repo().map_err(|error| error.to_string())?;
        let args = items::list_args(&watch.looks_for);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let printed = ask_gh(&gh, repo, &args).await;
        let printed = printed.map_err(|GhFailed(said)| gh_said(&said))?;
        let mut found = items::parsed(&watch.looks_for, &printed)
            .map_err(|error| format!("`gh` answered what Swarmed cannot read: {error}"))?;
        let listed = found.len();
        let oldest = found.first().map(|item| item.mark);
        if matches!(watch.looks_for, WatchFor::Pulls { not_mine: true }) {
            let me = self.github_login(&gh, repo).await;
            let me = me.ok_or_else(|| NO_LOGIN.to_string())?;
            found.retain(|item| !item.author.eq_ignore_ascii_case(&me));
        }
        Ok(Listing {
            items: found,
            listed,
            oldest,
        })
    }

    /// What of `listing` is new for `watch`, which saw `seen` last, and what it saw last once
    /// they are taken. With nothing seen yet, the look takes stock and nothing is new.
    async fn sorted(&self, watch: &Watch, seen: Option<Mark>, listing: Listing) -> Sorted {
        let Listing {
            items,
            listed,
            oldest,
        } = listing;
        let latest = items.iter().map(|item| item.mark).max();
        let now_seen = latest.into_iter().chain(seen).max().unwrap_or_default();
        let Some(seen) = seen else {
            return Sorted {
                now_seen,
                stock: true,
                ..Sorted::default()
            };
        };
        let fresh: Vec<Item> = items
            .into_iter()
            .filter(|item| item.mark > seen && item.open)
            .collect();
        let branches = match watch.looks_for {
            WatchFor::FailedRuns { .. } if !fresh.is_empty() => {
                self.tasks_branches(watch.project_id).await
            }
            _ => Vec::new(),
        };
        let on_task = |item: &Item| branches.iter().any(|(_, branch)| *branch == item.branch);
        let (passed, new): (Vec<Item>, Vec<Item>) = fresh
            .into_iter()
            .partition(|item| item.kind == WatchedKind::Run && on_task(item));
        Sorted {
            new,
            passed: passed.len(),
            now_seen,
            stock: false,
            full: listed >= LISTED && oldest.is_some_and(|oldest| oldest > seen),
        }
    }

    /// Starts each of `new`, the oldest first, as watch `id`'s run `taken` says, within its
    /// limit for the hour; says what each came to.
    async fn watch_start_all(
        self: &Arc<Self>,
        id: i64,
        taken: &Taken,
        new: &[Item],
    ) -> Result<Vec<String>> {
        let mut starting = Starting {
            id,
            taken,
            tasks: Vec::new(),
        };
        let mut outcomes = Vec::new();
        let mut going = new.iter().enumerate();
        let mut stopped = false;
        while let (false, Some((at, item))) = (stopped, going.next()) {
            let more = new.len() - at - 1;
            let (said, stop) = self.watch_start_counted(&mut starting, item, more).await?;
            outcomes.push(said);
            stopped = stop;
        }
        Ok(outcomes)
    }

    /// Starts `item`, unless the watch started as many runs in the last hour as it may, which
    /// pauses it instead, leaving `item` and the `more` after it; says what came of it, and
    /// whether what is after it is left.
    async fn watch_start_counted(
        self: &Arc<Self>,
        starting: &mut Starting<'_>,
        item: &Item,
        more: usize,
    ) -> Result<(String, bool)> {
        let (id, per_hour) = (starting.id, starting.taken.per_hour);
        let said = capitalised(&item.kind.said(item.number));
        let since = seconds_now() - HOUR;
        if self.store().watch_runs_since(id, since)? >= per_hour {
            let pause = Pause::at_limit(per_hour);
            self.watch_paused_for(id, &pause)?;
            return Ok((left_at_limit(&said, more, &pause.why), true));
        }
        let outcome = self.watch_start(starting, item).await?;
        Ok(outcome.said(&said))
    }

    /// Starts the watch's prompt for `item` where its take sends it, and keeps the run. A new
    /// task while the repository has no room for one more stack is not started, and kept as
    /// such, not counted toward the limit.
    async fn watch_start(
        self: &Arc<Self>,
        starting: &mut Starting<'_>,
        item: &Item,
    ) -> Result<Outcome> {
        let (id, taken) = (starting.id, starting.taken);
        let (name, title) = named(item);
        let (branch, more) = self.pull_branch(taken, item).await;
        let origin = Origin {
            watched: Some(watched_of(id, item)),
            filled: Some(filled(&taken.prompt, item, id, more)),
            ..Origin::default()
        };
        let prompt = taken.prompt.as_str();
        if let ScheduleTarget::NewTask { project_id, .. } = &taken.target
            && let Err(error) = self.room_for_a_task(*project_id, &starting.tasks)
        {
            let refused = Ran::new(RunKind::NoRoom, NO_ROOM);
            self.store().watch_ran(id, &run_of(item, &refused), false)?;
            return Ok(Outcome::Refused(error.to_string()));
        }
        let went = match &taken.target {
            ScheduleTarget::Session { session_id } => {
                self.deliver_into(*session_id, prompt, origin)
            }
            ScheduleTarget::NewSession { task_id, start } => {
                let options = SessionOptions {
                    title: Some(title),
                    ..start.options()
                };
                self.deliver_new_session((*task_id, &options), prompt, origin)
            }
            ScheduleTarget::NewTask {
                project_id, start, ..
            } => {
                let plan = NewTaskPlan {
                    named: Some((name, title)),
                    issue: (item.kind == WatchedKind::Issue).then_some(item.number),
                    existing_branch: branch.as_deref(),
                    ..NewTaskPlan::default()
                };
                let delivered = self.deliver_new_task((*project_id, start), plan, prompt, origin);
                delivered.await
            }
        };
        starting
            .tasks
            .extend(went.as_ref().ok().and_then(Went::task));
        self.watch_ran(id, item, &went)
    }

    /// Keeps what starting `item` for watch `id` came to, pausing the watch when its new
    /// session could not start.
    fn watch_ran(&self, id: i64, item: &Item, went: &Result<Went>) -> Result<Outcome> {
        let (ran, session, task) = match went {
            Ok(went) => (went.ran(None), went.session(), went.task()),
            Err(error) => (Ran::failed(error), None, None),
        };
        let run = WatchRun {
            session_id: session,
            task_id: task,
            ..run_of(item, &ran)
        };
        self.store().watch_ran(id, &run, true)?;
        if let Ok(Went::Paused(pause)) = went {
            self.watch_paused_for(id, pause)?;
            return Ok(Outcome::Paused(lowered(&pause.why)));
        }
        Ok(Outcome::Went(ran.said))
    }

    /// The pull request branch a new task for `item` checks out, and what its prompt says
    /// when it starts from the base instead. Only for a new task for a pull request: its
    /// branch when that is in this repository and no task is on it.
    async fn pull_branch(
        &self,
        taken: &Taken,
        item: &Item,
    ) -> (Option<String>, Option<&'static str>) {
        let ScheduleTarget::NewTask { project_id, .. } = &taken.target else {
            return (None, None);
        };
        if item.kind != WatchedKind::Pull {
            return (None, None);
        }
        let taken_by_task = self
            .tasks_branches(*project_id)
            .await
            .iter()
            .any(|(_, branch)| *branch == item.branch);
        if item.elsewhere || item.branch.is_empty() || taken_by_task {
            let more = "This task starts from the repository's base branch, not the pull \
                        request's: `gh pr checkout` with its number takes that branch.";
            return (None, Some(more));
        }
        (Some(item.branch.clone()), None)
    }

    /// Pauses watch `id` as `pause` says, telling the user once: when this is the pause that
    /// paused it.
    fn watch_paused_for(&self, id: i64, pause: &Pause) -> Result<()> {
        if self.store().watch_pause_if_running(id, pause)? {
            self.live.publish_apart(AgentEvent::WatchPaused {
                watch: id,
                why: pause.why.clone(),
                kind: pause.kind,
            });
        }
        self.watches_changed();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_watch_waits_longer_while_gh_fails() {
        assert_eq!(wait_after(0), LOOK_EVERY);
        assert_eq!(
            wait_after(1),
            LOOK_EVERY,
            "never sooner than the usual pace"
        );
        assert_eq!(wait_after(5), Duration::from_mins(8));
        assert_eq!(wait_after(40), crate::MAX_BACKOFF);
    }

    #[test]
    fn gh_signed_out_is_said_in_words() {
        let said = "To get started with GitHub CLI, please run:  gh auth login\n\
                    Alternatively, populate the GH_TOKEN environment variable.";
        assert_eq!(gh_said(said), "`gh` is not signed in: run `gh auth login`");
        assert_eq!(gh_said("X no git remotes found"), "no git remotes found");
        assert_eq!(gh_said(""), "`gh` gave no answer");
    }

    #[test]
    fn a_look_names_its_first_items_and_counts_the_rest() {
        let outcomes: Vec<String> = (1..=5).map(|n| format!("Issue #{n}: sent")).collect();
        assert_eq!(
            look_said(NOTHING_NEW, &outcomes),
            "Issue #1: sent; Issue #2: sent; Issue #3: sent; and 2 more"
        );
        let passed = "Nothing new; 2 failed run(s) on tasks' branches passed over";
        assert_eq!(
            look_said(passed, &outcomes[..1]),
            "Issue #1: sent; 2 failed run(s) on tasks' branches passed over"
        );
        assert_eq!(look_said(TOOK_STOCK, &[]), TOOK_STOCK);
        // What is kept of what a look started says its kind in its words too.
        assert_eq!(RunKind::of_words(NO_ROOM), RunKind::NoRoom);
        assert_eq!(RunKind::of_words(&more_than_listed()), RunKind::PassedOver);
        assert_eq!(
            named(&Item::issue_for_tests(12, "Loops", "", "")).0,
            "issue-12"
        );
    }
}
