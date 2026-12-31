//! A link that rests and tells its host another push address: what each kind of host makes of it, what
//! ends it, and that nothing else of the phone takes notice.

use std::future::{pending, ready};
use std::time::Duration;

use swarmed_protocol::{CloseCode, Door, Hello, HostWord, Method, PushAddress, PushRegistration};
use tokio::time::{Instant, sleep, timeout};

use super::coming_back::{REACHING, SOON, comes_to_rest, has_nothing_open};
use super::kept::{World, file, nothing_more_was_asked, patient, quick, stands, stands_up, world};
use super::push::registration;
use super::served::{Asked, asked, begun, both, closes};
use super::{Does, PATIENCE, Seen, call, closed_with, hello, takes, welcome};
use crate::call::Limits;
use crate::{AskError, Kept, PushError, ReachError, RegisteringAtRest, Standing};

type Came = Result<(), PushError>;

const TOLD: Came = Ok(());
const NOT_SENT: Came = Err(PushError::Asked(AskError::NotSent));
const NO_ANSWER: Came = Err(PushError::Asked(AskError::NoAnswer));
const NOT_PAIRED: Came = Err(PushError::Asked(AskError::NotPaired));

/// A host, and a phone whose link to it rests.
struct AtRest {
    world: World,
    kept: Kept,
}

impl AtRest {
    async fn new(limits: &Limits) -> Self {
        let world = world(limits).await;
        let kept = world.phone.keep_at_rest(&world.host);
        Self { world, kept }
    }

    fn begins(&self) -> RegisteringAtRest {
        self.kept.push_register_at_rest(&registration())
    }

    async fn tells(&self) -> Came {
        self.begins().answered().await
    }

    /// What comes of it. As the app hears it, nothing of the phone's is open, and the link rests as
    /// before.
    async fn hears(&self) -> Came {
        let came = self.tells().await;
        let open = self.world.phone.caller.bound().await;
        assert_eq!(open, None, "nothing is open any more");
        assert_eq!(self.kept.standing(), REACHING);
        came
    }

    /// What comes of it while the host does this.
    async fn told<T>(&self, host: impl Future<Output = T>) -> (Came, T) {
        both(self.hears(), host).await
    }

    /// What comes of it where the host does as told, instead of welcoming the phone. That host may
    /// wait for longer than the phone is there: whether its word arrived, it does not hear.
    async fn turned_away(&self, does: Does) -> Came {
        let host = async {
            let _seen = takes(&self.world.endpoint, does).await;
            pending().await
        };
        tokio::select! {
            came = timeout(PATIENCE, self.hears()) => came.expect("an end"),
            never = host => never,
        }
    }

    /// Lets the phone in, and gives what it asks for first.
    async fn is_asked(&self) -> (Seen, Asked) {
        let seen = self.world.takes().await;
        let asked = asked(&seen.connection).await;
        (seen, asked)
    }

    /// Lets the phone in and answers what it asks, and stays until it is gone.
    async fn answers(&self, status: u16, body: &str) {
        let (seen, asked) = self.is_asked().await;
        asked.answers(status, body).await;
        let _gone = seen.connection.closed().await;
    }

    /// The app wants its link, which then comes up over another endpoint. Gives what came of what the
    /// link did, which it hears at once.
    async fn wakes(&self, came: impl Future<Output = Came>) -> Came {
        let since = Instant::now();
        self.kept.try_now();
        let app = async {
            let came = came.await;
            assert!(since.elapsed() < SOON / 2, "{:?}", since.elapsed());
            stands_up(&self.kept).await;
            came
        };
        let (came, seen) = both(app, self.world.takes()).await;
        nothing_more_was_asked(&self.kept, &seen.connection).await;
        came
    }
}

/// What comes of it where the host does as told, instead of welcoming the phone.
async fn turned_away(does: Does) -> Came {
    AtRest::new(&patient()).await.turned_away(does).await
}

