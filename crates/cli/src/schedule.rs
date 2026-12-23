//! `swarmed schedule`: prompts sent at a time, or again and again, into a session or a new one.
//!
//! The core keeps and runs the schedules (`schedules.rs` there); what a person writes is read
//! here, in the local time zone, as a snooze's times are (`times.rs`). Only the Swarmed that
//! keeps house sends them, which is the app or `swarmed serve`: a command keeps a schedule,
//! and leaves sending it to that one.

use std::path::PathBuf;

use anyhow::{Result, anyhow};
use clap::{Args, Subcommand};
use jiff::ZonedDateTime;
use jiff::tz::TimeZone;
use swarmed_core::agent::{Effort, Supervision};
use swarmed_core::{
    Core, EnvironmentChoice, IssueRef, NewSchedule, Schedule, ScheduleRule, ScheduleTarget,
    SessionSetup, TaskSetup, TrackerIssue, Weekday,
};

use crate::issue::{issue_ref, issue_said, recorded};
use crate::session::from_here;
use crate::times::{local, until_time};
use crate::{environment_choice, say};

#[derive(Debug, Subcommand)]
pub(crate) enum ScheduleCommand {
    /// Keep a schedule: PROMPT is sent at its time into a session, into a new session in a
    /// task, or once into a new task. Give one place and one time.
    Add(Box<AddArgs>),
    /// List the schedules, one line each: id, when, where, next time, last run, missed runs,
    /// and why it is paused.
    List,
    /// Pause a schedule: it sends nothing until it is resumed.
    Pause { id: i64 },
    /// Let a paused schedule run again, from now.
    Resume { id: i64 },
    /// Run a schedule now: the app or `swarmed serve` sends it within seconds, or once one
    /// runs.
    Run { id: i64 },
    /// Delete a schedule.
    Remove { id: i64 },
}

#[derive(Debug, Args)]
pub(crate) struct AddArgs {
    /// What is sent, as typed: a `/skill` in it is called as in any message.
    prompt: String,
    #[command(flatten)]
    place: Place,
    #[command(flatten)]
    when: When,
    /// With `--every`, the first time: HH:MM, YYYY-MM-DD HH:MM or RFC 3339; without it, the
    /// next whole minute.
    #[arg(long, value_name = "TIME", requires = "every")]
    from: Option<String>,
    /// With `--weekdays`, the time of day, HH:MM.
    #[arg(long, value_name = "HH:MM", requires = "weekdays")]
    time: Option<String>,
    #[command(flatten)]
    start: Start,
    #[command(flatten)]
    setup: Setup,
}

/// Where a schedule goes: one of the three.
#[derive(Debug, Args)]
#[group(required = true, multiple = false)]
struct Place {
    /// Into this session, each time.
    #[arg(long, value_name = "ID")]
    session: Option<i64>,
    /// Into a new session in this task each time.
    #[arg(long, num_args = 2, value_names = ["PROJECT", "TASK"])]
    task: Option<Vec<String>>,
    /// Once, into a new task in this project, named as a new task is.
    #[arg(long, value_name = "PROJECT")]
    new_task: Option<String>,
}

/// When a schedule runs: one of the four.
#[derive(Debug, Args)]
#[group(required = true, multiple = false)]
struct When {
    /// Once: HH:MM for the next such time, YYYY-MM-DD HH:MM, or RFC 3339.
    #[arg(long, value_name = "TIME")]
    at: Option<String>,
    /// Every this many hours, 1 to 168, from `--from` or the next whole minute.
    #[arg(long, value_name = "HOURS")]
    every: Option<u32>,
    /// Every day at this time of day, HH:MM.
    #[arg(long, value_name = "HH:MM")]
    daily: Option<String>,
    /// On these days, such as `mon,wed,fri`, at `--time`.
    #[arg(long, value_name = "DAYS", requires = "time")]
    weekdays: Option<String>,
}

