//! When a phone is told what waits, and what follows from the answer of the push service. Of one
//! phone, in memory, with the time given in.
//!
//! - **What waits has to differ from what the phone was told, and to have for [`SETTLES`].** So
//!   several that come at once make one push, and one that is answered right away makes none. A
//!   further change does not start the time anew, or a busy hour would hold everything back.
//! - **One push at a time.** One whose answer never came back here counts as not answered after
//!   [`UNDER_WAY_FOR`].
//! - **After a failure it is tried again** in [`FIRST_WAIT`], then in twice as long each time, up to
//!   [`LONGEST_WAIT`], or when the push service said if that is later. Until then nothing is sent to
//!   that phone, whatever changes meanwhile: the trouble is the same for it. The first push that is
//!   taken ends that, a sample too.
//! - **A push without an answer may have come.** What the phone shows is not known then, so it is
//!   told again even if what waits is by now what it was told before.
//! - **So is a phone that has another address now,** also if nothing waits any more. The push service
//!   takes a push for an address that leads nowhere since, for some time, so what the phone was told at
//!   the one before may never have come.
//! - **404 and 410 say that the address is gone.** 403 says that it belongs to another key, but a
//!   clock that is wrong here brings it too, or a fault there. So only a second one in a row that
//!   comes [`REFUSED_FOR`] after the first counts as gone. Any other answer in between ends the row,
//!   and no answer does not.
//! - **After a restart all of it begins anew,** and nothing is lost by it: what waits is compared
//!   with what the phone was told, which is in the store.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use super::PhonePushAnswer;
use super::waiting::Told;

/// For how long what waits has to differ from what a phone was told before it is told.
pub(super) const SETTLES: Duration = Duration::from_secs(5);

/// How long the push service has for its answer.
///
/// For whoever sends a push to go by, so that it is over before the next one is handed out.
pub const PHONE_PUSH_ANSWER_WITHIN: Duration = Duration::from_secs(30);

/// How long a push counts as under way at most.
const UNDER_WAY_FOR: Duration = Duration::from_secs(60);

/// How long is waited after the first failure, and at most after any.
const FIRST_WAIT: Duration = Duration::from_secs(10);
const LONGEST_WAIT: Duration = Duration::from_mins(10);

/// The longest that the push service may put off a phone.
const LONGEST_PUT_OFF: Duration = Duration::from_hours(24);

/// How long the push service has to have refused a phone's address before it counts as gone.
const REFUSED_FOR: Duration = Duration::from_mins(10);

/// How much time there is between two samples for a phone.
const SAMPLE_EVERY: Duration = Duration::from_secs(10);

/// How it stands with the pushes for one phone.
#[derive(Debug, Default)]
pub(super) struct Phone {
    /// Since when what waits differs from what it was told, while it is not connected.
    differs_since: Option<Instant>,
    /// Since when a push is under way.
    under_way: Option<Instant>,
    /// Whether it may have been told something else than what the store has.
    unsure: bool,
    /// How often in a row it could not be told.
    failures: u32,
    /// Until when nothing is sent, after a failure.
    waits_until: Option<Instant>,
    /// When its address was first refused, of a row that goes on.
    refused_since: Option<Instant>,
    /// Its last sample.
    sample: Option<Sample>,
    /// What waited as its user put the app away, having looked at it.
    seen: HashSet<Told>,
}

/// A sample that was handed out.
#[derive(Debug, Clone, Copy)]
struct Sample {
    at: Instant,
    under_way: bool,
}

impl Sample {
    /// How long after this one the next may go out.
    const fn apart(self) -> Duration {
        if self.under_way {
            UNDER_WAY_FOR
        } else {
            SAMPLE_EVERY
        }
    }
}

/// What an answer of the push service means for the phone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Came {
    /// The push was taken, and goes on to the phone.
    Taken,
    /// The address is of no use any more.
    Gone,
    /// It was not taken, or nobody knows.
    Not,
}