/// The same where the host does not take the call at all, as of a phone that it does not know.
async fn refused_the_call() -> Came {
    let phone = AtRest::new(&patient()).await;
    let refuses = async { call(&phone.world.endpoint).await.refuse() };
    phone.told(refuses).await.0
}

/// What comes of it where the host lets the phone in, and then does this with what it asks.
async fn does<F: Future<Output = ()>>(does: impl FnOnce(Seen, Asked) -> F) -> Came {
    let phone = AtRest::new(&patient()).await;
    let host = async {
        let (seen, asked) = phone.is_asked().await;
        does(seen, asked).await;
    };
    phone.told(host).await.0
}

/// What comes of it where the host answers so, and stays until the phone is gone.
async fn answers(status: u16, body: &str) -> Came {
    let phone = AtRest::new(&patient()).await;
    phone.told(phone.answers(status, body)).await.0
}

fn refused(status: u16) -> Came {
    let error = "Not so.".to_owned();
    Err(AskError::Refused { status, error }.into())
}

#[tokio::test]
async fn the_host_is_told_once_and_hears_a_goodbye_and_nothing_else_happens() {
    let phone = AtRest::new(&quick()).await;
    let host = async {
        let (mut seen, asked) = phone.is_asked().await;
        let head = &asked.head;
        assert_eq!((head.door, head.method), (Door::Push, Method::Post));
        assert_eq!(head.path, "/");
        assert!(head.press.is_none() && head.headers.is_empty());
        assert_eq!(PushRegistration::read(&asked.body), Ok(registration()));
        // It names its relays to each phone that comes in.
        let elsewhere = vec!["https://127.0.0.1:9".to_owned()];
        let word = HostWord::Relays { relays: elsewhere }.framed();
        let says = seen.to_phone.as_mut().expect("the stream of its words");
        says.write_all(&word.expect("is short"))
            .await
            .expect("a phone");
        sleep(Duration::from_millis(100)).await;
        asked.answers(200, "{}").await;
        let another = seen.connection.accept_bi().await;
        assert!(another.is_err(), "it asks for nothing else");
        closed_with(seen.ending).await
    };
    let stands_otherwise = async {
        phone.kept.standing_after(&REACHING).await;
        panic!("the link rests")
    };
    let (came, goodbye) = tokio::select! {
        told = phone.told(host) => told,
        never = stands_otherwise => never,
    };
    assert_eq!((came, goodbye), (TOLD, CloseCode::Done.number()));
    assert_eq!(phone.kept.host(), phone.world.host, "no word was heard");
    phone.world.is_left_alone().await;
    assert_eq!(phone.world.phone.caller.endpoints(), 1);

    // The link is as good as before, and so is the next of these.
    assert_eq!(phone.told(phone.answers(200, "{}")).await.0, TOLD);
    phone.kept.try_now();
    let _seen = phone.world.takes().await;
    stands_up(&phone.kept).await;
    assert_eq!(phone.world.phone.caller.endpoints(), 3);
}

/// As the system starts the job while the app is just being put away.
#[tokio::test]
async fn a_link_that_has_just_been_told_to_rest_says_goodbye_first() {
    let world = world(&quick()).await;
    let (kept, before) = world.up().await;
    let phone = AtRest { world, kept };
    phone.kept.rest();
    let host = async {
        let goodbye = closed_with(before.ending).await;
        assert_eq!(goodbye, CloseCode::Done.number());
        phone.answers(200, "{}").await;
    };
    assert_eq!(phone.told(host).await.0, TOLD);
    assert_eq!(phone.world.phone.caller.endpoints(), 2);
}

