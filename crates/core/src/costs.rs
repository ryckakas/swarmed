//! What the agents say their work has cost, summed by day and by task.
//!
//! An agent reports a running total at the end of each turn. Claude Code's is the
//! conversation's: it keeps it when the session is resumed, and says `init` again with every
//! turn, so neither starts it over. What a turn cost is therefore the step from the total
//! before it. A total lower than the one before means one that started from nothing, after
//! `/clear` or an agent that counts per run, and counts whole. The figures are the agents' own,
//! at API prices: on a subscription they say what the work would have cost, not what was paid.
//!
//! A turn whose agent did not say what it cost (`TurnDone` without a cost: Codex, Cursor,
//! Antigravity, Grok Build on a route that prices nothing) is left out of the sums, and counted
//! apart, so that a front end can say how much of the work a figure covers rather than show a
//! cost of nothing ([`Coverage`]). It leaves the total before it as it was: the next turn's
//! step is from the last total said.
//!
//! A conversation started outside Swarmed and taken in (`outside.rs`) comes with the total it
//! had then ([`AgentEvent::TakenIn`]'s `cost_before`), which its agent goes on from: that is
//! where the session's first step starts, and nothing it spent. Its earlier turns said no cost,
//! and count apart.

use rusqlite::params;
use serde::Serialize;

use crate::agent::AgentEvent;
use crate::{Core, Result};

/// How many tasks are listed, the most expensive first.
const LISTED_TASKS: usize = 12;
/// How many days the daily figures go back.
const LISTED_DAYS: usize = 14;

/// What one task's sessions have cost.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TaskCost {
    /// The task's project.
    pub project: String,
    /// The task.
    pub task: String,
    /// In US dollars.
    pub usd: f64,
}

/// What was spent on one day.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DayCost {
    /// The day, as `YYYY-MM-DD` in local time.
    pub day: String,
    /// In US dollars.
    pub usd: f64,
}

/// How many turns ended, and how many of them said what they cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Coverage {
    /// Every turn that ended.
    pub turns: u32,
    /// Those whose agent said what they cost, nothing included.
    pub priced: u32,
}

impl Coverage {
    /// Counts one more turn, priced or not.
    pub fn count(&mut self, priced: bool) {
        self.turns += 1;
        self.priced += u32::from(priced);
    }
}

/// How much of the work the sums of [`Costs`] cover, span by span.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct CostCoverage {
    /// Today, in local time.
    pub today: Coverage,
    /// The last seven days, today included.
    pub week: Coverage,
    /// Since Swarmed started keeping conversations.
    pub total: Coverage,
}

/// What the agents report their work has cost, in US dollars at API prices.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Costs {
    /// Today, in local time.
    pub today: f64,
    /// The last seven days, today included.
    pub week: f64,
    /// Since Swarmed started keeping conversations.
    pub total: f64,
    /// The most expensive tasks, the most expensive first.
    pub tasks: Vec<TaskCost>,
    /// The last days on which something was spent, the newest first.
    pub days: Vec<DayCost>,
    /// How many turns `today`, `week` and `total` cover, of how many.
    pub coverage: CostCoverage,
}

/// One stored event that matters here, in the order it was stored.
struct Reported {
    session: i64,
    day: String,
    project: String,
    task: String,
    /// The running total the agent reported at the end of a turn; `None` where it said none.
    total: Option<f64>,
    /// Whether `total` is where the session starts from rather than the end of a turn: the
    /// total a conversation taken in had before ([`AgentEvent::TakenIn`]), which is no turn.
    before: bool,
}

/// One turn's cost: where and when it was spent.
struct Spent {
    day: String,
    project: String,
    task: String,
    /// `None` where the agent did not say.
    usd: Option<f64>,
}

/// What each turn cost: the step from the total the session reported before it.
fn spent(reported: Vec<Reported>) -> Vec<Spent> {
    let mut before: std::collections::HashMap<i64, f64> = std::collections::HashMap::new();
    let mut steps = Vec::new();
    for event in reported {
        if event.before {
            before.extend(event.total.map(|total| (event.session, total)));
            continue;
        }
        let usd = event.total.map(|total| {
            let last = before.insert(event.session, total).unwrap_or(0.0);
            step(last, total)
        });
        steps.push(Spent {
            day: event.day,
            project: event.project,
            task: event.task,
            usd,
        });
    }
    steps
}

/// What a turn cost, given the session's total before it and the one it ended with. A total
/// below the last one started from nothing: it counts whole.
fn step(last: f64, total: f64) -> f64 {
    if total >= last { total - last } else { total }
}

