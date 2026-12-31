//! Holding back what is new to a phone while somebody uses the Mac and sees it there
//! (`phone_push/sending.rs`): what goes all the same, what goes once they have left, and with a sound or
//! without. Whether somebody is there is said by a script in place of `ioreg` (`mac.rs`), which counts
//! how often it is started: twice to say that somebody is there or that the Mac is locked, and once to
//! say that nobody has touched it for two minutes.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

use super::*;

/// A core that keeps house and sends to [`PIXEL`], with somebody at its Mac.
struct Host {
    fx: Fixture,
    core: Core,
    mac: Mac,
    /// When the test began, and the moments right before and after that.
    start: PhonePushTime,
    around: [Instant; 2],
}

impl Host {
    async fn new() -> Self {
        let fx = fixture();
        let core = sending(&fx).await;
        let mac = Mac::of(&fx);
        mac.somebody();
        let before = Instant::now();
        let start = PhonePushTime::now();
        Self {
            fx,
            core,
            mac,
            start,
            around: [before, Instant::now()],
        }
    }

    /// The same without a window, as `swarmed serve` is.
    async fn without_window() -> Self {
        let mut host = Self::new().await;
        host.starts_again(Core::arrive_without_window);
        host
    }

    /// Ends the core, and has another one keep house on the same data that `arrives` like this.
    fn starts_again(&mut self, arrives: fn(&Core) -> swarmed_core::Result<usize>) {
        // The one before is gone with this, and lets go of the house and of its window's lock.
        self.core = beside(&self.fx);
        arrives(&self.core).expect("arrives");
        assert!(self.core.house_here());
    }

    fn at(&self, second: u64) -> PhonePushTime {
        seconds(self.start, second)
    }

    fn stands(&self, id: i64, status: &str, at: i64) {
        stands(&self.fx, id, status, status == "idle", at);
    }

    /// A session called `title` that stands at `status` since `at`.
    fn waits(&self, title: &str, status: &str, at: i64) -> i64 {
        let id = session(&self.core, title).id;
        self.stands(id, status, at);
        id
    }

    /// Sees that nothing is told at `second`, and when it says to ask again, if at all.
    #[track_caller]
    fn silent(&self, second: u64, again: Option<u64>) {
        let looked = self.core.phone_push_next(self.at(second)).expect("looks");
        assert!(looked.message.is_none(), "told at {second}");
        let (asked, says) = (looked.ask_again, again.map(Duration::from_secs));
        assert_eq!(asked.is_some(), says.is_some(), "at {second}: {asked:?}");
        let Some((asked, says)) = asked.zip(says) else {
            return;
        };
        let [earliest, latest] = self.around.map(|start| start + says);
        assert!((earliest..=latest).contains(&asked), "at {second}: again");
    }

    /// The push that goes at `second`.
    #[track_caller]
    fn goes(&self, second: u64) -> PhonePushMessage {
        let message = next(&self.core, self.at(second));
        message.unwrap_or_else(|| panic!("nothing is told at {second}"))
    }

    fn came(&self, message: PhonePushMessage, answer: PhonePushAnswer, second: u64) {
        let came = self.core.phone_push_came(message, answer, self.at(second));
        came.expect("hears");
    }

    /// Has [`PIXEL`] know at second 5 that these wait, while nobody is at the Mac. Then somebody is.
    #[track_caller]
    fn knows<const ALL: usize>(&self, all: [&str; ALL]) -> [i64; ALL] {
        let mut since = 100;
        let ids = all.map(|title| {
            since += 1;
            self.waits(title, "waiting", since)
        });
        self.mac.nobody();
        self.silent(0, Some(5));
        self.came(self.goes(5), TAKEN, 5);
        self.silent(5, None);
        self.mac.somebody();
        ids
    }

    /// Sees that the program was started this often since it was asked last, by `before`.
    #[track_caller]
    fn asked(&self, before: usize, times: usize, why: &str) {
        assert_eq!(self.mac.calls() - before, times, "{why}");
    }
}

/// The titles of what `message` says waits, each with whether it makes no sound.
fn quiet(message: &PhonePushMessage) -> Vec<(String, bool)> {
    let all = waits(PIXEL, message).waits.into_iter();
    all.map(|one| (one.title, one.quiet)).collect()
}

/// What [`titles`] gives of a push that says that nothing waits.
const NOTHING: [String; 0] = [];

/// The titles alone.
fn titles(message: &PhonePushMessage) -> Vec<String> {
    let all = quiet(message).into_iter();
    all.map(|(title, _)| title).collect()
}