/// What the app asked for before it was put away is for a link that it wants, however long that takes.
#[tokio::test]
async fn what_waits_for_a_link_waits_on_and_is_not_asked_over_this_one() {
    let limit = Duration::from_millis(700);
    let limits = Limits {
        link: limit,
        ..quick()
    };
    let phone = AtRest::new(&limits).await;
    let host = async {
        let (seen, asked) = phone.is_asked().await;
        sleep(limit * 2).await;
        asked.answers(200, "{}").await;
        assert!(seen.connection.accept_bi().await.is_err(), "nothing else");
        phone.kept.try_now();
        let (seen, waited) = phone.is_asked().await;
        assert_eq!(waited.head.path, "/index.html");
        waited.answers(200, "{}").await;
        seen
    };
    let file = file();
    let app = async { tokio::join!(phone.kept.ask(&file), phone.tells()) };
    let ((file, came), _seen) = both(app, host).await;
    assert_eq!(came, TOLD);
    assert_eq!(file.map(|answer| answer.status), Ok(200));
}

/// What `kept` says at once, without another endpoint.
async fn says_at_once(world: &World, kept: &Kept) -> Came {
    let opened = world.phone.caller.endpoints();
    let to = registration();
    let came = timeout(SOON / 4, kept.push_register_at_rest(&to).answered()).await;
    assert_eq!(world.phone.caller.endpoints(), opened);
    came.expect("at once")
}

#[tokio::test]
async fn a_link_that_does_not_rest_leaves_it_to_the_app() {
    let world = world(&patient()).await;
    let kept = world.phone.keep(&world.host);
    assert_eq!(says_at_once(&world, &kept).await, NOT_SENT, "it is wanted");
    let seen = world.takes().await;
    stands_up(&kept).await;
    assert_eq!(says_at_once(&world, &kept).await, NOT_SENT, "it is up");
    nothing_more_was_asked(&kept, &seen.connection).await;

    // The app may still have it rest once it is over.
    closes(&seen.connection, CloseCode::NotPaired);
    stands(&kept, &Standing::Over(ReachError::NotPaired)).await;
    kept.rest();
    assert_eq!(says_at_once(&world, &kept).await, NOT_PAIRED);

    let ended = world.phone.keep_at_rest(&world.host);
    ended.end();
    assert_eq!(says_at_once(&world, &ended).await, NOT_SENT, "it has ended");
}

#[tokio::test]
async fn there_is_one_at_a_time() {
    let phone = AtRest::new(&quick()).await;
    let host = async {
        let (seen, asked) = phone.is_asked().await;
        assert_eq!(says_at_once(&phone.world, &phone.kept).await, NOT_SENT);
        asked.answers(200, "{}").await;
        seen
    };
    assert_eq!(phone.told(host).await.0, TOLD);
}

#[tokio::test]
async fn an_app_that_is_back_before_it_began_has_its_link_and_the_host_was_not_told() {
    let phone = AtRest::new(&quick()).await;
    let mut tells = Box::pin(phone.tells());
    // It is left for the task that keeps the link, which has no turn in between.
    tokio::select! {
        biased;
        came = &mut tells => panic!("nobody was asked: {came:?}"),
        () = ready(()) => {}
    }
    assert_eq!(phone.wakes(tells).await, NOT_SENT);
    assert_eq!(phone.world.phone.caller.endpoints(), 1);
}

#[tokio::test]
async fn an_app_that_is_back_before_the_host_let_it_in_has_its_link_at_once() {
    let phone = AtRest::new(&quick()).await;
    let mut tells = Box::pin(phone.tells());
    let _seen = tokio::select! {
        came = &mut tells => panic!("nobody let it in: {came:?}"),
        seen = takes(&phone.world.endpoint, Does::Nothing) => seen,
    };
    assert_eq!(phone.wakes(tells).await, NOT_SENT);
    assert_eq!(phone.world.phone.caller.endpoints(), 2);
}

#[tokio::test]
async fn an_app_that_is_back_before_the_answer_has_its_link_and_nobody_knows() {
    let phone = AtRest::new(&quick()).await;
    let mut tells = Box::pin(phone.tells());
    let _asked = tokio::select! {
        came = &mut tells => panic!("nobody answered: {came:?}"),
        asked = phone.is_asked() => asked,
    };
    assert_eq!(phone.wakes(tells).await, NO_ANSWER);
    assert_eq!(phone.world.phone.caller.endpoints(), 2);
}