/// What a new session runs on, for `--task` and `--new-task`.
#[derive(Debug, Args)]
struct Start {
    /// The agent, by its id from `swarmed agents`; defaults to Claude Code.
    #[arg(long, conflicts_with = "session")]
    agent: Option<String>,
    /// The model; defaults to the agent's own default.
    #[arg(long, conflicts_with = "session")]
    model: Option<String>,
    /// How hard the model thinks: low, medium, high, xhigh or max.
    #[arg(long, value_parser = effort, conflicts_with = "session")]
    effort: Option<Effort>,
    /// How much it may do without asking: ask, auto, plan or bypass; defaults to the
    /// settings' default.
    #[arg(long, value_parser = supervision, conflicts_with = "session")]
    supervision: Option<Supervision>,
    /// What the new session is for: architect, planner, implementer or reviewer; an
    /// architect or a planner starts in plan mode and a reviewer in Auto, unless the role
    /// defaults in the settings say otherwise; Auto only on Claude Code. Without it, or with
    /// `none`, it has no role.
    #[arg(long, conflicts_with = "session")]
    role: Option<String>,
}

/// The places other than a new task. What only a new task is set up with conflicts with them
/// rather than requiring `--new-task`: clap lets a requirement go when what is required
/// conflicts with what is given, as `--new-task` does with the other places.
const ELSEWHERE: [&str; 2] = ["session", "task"];

/// What else a new task is set up with, for `--new-task` alone: as `swarmed task new` takes
/// it, kept until the schedule runs.
#[derive(Debug, Args)]
struct Setup {
    /// The issue the task is for, which it records: a GitHub issue's number (`12`), which its
    /// pull request text then closes (`Closes #12`), or a key of the tracker the project's
    /// issues come from (`ENG-123`), which its pull request text names. Its text is not read:
    /// say in PROMPT what the agent is to know of it.
    #[arg(long, value_parser = issue_ref, conflicts_with_all = ELSEWHERE)]
    issue: Option<IssueRef>,
    /// Make the task on this pull request's branch, read through your `gh` when the schedule
    /// runs. If it cannot be read then, the schedule is paused, saying why.
    #[arg(
        long = "pr",
        visible_alias = "pull",
        value_parser = clap::value_parser!(u64).range(1..),
        conflicts_with_all = ELSEWHERE
    )]
    pull: Option<u64>,
    /// Set the task up in this environment of the project; see `swarmed environment`.
    /// Without it, the task is set up in the project's default environment, if it has one.
    #[arg(long, conflicts_with = "no_environment", conflicts_with_all = ELSEWHERE)]
    environment: Option<String>,
    /// Set the task up the project's own way, whatever its default environment.
    #[arg(long, conflicts_with_all = ELSEWHERE)]
    no_environment: bool,
    /// A file or folder for the first message to point the agent at; may be given more than
    /// once. It has to be there when the schedule is kept, and when it runs.
    #[arg(long = "file", value_name = "PATH", conflicts_with_all = ELSEWHERE)]
    files: Vec<PathBuf>,
}

/// Reads `--effort`.
fn effort(value: &str) -> std::result::Result<Effort, String> {
    Effort::parse(value).ok_or_else(|| "use low, medium, high, xhigh or max".to_string())
}

/// Reads `--supervision`.
fn supervision(value: &str) -> std::result::Result<Supervision, String> {
    Supervision::parse(value).ok_or_else(|| "use ask, auto, plan or bypass".to_string())
}

/// The days `text` names, such as `mon,wed`.
fn days_of(text: &str) -> Result<Vec<Weekday>> {
    let day = |word: &str| {
        Weekday::named(word).ok_or_else(|| {
            anyhow!("`{word}` is not a day: use mon, tue, wed, thu, fri, sat or sun")
        })
    };
    text.split(',').map(day).collect()
}

/// The next whole minute after `now`, in seconds since 1970: where `--every` starts without
/// `--from`. Now itself would race the clock: a second later, the core would count it as
/// passed and start an interval later.
fn next_minute(now: &ZonedDateTime) -> i64 {
    (now.timestamp().as_second() / 60 + 1) * 60
}

/// When `args` asks a schedule to run, with `now` for the day and time zone a time leaves out.
fn rule_of(args: &AddArgs, now: &ZonedDateTime) -> Result<ScheduleRule> {
    let when = &args.when;
    if let Some(at) = &when.at {
        let at = until_time(at, now)?.as_second();
        return Ok(ScheduleRule::Once { at });
    }
    if let Some(hours) = when.every {
        let from = match &args.from {
            Some(from) => until_time(from, now)?.as_second(),
            None => next_minute(now),
        };
        return Ok(ScheduleRule::Every { hours, from });
    }
    if let Some(time) = &when.daily {
        let time = time.clone();
        return Ok(ScheduleRule::Daily { time });
    }
    let days = when.weekdays.as_deref().map(days_of).transpose()?;
    let days = days.ok_or_else(|| anyhow!("say when: --at, --every, --daily or --weekdays"))?;
    let time = args.time.clone().unwrap_or_default();
    Ok(ScheduleRule::Weekdays { days, time })
}

