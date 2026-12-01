//! When a schedule runs: its next time after a moment, in local time, what a run that came due
//! late comes to, and both in words.
//!
//! Every function here is pure: the time zone and the moment are handed in, so that the tests
//! can hold them to a zone with changes of clocks (`Europe/Berlin`) whatever the machine's is.

use jiff::Timestamp;
use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;

use super::{ScheduleRule, Weekday};

/// How late a run may be and still count as on time, in seconds: the house looks every few
/// seconds, and a Swarmed that was busy starting, or a machine that just woke, is a little
/// late without having missed anything.
pub(crate) const GRACE: i64 = 10 * 60;

/// How late a one-off may still be sent, in seconds: a day. Past that it is missed, since what
/// it asks for has most likely gone stale. Decided by the user; no setting changes it.
pub(crate) const LATE_LIMIT: i64 = 24 * 60 * 60;

/// The longest gap of a schedule that runs every N hours: a week.
pub(crate) const MAX_HOURS: u32 = 168;

/// The most missed runs counted at once, so that a schedule left for years costs no more than
/// a few milliseconds to move on.
const MAX_COUNTED: usize = 100_000;

/// Every day of the week, for a schedule that runs daily.
const EVERY_DAY: [Weekday; 7] = [
    Weekday::Mon,
    Weekday::Tue,
    Weekday::Wed,
    Weekday::Thu,
    Weekday::Fri,
    Weekday::Sat,
    Weekday::Sun,
];

/// `text`, written `HH:MM` (or `H:MM`), as a time of day; `None` for anything else.
pub(crate) fn time_of_day(text: &str) -> Option<Time> {
    let (hour, minute) = text.trim().split_once(':')?;
    let number = |part: &str, most: usize| {
        let digits = (1..=most).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit());
        digits.then(|| part.parse::<i8>().ok()).flatten()
    };
    if minute.len() != 2 {
        return None;
    }
    Time::new(number(hour, 2)?, number(minute, 2)?, 0, 0).ok()
}

/// The first time `rule` runs later than `after`, in seconds since 1970, with times of day
/// read in `zone`. `None` for a one-off whose time has come, and for a rule that cannot run:
/// a time of day that is none, no weekday, or no hours.
///
/// A time of day a change of clocks skips runs at the same time after the change (02:30 on
/// the day clocks go forward is 03:30); one it repeats runs once, at the first of the two.
/// Every N hours counts hours as they pass, not as the clock shows them: across a change of
/// clocks, a run every 24 hours comes an hour earlier or later on the wall.
pub(crate) fn next_after(rule: &ScheduleRule, after: i64, zone: &TimeZone) -> Option<i64> {
    match rule {
        ScheduleRule::Once { at } => (*at > after).then_some(*at),
        ScheduleRule::Every { hours, from } => every_after(*hours, *from, after),
        ScheduleRule::Daily { time } => on_days_after(time, &EVERY_DAY, after, zone),
        ScheduleRule::Weekdays { days, time } => on_days_after(time, days, after, zone),
    }
}

/// The first of `from`, then every `hours` after it, that is later than `after`.
fn every_after(hours: u32, from: i64, after: i64) -> Option<i64> {
    if hours == 0 {
        return None;
    }
    if from > after {
        return Some(from);
    }
    let period = i64::from(hours) * 3600;
    let passed = (after - from) / period + 1;
    from.checked_add(passed.checked_mul(period)?)
}

/// The first `time` of day on one of `days`, in `zone`, that is later than `after`.
fn on_days_after(time: &str, days: &[Weekday], after: i64, zone: &TimeZone) -> Option<i64> {
    let time = time_of_day(time)?;
    let today = Timestamp::from_second(after)
        .ok()?
        .to_zoned_datetime(zone.clone())
        .date();
    // Today and the week after it hold each weekday at least once after today's time passed.
    let dates = std::iter::successors(Some(today), |date| date.tomorrow().ok()).take(8);
    dates
        .filter(|date| days.iter().any(|day| day.is(date.weekday())))
        .filter_map(|date| local_second(date, time, zone))
        .find(|at| *at > after)
}

/// `time` on `date` in `zone`, in seconds since 1970.
fn local_second(date: Date, time: Time, zone: &TimeZone) -> Option<i64> {
    let zoned = date
        .to_datetime(time)
        .to_zoned_datetime(zone.clone())
        .ok()?;
    Some(zoned.timestamp().as_second())
}