#[tokio::test]
async fn what_is_new_is_held_back_and_goes_in_one_push_once_they_have_left() {
    let host = Host::new().await;
    host.waits("first", "waiting", 100);
    host.silent(0, Some(5));
    host.silent(4, Some(5));
    host.asked(0, 0, "it was not due yet");
    host.silent(5, Some(20));
    host.asked(0, 2, "it is due");
    // Whatever happens meanwhile, that counts until it is asked again.
    host.waits("second", "waiting", 200);
    for second in [6, 11, 19] {
        host.silent(second, Some(20));
    }
    host.asked(0, 2, "it said when");
    host.silent(20, Some(35));
    host.silent(3600, Some(3615));
    host.asked(0, 6, "each time that it said");

    host.mac.untouched(0, true);
    host.waits("third", "waiting", 300);
    host.silent(3614, Some(3615));
    let message = host.goes(3615);
    assert_eq!(titles(&message), ["third", "second", "first"]);
    assert_eq!(header(&message, "Urgency"), "high");
    host.came(message, TAKEN, 3615);
    host.silent(3616, None);
    host.asked(0, 8, "nothing more is due");
}

#[tokio::test]
async fn nobody_is_there_once_it_is_locked_or_untouched_for_two_minutes() {
    let host = Host::new().await;
    host.waits("one", "waiting", 100);
    host.mac.untouched(119, false);
    host.silent(0, Some(5));
    host.silent(5, Some(6));
    host.mac.untouched(120, false);
    host.goes(6);

    let host = Host::new().await;
    host.waits("one", "waiting", 100);
    host.mac.untouched(0, true);
    host.silent(0, Some(5));
    host.goes(5);
}

#[tokio::test]
async fn what_is_answered_at_the_mac_meanwhile_is_never_told() {
    let host = Host::new().await;
    let one = host.waits("one", "waiting", 100);
    host.silent(0, Some(5));
    host.silent(5, Some(20));
    host.stands(one, "working", 101);
    host.silent(6, None);
    host.mac.nobody();
    host.silent(20, None);
    // The next one is another, with five seconds of its own.
    host.mac.somebody();
    host.stands(one, "waiting", 102);
    host.silent(30, Some(35));
}

#[tokio::test]
async fn what_is_over_is_told_silently_and_nobody_asks_whether_they_are_there() {
    let host = Host::new().await;
    let [one, _] = host.knows(["one", "two"]);
    let before = host.mac.calls();
    host.stands(one, "working", 200);
    host.silent(10, Some(15));
    let message = host.goes(15);
    assert_eq!(quiet(&message), [("two".to_string(), false)]);
    assert_eq!(header(&message, "Urgency"), "normal");
    host.came(message, TAKEN, 15);
    host.silent(15, None);
    host.asked(before, 0, "nothing was new");
}

#[tokio::test]
async fn of_both_at_once_the_phone_is_told_what_is_over_and_the_rest_later() {
    let host = Host::new().await;
    let [one, _] = host.knows(["one", "two"]);
    host.stands(one, "working", 200);
    host.waits("new", "waiting", 300);
    host.silent(10, Some(15));
    let message = host.goes(15);
    assert_eq!(titles(&message), ["two"]);
    assert_eq!(header(&message, "Urgency"), "normal");
    host.silent(16, Some(75));
    host.came(message, TAKEN, 17);
    host.silent(17, Some(30));
    host.mac.nobody();
    // It had its five seconds, and is new to the phone still.
    let message = host.goes(30);
    assert_eq!(titles(&message), ["new", "two"]);
    assert_eq!(header(&message, "Urgency"), "high");
}

#[tokio::test]
async fn what_is_over_has_its_own_five_seconds_after_an_hour_in_which_something_was_held_back() {
    let host = Host::new().await;
    let [one, two] = host.knows(["one", "two"]);
    let new = host.waits("new", "waiting", 300);
    host.silent(10, Some(15));
    host.silent(15, Some(30));
    host.silent(3600, Some(3615));
    host.stands(one, "working", 400);
    host.silent(3601, Some(3606));
    host.silent(3605, Some(3606));
    let message = host.goes(3606);
    assert_eq!(titles(&message), ["two"]);
    host.came(message, TAKEN, 3606);
    // Also if what was held back is answered in the same moment.
    host.silent(3607, Some(3615));
    host.stands(two, "working", 500);
    host.stands(new, "working", 500);
    host.silent(3608, Some(3613));
    assert_eq!(titles(&host.goes(3613)), NOTHING);
}

