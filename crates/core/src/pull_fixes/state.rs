//! What sending a task's pull request news by itself keeps with the task, and what a look at it
//! comes to: decided here without asking anything, so that it is tested on its own.
//!
//! The state is JSON in `tasks.pull_fixes`, its fields only added, never renamed. It replaces
//! the one it was decided from or nothing ([`Store::pull_fixes_swap`]), before anything is
//! sent: whichever process wins sends, and each piece of news goes once. One this version cannot
//! read counts as none, so the next look takes stock.
//!
//! A pause at the hour's cap lasts until the user resumes it. One that came of sending without
//! the user ([`FixState::without_you`]) is over once they write too
//! ([`FixState::waits_for_the_user`]), whatever is asked of the agent by then.

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::following::running;
use crate::pulls::{Check, CheckOutcome, Pull};
use crate::store::Store;

/// How long the cap counts sends over, in seconds.
pub(super) const HOUR: i64 = 60 * 60;

/// What is kept of a task's sending by itself. Kept as JSON with the task, so its fields are
/// only added, never renamed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct FixState {
    /// The pull request it is about, by its number.
    pub(crate) number: u64,
    /// The head commit `failed` is of.
    pub(crate) head: String,
    /// The failed checks sent on `head`, or taken stock of, each by [`key`].
    pub(crate) failed: Vec<String>,
    /// Whether the conflict with the base there is now was sent, or taken stock of: false
    /// again once it clears, so that a conflict after that is sent.
    pub(crate) conflicts: bool,
    /// Up to when reviews and comments were taken in, as GitHub writes a time: only what came
    /// later can be sent.
    pub(crate) heard: String,
    /// When each send the cap counts went, in seconds since 1970: those of the last hour, and
    /// while the agent is asked to push its fixes every one since the user last wrote
    /// ([`Found::counted_since`]).
    pub(crate) sent: Vec<i64>,
    /// When it paused at the cap, in seconds since 1970, if it did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) paused_at: Option<i64>,
    /// Whether it paused for what it sent without the user, the last hour's sends alone being
    /// fewer than the cap. Absent from what was kept before this.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) without_you: bool,
}

impl FixState {
    /// Since when it is paused for want of a message of the user's, in seconds since 1970: a
    /// message from then on ends that pause. None for a pause at the hour's cap, which a
    /// message does not end, and while it is not paused.
    pub(crate) fn waits_for_the_user(&self) -> Option<i64> {
        self.paused_at.filter(|_| self.without_you)
    }
}

/// A kept state; nothing for one this version cannot read, which the next look takes stock
/// in place of.
pub(crate) fn read(text: &str) -> Option<FixState> {
    serde_json::from_str(text).ok()
}

/// What a failed check is kept by: its workflow and name, or its name alone.
pub(crate) fn key(check: &Check) -> String {
    match &check.workflow {
        Some(workflow) => format!("{workflow} / {}", check.name),
        None => check.name.clone(),
    }
}

/// The checks of `pull` that failed, the first of each [`key`] only.
pub(crate) fn failed_checks(pull: &Pull) -> Vec<&Check> {
    let mut keys: Vec<String> = Vec::new();
    let mut failed = Vec::new();
    for check in (pull.checks.iter()).filter(|check| check.outcome == CheckOutcome::Failed) {
        let key = key(check);
        if !keys.contains(&key) {
            keys.push(key);
            failed.push(check);
        }
    }
    failed
}

/// What a look does before it asks GitHub anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Before {
    /// Takes stock and sends nothing: nothing was kept, or it was of another pull request.
    Stock(FixState),
    /// Paused at the cap: nothing, until that is over.
    Paused,
    /// Looks on from what was kept, asking for reviews and comments first if `remarks`: the
    /// pull request changed since they were taken in.
    Look {
        /// What was kept.
        old: FixState,
        /// Whether to ask for reviews and comments.
        remarks: bool,
    },
}

/// What a look at pull request `pull`, at commit `head` and changed last at `updated_at`, does
/// first, `old` being what was kept.
pub(crate) fn before(old: Option<FixState>, pull: &Pull, head: &str, updated_at: &str) -> Before {
    let Some(old) = old.filter(|old| old.number == pull.number) else {
        return Before::Stock(FixState {
            number: pull.number,
            head: head.to_string(),
            failed: failed_checks(pull).into_iter().map(key).collect(),
            conflicts: pull.conflicts,
            heard: updated_at.to_string(),
            sent: Vec::new(),
            paused_at: None,
            without_you: false,
        });
    };
    if old.paused_at.is_some() {
        return Before::Paused;
    }
    let remarks = updated_at > old.heard.as_str();
    Before::Look { old, remarks }
}