/// The goodbye takes two seconds, which an app that is back waits for no more than elsewhere.
#[tokio::test]
async fn an_app_that_is_back_after_the_answer_has_its_link_at_once() {
    let phone = AtRest::new(&quick()).await;
    let mut tells = Box::pin(phone.tells());
    let answers = async {
        let (seen, asked) = phone.is_asked().await;
        asked.answers(200, "{}").await;
        assert_eq!(closed_with(seen.ending).await, CloseCode::Done.number());
    };
    tokio::select! {
        came = &mut tells => panic!("the goodbye takes its time: {came:?}"),
        () = answers => {}
    }
    assert_eq!(phone.wakes(tells).await, TOLD);
    assert_eq!(phone.world.phone.caller.endpoints(), 2);
}

#[tokio::test]
async fn a_host_that_does_not_let_the_phone_in_was_not_told() {
    let try_again = Does::Refuses(hello(&Hello::TryAgain), CloseCode::TryAgain.number());
    let newer = Does::Says(hello(&Hello::Welcome(welcome(&[91]))));
    let all = tokio::join!(
        turned_away(try_again),
        turned_away(newer),
        turned_away(Does::Closes(CloseCode::Going.number())),
        refused_the_call(),
    );
    assert_eq!(all, (NOT_SENT, NOT_SENT, NOT_SENT, NOT_SENT));
}

/// By that alone the app would not forget the host: only an open link has it do that.
#[tokio::test]
async fn a_definite_not_paired_is_told_and_the_link_finds_it_out_by_itself() {
    let not_paired = || {
        let code = CloseCode::NotPaired.number();
        Does::Refuses(hello(&Hello::NotPaired), code)
    };
    let instead = does(|seen, _asked| async move {
        closes(&seen.connection, CloseCode::NotPaired);
    });
    let all = tokio::join!(turned_away(not_paired()), instead);
    assert_eq!(all, (NOT_PAIRED, NOT_PAIRED));

    let phone = AtRest::new(&patient()).await;
    assert_eq!(phone.turned_away(not_paired()).await, NOT_PAIRED);
    phone.world.is_left_alone().await;
    phone.kept.try_now();
    takes(&phone.world.endpoint, not_paired()).await;
    stands(&phone.kept, &Standing::Over(ReachError::NotPaired)).await;
}

