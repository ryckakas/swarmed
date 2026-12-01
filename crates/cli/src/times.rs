//! Times as people write them, read in the local time zone, and shown as the local clock
//! shows them: for a snooze (`snooze.rs`) and a schedule (`schedule.rs`).

use anyhow::{Result, anyhow};
use jiff::civil::{DateTime, Time};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

/// The time `text` names, read as `--until` takes it, with `now` for the day and time zone it
/// leaves out.
pub(crate) fn until_time(text: &str, now: &ZonedDateTime) -> Result<Timestamp> {
    let text = text.trim();
    if let Ok(exact) = text.parse::<Timestamp>() {
        return Ok(exact);
    }
    if let Ok(local) = text.parse::<DateTime>() {
        return Ok(local
            .to_zoned_datetime(now.time_zone().clone())?
            .timestamp());
    }
    let time = text
        .parse::<Time>()
        .map_err(|_| anyhow!("`{text}` is not a time: use HH:MM, YYYY-MM-DD HH:MM or RFC 3339"))?;
    let today = now.with().time(time).build()?;
    if today.timestamp() > now.timestamp() {
        return Ok(today.timestamp());
    }
    let tomorrow = today.date().tomorrow()?.to_datetime(time);
    Ok(tomorrow
        .to_zoned_datetime(now.time_zone().clone())?
        .timestamp())
}

/// `at`, in seconds since 1970, as the local clock shows it: day, date and time.
pub(crate) fn local(at: i64, zone: TimeZone) -> String {
    Timestamp::from_second(at).map_or_else(
        |_| at.to_string(),
        |at| {
            at.to_zoned_datetime(zone)
                .strftime("%a %d %b %H:%M")
                .to_string()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Now, as a clock in Berlin shows it at `at`.
    fn berlin(at: &str) -> ZonedDateTime {
        let zone = TimeZone::get("Europe/Berlin").expect("a known zone");
        at.parse::<DateTime>()
            .expect("a date and time")
            .to_zoned_datetime(zone)
            .expect("in the zone")
    }

    fn exact(at: &str) -> Timestamp {
        at.parse().expect("a timestamp")
    }

    #[test]
    fn a_time_of_day_is_its_next_coming() {
        let now = berlin("2026-11-28 08:30");
        let later = until_time("09:00", &now).expect("reads");
        assert_eq!(later, exact("2026-11-28T08:00:00Z"));
        let passed = until_time("08:00", &now).expect("reads");
        assert_eq!(passed, exact("2026-11-29T07:00:00Z"));
        // The very minute it is now has come already.
        let now = berlin("2026-11-28 09:00");
        let same = until_time("09:00", &now).expect("reads");
        assert_eq!(same, exact("2026-11-29T08:00:00Z"));
    }

    #[test]
    fn a_date_and_time_is_local_and_an_offset_is_kept() {
        let now = berlin("2026-11-28 08:30");
        let local = until_time("2026-12-01 09:00", &now).expect("reads");
        assert_eq!(local, exact("2026-12-01T08:00:00Z"));
        let iso = until_time("2026-12-01T09:00", &now).expect("reads");
        assert_eq!(iso, local);
        let offset = until_time("2026-12-01T09:00:00-05:00", &now).expect("reads");
        assert_eq!(offset, exact("2026-12-01T14:00:00Z"));
        assert!(until_time("tomorrow", &now).is_err());
        assert!(until_time("25:00", &now).is_err());
    }
}