#[tokio::test]
async fn a_finished_session_that_was_held_back_makes_no_sound_and_all_else_does() {
    let host = Host::new().await;
    host.waits("asks", "waiting", 100);
    host.waits("failed", "errored", 100);
    host.waits("finished", "idle", 100);
    host.silent(0, Some(5));
    host.silent(5, Some(20));
    // Not there for five seconds by the time they leave.
    host.waits("just now", "idle", 200);
    host.silent(18, Some(20));
    host.mac.nobody();
    let message = host.goes(20);
    let told = |title: &str, quiet| (title.to_string(), quiet);
    let all = [
        told("asks", false),
        told("failed", false),
        told("just now", false),
        told("finished", true),
    ];
    assert_eq!(quiet(&message), all);
    assert_eq!(header(&message, "Urgency"), "high");
    host.came(message, answer(500), 20);
    // It stays so for as long as it waits.
    let message = host.goes(30);
    assert_eq!(quiet(&message), all);
    host.came(message, TAKEN, 30);
    host.waits("failed too", "errored", 300);
    host.silent(40, Some(45));
    let message = host.goes(45);
    assert_eq!(quiet(&message)[4], told("finished", true));
}

/// A host where one asks, for which the Mac was asked at second 5, and another has finished since. What
/// the Mac said counts until second 20, and by then the five seconds of both are over.
async fn finished_after_the_mac_was_asked() -> Host {
    let host = Host::new().await;
    host.waits("asks", "waiting", 100);
    host.silent(0, Some(5));
    host.silent(5, Some(20));
    host.waits("finished", "idle", 200);
    host.silent(6, Some(20));
    host.silent(12, Some(20));
    host.asked(0, 2, "what it said still counts");
    host
}

/// They may have locked it before that finished.
#[tokio::test]
async fn one_that_finished_since_the_mac_was_asked_makes_a_sound_if_they_have_left() {
    let host = finished_after_the_mac_was_asked().await;
    host.mac.untouched(0, true);
    let told = [("asks".to_string(), false), ("finished".to_string(), false)];
    assert_eq!(quiet(&host.goes(20)), told);
}

#[tokio::test]
async fn one_that_finished_since_the_mac_was_asked_makes_none_if_they_are_there_as_it_is_asked_again()
 {
    let host = finished_after_the_mac_was_asked().await;
    host.silent(20, Some(35));
    host.mac.untouched(0, true);
    let told = [("asks".to_string(), false), ("finished".to_string(), true)];
    assert_eq!(quiet(&host.goes(35)), told);
}

#[tokio::test]
async fn one_that_only_waited_for_its_five_seconds_was_not_held_back() {
    let host = Host::new().await;
    host.waits("finished", "idle", 100);
    host.silent(0, Some(5));
    host.mac.nobody();
    let message = host.goes(5);
    assert_eq!(quiet(&message), [("finished".to_string(), false)]);
}

#[tokio::test]
async fn a_sample_and_the_last_push_go_at_once() {
    let host = Host::new().await;
    host.waits("one", "waiting", 100);
    host.silent(0, Some(5));
    host.silent(5, Some(20));
    let before = host.mac.calls();
    let under = self::host(&host.core);
    let sample = host.core.phone_push_sample(&under, &PIXEL.0, host.at(6));
    let sample = sample.expect("is sent");
    assert_eq!(PIXEL.reads(&sample), Push::Sample);
    assert_eq!(header(&sample, "Urgency"), "high");
    host.came(sample, TAKEN, 7);
    host.silent(7, Some(20));

    let phone = host.core.paired_devices().expect("lists")[0].id;
    host.core.pairing_revoke(phone).expect("revokes");
    assert_eq!(PIXEL.reads(&host.goes(8)), Push::NotPaired);
    host.asked(before, 0, "neither is ever held back");
}

#[tokio::test]
async fn a_connected_phone_never_gets_as_far_and_what_was_held_back_stays_seen() {
    let host = Host::new().await;
    host.waits("finished", "idle", 100);
    host.silent(0, Some(5));
    host.silent(5, Some(20));
    let before = host.mac.calls();
    let under = self::host(&host.core);
    host.core
        .phone_app_connected(&under, &PIXEL.0, PhoneWay::Relay)
        .expect("notes");
    host.waits("asks", "waiting", 200);
    for second in [6, 20, 30] {
        assert!(next(&host.core, host.at(second)).is_none());
    }
    host.asked(before, 0, "it sees for itself");
    host.core
        .phone_app_disconnected(&under, &PIXEL.0)
        .expect("notes");
    host.mac.nobody();
    host.silent(31, Some(36));
    let told = quiet(&host.goes(36));
    assert_eq!(told, [("asks".into(), false), ("finished".into(), true)]);
}