/// The steps summed up, with `today` and the day seven days back as `YYYY-MM-DD`. Only a step
/// that cost something lists its day and task.
fn summed(steps: &[Spent], today: &str, week_start: &str) -> Costs {
    let mut costs = Costs::default();
    for step in steps {
        let covered = &mut costs.coverage;
        add_up(&mut costs.total, &mut covered.total, step.usd);
        if step.day.as_str() == today {
            add_up(&mut costs.today, &mut covered.today, step.usd);
        }
        if step.day.as_str() >= week_start {
            add_up(&mut costs.week, &mut covered.week, step.usd);
        }
        let Some(usd) = step.usd.filter(|usd| *usd > 0.0) else {
            continue;
        };
        add_to(
            &mut costs.days,
            step,
            |day| day.day == step.day,
            || DayCost {
                day: step.day.clone(),
                usd: 0.0,
            },
        )
        .usd += usd;
        add_to(
            &mut costs.tasks,
            step,
            |task| task.project == step.project && task.task == step.task,
            || TaskCost {
                project: step.project.clone(),
                task: step.task.clone(),
                usd: 0.0,
            },
        )
        .usd += usd;
    }
    costs.days.sort_by(|a, b| b.day.cmp(&a.day));
    costs.days.truncate(LISTED_DAYS);
    costs.tasks.sort_by(|a, b| b.usd.total_cmp(&a.usd));
    costs.tasks.truncate(LISTED_TASKS);
    costs
}

/// Adds a turn to one span's sum, and to how many turns the sum covers.
fn add_up(sum: &mut f64, coverage: &mut Coverage, usd: Option<f64>) {
    coverage.count(usd.is_some());
    *sum += usd.unwrap_or(0.0);
}

/// The entry of `list` that `is` picks out, made first if it is not there yet.
fn add_to<'a, T>(
    list: &'a mut Vec<T>,
    _step: &Spent,
    is: impl Fn(&T) -> bool,
    make: impl FnOnce() -> T,
) -> &'a mut T {
    let at = list.iter().position(is).unwrap_or_else(|| {
        list.push(make());
        list.len() - 1
    });
    &mut list[at]
}

/// A stored event with where it belongs: session, day, project, task, and the event itself.
type Row = (i64, String, String, String, String);

/// A row as something reported, if its event is the end of a turn, with the running total it
/// reports or none, or a conversation taken in, with the total it had before.
fn reported((session, day, project, task, event): Row) -> Option<Reported> {
    let (total, before) = match serde_json::from_str(&event).ok()? {
        AgentEvent::TurnDone { cost_usd, .. } => (cost_usd, false),
        AgentEvent::TakenIn { cost_before, .. } => (cost_before, true),
        _ => return None,
    };
    Some(Reported {
        session,
        day,
        project,
        task,
        total,
        before,
    })
}

impl Core {
    /// What the agents report their work has cost: today, this week, in all, by task and by
    /// day. Closed sessions and removed tasks' sessions that are still stored count too.
    pub fn costs(&self) -> Result<Costs> {
        let store = self.store();
        let (today, week_start): (String, String) = store.conn.query_row(
            "SELECT date('now', 'localtime'), date('now', 'localtime', '-6 days')",
            params![],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let mut statement = store.conn.prepare(
            "SELECT e.session_id, date(e.created_at, 'localtime'), p.name, t.name, e.event
             FROM session_events e
             JOIN sessions s ON s.id = e.session_id
             JOIN tasks t ON t.id = s.task_id
             JOIN projects p ON p.id = t.project_id
             WHERE e.event LIKE '{\"type\":\"turn_done\"%'
                OR e.event LIKE '{\"type\":\"taken_in\"%'
             ORDER BY e.id",
        )?;
        let rows = statement.query_map(params![], |row| {
            let event: String = row.get(4)?;
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, event))
        })?;
        let rows = rows.collect::<rusqlite::Result<Vec<Row>>>()?;
        let reported = rows.into_iter().filter_map(reported).collect();
        Ok(summed(&spent(reported), &today, &week_start))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(session: i64, day: &str, task: &str, total: f64) -> Reported {
        said(session, day, task, Some(total))
    }

    fn said(session: i64, day: &str, task: &str, total: Option<f64>) -> Reported {
        Reported {
            session,
            day: day.to_string(),
            project: "demo".to_string(),
            task: task.to_string(),
            total,
            before: false,
        }
    }

    /// A conversation taken in by session `session`, with the total it had before.
    fn taken_in(session: i64, total: Option<f64>) -> Reported {
        Reported {
            before: true,
            ..said(session, "d", "one", total)
        }
    }