/// What a run that came due at `due` comes to at `now`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Run {
    /// It goes now, `late` once it is past [`GRACE`]; `next` is the schedule's time after it.
    Goes { late: bool, next: Option<i64> },
    /// It is not sent: `count` runs were missed since `due`, and `next` is the schedule's
    /// time to come, if it has one.
    Missed { count: u32, next: Option<i64> },
}

/// What a run of `rule` that came due at `due` comes to at `now`, with times of day read in
/// `zone`. Up to [`GRACE`] late it goes, on time. Later than that, a one-off goes, said to be
/// late, up to [`LATE_LIMIT`], and is missed past it; a repeating run is missed, with every
/// run since that came while nothing sent it, and the schedule runs at its next time.
pub(crate) fn run_of(rule: &ScheduleRule, due: i64, now: i64, zone: &TimeZone) -> Run {
    let late = now - due;
    if late <= GRACE {
        // A one-off is done with once it ran, whatever its row said.
        let next = if rule.is_once() {
            None
        } else {
            next_after(rule, now.max(due), zone)
        };
        return Run::Goes { late: false, next };
    }
    if rule.is_once() {
        return if late <= LATE_LIMIT {
            Run::Goes {
                late: true,
                next: None,
            }
        } else {
            Run::Missed {
                count: 1,
                next: None,
            }
        };
    }
    Run::Missed {
        count: missed_between(rule, due, now, zone),
        next: next_after(rule, now, zone),
    }
}

/// How many runs of `rule` came from `due` up to `now`, `due` itself among them.
fn missed_between(rule: &ScheduleRule, due: i64, now: i64, zone: &TimeZone) -> u32 {
    let runs = std::iter::successors(Some(due), |at| {
        next_after(rule, *at, zone).filter(|next| *next <= now)
    });
    u32::try_from(runs.take(MAX_COUNTED).count()).unwrap_or(u32::MAX)
}

/// The time `text` names, in seconds since 1970: RFC 3339 with its offset, or a date and time
/// (`2026-12-01 09:00`) as the clock in `zone` shows it. `None` for anything else.
pub(crate) fn time_named(text: &str, zone: &TimeZone) -> Option<i64> {
    let text = text.trim();
    if let Ok(exact) = text.parse::<Timestamp>() {
        return Some(exact.as_second());
    }
    let civil = text.parse::<jiff::civil::DateTime>().ok()?;
    let zoned = civil.to_zoned_datetime(zone.clone()).ok()?;
    Some(zoned.timestamp().as_second())
}

/// `at`, in seconds since 1970, as the clock in `zone` shows it: day, date and time, with the
/// year.
pub(crate) fn local(at: i64, zone: &TimeZone) -> String {
    Timestamp::from_second(at).map_or_else(
        |_| at.to_string(),
        |at| {
            at.to_zoned_datetime(zone.clone())
                .strftime("%a %d %b %Y %H:%M")
                .to_string()
        },
    )
}

/// When `rule` runs, in words, with times read in `zone`: "Once, Sat 28 Nov 2026 09:00",
/// "Every 3 hours from …", "Daily at 09:00", "Mon, Wed at 09:00".
pub(crate) fn rule_said(rule: &ScheduleRule, zone: &TimeZone) -> String {
    match rule {
        ScheduleRule::Once { at } => format!("Once, {}", local(*at, zone)),
        ScheduleRule::Every { hours: 1, from } => format!("Every hour from {}", local(*from, zone)),
        ScheduleRule::Every { hours, from } => {
            format!("Every {hours} hours from {}", local(*from, zone))
        }
        ScheduleRule::Daily { time } => format!("Daily at {time}"),
        ScheduleRule::Weekdays { days, time } => {
            let days: Vec<&str> = EVERY_DAY
                .iter()
                .filter(|day| days.contains(day))
                .map(|day| day.short())
                .collect();
            format!("{} at {time}", days.join(", "))
        }
    }
}