#[tokio::test]
async fn a_phone_that_may_have_been_told_is_told_again_unless_something_is_new_to_it() {
    let host = Host::new().await;
    host.mac.nobody();
    let one = host.waits("one", "waiting", 100);
    host.silent(0, Some(5));
    host.came(host.goes(5), PhonePushAnswer::None, 5);
    host.mac.somebody();
    let before = host.mac.calls();
    host.silent(6, Some(15));
    host.asked(before, 0, "it failed a moment ago");
    host.silent(15, Some(30));
    host.asked(before, 2, "it does not have it, as far as anybody knows");
    host.stands(one, "working", 200);
    host.silent(16, Some(21));
    assert_eq!(titles(&host.goes(21)), NOTHING);
    host.asked(before, 2, "nothing is new to it");
}

#[tokio::test]
async fn after_a_failure_it_waits_first_and_is_held_back_then() {
    let host = Host::new().await;
    host.waits("one", "waiting", 100);
    host.mac.nobody();
    host.silent(0, Some(5));
    host.came(host.goes(5), answer(500), 5);
    host.mac.somebody();
    let before = host.mac.calls();
    host.silent(6, Some(15));
    host.silent(14, Some(15));
    host.asked(before, 0, "no push would go");
    host.silent(15, Some(30));
    host.asked(before, 2, "one would");
    host.mac.nobody();
    // What failed after it was held back waits as any other, and no longer.
    host.came(host.goes(30), answer(500), 30);
    host.silent(31, Some(50));
    assert_eq!(titles(&host.goes(50)), ["one"]);
}

#[tokio::test]
async fn with_the_switch_on_nothing_is_held_back_and_nobody_asks() {
    let host = Host::new().await;
    let always = |on| set(&host.core, |settings| settings.remote_push_always = on);
    host.waits("one", "waiting", 100);
    always(true);
    host.silent(0, Some(5));
    host.came(host.goes(5), TAKEN, 5);
    host.asked(0, 0, "it does not matter");

    // Turned on meanwhile, it counts at the next look.
    always(false);
    host.waits("two", "waiting", 200);
    host.silent(10, Some(15));
    host.silent(15, Some(30));
    host.asked(0, 2, "it does now");
    always(true);
    assert_eq!(titles(&host.goes(16)), ["two", "one"]);
    host.asked(0, 2, "and then no more");
}

#[tokio::test]
async fn it_is_held_back_only_while_a_swarmed_has_a_window() {
    let host = Host::without_window().await;
    host.waits("one", "waiting", 100);
    host.silent(0, Some(5));
    host.came(host.goes(5), TAKEN, 5);
    host.asked(0, 0, "nothing is shown here");

    let app = beside(&host.fx);
    app.arrive().expect("arrives");
    assert!(!app.house_here());
    host.waits("two", "waiting", 200);
    host.silent(10, Some(15));
    host.silent(15, Some(30));
    host.asked(0, 2, "the other one shows it");
    drop(app);
    assert_eq!(titles(&host.goes(16)), ["two", "one"]);
    host.asked(0, 2, "nobody has to be asked for that");
}

/// Holds the lock that is on `ARGV[0]` as a Swarmed with a window does, until it is ended, or this test
/// is gone and its input with it. In Perl, which each system here has: a macOS has no `flock` command.
const HOLDS: &str = "use Fcntl ':flock'; $| = 1; open(my $file, '+<', $ARGV[0]) or die; \
                     flock($file, LOCK_SH) or die; print qq(held\\n); <STDIN>;";

#[tokio::test]
async fn an_app_that_is_killed_holds_nothing_back_any_more() {
    let host = Host::without_window().await;
    let lock = host.fx.paths.data_dir.join("run").join("window.lock");
    let mut app = Command::new("perl")
        .args(["-e", HOLDS])
        .arg(lock)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("perl runs");
    let mut said = String::new();
    BufReader::new(app.stdout.take().expect("is piped"))
        .read_line(&mut said)
        .expect("says so");
    assert_eq!(said, "held\n");

    host.waits("one", "waiting", 100);
    host.silent(0, Some(5));
    host.silent(5, Some(20));
    host.silent(6, Some(20));
    // By SIGKILL, so that it can put nothing in order.
    app.kill().expect("is killed");
    app.wait().expect("has ended");
    assert_eq!(titles(&host.goes(7)), ["one"]);
    host.asked(0, 2, "nobody has to be asked for that");
}

