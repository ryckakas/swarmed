//! `swarmed schedule`: prompts sent at a time, or again and again, into a session or a new one.
//!
//! The core keeps and runs the schedules (`schedules.rs` there); what a person writes is read
//! here, in the local time zone, as a snooze's times are (`times.rs`). Only the Swarmed that
//! keeps house sends them, which is the app: a command keeps a schedule, and leaves sending it
//! to the app.

use anyhow::{Result, anyhow};
use clap::{Args, Subcommand};
use jiff::ZonedDateTime;
use jiff::tz::TimeZone;
use swarmed_core::agent::{Effort, Supervision};
use swarmed_core::{
    Core, NewSchedule, Schedule, ScheduleRule, ScheduleTarget, SessionSetup, Weekday,
};

use crate::say;
use crate::times::{local, until_time};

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
    /// Run a schedule now: the app sends it within seconds, or once it runs.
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

/// Where `args` asks a schedule to go. A new session runs as `--agent`, `--model`, `--effort`
/// and `--supervision` say, with the settings' default supervision.
fn target_of(core: &Core, args: &AddArgs) -> Result<ScheduleTarget> {
    let place = &args.place;
    if let Some(session_id) = place.session {
        return Ok(ScheduleTarget::Session { session_id });
    }
    let start = SessionSetup {
        agent: args.start.agent.clone(),
        model: args.start.model.clone(),
        supervision: match args.start.supervision {
            Some(supervision) => supervision,
            None => core.settings()?.default_supervision,
        },
        effort: args.start.effort,
        fast: false,
        role: None,
    };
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
    Ok(ScheduleTarget::NewTask { project_id, start })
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
        schedule.place,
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
                "asked: the app sends it within seconds"
            } else {
                "asked: it goes once the app runs"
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
}
