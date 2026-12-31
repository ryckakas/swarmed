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
//! - **What is new to the phone is held back while somebody uses the Mac** (#876), who sees it there.
//!   That is asked only once a push would go, so the five seconds and the wait after a failure come
//!   first ([`Phone::held_back`]). As soon as nobody is there, all that still waits goes in one push,
//!   without another five seconds: it had them.
//! - **What is over is not held back with it** ([`Phone::over_due`]). It takes a notice away, and has
//!   five seconds of its own, however long something else has been held.
//! - **A finished session that was held back counts as seen,** as if its user had looked at it in the
//!   app: whoever sat at the Mac was shown it. So the phone hears of it without a sound. That takes
//!   somebody who was there after its five seconds, by what macOS said just then: by an older answer
//!   that still counts they may have locked the Mac before it finished. A request or an error keeps its
//!   sound, since it still wants something.
//! - **After a restart all of it begins anew,** and nothing is lost by it: what waits is compared
//!   with what the phone was told, which is in the store. What had been seen or held back is new then,
//!   and a finished session makes a sound after all.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use swarmed_protocol::Waiting;

use super::PhonePushAnswer;
use super::tries::{Came, Tries, UNDER_WAY_FOR};
use super::waiting::Told;

/// For how long what waits has to differ from what a phone was told before it is told.
pub(super) const SETTLES: Duration = Duration::from_secs(5);

/// How much time there is between two samples for a phone.
const SAMPLE_EVERY: Duration = Duration::from_secs(10);

/// How what waits differs from what a phone was told.
#[derive(Debug, Default)]
pub(super) struct Differs {
    /// What waits and it was not told.
    pub(super) new: HashSet<Told>,
    /// Whether it was told something that waits no more.
    pub(super) over: bool,
}

impl Differs {
    /// How `waits` differs from what was `told`. In which order it waits does not count.
    pub(super) fn between(waits: &[Waiting], told: &HashSet<Told>) -> Self {
        let waits: HashSet<Told> = waits.iter().map(Told::of).collect();
        Self {
            over: !told.is_subset(&waits),
            new: &waits - told,
        }
    }
}

/// How it stands with the pushes for one phone.
#[derive(Debug, Default)]
pub(super) struct Phone {
    /// Since when what waits differs from what it was told, without what is held back, while it is not
    /// connected.
    differs_since: Option<Instant>,
    /// Since when something that it was told is over, of all that.
    over_since: Option<Instant>,
    /// What is new to it, while it is not connected.
    new: HashMap<Told, New>,
    tries: Tries,
    /// Whether it may have been told something else than what the store has.
    unsure: bool,
    /// Its last sample.
    sample: Option<Sample>,
    /// What waited as its user put the app away, having looked at it, and what is finished and was held
    /// back while they were at the Mac.
    seen: HashSet<Told>,
}

/// Something that is new to a phone.
#[derive(Debug, Clone, Copy)]
struct New {
    since: Instant,
    /// Whether a push was due that would have told it, had nobody been at the Mac.
    held: bool,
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
    /// When this phone is to be told what waits, by how that `differs` from what it was told: at once
    /// for a time that is not after `now`, and never while nothing changes for none. Whether somebody is
    /// at the Mac does not count yet.
    pub(super) fn due(&mut self, differs: &Differs, now: Instant) -> Option<Instant> {
        self.unsure |= self.tries.give_up(now);
        self.new.retain(|one, _| differs.new.contains(one));
        let new = New {
            since: now,
            held: false,
        };
        for one in &differs.new {
            self.new.entry(*one).or_insert(new);
        }
        self.over_since = since(self.over_since, differs.over, now);
        let not_held = self.new.values().any(|one| !one.held);
        let differs = differs.over || self.unsure || not_held;
        self.differs_since = since(self.differs_since, differs, now);
        let settled = if self.new.values().any(|one| one.held) {
            now
        } else {
            self.differs_since? + SETTLES
        };
        Some(settled).max(self.tries.free_at())
    }

    /// What is new to it is due `now` and is not told, since somebody counts as being at the Mac. Only if
    /// that was `said_now` were they shown what is finished.
    pub(super) fn held_back(&mut self, now: Instant, said_now: bool) {
        if said_now {
            self.shown(now);
        }
        self.new.values_mut().for_each(|one| one.held = true);
        // The time runs on for the rest of what differs alone.
        self.differs_since = self.over_since;
    }