/// What a new session runs on, as `start` says, with the settings' default supervision when it
/// says none. A role of `none` is no role.
fn setup_of(core: &Core, start: &Start) -> Result<SessionSetup> {
    Ok(SessionSetup {
        agent: start.agent.clone(),
        model: start.model.clone(),
        supervision: match start.supervision {
            Some(supervision) => supervision,
            None => core.settings()?.default_supervision,
        },
        effort: start.effort,
        fast: false,
        role: role_of(start),
    })
}

/// The role `start` gives a new session: none for `none`, as `swarmed task new` reads it.
fn role_of(start: &Start) -> Option<String> {
    let role = start.role.as_deref();
    let role = role.filter(|role| !role.eq_ignore_ascii_case("none"));
    role.map(str::to_string)
}

/// What else a new task is set up with, as `setup` says: its files from where the terminal is,
/// its issue as [`recorded`] reads it, with `tracker_issue_of` the project's
/// `Core::tracker_issue_of`.
fn task_of(
    setup: &Setup,
    tracker_issue_of: impl FnOnce(&str) -> swarmed_core::Result<TrackerIssue>,
) -> Result<TaskSetup> {
    let (issue, tracker_issue) = recorded(setup.issue.clone(), tracker_issue_of)?;
    Ok(TaskSetup {
        environment: environment_choice(setup.environment.clone(), setup.no_environment),
        issue,
        tracker_issue,
        pull: setup.pull,
        files: from_here(&setup.files)?,
        ..TaskSetup::default()
    })
}

/// Where `args` asks a schedule to go. A new session runs as `--agent`, `--model`, `--effort`,
/// `--supervision` and `--role` say; a new task is set up as `--issue`, `--pr`,
/// `--environment` and `--file` say.
fn target_of(core: &Core, args: &AddArgs) -> Result<ScheduleTarget> {
    let place = &args.place;
    if let Some(session_id) = place.session {
        return Ok(ScheduleTarget::Session { session_id });
    }
    let start = setup_of(core, &args.start)?;
    if let Some([project, task]) = place.task.as_deref() {
        let (_, task) = core.task(project, task)?;
        let task_id = task.id;
        return Ok(ScheduleTarget::NewSession { task_id, start });
    }
    let project = place
        .new_task
        .as_deref()
        .ok_or_else(|| anyhow!("say where: --session, --task or --new-task"))?;
    let project_id = core.project(project)?.id;
    Ok(ScheduleTarget::NewTask {
        project_id,
        start,
        task: task_of(&args.setup, |key| core.tracker_issue_of(project, key))?,
    })
}

/// What a new task is set up with besides its session's setup, briefly: "for issue #12, in
/// environment staging, 2 files"; nothing for a plain one.
fn task_said(task: &TaskSetup) -> String {
    let count = |count: usize, one: &str| match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        _ => Some(format!("{count} {one}s")),
    };
    let environment = match &task.environment {
        EnvironmentChoice::Default => None,
        EnvironmentChoice::Own => Some("with no environment".to_string()),
        EnvironmentChoice::Named(name) => Some(format!("in environment {name}")),
    };
    let parts = [
        task.branch
            .as_ref()
            .map(|branch| format!("on branch {branch}")),
        task.pull.map(|pull| format!("on pull request #{pull}")),
        issue_said(task.issue, task.tracker_issue.as_ref()).map(|said| format!("for {said}")),
        environment,
        count(task.files.len(), "file"),
        count(task.sessions.len() + task.github.len(), "mention"),
        count(task.images.len(), "image"),
    ];
    let said: Vec<String> = parts.into_iter().flatten().collect();
    said.join(", ")
}

/// Where `schedule` goes, in words, with what its new task is set up with, if anything.
fn place_said(schedule: &Schedule) -> String {
    let said = match &schedule.target {
        ScheduleTarget::NewTask { task, .. } => task_said(task),
        _ => String::new(),
    };
    if said.is_empty() {
        schedule.place.clone()
    } else {
        format!("{}, {said}", schedule.place)
    }
}

/// `at`, if it is anything, as the local clock shows it; `-` for nothing.
fn time_said(at: Option<i64>) -> String {
    at.map_or_else(|| "-".to_string(), |at| local(at, TimeZone::system()))
}