/// What a look found besides the pull request as kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    /// Up to when reviews and comments are taken in now.
    pub(crate) heard: String,
    /// How many reviews and comments came that are to be sent.
    pub(crate) remarks: usize,
    /// The time now, in seconds since 1970.
    pub(crate) now: i64,
    /// How many sends an hour the settings allow.
    pub(crate) per_hour: u32,
    /// The moment since which a send counts however old, in seconds since 1970, while the agent
    /// is asked to push its fixes: when the user last wrote, 0 if they never did. None while no
    /// push is asked for, when only the last hour's sends count, and while there is no send to
    /// count.
    pub(crate) counted_since: Option<i64>,
    /// Whether the task has an open session to send into.
    pub(crate) session: bool,
}

/// What is due to be sent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Due {
    /// The failed checks, each by [`key`].
    pub(crate) checks: Vec<String>,
    /// Whether the branch came to conflict with its base.
    pub(crate) conflicts: bool,
    /// How many reviews and comments.
    pub(crate) remarks: usize,
}

impl Due {
    fn is_empty(&self) -> bool {
        self.checks.is_empty() && !self.conflicts && self.remarks == 0
    }
}

/// What a look comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Next {
    /// Nothing changes.
    Same,
    /// This is kept, and nothing is sent: nothing is due, or there is no open session to send
    /// it into, and nothing is sent later for it.
    Keep(FixState),
    /// This is kept, paused at the cap: nothing else moves.
    Pause(FixState),
    /// What is due is sent, and this kept first, with the send counted.
    Send(Due, FixState),
}

/// What a look at `pull`, at commit `head`, comes to, `old` being what was kept and `found`
/// what else it found.
///
/// Failed checks are due once none of the head's checks runs, those not sent on that head
/// yet; a push starts them over. A conflict is due when it came, and again after it cleared.
/// Due news goes as one send, which the cap counts once; past the cap, it pauses instead.
///
/// What the cap counts are the last hour's sends, and every one after
/// [`Found::counted_since`]: a fix that is pushed runs the checks again, and one that fails each
/// time takes longer than an hour to reach the cap by the hour alone, so the two would go round
/// for good.
pub(crate) fn next(old: &FixState, pull: &Pull, head: &str, found: &Found) -> Next {
    let mut state = old.clone();
    state.heard.clone_from(&found.heard);
    let unanswered = |at: i64| found.counted_since.is_some_and(|since| at > since);
    (state.sent).retain(|at| in_last_hour(*at, found.now) || unanswered(*at));
    if state.head != head {
        state.head = head.to_string();
        state.failed.clear();
    }
    let mut due = Due {
        remarks: found.remarks,
        conflicts: pull.conflicts && !old.conflicts,
        ..Due::default()
    };
    state.conflicts = pull.conflicts;
    if !running(pull) {
        let keys = failed_checks(pull).into_iter().map(key);
        due.checks = keys.filter(|key| !state.failed.contains(key)).collect();
        state.failed.extend(due.checks.iter().cloned());
    }
    if due.is_empty() || !found.session {
        return if state == *old {
            Next::Same
        } else {
            Next::Keep(state)
        };
    }
    let cap = usize::try_from(found.per_hour).unwrap_or(usize::MAX);
    if state.sent.len() >= cap {
        let (last_hour, _) = sends(&state, found.now);
        return Next::Pause(FixState {
            sent: state.sent,
            paused_at: Some(found.now),
            without_you: last_hour < cap,
            ..old.clone()
        });
    }
    state.sent.push(found.now);
    Next::Send(due, state)
}

/// Whether a send at `at` went in the hour before `now`.
const fn in_last_hour(at: i64, now: i64) -> bool {
    now - at < HOUR
}

/// How many of `state`'s sends went in the hour before `now`, and when the last one went.
pub(crate) fn sends(state: &FixState, now: i64) -> (usize, Option<i64>) {
    let last_hour = (state.sent.iter().filter(|at| in_last_hour(**at, now))).count();
    (last_hour, state.sent.iter().copied().max())
}

impl Store {
    /// What sending a task's news by itself kept, as it is kept.
    pub(crate) fn pull_fixes_text(&self, task: i64) -> Result<Option<String>> {
        let sql = "SELECT pull_fixes FROM tasks WHERE id = ?1";
        let text = self.conn.query_row(sql, params![task], |row| row.get(0));
        Ok(text.optional()?.flatten())
    }