impl Phone {
    /// When this phone is to be told what waits, if that `differs` from what it was told: at once for
    /// a time that is not after `now`, and never while nothing changes for none.
    pub(super) fn due(&mut self, differs: bool, now: Instant) -> Option<Instant> {
        self.give_up(now);
        if !differs && !self.unsure {
            self.differs_since = None;
            return None;
        }
        let since = *self.differs_since.get_or_insert(now);
        let free = self.under_way.map(|since| since + UNDER_WAY_FOR);
        [Some(since + SETTLES), self.waits_until, free]
            .into_iter()
            .max()
            .flatten()
    }

    /// Nothing is to be told while the phone is connected, or while notices are off.
    pub(super) const fn rest(&mut self) {
        self.differs_since = None;
    }

    /// A push was handed out.
    pub(super) const fn handed_out(&mut self, now: Instant) {
        self.under_way = Some(now);
    }

    /// The push that was handed out was none after all, and nothing was sent.
    pub(super) const fn taken_back(&mut self) {
        self.under_way = None;
    }

    /// Whether a sample may go out now, which it then does.
    pub(super) fn sample(&mut self, now: Instant) -> bool {
        let apart = |last: Sample| now.duration_since(last.at) >= last.apart();
        let free = self.sample.is_none_or(apart);
        if free {
            self.sample = Some(Sample {
                at: now,
                under_way: true,
            });
        }
        free
    }

    /// What `answer` means, which came `now` for the push under way, or for the `sample`.
    pub(super) fn came(&mut self, sample: bool, answer: PhonePushAnswer, now: Instant) -> Came {
        if !sample {
            self.under_way = None;
        } else if let Some(last) = &mut self.sample {
            last.under_way = false;
        }
        let came = self.judged(answer, now);
        match came {
            Came::Taken => {
                self.starts_over();
                self.unsure &= sample;
                self.differs_since = None;
            }
            Came::Gone => self.starts_over(),
            Came::Not if sample => self.put_off(answer.retry_after(), now),
            Came::Not => self.failed(answer, now),
        }
        came
    }

    fn judged(&mut self, answer: PhonePushAnswer, now: Instant) -> Came {
        let PhonePushAnswer::Status { status, .. } = answer else {
            return Came::Not;
        };
        if status != 403 {
            self.refused_since = None;
        }
        match status {
            200..=299 => Came::Taken,
            404 | 410 => Came::Gone,
            403 if self.refused_for(now) >= REFUSED_FOR => Came::Gone,
            _ => Came::Not,
        }
    }

    /// For how long the address has been refused, by one more refusal now.
    fn refused_for(&mut self, now: Instant) -> Duration {
        now.duration_since(*self.refused_since.get_or_insert(now))
    }

    fn failed(&mut self, answer: PhonePushAnswer, now: Instant) {
        self.unsure |= matches!(answer, PhonePushAnswer::None);
        let wait = FIRST_WAIT.saturating_mul(2_u32.saturating_pow(self.failures));
        self.failures = self.failures.saturating_add(1);
        self.put_off(Some(wait.min(LONGEST_WAIT)), now);
        self.put_off(answer.retry_after(), now);
    }

    /// Sends nothing for this long, unless it is longer already.
    fn put_off(&mut self, wait: Option<Duration>, now: Instant) {
        let until = wait.map(|wait| now + wait.min(LONGEST_PUT_OFF));
        self.waits_until = self.waits_until.max(until);
    }

    /// Takes a push that has been under way for too long for one without an answer.
    fn give_up(&mut self, now: Instant) {
        let too_long = |since: Instant| now.duration_since(since) >= UNDER_WAY_FOR;
        if self.under_way.is_some_and(too_long) {
            self.under_way = None;
            self.failed(PhonePushAnswer::None, now);
        }
    }

    /// The phone has another address now than the one it was last told at, and is told anew there.
    pub(super) const fn moved(&mut self) {
        self.starts_over();
        self.unsure = true;
    }

    /// Forgets what failed: the phone was reached, or has another address now.
    pub(super) const fn starts_over(&mut self) {
        self.failures = 0;
        self.waits_until = None;
        self.refused_since = None;
    }

    /// The user of the phone has looked at all that waits now.
    pub(super) fn has_seen(&mut self, waits: HashSet<Told>) {
        self.seen = waits;
    }

    /// Forgets what was seen and waits no more.
    pub(super) fn still_waits(&mut self, waits: &HashSet<Told>) {
        self.seen.retain(|seen| waits.contains(seen));
    }