/// One line for `schedule`: id, when, where, next time, last run, missed runs, and why it is
/// paused, apart by tabs.
fn line(schedule: &Schedule) -> String {
    let last = match (&schedule.last, schedule.last_at) {
        (Some(last), Some(at)) => format!("{last} ({})", time_said(Some(at))),
        (Some(last), None) => last.clone(),
        (None, _) => "-".to_string(),
    };
    format!(
        "{}\t{}\t{}\t{}\t{last}\t{}\t{}",
        schedule.id,
        schedule.rule.said(),
        place_said(schedule),
        time_said(schedule.next_at),
        schedule.missed,
        schedule.paused.as_deref().unwrap_or("-"),
    )
}

/// Prints one line for each of `schedules`.
fn list(schedules: &[Schedule]) {
    for schedule in schedules {
        say(&line(schedule));
    }
}

pub(crate) fn run(core: &Core, command: ScheduleCommand) -> Result<()> {
    let schedules = match command {
        ScheduleCommand::Add(args) => {
            let new = NewSchedule {
                prompt: args.prompt.clone(),
                rule: rule_of(&args, &ZonedDateTime::now())?,
                target: target_of(core, &args)?,
                images: Vec::new(),
            };
            let all = core.schedule_add(&new)?;
            let made = all.iter().max_by_key(|schedule| schedule.id);
            say(&made.map_or_else(String::new, line));
            return Ok(());
        }
        ScheduleCommand::List => core.schedules()?,
        ScheduleCommand::Pause { id } => core.schedule_pause(id, true)?,
        ScheduleCommand::Resume { id } => core.schedule_pause(id, false)?,
        ScheduleCommand::Remove { id } => core.schedule_remove(id)?,
        ScheduleCommand::Run { id } => {
            core.schedule_run_now(id)?;
            say(if core.house_kept() {
                "asked: the Swarmed that keeps house sends it within seconds"
            } else {
                "asked: it goes once the app or swarmed serve runs"
            });
            return Ok(());
        }
    };
    list(&schedules);
    Ok(())
}

#[cfg(test)]
mod tests {
    use clap::Parser;
    use jiff::civil::DateTime;
    use swarmed_core::Tracker;

    use super::*;

    #[derive(Debug, Parser)]
    struct Cli {
        #[command(subcommand)]
        command: ScheduleCommand,
    }

    /// `swarmed schedule add` with `words` after it, as read, or `None` if it is refused.
    fn add(words: &[&str]) -> Option<Box<AddArgs>> {
        let words = ["schedule", "add"].iter().chain(words);
        match Cli::try_parse_from(words).ok()?.command {
            ScheduleCommand::Add(args) => Some(args),
            _ => None,
        }
    }

    /// Now, as a clock in Berlin shows it at `at`.
    fn berlin(at: &str) -> ZonedDateTime {
        let zone = TimeZone::get("Europe/Berlin").expect("a known zone");
        let civil = at.parse::<DateTime>().expect("a date and time");
        civil.to_zoned_datetime(zone).expect("in the zone")
    }

    fn second(at: &str) -> i64 {
        let exact = at.parse::<jiff::Timestamp>().expect("a timestamp");
        exact.as_second()
    }

    #[test]
    fn a_time_is_read_as_a_snooze_reads_it() {
        let now = berlin("2026-11-28 08:30");
        let args = add(&["hi", "--session", "4", "--at", "09:00"]).expect("parses");
        let rule = rule_of(&args, &now).expect("reads");
        assert_eq!(
            rule,
            ScheduleRule::Once {
                at: second("2026-11-28T08:00:00Z")
            }
        );
        let args =
            add(&["hi", "--session", "4", "--every", "3", "--from", "10:00"]).expect("parses");
        let rule = rule_of(&args, &now).expect("reads");
        assert_eq!(
            rule,
            ScheduleRule::Every {
                hours: 3,
                from: second("2026-11-28T09:00:00Z")
            }
        );
        // Without `--from`, from the next whole minute: now itself would race the clock.
        let now = berlin("2026-11-28 08:30:20");
        let args = add(&["hi", "--session", "4", "--every", "3"]).expect("parses");
        let rule = rule_of(&args, &now).expect("reads");
        assert_eq!(
            rule,
            ScheduleRule::Every {
                hours: 3,
                from: second("2026-11-28T07:31:00Z")
            }
        );
    }

