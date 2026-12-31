//! When a push that failed is tried again, and what an answer of the push service means. Of the pushes
//! that go to one address, in memory, with the time given in. Whom they tell what, and when there is
//! something to tell, is not known here.
//!
//! - **One push at a time.** One whose answer never came back here counts as not answered after
//!   [`UNDER_WAY_FOR`].
//! - **After a failure it is tried again** in [`FIRST_WAIT`], then in twice as long each time, up to
//!   [`LONGEST_WAIT`], or when the push service said if that is later. Until then nothing is sent to
//!   that address: the trouble is the same for whatever is new meanwhile. The first push that is taken
//!   ends that.
//! - **404 and 410 say that the address is gone.** 403 says that it belongs to another key, but a
//!   clock that is wrong here brings it too, or a fault there. So only a second one in a row that
//!   comes [`REFUSED_FOR`] after the first counts as gone. Any other answer in between ends the row,
//!   and no answer does not.

use std::time::{Duration, Instant};

use super::PhonePushAnswer;

/// How long the push service has for its answer.
///
/// For whoever sends a push to go by, so that it is over before the next one is handed out.
pub const PHONE_PUSH_ANSWER_WITHIN: Duration = Duration::from_secs(30);

/// How long a push counts as under way at most.
pub(super) const UNDER_WAY_FOR: Duration = Duration::from_secs(60);

/// How long is waited after the first failure, and at most after any.
const FIRST_WAIT: Duration = Duration::from_secs(10);
const LONGEST_WAIT: Duration = Duration::from_mins(10);

/// The longest that the push service may put off an address.
const LONGEST_PUT_OFF: Duration = Duration::from_hours(24);

/// How long the push service has to have refused an address before it counts as gone.
const REFUSED_FOR: Duration = Duration::from_mins(10);

/// How it stands with the pushes to one address.
#[derive(Debug, Default)]
pub(super) struct Tries {
    /// Since when a push is under way.
    under_way: Option<Instant>,
    /// How many failed in a row.
    failures: u32,
    /// Until when nothing is sent, after a failure.
    waits_until: Option<Instant>,
    /// When the address was first refused, of a row that goes on.
    refused_since: Option<Instant>,
}

/// What an answer of the push service means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Came {
    /// The push was taken, and goes on to the phone.
    Taken,
    /// The address is of no use any more.
    Gone,
    /// It was not taken, or nobody knows.
    Not,
}

impl Tries {
    /// From when on the next push may go, or none if nothing is in its way.
    pub(super) fn free_at(&self) -> Option<Instant> {
        let answered = self.under_way.map(|since| since + UNDER_WAY_FOR);
        self.waits_until.max(answered)
    }

    /// A push was handed out.
    pub(super) const fn handed_out(&mut self, now: Instant) {
        self.under_way = Some(now);
    }

    /// The push that was handed out was none after all, and nothing was sent.
    pub(super) const fn taken_back(&mut self) {
        self.under_way = None;
    }

    /// Takes a push that has been under way for too long for one without an answer. Says whether there
    /// was one.
    pub(super) fn give_up(&mut self, now: Instant) -> bool {
        let too_long = |since: Instant| now.duration_since(since) >= UNDER_WAY_FOR;
        let given_up = self.under_way.is_some_and(too_long);
        if given_up {
            self.came(PhonePushAnswer::None, now);
        }
        given_up
    }

    /// What `answer` means, which came `now` for the push under way.
    pub(super) fn came(&mut self, answer: PhonePushAnswer, now: Instant) -> Came {
        self.under_way = None;
        let came = self.came_beside(answer, now);
        if came == Came::Not {
            let wait = FIRST_WAIT.saturating_mul(2_u32.saturating_pow(self.failures));
            self.failures = self.failures.saturating_add(1);
            self.put_off(Some(wait.min(LONGEST_WAIT)), now);
        }
        came
    }

    /// What `answer` means, which came `now` for a push that went out beside the one under way. If it
    /// failed, that counts only as far as the push service asked to wait.
    pub(super) fn came_beside(&mut self, answer: PhonePushAnswer, now: Instant) -> Came {
        let came = self.judged(answer, now);
        match came {
            Came::Taken | Came::Gone => self.starts_over(),
            Came::Not => self.put_off(answer.retry_after(), now),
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

    /// Sends nothing for this long, unless it is longer already.
    fn put_off(&mut self, wait: Option<Duration>, now: Instant) {
        let until = wait.map(|wait| now + wait.min(LONGEST_PUT_OFF));
        self.waits_until = self.waits_until.max(until);
    }

    /// Forgets what failed: the phone was reached, or has another address now.
    pub(super) const fn starts_over(&mut self) {
        self.failures = 0;
        self.waits_until = None;
        self.refused_since = None;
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

    /// The pushes to one address, by the seconds since the test began.
    struct Told {
        tries: Tries,
        start: Instant,
    }

    impl Told {
        fn new() -> Self {
            Self {
                tries: Tries::default(),
                start: Instant::now(),
            }
        }

        fn at(&self, second: u64) -> Instant {
            self.start + Duration::from_secs(second)
        }

        /// The second from which on the next may go, if anything is in its way.
        fn free_at(&self) -> Option<u64> {
            let free = self.tries.free_at()?;
            Some(free.duration_since(self.start).as_secs())
        }

        /// A push that goes out and is answered in the same second.
        fn push(&mut self, answer: PhonePushAnswer, second: u64) -> Came {
            let now = self.at(second);
            self.tries.handed_out(now);
            self.tries.came(answer, now)
        }

        /// The same beside the one under way.
        fn beside(&mut self, answer: PhonePushAnswer, second: u64) -> Came {
            self.tries.came_beside(answer, self.at(second))
        }
    }

    #[test]
    fn one_without_an_answer_is_a_failure_after_a_minute() {
        let mut told = Told::new();
        assert_eq!(told.free_at(), None);
        told.tries.handed_out(told.at(5));
        assert!(!told.tries.give_up(told.at(64)));
        assert_eq!(told.free_at(), Some(65));
        assert!(told.tries.give_up(told.at(65)));
        assert_eq!(told.free_at(), Some(75));
        assert!(!told.tries.give_up(told.at(300)), "none is under way");
    }

    #[test]
    fn an_address_the_push_service_does_not_know_is_gone_at_once() {
        for gone in [404, 410] {
            assert_eq!(Told::new().push(status(gone), 0), Came::Gone);
            assert_eq!(Told::new().beside(status(gone), 0), Came::Gone);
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
            second = told.free_at().expect("is tried again");
        }
        assert_eq!(second, 630);
    }
}