    /// Whoever is at the Mac `now` was shown what is finished, of what is new to the phone.
    fn shown(&mut self, now: Instant) {
        let settled = |one: &New| now.duration_since(one.since) >= SETTLES;
        let shown = self
            .new
            .iter()
            .filter(|(told, one)| told.is_finished() && settled(one));
        self.seen.extend(shown.map(|(told, _)| *told));
    }

    /// When it is to be told what is over, if anything is, while what is new to it is held back.
    pub(super) fn over_due(&self) -> Option<Instant> {
        Some(self.over_since? + SETTLES).max(self.tries.free_at())
    }

    /// Nothing is to be told while the phone is connected, or while notices are off.
    pub(super) fn rest(&mut self) {
        self.differs_since = None;
        self.over_since = None;
        self.new.clear();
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

    /// What `answer` means, which came `now` for the push under way, by which the phone was `told` this,
    /// or for the sample if that is none.
    pub(super) fn came(
        &mut self,
        told: Option<&[Told]>,
        answer: PhonePushAnswer,
        now: Instant,
    ) -> Came {
        let came = if told.is_some() {
            self.unsure |= matches!(answer, PhonePushAnswer::None);
            self.tries.came(answer, now)
        } else {
            self.sample_answered();
            self.tries.came_beside(answer, now)
        };
        if came == Came::Taken {
            self.unsure &= told.is_none();
            self.differs_since = None;
            self.over_since = None;
            // What was held back and not told by it stays so, and has no other five seconds to wait.
            let told = told.unwrap_or_default();
            self.new.retain(|one, _| !told.contains(one));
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

    /// The user of the phone has looked at all that waits now. What was seen before and waits no more is
    /// forgotten at the next look, and not here: something may have been held back since `waits` was read.
    pub(super) fn has_seen(&mut self, waits: HashSet<Told>) {
        self.seen.extend(waits);
    }

    /// Forgets what was seen and waits no more.
    pub(super) fn still_waits(&mut self, waits: &HashSet<Told>) {
        self.seen.retain(|seen| waits.contains(seen));
    }

    /// Whether the user of the phone has seen already that this waits, there or at the Mac.
    pub(super) fn saw(&self, one: Told) -> bool {
        self.seen.contains(&one)
    }
}

/// Since when something is so that `is` so `now`, and was `before` since then.
fn since(before: Option<Instant>, is: bool, now: Instant) -> Option<Instant> {
    is.then(|| before.unwrap_or(now))
}

#[cfg(test)]
mod tests {
    use swarmed_protocol::WaitingKind;

    use super::*;
    use crate::phone_push::waiting::Told as Waits;

    /// A session that waits, by its id.
    fn waits(session: i64, kind: WaitingKind) -> Waits {
        Waits::of(&Waiting {
            session,
            title: String::new(),
            repository: None,
            task: String::new(),
            kind,
            since: 100,
            quiet: false,
        })
    }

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
            let asks = [waits(1, WaitingKind::NeedsYou)];
            self.stands(&asks[..usize::from(differs)], false, second)
        }

        /// The same, with these `new` to it, and something that it was told `over` or not.
        fn stands(&mut self, new: &[Waits], over: bool, second: u64) -> Option<u64> {
            let new = new.iter().copied().collect();
            let due = self.phone.due(&Differs { new, over }, self.at(second));
            self.second(due)
        }

        /// The second at which it is due to be told what is over.
        fn over_due(&self) -> Option<u64> {
            self.second(self.phone.over_due())
        }

        fn second(&self, due: Option<Instant>) -> Option<u64> {
            Some(due?.duration_since(self.start).as_secs())
        }

        /// Somebody was at the Mac as it was due, as macOS said just then.
        fn held_back(&mut self, second: u64) {
            self.phone.held_back(self.at(second), true);
        }

        /// A push that goes out and is answered in the same second.
        fn push(&mut self, answer: PhonePushAnswer, second: u64) -> Came {
            let now = self.at(second);
            self.phone.handed_out(now);
            self.phone.came(Some(&[]), answer, now)
        }

        fn sample(&mut self, answer: PhonePushAnswer, second: u64) -> Came {
            let now = self.at(second);
            assert!(self.phone.sample(now), "a sample at {second}");
            self.phone.came(None, answer, now)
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
        told.phone.came(None, status(201), told.at(31));
        assert!(told.phone.sample(told.at(31)));
        told.phone.came(None, status(500), told.at(32));
        assert!(!told.phone.sample(told.at(40)));
        assert!(told.phone.sample(told.at(41)));
        assert!(told.phone.sample(told.at(101)), "one that was never told");
        // One that failed holds nothing else up, and one that came shows that the way is free.
        told.phone.came(None, status(500), told.at(101));
        assert_eq!(told.due(true, 101), Some(106));
        assert_eq!(told.push(status(500), 106), Came::Not);
        assert_eq!(told.sample(status(201), 111), Came::Taken);
        assert_eq!(told.due(true, 111), Some(116));
    }

    const ASKS: WaitingKind = WaitingKind::NeedsYou;
    const DONE: WaitingKind = WaitingKind::Finished;

    #[test]
    fn what_was_held_back_has_no_other_five_seconds_to_wait_and_a_failure_still_has_its_own() {
        let mut told = Told::new();
        let asks = [waits(1, ASKS)];
        assert_eq!(told.stands(&asks, false, 0), Some(5));
        told.held_back(5);
        assert_eq!(told.stands(&asks, false, 3600), Some(3600));
        assert_eq!(told.over_due(), None);
        assert_eq!(told.push(status(500), 3600), Came::Not);
        assert_eq!(told.stands(&asks, false, 3601), Some(3610));
        // What was told is not new any more, also in the moment before the store has that.
        let now = told.at(3610);
        told.phone.handed_out(now);
        let came = told.phone.came(Some(&asks), status(201), now);
        assert_eq!(came, Came::Taken);
        assert_eq!(told.stands(&asks, false, 3610), Some(3615));
        // Answered while it was held back, it is over, and the next one is another.
        told.held_back(3615);
        assert_eq!(told.stands(&[], false, 3620), None);
        assert_eq!(told.stands(&asks, false, 3621), Some(3626));
    }

    #[test]
    fn what_is_over_has_five_seconds_of_its_own_however_long_something_is_held_back() {
        let mut told = Told::new();
        let asks = [waits(1, ASKS)];
        assert_eq!(told.stands(&asks, false, 0), Some(5));
        told.held_back(5);
        assert_eq!(told.stands(&asks, true, 3600), Some(3600));
        assert_eq!(told.over_due(), Some(3605));
        told.held_back(3600);
        assert_eq!(told.stands(&asks, true, 3605), Some(3605));
        assert_eq!(told.over_due(), Some(3605));
        // Being told that starts nothing anew for what is held back.
        assert_eq!(told.push(status(201), 3605), Came::Taken);
        assert_eq!(told.stands(&asks, false, 3606), Some(3606));
        told.held_back(3606);
        // If that is answered just then, the rest still has its time.
        assert_eq!(told.stands(&asks, true, 3700), Some(3700));
        told.held_back(3700);
        assert_eq!(told.stands(&[], true, 3702), Some(3705));
        // Also as that failed.
        assert_eq!(told.push(status(500), 3705), Came::Not);
        told.stands(&asks, true, 3706);
        assert_eq!(told.over_due(), Some(3715));
    }

    #[test]
    fn a_finished_session_counts_as_seen_once_somebody_is_there_after_its_five_seconds() {
        let mut told = Told::new();
        let [asks, failed] = [waits(1, ASKS), waits(2, WaitingKind::Failed)];
        let [done, later] = [waits(3, DONE), waits(4, DONE)];
        let saw = |told: &Told| [asks, failed, done, later].map(|one| told.phone.saw(one));
        let all = [asks, failed, done];
        assert_eq!(told.stands(&all, false, 0), Some(5));
        // Held back by an answer from before, nobody need have seen it.
        told.phone.held_back(told.at(5), false);
        assert_eq!(saw(&told), [false; 4]);
        told.held_back(5);
        assert_eq!(saw(&told), [false, false, true, false]);
        // One that comes while others are held back would go with them, and has not been there for long.
        let all = [asks, failed, done, later];
        assert_eq!(told.stands(&all, false, 10), Some(10));
        told.held_back(14);
        assert_eq!(saw(&told), [false, false, true, false]);
        assert_eq!(told.stands(&all, false, 14), Some(14));
        told.held_back(15);
        assert_eq!(saw(&told), [false, false, true, true]);

        // As the user puts the app away, and while it is connected, it stays so.
        told.phone.rest();
        told.phone.has_seen(HashSet::from([asks]));
        assert_eq!(saw(&told), [true, false, true, true]);
        assert_eq!(told.stands(&all, false, 20), Some(25), "it had gone");
        // Until it waits no more.
        told.phone
            .still_waits(&HashSet::from([asks, failed, later]));
        assert_eq!(saw(&told), [true, false, false, true]);
    }
}
