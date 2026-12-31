//! When a phone is told what waits, and what it is taken to know by the answer of the push service. Of
//! one phone, in memory, with the time given in. When a push that failed is tried again, and what an
//! answer means, is in `tries.rs`.
//!
//! - **What waits has to differ from what the phone was told, and to have for [`SETTLES`].** So
//!   several that come at once make one push, and one that is answered right away makes none. A
//!   further change does not start the time anew, or a busy hour would hold everything back.
//! - **One push at a time, and after a failure none for a while,** whatever changes meanwhile. The
//!   first push that is taken ends that, a sample too.
//! - **A push without an answer may have come.** What the phone shows is not known then, so it is
//!   told again even if what waits is by now what it was told before.
//! - **So is a phone that has another address now,** also if nothing waits any more. The push service
//!   takes a push for an address that leads nowhere since, for some time, so what the phone was told at
//!   the one before may never have come.
//! - **After a restart all of it begins anew,** and nothing is lost by it: what waits is compared
//!   with what the phone was told, which is in the store.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use super::PhonePushAnswer;
use super::tries::{Came, Tries, UNDER_WAY_FOR};
use super::waiting::Told;

/// For how long what waits has to differ from what a phone was told before it is told.
pub(super) const SETTLES: Duration = Duration::from_secs(5);

/// How much time there is between two samples for a phone.
const SAMPLE_EVERY: Duration = Duration::from_secs(10);

/// How it stands with the pushes for one phone.
#[derive(Debug, Default)]
pub(super) struct Phone {
    /// Since when what waits differs from what it was told, while it is not connected.
    differs_since: Option<Instant>,
    tries: Tries,
    /// Whether it may have been told something else than what the store has.
    unsure: bool,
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

impl Phone {
    /// When this phone is to be told what waits, if that `differs` from what it was told: at once for
    /// a time that is not after `now`, and never while nothing changes for none.
    pub(super) fn due(&mut self, differs: bool, now: Instant) -> Option<Instant> {
        self.unsure |= self.tries.give_up(now);
        if !differs && !self.unsure {
            self.differs_since = None;
            return None;
        }
        let since = *self.differs_since.get_or_insert(now);
        Some(since + SETTLES).max(self.tries.free_at())
    }

    /// Nothing is to be told while the phone is connected, or while notices are off.
    pub(super) const fn rest(&mut self) {
        self.differs_since = None;
    }

    /// A push was handed out.
    pub(super) const fn handed_out(&mut self, now: Instant) {
        self.tries.handed_out(now);
    }

    /// The push that was handed out was none after all, and nothing was sent.
    pub(super) const fn taken_back(&mut self) {
        self.tries.taken_back();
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
        let came = if sample {
            self.sample_answered();
            self.tries.came_beside(answer, now)
        } else {
            self.unsure |= matches!(answer, PhonePushAnswer::None);
            self.tries.came(answer, now)
        };
        if came == Came::Taken {
            self.unsure &= sample;
            self.differs_since = None;
        }
        came
    }

    const fn sample_answered(&mut self) {
        if let Some(last) = &mut self.sample {
            last.under_way = false;
        }
    }

    /// The phone has another address now than the one it was last told at, and is told anew there.
    pub(super) const fn moved(&mut self) {
        self.starts_over();
        self.unsure = true;
    }

    /// Forgets what failed: the phone was reached, or has another address now.
    pub(super) const fn starts_over(&mut self) {
        self.tries.starts_over();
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