    #[test]
    fn weekdays_take_days_and_a_time() {
        let now = berlin("2026-11-28 08:30");
        let words = [
            "hi",
            "--task",
            "demo",
            "one",
            "--weekdays",
            "mon,Wed",
            "--time",
            "09:00",
        ];
        let args = add(&words).expect("parses");
        assert_eq!(
            args.place.task.as_deref(),
            Some(&["demo".to_string(), "one".to_string()][..])
        );
        let rule = rule_of(&args, &now).expect("reads");
        assert_eq!(
            rule,
            ScheduleRule::Weekdays {
                days: vec![Weekday::Mon, Weekday::Wed],
                time: "09:00".to_string()
            }
        );
        let wrong = add(&[
            "hi",
            "--session",
            "4",
            "--weekdays",
            "mon,someday",
            "--time",
            "9:00",
        ])
        .expect("parses");
        assert!(rule_of(&wrong, &now).is_err());
        // Days without a time are refused as they are given.
        assert!(add(&["hi", "--session", "4", "--weekdays", "mon"]).is_none());
    }

    #[test]
    fn one_place_and_one_time_are_given() {
        assert!(add(&["hi", "--daily", "09:00"]).is_none());
        assert!(add(&["hi", "--session", "4"]).is_none());
        assert!(
            add(&[
                "hi",
                "--session",
                "4",
                "--new-task",
                "demo",
                "--daily",
                "09:00"
            ])
            .is_none()
        );
        assert!(add(&["hi", "--session", "4", "--daily", "09:00", "--at", "10:00"]).is_none());
        // What a new session runs on is for a new session.
        assert!(
            add(&[
                "hi",
                "--session",
                "4",
                "--daily",
                "09:00",
                "--model",
                "opus"
            ])
            .is_none()
        );
        let args = add(&[
            "hi",
            "--new-task",
            "demo",
            "--at",
            "10:00",
            "--supervision",
            "auto",
            "--effort",
            "high",
        ])
        .expect("parses");
        assert_eq!(args.start.supervision, Some(Supervision::Auto));
        assert_eq!(args.start.effort, Some(Effort::High));
        assert!(
            add(&[
                "hi",
                "--new-task",
                "demo",
                "--at",
                "10:00",
                "--supervision",
                "all"
            ])
            .is_none()
        );
    }

    #[test]
    fn a_role_is_for_a_new_session_and_none_is_no_role() {
        let args = add(&[
            "hi", "--task", "demo", "one", "--daily", "09:00", "--role", "planner",
        ])
        .expect("parses");
        assert_eq!(args.start.role.as_deref(), Some("planner"));
        let none = |role: &str| {
            let words = ["hi", "--new-task", "demo", "--at", "10:00", "--role", role];
            role_of(&add(&words).expect("parses").start)
        };
        assert_eq!(none("None"), None);
        assert_eq!(none("reviewer").as_deref(), Some("reviewer"));
        let words = [
            "hi",
            "--session",
            "4",
            "--daily",
            "09:00",
            "--role",
            "planner",
        ];
        assert!(add(&words).is_none());
    }

    #[test]
    fn a_new_task_is_set_up_as_task_new_sets_one_up() {
        let words = [
            "hi",
            "--new-task",
            "demo",
            "--at",
            "10:00",
            "--issue",
            "12",
            "--pull",
            "14",
            "--environment",
            "staging",
            "--file",
            "notes.md",
            "--file",
            "/tmp/plan.md",
        ];
        let task = task_of(&add(&words).expect("parses").setup, github).expect("reads");
        let here = std::env::current_dir().expect("a folder");
        let expected = TaskSetup {
            environment: EnvironmentChoice::Named("staging".to_string()),
            issue: Some(12),
            pull: Some(14),
            files: vec![here.join("notes.md"), PathBuf::from("/tmp/plan.md")],
            ..TaskSetup::default()
        };
        assert_eq!(task, expected);
        let words = ["hi", "--new-task", "demo", "--at", "10:00", "--pr", "3"];
        let task = task_of(&add(&words).expect("parses").setup, github).expect("reads");
        assert_eq!(task.pull, Some(3));
        let words = [
            "hi",
            "--new-task",
            "demo",
            "--at",
            "10:00",
            "--no-environment",
        ];
        let task = task_of(&add(&words).expect("parses").setup, github).expect("reads");
        assert_eq!(task.environment, EnvironmentChoice::Own);
        let words = ["hi", "--new-task", "demo", "--at", "10:00"];
        let task = task_of(&add(&words).expect("parses").setup, github).expect("reads");
        assert!(task.is_plain());
    }