#[tokio::test]
async fn a_mac_that_does_not_say_holds_nothing_back() {
    const SHORT: Duration = Duration::from_millis(300);
    const LONG: Duration = Duration::from_secs(60);
    for (says, within) in [
        ("exec sleep 30", SHORT),
        ("cat input; exit 1", LONG),
        ("echo '      \"HIDIdleTime\" = soon'", LONG),
        ("true", LONG),
    ] {
        let mut host = Host::new().await;
        host.mac.asked_through(&mut host.core, says, within);
        host.waits("one", "waiting", 100);
        host.silent(0, Some(5));
        assert_eq!(titles(&host.goes(5)), ["one"], "{says}");
    }
}

/// Waits until there is a `file`, for `within` at most.
fn until_there(file: &Path, within: Duration) {
    let since = Instant::now();
    while !file.exists() {
        assert!(since.elapsed() < within, "nobody made {}", file.display());
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Asking takes a moment, in which the rest of Swarmed goes on.
#[tokio::test]
async fn while_the_mac_is_asked_nothing_is_locked_and_what_changes_then_counts() {
    let mut host = Host::new().await;
    host.mac.nobody();
    let script = "echo > asked; until [ -e go ]; do sleep 0.02; done; cat input";
    let within = Duration::from_secs(20);
    host.mac.asked_through(&mut host.core, script, within);
    let one = host.waits("one", "waiting", 100);
    host.waits("two", "waiting", 200);
    host.silent(0, Some(5));

    let since = Instant::now();
    let message = std::thread::scope(|scope| {
        let looks = scope.spawn(|| host.goes(5));
        until_there(&host.mac.file("asked"), within);
        // The first takes the store and the second how it stands with the phones.
        host.core.session(one).expect("reads");
        let under = self::host(&host.core);
        let sample = host.core.phone_push_sample(&under, &PIXEL.0, host.at(5));
        sample.expect("is made");
        host.stands(one, "working", 300);
        std::fs::write(host.mac.file("go"), "").expect("writes");
        looks.join().expect("looks")
    });
    assert!(since.elapsed() < within, "something waited for the answer");
    assert_eq!(titles(&message), ["two"]);
}

#[tokio::test]
async fn after_a_restart_it_is_new_again_and_a_finished_one_makes_a_sound() {
    let mut host = Host::new().await;
    host.waits("finished", "idle", 100);
    host.silent(0, Some(5));
    host.silent(5, Some(20));
    host.starts_again(Core::arrive);
    host.silent(6, Some(11));
    host.mac.nobody();
    let message = host.goes(11);
    assert_eq!(quiet(&message), [("finished".to_string(), false)]);
}

#[tokio::test]
async fn one_phone_that_is_held_back_keeps_no_other_from_being_told_what_is_over() {
    let host = Host::new().await;
    registered(&host.core, TABLET, &[WaitingKind::Failed]);
    let asks = host.waits("asks", "waiting", 100);
    host.mac.nobody();
    host.silent(0, Some(5));
    for message in [host.goes(5), host.goes(5)] {
        host.came(message, TAKEN, 5);
    }
    host.mac.somebody();
    let before = host.mac.calls();
    host.stands(asks, "working", 200);
    host.waits("failed", "errored", 300);
    host.silent(10, Some(15));
    // The second one on the list hears nothing new, so that it need not wait for an answer.
    let tablet = host.goes(15);
    assert_eq!(tablet.address().as_str(), TABLET.address());
    assert_eq!(waits(TABLET, &tablet).waits, []);
    host.asked(before, 0, "it does not matter for this one");
    let pixel = host.goes(15);
    assert_eq!(pixel.address().as_str(), PIXEL.address());
    assert_eq!(titles(&pixel), NOTHING);
    host.asked(before, 2, "it does for this one");
    host.came(tablet, TAKEN, 15);
    host.came(pixel, TAKEN, 15);

    // One answer counts for both.
    host.stands(asks, "waiting", 400);
    host.silent(20, Some(25));
    host.silent(30, Some(45));
    host.asked(before, 4, "once for all");
    host.mac.untouched(0, true);
    let all = [host.goes(45), host.goes(45)];
    let addresses = all.each_ref().map(|one| one.address().as_str().to_owned());
    assert_eq!(addresses, [PIXEL.address(), TABLET.address()]);
    assert_eq!(titles(&all[0]), ["asks", "failed"]);
    assert_eq!(waits(TABLET, &all[1]).waits.len(), 1);
}