    fn usd(steps: &[Spent]) -> Vec<Option<f64>> {
        steps.iter().map(|step| step.usd).collect()
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn a_turn_costs_the_step_from_the_total_before_it() {
        let steps = spent(vec![
            at(1, "2026-11-19", "one", 0.10),
            // Resumed the next day, Claude Code goes on from the conversation's total.
            at(1, "2026-11-20", "one", 0.25),
            // Another session's totals are its own.
            at(2, "2026-11-20", "two", 1.00),
            // A turn that cost nothing, such as a command Claude Code answers, says so.
            at(2, "2026-11-20", "two", 1.00),
        ]);
        let usd = usd(&steps);
        assert_eq!(usd.len(), 4);
        assert!(near(usd[0].unwrap_or_default(), 0.10));
        assert!(near(usd[1].unwrap_or_default(), 0.15));
        assert_eq!((usd[2], usd[3]), (Some(1.00), Some(0.0)));
    }

    #[test]
    fn a_turn_that_said_no_cost_has_none_and_leaves_the_total_before_it() {
        let steps = spent(vec![
            at(1, "d", "one", 0.50),
            // A turn Grok Build could not price, between two it did.
            said(1, "d", "one", None),
            at(1, "d", "one", 0.75),
            // Codex says no cost at all.
            said(2, "d", "two", None),
        ]);
        assert_eq!(usd(&steps), [Some(0.50), None, Some(0.25), None]);
    }

    #[test]
    fn a_conversation_taken_in_starts_from_its_total_before_without_counting_it() {
        let steps = spent(vec![
            // What it said in a terminal: its turns' costs are not known.
            said(1, "d", "one", None),
            said(1, "d", "one", None),
            taken_in(1, Some(1.5)),
            // Claude Code goes on from the conversation's total.
            at(1, "d", "one", 1.75),
            at(1, "d", "one", 2.0),
            // One taken in that said no total starts from nothing.
            taken_in(2, None),
            at(2, "d", "two", 0.5),
        ]);
        // The take-in is no turn: nothing of it is counted, priced or not.
        assert_eq!(usd(&steps), [None, None, Some(0.25), Some(0.25), Some(0.5)]);
        let costs = summed(&steps, "d", "d");
        assert!(near(costs.total, 1.0), "{}", costs.total);
        let expected = Coverage {
            turns: 5,
            priced: 3,
        };
        assert_eq!(costs.coverage.total, expected);
    }

    #[test]
    fn a_total_that_went_down_counts_whole() {
        let steps = spent(vec![
            at(1, "d", "one", 0.50),
            // After `/clear`, Claude Code counts the new conversation from nothing.
            at(1, "d", "one", 0.20),
        ]);
        assert_eq!(steps[1].usd, Some(0.20));
    }

    #[test]
    fn steps_are_summed_by_day_and_by_task() {
        let steps = spent(vec![
            at(1, "2026-11-10", "one", 2.0),
            at(2, "2026-11-19", "two", 0.5),
            at(3, "2026-11-20", "one", 0.25),
        ]);
        let costs = summed(&steps, "2026-11-20", "2026-11-14");
        assert!(near(costs.today, 0.25));
        assert!(near(costs.week, 0.75));
        assert!(near(costs.total, 2.75));
        assert_eq!(costs.days[0].day, "2026-11-20");
        assert_eq!(costs.days.len(), 3);
        assert_eq!(costs.tasks[0].task, "one");
        assert!(near(costs.tasks[0].usd, 2.25));
        assert_eq!(costs.tasks[1].task, "two");
        let all = Coverage {
            turns: 3,
            priced: 3,
        };
        assert_eq!(costs.coverage.total, all);
    }

    #[test]
    fn turns_that_said_no_cost_are_counted_apart_and_cost_nothing_in_the_sums() {
        let steps = spent(vec![
            at(1, "2026-11-10", "one", 2.0),
            said(2, "2026-11-19", "two", None),
            at(3, "2026-11-20", "one", 0.25),
            said(4, "2026-11-20", "three", None),
            // A cost of nothing is a cost said.
            at(5, "2026-11-20", "four", 0.0),
        ]);
        let costs = summed(&steps, "2026-11-20", "2026-11-14");
        assert!(near(costs.today, 0.25) && near(costs.week, 0.25) && near(costs.total, 2.25));
        let coverage = |turns, priced| Coverage { turns, priced };
        let expected = CostCoverage {
            today: coverage(3, 2),
            week: coverage(4, 2),
            total: coverage(5, 3),
        };
        assert_eq!(costs.coverage, expected);
        // Only what cost something is listed.
        let tasks: Vec<_> = costs.tasks.iter().map(|task| task.task.as_str()).collect();
        assert_eq!(tasks, ["one"]);
        assert_eq!(costs.days.len(), 2);
    }

    #[test]
    fn only_ended_turns_are_read_with_their_cost_or_none() {
        let total_in = |event: &str| {
            let row = (
                1,
                "d".into(),
                "demo".into(),
                "one".into(),
                event.to_string(),
            );
            reported(row).map(|reported| reported.total)
        };
        assert_eq!(total_in(r#"{"type":"text","text":"hi"}"#), None);
        // Claude Code says `init` with every turn: it starts nothing over.
        let init = r#"{"type":"init","agent_session_id":"a","model":"m","permission_mode":"default","api_key_source":"none","mcp_servers":[],"skills":0,"slash_commands":[]}"#;
        assert_eq!(total_in(init), None);
        let done = |cost: &str| {
            format!(r#"{{"type":"turn_done","is_error":false,"result":null,"cost_usd":{cost}}}"#)
        };
        assert_eq!(total_in(&done("0.5")), Some(Some(0.5)));
        assert_eq!(total_in(&done("null")), Some(None));
        // A conversation taken in, with the total it had before, or none said.
        let taken_in =
            r#"{"type":"taken_in","agent":"claude","conversation":"c","cost_before":1.5}"#;
        assert_eq!(total_in(taken_in), Some(Some(1.5)));
        let unpriced = r#"{"type":"taken_in","agent":"codex","conversation":"c"}"#;
        assert_eq!(total_in(unpriced), Some(None));
    }
}