    /// A key's issue in a repository whose issues are on GitHub, as the core refuses it.
    fn github(key: &str) -> swarmed_core::Result<TrackerIssue> {
        Err(swarmed_core::Error::Issue(format!(
            "this repository's issues are on GitHub: {key} is none of them"
        )))
    }

    #[test]
    fn a_new_task_takes_an_issue_by_number_or_by_its_trackers_key() {
        let words = [
            "hi",
            "--new-task",
            "demo",
            "--at",
            "10:00",
            "--issue",
            "#12",
        ];
        let setup = add(&words).expect("parses").setup;
        let unasked =
            |_: &str| -> swarmed_core::Result<TrackerIssue> { panic!("a number asks nothing") };
        let task = task_of(&setup, unasked).expect("reads");
        assert_eq!((task.issue, task.tracker_issue), (Some(12), None));
        let words = [
            "hi",
            "--new-task",
            "demo",
            "--at",
            "10:00",
            "--issue",
            "eng-7",
        ];
        let setup = add(&words).expect("parses").setup;
        let linear = |key: &str| TrackerIssue::new(Tracker::Linear, key);
        let task = task_of(&setup, linear).expect("reads");
        let expected = TrackerIssue::new(Tracker::Linear, "ENG-7").expect("a key");
        assert_eq!((task.issue, task.tracker_issue), (None, Some(expected)));
        let refused = task_of(&setup, github).expect_err("on GitHub");
        assert!(refused.to_string().contains("on GitHub"), "{refused}");
        assert!(
            add(&[
                "hi",
                "--new-task",
                "demo",
                "--at",
                "10:00",
                "--issue",
                "eng"
            ])
            .is_none()
        );
    }

    #[test]
    fn what_a_new_task_is_set_up_with_is_for_a_new_task_alone() {
        let new_task: &[&str] = &["hi", "--new-task", "demo", "--at", "10:00"];
        let elsewhere: [&[&str]; 2] = [
            &["hi", "--task", "demo", "one", "--daily", "09:00"],
            &["hi", "--session", "4", "--daily", "09:00"],
        ];
        let only_new_task: [&[&str]; 6] = [
            &["--issue", "12"],
            &["--pr", "14"],
            &["--pull", "14"],
            &["--environment", "staging"],
            &["--no-environment"],
            &["--file", "notes.md"],
        ];
        for flag in only_new_task {
            let with = |place: &[&str]| add(&[place, flag].concat());
            assert!(with(new_task).is_some(), "{flag:?}");
            let taken = elsewhere.iter().find(|place| with(place).is_some());
            assert_eq!(taken, None, "{flag:?}");
        }
        let refused: [&[&str]; 3] = [
            &["--environment", "staging", "--no-environment"],
            &["--issue", "0"],
            &["--pr", "0"],
        ];
        for flags in refused {
            assert!(add(&[new_task, flags].concat()).is_none(), "{flags:?}");
        }
    }

    #[test]
    fn a_new_task_says_what_it_is_set_up_with_where_it_goes() {
        assert_eq!(task_said(&TaskSetup::default()), "");
        let task = TaskSetup {
            branch: Some("export".to_string()),
            environment: EnvironmentChoice::Named("staging".to_string()),
            issue: Some(12),
            files: vec![PathBuf::from("/a"), PathBuf::from("/b")],
            sessions: vec![4],
            github: vec![14],
            images: vec!["pasted-1.png".to_string()],
            ..TaskSetup::default()
        };
        assert_eq!(
            task_said(&task),
            "on branch export, for issue #12, in environment staging, 2 files, 2 mentions, 1 image"
        );
        let tracker = TaskSetup {
            tracker_issue: Some(TrackerIssue::new(Tracker::Jira, "TEAM-9").expect("a key")),
            ..TaskSetup::default()
        };
        assert_eq!(task_said(&tracker), "for Jira issue TEAM-9");
        let own = TaskSetup {
            pull: Some(3),
            environment: EnvironmentChoice::Own,
            ..TaskSetup::default()
        };
        assert_eq!(task_said(&own), "on pull request #3, with no environment");
    }
}