#[tokio::test]
async fn a_refusal_a_host_that_is_too_old_and_one_that_goes_are_told_apart() {
    let no = r#"{"error":"Not so."}"#;
    let goes = does(|seen, _asked| async move { closes(&seen.connection, CloseCode::Going) });
    let all = tokio::join!(
        answers(400, no),
        answers(409, no),
        answers(503, no),
        answers(404, r#"{"error":"Nothing is here."}"#),
        goes,
    );
    let too_old = Err(PushError::TooOld);
    let apart = (refused(400), refused(409), refused(503), too_old, NO_ANSWER);
    assert_eq!(all, apart);
}

#[tokio::test]
async fn it_is_over_in_time_whether_nobody_is_there_or_nobody_answers() {
    let usual = Limits::default();
    let all = usual.at_rest + usual.farewell;
    assert_eq!(all, Duration::from_secs(20), "what the job waits at most");

    let soon = Limits {
        at_rest: Duration::from_secs(2),
        ..patient()
    };
    let (gone, silent) = tokio::join!(AtRest::new(&soon), AtRest::new(&soon));
    gone.world.endpoint.close().await;
    let since = Instant::now();
    let ((nobody, ()), (no_answer, (seen, _asked))) = tokio::join!(
        gone.told(async {}),
        silent.told(async {
            let (seen, asked) = silent.is_asked().await;
            (closed_with(seen.ending).await, asked)
        }),
    );
    assert_eq!((nobody, no_answer), (NOT_SENT, NO_ANSWER));
    assert_eq!(seen, CloseCode::Done.number(), "it said goodbye");
    let took = since.elapsed();
    assert!(took >= soon.at_rest, "it waited: {took:?}");
    assert!(
        took < soon.at_rest + soon.farewell + soon.farewell,
        "{took:?}"
    );
}

/// The host's end of a connection over which it was asked and has not answered, once `ends` was done.
async fn ended_in_the_middle(phone: &AtRest, ends: impl Future<Output = ()>) -> Came {
    let host = async {
        let (seen, _asked) = phone.is_asked().await;
        ends.await;
        let goodbye = closed_with(seen.ending).await;
        assert_eq!(goodbye, CloseCode::Done.number());
    };
    both(phone.tells(), host).await.0
}

#[tokio::test]
async fn whatever_ends_the_link_ends_this_too_and_leaves_nothing_open() {
    let limits = quick();
    let (ended, closed) = tokio::join!(AtRest::new(&limits), AtRest::new(&limits));
    let all = tokio::join!(
        ended_in_the_middle(&ended, async { ended.kept.end() }),
        ended_in_the_middle(&closed, closed.world.phone.close()),
    );
    assert_eq!(all, (NO_ANSWER, NO_ANSWER));
    for phone in [ended, closed] {
        stands(&phone.kept, &Standing::Stopped).await;
        has_nothing_open(&phone.world.phone).await;
        phone.world.is_left_alone().await;
        assert_eq!(phone.world.phone.caller.endpoints(), 1);
    }

    let phone = AtRest::new(&limits).await;
    let ends = async {
        let _seen = takes(&phone.world.endpoint, Does::Nothing).await;
        phone.kept.end();
    };
    let (came, ()) = both(phone.tells(), ends).await;
    assert_eq!(came, NOT_SENT, "the host had not let it in");
    has_nothing_open(&phone.world.phone).await;
}

/// The app shows another host by now, or this one anew.
#[tokio::test]
async fn another_link_of_the_same_phone_ends_it_and_is_not_disturbed() {
    let phone = AtRest::new(&quick()).await;
    let world = &phone.world;
    let host = async {
        let (_seen, _asked) = phone.is_asked().await;
        world.up().await
    };
    let (came, (kept, seen)) = both(phone.tells(), host).await;
    assert_eq!(came, NO_ANSWER);
    stands(&phone.kept, &Standing::Stopped).await;
    // Longer than whatever this left to be let go of could take.
    sleep(SOON + SOON / 4).await;
    nothing_more_was_asked(&kept, &seen.connection).await;
    assert_eq!(seen.connection.close_reason(), None);
}

/// Gives it up once the host is as far as this. Nothing is open soon after, and the host hears so.
async fn given_up(phone: &AtRest, host: impl Future<Output = Seen>) {
    let seen = tokio::select! {
        came = phone.tells() => panic!("nobody answered: {came:?}"),
        seen = host => seen,
    };
    has_nothing_open(&phone.world.phone).await;
    let ended = timeout(SOON, seen.ending).await;
    assert!(ended.is_ok(), "the host hears of it");
    assert_eq!(phone.kept.standing(), REACHING);
}

/// Whoever calls next has to wait for a call that is under way.
#[tokio::test]
async fn another_link_of_the_same_phone_does_not_wait_for_a_host_that_says_nothing() {
    let phone = AtRest::new(&quick()).await;
    let world = &phone.world;
    let host = async {
        let _silent = takes(&world.endpoint, Does::Nothing).await;
        timeout(SOON, world.up()).await.expect("at once")
    };
    let (came, _up) = both(phone.tells(), host).await;
    assert_eq!(came, NOT_SENT);
}

/// As Kotlin lets go of it without a word.
#[tokio::test]
async fn one_that_is_given_up_leaves_nothing_open_and_the_next_goes_through() {
    let phone = AtRest::new(&quick()).await;
    given_up(&phone, takes(&phone.world.endpoint, Does::Nothing)).await;
    given_up(&phone, async { phone.is_asked().await.0 }).await;
    assert_eq!(phone.told(phone.answers(200, "{}")).await.0, TOLD);
    assert_eq!(phone.world.phone.caller.endpoints(), 3);
}

/// What the app hears once it has ended `begun`: at once, though the goodbye takes two seconds.
async fn says_once_ended(begun: &RegisteringAtRest) -> Came {
    begun.end();
    let came = timeout(SOON / 4, begun.answered()).await;
    came.expect("at once")
}

/// What comes of it where the app ends it once the host is as far as this. Nothing is open soon
/// after, the host hears so, and the link rests on.
async fn ended(phone: &AtRest, host: impl Future<Output = Seen>) -> Came {
    let begun = phone.begins();
    let seen = timeout(PATIENCE, host).await.expect("a call");
    let came = says_once_ended(&begun).await;
    let open = phone.world.phone.caller.bound().await;
    assert!(open.is_some(), "the goodbye takes its time");
    has_nothing_open(&phone.world.phone).await;
    let ended = timeout(SOON, seen.ending).await;
    assert!(ended.is_ok(), "the host hears of it");
    assert_eq!(phone.kept.standing(), REACHING);
    came
}

/// As the system stops the job, mostly since the network went.
#[tokio::test]
async fn one_that_the_app_ends_says_at_once_whether_it_had_gone_out() {
    let phone = AtRest::new(&quick()).await;
    let connects = takes(&phone.world.endpoint, Does::Nothing);
    assert_eq!(ended(&phone, connects).await, NOT_SENT);
    let is_asked = async { phone.is_asked().await.0 };
    assert_eq!(ended(&phone, is_asked).await, NO_ANSWER);
    phone.world.is_left_alone().await;
    assert_eq!(phone.told(phone.answers(200, "{}")).await.0, TOLD);
    assert_eq!(phone.world.phone.caller.endpoints(), 3);
}

/// The host does nothing with half of it, so the job may come again.
#[tokio::test]
async fn a_request_that_had_not_gone_out_whole_was_not_sent_though_the_host_let_the_phone_in() {
    let phone = AtRest::new(&quick()).await;
    // More than may be on its way while the host reads none of it.
    let long = PushRegistration {
        address: PushAddress::new("a".repeat(4 << 20)),
        ..registration()
    };
    let half_sent = async || {
        let begun_at_rest = phone.kept.push_register_at_rest(&long);
        let seen = phone.world.takes().await;
        let half = begun(&seen.connection).await;
        (begun_at_rest, seen, half)
    };
    let (ended, _seen, _half) = half_sent().await;
    assert_eq!(says_once_ended(&ended).await, NOT_SENT);
    has_nothing_open(&phone.world.phone).await;

    let (woken, _seen, _half) = half_sent().await;
    assert_eq!(phone.wakes(woken.answered()).await, NOT_SENT);
}

/// To ask for the answer is not to end it, and neither is to stop asking.
#[tokio::test]
async fn one_that_is_ended_during_the_goodbye_has_its_answer_at_once() {
    let phone = AtRest::new(&quick()).await;
    let begun = phone.begins();
    let (seen, asked) = phone.is_asked().await;
    let early = timeout(Duration::from_millis(50), begun.answered()).await;
    assert!(early.is_err(), "nobody answered: {early:?}");
    asked.answers(200, "{}").await;
    assert_eq!(closed_with(seen.ending).await, CloseCode::Done.number());
    let early = timeout(Duration::from_millis(50), begun.answered()).await;
    assert!(early.is_err(), "the goodbye takes its time: {early:?}");
    assert_eq!(says_once_ended(&begun).await, TOLD);
}

#[tokio::test]
async fn one_that_is_over_keeps_its_answer_and_ends_nothing_that_comes_after_it() {
    let phone = AtRest::new(&quick()).await;
    let first = phone.begins();
    let (came, ()) = both(first.answered(), phone.answers(200, "{}")).await;
    assert_eq!(came, TOLD);

    let second = phone.begins();
    // The second is not even taken up yet.
    first.end();
    let host = async {
        let (seen, asked) = phone.is_asked().await;
        first.end();
        sleep(Duration::from_millis(100)).await;
        asked.answers(200, "{}").await;
        let _gone = seen.connection.closed().await;
    };
    assert_eq!(both(second.answered(), host).await.0, TOLD);
    drop(second);
    assert_eq!(says_once_ended(&first).await, TOLD);
}

/// One that is ended before the link has come to rest is not made up for, and the next may wait in
/// its place.
#[tokio::test]
async fn one_that_was_ended_before_it_began_never_begins() {
    let world = world(&quick()).await;
    let (kept, _seen) = world.up().await;
    let phone = AtRest { world, kept };
    phone.kept.rest();
    let first = phone.begins();
    assert_eq!(says_once_ended(&first).await, NOT_SENT);
    let given_up = timeout(Duration::from_millis(50), phone.tells()).await;
    assert!(given_up.is_err(), "the goodbye takes its time");
    comes_to_rest(&phone.world.phone, &phone.kept).await;
    phone.world.is_left_alone().await;
    assert_eq!(phone.world.phone.caller.endpoints(), 1);
}

/// What comes of it where the app ends it in the same moment as it is back, once the host is as far
/// as this. Its link comes up as always.
async fn ended_as_it_wakes<T>(ends_first: bool, host: impl AsyncFn(&AtRest) -> T) -> Came {
    let phone = AtRest::new(&quick()).await;
    let begun = phone.begins();
    let _as_far = host(&phone).await;
    if ends_first {
        begun.end();
    }
    let ends = async {
        begun.end();
        begun.answered().await
    };
    phone.wakes(ends).await
}

/// The user opens the app just as the system stops the job.
#[tokio::test]
async fn an_app_that_is_back_as_it_ends_this_has_its_link() {
    for ends_first in [true, false] {
        let all = tokio::join!(
            ended_as_it_wakes(ends_first, async |_phone| ()),
            ended_as_it_wakes(ends_first, async |phone| {
                takes(&phone.world.endpoint, Does::Nothing).await
            }),
            ended_as_it_wakes(ends_first, async |phone| phone.is_asked().await),
        );
        assert_eq!(all, (NOT_SENT, NOT_SENT, NO_ANSWER));
    }
}

#[tokio::test]
async fn one_that_is_ended_late_leaves_the_link_alone_that_is_wanted_by_then() {
    let phone = AtRest::new(&quick()).await;
    let before = phone.begins();
    phone.kept.try_now();
    let seen = phone.world.takes().await;
    stands_up(&phone.kept).await;
    let beside = phone.begins();
    for late in [before, beside] {
        assert_eq!(says_once_ended(&late).await, NOT_SENT);
    }
    phone.world.is_left_alone().await;
    nothing_more_was_asked(&phone.kept, &seen.connection).await;
    assert_eq!(phone.world.phone.caller.endpoints(), 1);
}

#[tokio::test]
async fn nothing_tells_where_the_phone_gets_its_pushes() {
    let phone = AtRest::new(&patient()).await;
    let mut said = Vec::new();
    let host = async {
        let (seen, asked) = phone.is_asked().await;
        let beside = phone.begins();
        said.push(format!(
            "{beside:?} {:?} {:?}",
            phone.kept, phone.world.phone
        ));
        closes(&seen.connection, CloseCode::Going);
        drop(asked);
    };
    let (came, ()) = phone.told(host).await;
    for came in [
        came,
        NOT_SENT,
        NOT_PAIRED,
        refused(409),
        Err(PushError::TooOld),
    ] {
        let error = came.expect_err("a failure");
        said.push(format!("{error:?} {error}"));
    }
    let said = said.join("\n");
    let to = serde_json::to_value(registration()).expect("JSON");
    for secret in ["address", "signer", "key", "secret"] {
        let secret = to[secret].as_str().expect("is written");
        assert!(!said.contains(secret), "{said}");
    }
}