    /// Keeps `new` for a task if `old` is still what is kept, and says whether it was: what
    /// another Swarmed kept meanwhile is not written over, and whatever it decided it sends.
    pub(crate) fn pull_fixes_swap(
        &self,
        task: i64,
        old: Option<&str>,
        new: Option<&str>,
    ) -> Result<bool> {
        let sql = "UPDATE tasks SET pull_fixes = ?3 WHERE id = ?1 AND pull_fixes IS ?2";
        Ok(self.conn.execute(sql, params![task, old, new])? > 0)
    }

    /// Forgets what every task kept of sending by itself, while it is off: turned on again, it
    /// takes stock. Writes only when something is kept.
    pub(crate) fn pull_fixes_forget_all(&self) -> Result<()> {
        let sql = "SELECT EXISTS (SELECT 1 FROM tasks WHERE pull_fixes IS NOT NULL)";
        let kept: bool = self.conn.query_row(sql, [], |row| row.get(0))?;
        if kept {
            let sql = "UPDATE tasks SET pull_fixes = NULL WHERE pull_fixes IS NOT NULL";
            self.conn.execute(sql, [])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pulls::PullState;

    fn check(name: &str, outcome: CheckOutcome) -> Check {
        Check {
            name: name.to_string(),
            workflow: Some("CI".to_string()),
            outcome,
            url: None,
            required: None,
            summary: None,
        }
    }

    fn pull(checks: &[(&str, CheckOutcome)], conflicts: bool) -> Pull {
        Pull {
            number: 142,
            title: "fix: the login".to_string(),
            url: "https://github.com/o/r/pull/142".to_string(),
            state: PullState::Open,
            draft: false,
            review: None,
            checks: checks.iter().map(|(n, o)| check(n, *o)).collect(),
            conflicts,
            head: String::new(),
            base: "main".to_string(),
            auto_merge: None,
            merge_state: None,
            merged_at: None,
        }
    }

    const T0: &str = "2026-12-11T10:00:00Z";
    const T1: &str = "2026-12-11T10:05:00Z";
    const NOW: i64 = 1_800_000_000;

    fn found(heard: &str, remarks: usize) -> Found {
        Found {
            heard: heard.to_string(),
            remarks,
            now: NOW,
            per_hour: 3,
            counted_since: None,
            session: true,
        }
    }

    /// What a first look at `pull` keeps.
    fn stock(pull: &Pull) -> FixState {
        match before(None, pull, "a", T0) {
            Before::Stock(state) => state,
            other => panic!("a first look takes stock: {other:?}"),
        }
    }

    #[test]
    fn a_first_look_and_another_pull_request_take_stock_of_what_is_there() {
        use CheckOutcome::{Failed, Passed};
        let failing = pull(
            &[("Test", Failed), ("Lint", Passed), ("Test", Failed)],
            true,
        );
        let state = stock(&failing);
        assert_eq!(state.failed, ["CI / Test"]);
        assert!(state.conflicts);
        assert_eq!((state.heard.as_str(), state.sent.len()), (T0, 0));
        // Nothing new since: nothing to send, and nothing to ask.
        assert_eq!(
            before(Some(state.clone()), &failing, "a", T0),
            Before::Look {
                old: state.clone(),
                remarks: false
            }
        );
        assert_eq!(next(&state, &failing, "a", &found(T0, 0)), Next::Same);
        // Another pull request on the branch: stock again, paused or not.
        let mut other = failing.clone();
        other.number = 143;
        let paused = FixState {
            paused_at: Some(NOW),
            ..state
        };
        assert!(matches!(
            before(Some(paused.clone()), &other, "a", T0),
            Before::Stock(FixState { number: 143, .. })
        ));
        assert_eq!(before(Some(paused), &failing, "a", T1), Before::Paused);
        // Kept by a newer version in a way this one cannot read: as none.
        assert_eq!(read("{\"number\": \"x\"}"), None);
        assert_eq!(read("{}"), Some(FixState::default()));
    }

    #[test]
    fn failed_checks_wait_for_the_head_to_settle_go_once_and_again_after_a_push() {
        use CheckOutcome::{Failed, Passed, Running};
        let state = stock(&pull(&[("Test", Running), ("Lint", Running)], false));
        // One failed while the other runs: nothing yet.
        let half = pull(&[("Test", Failed), ("Lint", Running)], false);
        assert_eq!(next(&state, &half, "a", &found(T0, 0)), Next::Same);
        // Settled: both failed ones together, counted once.
        let both = pull(
            &[("Test", Failed), ("Lint", Failed), ("Docs", Passed)],
            false,
        );
        let Next::Send(due, state) = next(&state, &both, "a", &found(T0, 0)) else {
            panic!("sent");
        };
        assert_eq!(due.checks, ["CI / Test", "CI / Lint"]);
        assert_eq!((due.conflicts, due.remarks), (false, 0));
        assert_eq!(state.sent, [NOW]);
        // Read again: sent already.
        assert_eq!(next(&state, &both, "a", &found(T0, 0)), Next::Same);
        // A push that fails the same check again sends it again, once its checks settle.
        let pushed = pull(&[("Test", Failed), ("Lint", Running)], false);
        let Next::Keep(waiting) = next(&state, &pushed, "b", &found(T0, 0)) else {
            panic!("a push starts over");
        };
        assert_eq!(waiting.failed, Vec::<String>::new());
        let settled = pull(&[("Test", Failed), ("Lint", Passed)], false);
        let Next::Send(due, _) = next(&waiting, &settled, "b", &found(T0, 0)) else {
            panic!("sent");
        };
        assert_eq!(due.checks, ["CI / Test"]);
    }

    #[test]
    fn a_conflict_goes_once_and_again_after_it_cleared() {
        let state = stock(&pull(&[], false));
        let conflicting = pull(&[], true);
        let Next::Send(due, state) = next(&state, &conflicting, "a", &found(T0, 0)) else {
            panic!("sent");
        };
        assert!(due.conflicts && due.checks.is_empty());
        assert_eq!(next(&state, &conflicting, "a", &found(T0, 0)), Next::Same);
        let Next::Keep(cleared) = next(&state, &pull(&[], false), "a", &found(T0, 0)) else {
            panic!("kept");
        };
        assert!(!cleared.conflicts);
        assert!(matches!(
            next(&cleared, &conflicting, "a", &found(T0, 0)),
            Next::Send(
                Due {
                    conflicts: true,
                    ..
                },
                _
            )
        ));
    }

    #[test]
    fn reviews_and_comments_are_asked_for_once_the_pull_request_changed_and_heard_moves_on() {
        let quiet = pull(&[], false);
        let state = stock(&quiet);
        let Before::Look { remarks, .. } = before(Some(state.clone()), &quiet, "a", T1) else {
            panic!("looks on");
        };
        assert!(remarks, "changed since: asked for");
        // None of them to send: only `heard` moves on.
        let Next::Keep(moved) = next(&state, &quiet, "a", &found(T1, 0)) else {
            panic!("kept");
        };
        assert_eq!(moved.heard, T1);
        assert_eq!(moved.sent, Vec::<i64>::new());
        let Next::Send(due, sent) = next(&state, &quiet, "a", &found(T1, 2)) else {
            panic!("sent");
        };
        assert_eq!((due.remarks, sent.heard.as_str()), (2, T1));
    }

    #[test]
    fn without_an_open_session_nothing_is_sent_counted_or_kept_for_later() {
        let state = stock(&pull(&[], false));
        let nowhere = Found {
            session: false,
            ..found(T1, 1)
        };
        let Next::Keep(kept) = next(&state, &pull(&[], true), "a", &nowhere) else {
            panic!("kept");
        };
        assert!(kept.conflicts && kept.sent.is_empty());
        assert_eq!(kept.heard, T1);
        assert_eq!(
            next(&kept, &pull(&[], true), "a", &found(T1, 0)),
            Next::Same
        );
    }

    #[test]
    fn past_the_cap_it_pauses_and_nothing_else_moves_and_an_hour_later_counts_again() {
        let state = FixState {
            sent: vec![NOW - HOUR, NOW - 600, NOW - 300, NOW - 60],
            ..stock(&pull(&[], false))
        };
        let Next::Pause(paused) = next(&state, &pull(&[], true), "a", &found(T1, 1)) else {
            panic!("paused");
        };
        assert_eq!(paused.paused_at, Some(NOW));
        assert_eq!(paused.sent, [NOW - 600, NOW - 300, NOW - 60]);
        assert!(!paused.conflicts, "nothing else moves");
        assert_eq!(paused.heard, T0);
        assert_eq!(sends(&paused, NOW), (3, Some(NOW - 60)));
        // With room left, it is sent.
        let roomier = Found {
            per_hour: 4,
            ..found(T1, 1)
        };
        let Next::Send(_, sent) = next(&state, &pull(&[], true), "a", &roomier) else {
            panic!("sent");
        };
        assert_eq!(sent.sent.len(), 4);
        assert_eq!(sends(&FixState::default(), NOW), (0, None));
    }

    /// Looks at a check that fails anew on a head of its own `rounds` times, `apart` seconds
    /// between them, the first at [`NOW`], three sends an hour allowed; `counted_since` says at
    /// a time what the cap counts from. How many sends each look counted with its own, and the
    /// pause that ended them, if one did.
    fn rounds(
        rounds: i64,
        apart: i64,
        counted_since: impl Fn(i64) -> Option<i64>,
    ) -> (Vec<usize>, Option<FixState>) {
        let failing = pull(&[("Test", CheckOutcome::Failed)], false);
        let mut state = stock(&pull(&[], false));
        let mut counted = Vec::new();
        for round in 0..rounds {
            let now = NOW + round * apart;
            let found = Found {
                now,
                counted_since: counted_since(now),
                ..found(T0, 0)
            };
            state = match next(&state, &failing, &format!("head {round}"), &found) {
                Next::Send(_, kept) => kept,
                Next::Pause(paused) => return (counted, Some(paused)),
                other => panic!("a new head that failed is sent or pauses: {other:?}"),
            };
            counted.push(state.sent.len());
        }
        (counted, None)
    }

    const MINUTES: i64 = 60;

    #[test]
    fn rounds_too_slow_for_the_hours_cap_go_on_while_no_push_is_asked_for() {
        let (counted, paused) = rounds(12, 25 * MINUTES, |_| None);
        assert_eq!(counted.len(), 12);
        assert_eq!(paused, None);
    }

    #[test]
    fn with_a_push_asked_for_slow_rounds_pause_at_the_cap_and_say_it_was_without_the_user() {
        // The user never wrote, or did so before the first send.
        for wrote in [0, NOW - 5] {
            let (counted, paused) = rounds(12, 25 * MINUTES, |_| Some(wrote));
            assert_eq!(counted, [1, 2, 3]);
            let paused = paused.expect("the fourth pauses");
            assert!(paused.without_you);
            assert_eq!(paused.sent.len(), 3);
            assert_eq!(paused.paused_at, Some(NOW + 75 * MINUTES));
            let kept = serde_json::to_string(&paused).expect("writes");
            assert_eq!(read(&kept), Some(paused));
        }
    }

    #[test]
    fn a_message_of_the_users_between_starts_the_count_again() {
        // Written a minute after the third send, at 50 minutes.
        let wrote = NOW + 51 * MINUTES;
        let since = |now| Some(if now > wrote { wrote } else { 0 });
        let (counted, paused) = rounds(12, 25 * MINUTES, since);
        // At 75 and 100 minutes the last hour's two still count, and later only what came after
        // the message: 75, 100 and 125 minutes, so 150 pauses.
        assert_eq!(counted, [1, 2, 3, 3, 3, 3]);
        assert!(paused.is_some_and(|paused| paused.without_you));
    }

    #[test]
    fn a_send_in_the_very_second_the_user_wrote_is_not_counted() {
        // The first send, once it is older than the hour.
        let (counted, paused) = rounds(5, 25 * MINUTES, |_| Some(NOW));
        assert_eq!(counted, [1, 2, 3, 3]);
        assert!(paused.is_some_and(|paused| paused.without_you));
    }

    #[test]
    fn reaching_the_cap_within_the_hour_pauses_as_ever_whether_or_not_a_push_is_asked_for() {
        for since in [None, Some(0)] {
            let (counted, paused) = rounds(12, 10 * MINUTES, |_| since);
            assert_eq!(counted, [1, 2, 3]);
            let paused = paused.expect("the fourth pauses");
            assert!(!paused.without_you, "{since:?}");
            let kept = serde_json::to_string(&paused).expect("writes");
            assert!(!kept.contains("without_you"), "{kept}");
        }
    }

    #[test]
    fn only_a_pause_that_came_of_sending_without_the_user_waits_for_them() {
        let paused = |paused_at, without_you| FixState {
            paused_at,
            without_you,
            ..FixState::default()
        };
        assert_eq!(paused(Some(NOW), true).waits_for_the_user(), Some(NOW));
        assert_eq!(paused(Some(NOW), false).waits_for_the_user(), None);
        assert_eq!(paused(None, false).waits_for_the_user(), None);
    }

    #[test]
    fn a_state_kept_before_it_said_why_it_paused_is_read_as_paused_within_the_hour() {
        let kept = r#"{"number": 142, "head": "a", "failed": ["CI / Test"], "conflicts": false,
            "heard": "2026-12-11T10:00:00Z", "sent": [1, 2, 3], "paused_at": 4}"#;
        let state = read(kept).expect("an older state is read");
        assert_eq!((state.paused_at, state.without_you), (Some(4), false));
    }
}