    /// Whether the user of the phone has seen already that this waits.
    pub(super) fn saw(&self, one: Told) -> bool {
        self.seen.contains(&one)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn status(status: u16) -> PhonePushAnswer {
        PhonePushAnswer::Status {
            status,
            retry_after: None,
        }
    }

    const fn later(status: u16, seconds: u64) -> PhonePushAnswer {
        PhonePushAnswer::Status {
            status,
            retry_after: Some(Duration::from_secs(seconds)),
        }
    }

    /// One phone, by the seconds since the test began.
    struct Told {
        phone: Phone,
        start: Instant,
    }

    impl Told {
        fn new() -> Self {
            Self {
                phone: Phone::default(),
                start: Instant::now(),
            }
        }

        fn at(&self, second: u64) -> Instant {
            self.start + Duration::from_secs(second)
        }

        /// The second at which it is due, asked at `second`.
        fn due(&mut self, differs: bool, second: u64) -> Option<u64> {
            let due = self.phone.due(differs, self.at(second))?;
            Some(due.duration_since(self.start).as_secs())
        }

        /// A push that goes out and is answered in the same second.
        fn push(&mut self, answer: PhonePushAnswer, second: u64) -> Came {
            let now = self.at(second);
            self.phone.handed_out(now);
            self.phone.came(false, answer, now)
        }

        fn sample(&mut self, answer: PhonePushAnswer, second: u64) -> Came {
            let now = self.at(second);
            assert!(self.phone.sample(now), "a sample at {second}");
            self.phone.came(true, answer, now)
        }
    }

    #[test]
    fn a_change_is_told_once_it_has_lasted_for_five_seconds() {
        let mut told = Told::new();
        assert_eq!(told.due(false, 0), None);
        assert_eq!(told.due(true, 10), Some(15));
        // More of it does not put it off.
        assert_eq!(told.due(true, 14), Some(15));
        // Taken back in time, there is nothing to tell, and the next one has its own five seconds.
        assert_eq!(told.due(false, 14), None);
        assert_eq!(told.due(true, 16), Some(21));
        // They do not run while the phone is connected.
        told.phone.rest();
        assert_eq!(told.due(true, 30), Some(35));
    }

    #[test]
    fn one_push_is_under_way_at_a_time_and_one_without_an_answer_ends_after_a_minute() {
        let mut told = Told::new();
        assert_eq!(told.due(true, 0), Some(5));
        told.phone.handed_out(told.at(5));
        assert_eq!(told.due(true, 6), Some(65));
        assert_eq!(told.due(true, 64), Some(65));
        assert_eq!(told.due(true, 65), Some(75), "it counts as a failure");
        told.phone.handed_out(told.at(75));
        told.phone.taken_back();
        assert_eq!(told.due(true, 75), Some(75));
    }

    #[test]
    fn it_is_tried_again_after_ten_seconds_and_then_twice_as_long_each_time() {
        let mut told = Told::new();
        assert_eq!(told.due(true, 0), Some(5));
        let mut second = 5;
        for wait in [10, 20, 40, 80, 160, 320, 600, 600] {
            assert_eq!(told.push(status(500), second), Came::Not);
            assert_eq!(told.due(true, second), Some(second + wait));
            second += wait;
        }
        // What is new meanwhile waits as well.
        assert_eq!(told.due(true, second), Some(second));
        assert_eq!(told.push(status(201), second), Came::Taken);
        assert_eq!(told.due(true, second), Some(second + 5));
        assert_eq!(told.push(status(500), second + 5), Came::Not);
        assert_eq!(told.due(true, second + 5), Some(second + 15));
    }

    #[test]
    fn the_push_service_says_when_unless_that_is_sooner_than_we_would() {
        for (asked, wait) in [(0, 10), (3, 10), (45, 45), (3600, 3600), (u64::MAX, 86_400)] {
            let mut told = Told::new();
            assert_eq!(told.push(later(503, asked), 0), Came::Not);
            assert_eq!(told.due(true, 0), Some(wait), "{asked}");
        }
        // Said to a sample, it counts for the rest too.
        let mut told = Told::new();
        assert_eq!(told.sample(later(429, 45), 0), Came::Not);
        assert_eq!(told.due(true, 0), Some(45));
    }

    #[test]
    fn a_push_without_an_answer_is_followed_by_another_whatever_waits_then() {
        let mut told = Told::new();
        assert_eq!(told.due(true, 0), Some(5));
        assert_eq!(told.push(PhonePushAnswer::None, 5), Came::Not);
        // It waits no more. If the phone was told that it does, it has to hear this.
        assert_eq!(told.due(false, 6), Some(15));
        assert_eq!(told.sample(status(201), 7), Came::Taken);
        assert_eq!(told.due(false, 8), Some(13), "a sample says nothing of it");
        assert_eq!(told.push(status(201), 15), Came::Taken);
        assert_eq!(told.due(false, 16), None);
        // One that was refused did not come.
        assert_eq!(told.push(status(500), 20), Came::Not);
        assert_eq!(told.due(false, 21), None);
    }

    #[test]
    fn a_phone_with_another_address_is_told_there_whatever_waits() {
        let mut told = Told::new();
        assert_eq!(told.push(status(500), 0), Came::Not);
        told.phone.moved();
        assert_eq!(told.due(false, 1), Some(6), "nothing failed at this one");
        assert_eq!(told.sample(status(201), 2), Came::Taken);
        assert_eq!(told.due(false, 6), Some(11), "a sample says nothing of it");
        assert_eq!(told.push(status(201), 11), Came::Taken);
        assert_eq!(told.due(false, 12), None);
    }

    #[test]
    fn an_address_the_push_service_does_not_know_is_gone_at_once() {
        for gone in [404, 410] {
            assert_eq!(Told::new().push(status(gone), 0), Came::Gone);
            assert_eq!(Told::new().sample(status(gone), 0), Came::Gone);
        }
        for not in [100, 301, 302, 307, 308, 400, 401, 413, 429, 500, 503] {
            assert_eq!(Told::new().push(status(not), 0), Came::Not, "{not}");
        }
    }

    #[test]
    fn an_address_that_is_refused_is_gone_after_ten_minutes_of_that() {
        let mut told = Told::new();
        for second in [0, 10, 30, 599] {
            assert_eq!(told.push(status(403), second), Came::Not, "{second}");
        }
        // No answer says nothing, neither way.
        assert_eq!(told.push(PhonePushAnswer::None, 599), Came::Not);
        assert_eq!(told.push(status(403), 600), Came::Gone);
        // The address after it begins anew.
        assert_eq!(told.push(status(403), 601), Came::Not);
    }

    #[test]
    fn another_answer_in_between_ends_a_row_of_refusals() {
        for between in [201, 400, 500, 503] {
            let mut told = Told::new();
            assert_eq!(told.push(status(403), 0), Came::Not);
            told.push(status(between), 300);
            assert_eq!(told.push(status(403), 700), Came::Not, "{between}");
            assert_eq!(told.push(status(403), 1299), Came::Not, "{between}");
            assert_eq!(told.push(status(403), 1300), Came::Gone, "{between}");
        }
        // By the waits after a failure there is a second one in time.
        let mut told = Told::new();
        let mut second = 0;
        while told.push(status(403), second) == Came::Not {
            second = told.due(true, second).expect("is tried again");
        }
        assert_eq!(second, 630);
    }

    #[test]
    fn a_sample_goes_one_at_a_time_and_once_in_ten_seconds() {
        let mut told = Told::new();
        assert!(told.phone.sample(told.at(0)));
        assert!(!told.phone.sample(told.at(30)), "one is under way");
        told.phone.came(true, status(201), told.at(31));
        assert!(told.phone.sample(told.at(31)));
        told.phone.came(true, status(500), told.at(32));
        assert!(!told.phone.sample(told.at(40)));
        assert!(told.phone.sample(told.at(41)));
        assert!(told.phone.sample(told.at(101)), "one that was never told");
        // One that failed holds nothing else up, and one that came shows that the way is free.
        told.phone.came(true, status(500), told.at(101));
        assert_eq!(told.due(true, 101), Some(106));
        assert_eq!(told.push(status(500), 106), Came::Not);
        assert_eq!(told.sample(status(201), 111), Came::Taken);
        assert_eq!(told.due(true, 111), Some(116));
    }
}