/// How late `seconds` is, in words for a schedule's last run: "35 min", "2 h", "1 h 20 min".
pub(crate) fn lateness(seconds: i64) -> String {
    let minutes = (seconds.max(0) + 30) / 60;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::DateTime;

    use super::*;

    fn berlin() -> TimeZone {
        TimeZone::get("Europe/Berlin").expect("a known zone")
    }

    /// `at`, as a clock in Berlin shows it, in seconds since 1970.
    fn local_at(at: &str) -> i64 {
        let civil = at.parse::<DateTime>().expect("a date and time");
        let zoned = civil.to_zoned_datetime(berlin()).expect("in the zone");
        zoned.timestamp().as_second()
    }

    /// `at`, in UTC, in seconds since 1970.
    fn utc(at: &str) -> i64 {
        at.parse::<Timestamp>().expect("a timestamp").as_second()
    }

    fn daily(time: &str) -> ScheduleRule {
        ScheduleRule::Daily {
            time: time.to_string(),
        }
    }

    #[test]
    fn a_time_of_day_is_hours_and_minutes() {
        assert_eq!(time_of_day("09:00"), Time::new(9, 0, 0, 0).ok());
        assert_eq!(time_of_day(" 9:05 "), Time::new(9, 5, 0, 0).ok());
        assert_eq!(time_of_day("23:59"), Time::new(23, 59, 0, 0).ok());
        for wrong in [
            "24:00", "9:5", "09:60", "0900", "", "a:00", "09:00:00", "-1:00",
        ] {
            assert_eq!(time_of_day(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_daily_time_stays_on_the_clock_across_both_changes_of_2026() {
        let zone = berlin();
        // Clocks go forward on Sunday 29 March 2026: 09:00 is 08:00 UTC before, 07:00 after.
        let saturday = local_at("2026-03-28 10:00");
        let next = next_after(&daily("09:00"), saturday, &zone);
        assert_eq!(next, Some(utc("2026-03-29T07:00:00Z")));
        let before = local_at("2026-03-28 08:00");
        let next = next_after(&daily("09:00"), before, &zone);
        assert_eq!(next, Some(utc("2026-03-28T08:00:00Z")));
        // And back on Sunday 25 October 2026.
        let saturday = local_at("2026-10-24 10:00");
        let next = next_after(&daily("09:00"), saturday, &zone);
        assert_eq!(next, Some(utc("2026-10-25T08:00:00Z")));
    }

    #[test]
    fn a_time_the_clocks_skip_runs_after_the_gap_and_one_they_repeat_runs_once() {
        let zone = berlin();
        // 02:30 does not happen on 29 March 2026: it runs at 03:30 summer time.
        let night = local_at("2026-03-29 00:00");
        let next = next_after(&daily("02:30"), night, &zone);
        assert_eq!(next, Some(utc("2026-03-29T01:30:00Z")));
        // 02:30 happens twice on 25 October 2026: it runs at the first, and not again that
        // night.
        let night = local_at("2026-10-25 00:00");
        let first = next_after(&daily("02:30"), night, &zone).expect("runs");
        assert_eq!(first, utc("2026-10-25T00:30:00Z"));
        let then = next_after(&daily("02:30"), first, &zone);
        assert_eq!(then, Some(utc("2026-10-26T01:30:00Z")));
    }

    #[test]
    fn weekdays_run_on_the_days_chosen_only() {
        let zone = berlin();
        let rule = ScheduleRule::Weekdays {
            days: vec![Weekday::Wed, Weekday::Mon],
            time: "09:00".to_string(),
        };
        // Saturday 28 November 2026: next is Monday 30th.
        let saturday = local_at("2026-11-28 12:00");
        let monday = next_after(&rule, saturday, &zone).expect("runs");
        assert_eq!(monday, local_at("2026-11-30 09:00"));
        let wednesday = next_after(&rule, monday, &zone);
        assert_eq!(wednesday, Some(local_at("2026-12-02 09:00")));
        // Monday before nine runs that day; a week ahead is reached too.
        let early = local_at("2026-11-30 08:59");
        assert_eq!(next_after(&rule, early, &zone), Some(monday));
        let only_monday = ScheduleRule::Weekdays {
            days: vec![Weekday::Mon],
            time: "09:00".to_string(),
        };
        let next = next_after(&only_monday, monday, &zone);
        assert_eq!(next, Some(local_at("2026-12-07 09:00")));
        let none = ScheduleRule::Weekdays {
            days: vec![],
            time: "09:00".to_string(),
        };
        assert_eq!(next_after(&none, saturday, &zone), None);
        assert_eq!(next_after(&daily("9am"), saturday, &zone), None);
    }

    #[test]
    fn every_n_hours_counts_hours_from_its_first_time() {
        let zone = berlin();
        let from = local_at("2026-11-28 09:00");
        let rule = ScheduleRule::Every { hours: 3, from };
        assert_eq!(next_after(&rule, from - 1, &zone), Some(from));
        assert_eq!(next_after(&rule, from, &zone), Some(from + 3 * 3600));
        assert_eq!(next_after(&rule, from + 3600, &zone), Some(from + 3 * 3600));
        assert_eq!(
            next_after(&rule, from + 3 * 3600, &zone),
            Some(from + 6 * 3600)
        );
        // Across the change of clocks the hours pass as they do: 24 hours after 09:00 the day
        // before clocks go forward is 10:00 on the wall.
        let from = local_at("2026-03-28 09:00");
        let rule = ScheduleRule::Every { hours: 24, from };
        let next = next_after(&rule, from, &zone);
        assert_eq!(next, Some(local_at("2026-03-29 10:00")));
        let never = ScheduleRule::Every { hours: 0, from };
        assert_eq!(next_after(&never, from, &zone), None);
    }

    #[test]
    fn a_one_off_runs_once() {
        let zone = berlin();
        let rule = ScheduleRule::Once { at: 1_000 };
        assert_eq!(next_after(&rule, 999, &zone), Some(1_000));
        assert_eq!(next_after(&rule, 1_000, &zone), None);
    }

    #[test]
    fn a_run_on_time_goes_and_a_late_one_off_goes_until_a_day_late() {
        let zone = berlin();
        let at = local_at("2026-11-28 09:00");
        let once = ScheduleRule::Once { at };
        let on_time = run_of(&once, at, at + GRACE, &zone);
        assert_eq!(
            on_time,
            Run::Goes {
                late: false,
                next: None
            }
        );
        let late = run_of(&once, at, at + GRACE + 1, &zone);
        assert_eq!(
            late,
            Run::Goes {
                late: true,
                next: None
            }
        );
        let day_late = run_of(&once, at, at + LATE_LIMIT, &zone);
        assert!(matches!(day_late, Run::Goes { late: true, .. }));
        let missed = run_of(&once, at, at + LATE_LIMIT + 1, &zone);
        assert_eq!(
            missed,
            Run::Missed {
                count: 1,
                next: None
            }
        );
    }

    #[test]
    fn missed_repeating_runs_are_counted_and_the_next_is_kept() {
        let zone = berlin();
        let due = local_at("2026-11-25 09:00");
        // Swarmed came back on Saturday at noon: Wednesday, Thursday, Friday and Saturday's
        // nine o'clock went by, and Sunday's is next.
        let now = local_at("2026-11-28 12:00");
        let missed = run_of(&daily("09:00"), due, now, &zone);
        assert_eq!(
            missed,
            Run::Missed {
                count: 4,
                next: Some(local_at("2026-11-29 09:00"))
            }
        );
        // A run a little late still goes, and the next comes after it.
        let on_time = run_of(&daily("09:00"), due, due + 60, &zone);
        assert_eq!(
            on_time,
            Run::Goes {
                late: false,
                next: Some(local_at("2026-11-26 09:00"))
            }
        );
        let every = ScheduleRule::Every {
            hours: 1,
            from: due,
        };
        let missed = run_of(&every, due, due + 5 * 3600 + 1, &zone);
        assert_eq!(
            missed,
            Run::Missed {
                count: 6,
                next: Some(due + 6 * 3600)
            }
        );
    }

    #[test]
    fn a_time_is_named_locally_or_with_its_offset() {
        let zone = berlin();
        let local = time_named("2026-12-01 09:00", &zone);
        assert_eq!(local, Some(utc("2026-12-01T08:00:00Z")));
        let exact = time_named("2026-12-01T09:00:00+00:00", &zone);
        assert_eq!(exact, Some(utc("2026-12-01T09:00:00Z")));
        assert_eq!(time_named("tomorrow", &zone), None);
    }

    #[test]
    fn a_rule_and_a_delay_are_said_in_words() {
        let zone = berlin();
        let at = local_at("2026-11-28 09:00");
        assert_eq!(
            rule_said(&ScheduleRule::Once { at }, &zone),
            "Once, Sat 28 Nov 2026 09:00"
        );
        assert_eq!(
            rule_said(&ScheduleRule::Every { hours: 1, from: at }, &zone),
            "Every hour from Sat 28 Nov 2026 09:00"
        );
        assert_eq!(
            rule_said(&ScheduleRule::Every { hours: 6, from: at }, &zone),
            "Every 6 hours from Sat 28 Nov 2026 09:00"
        );
        assert_eq!(rule_said(&daily("09:00"), &zone), "Daily at 09:00");
        let rule = ScheduleRule::Weekdays {
            days: vec![Weekday::Fri, Weekday::Mon],
            time: "17:30".to_string(),
        };
        assert_eq!(rule_said(&rule, &zone), "Mon, Fri at 17:30");
        assert_eq!(lateness(35 * 60), "35 min");
        assert_eq!(lateness(2 * 3600 + 10), "2 h");
        assert_eq!(lateness(80 * 60), "1 h 20 min");
    }
}
