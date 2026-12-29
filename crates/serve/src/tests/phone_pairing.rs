//! Phones that pair: as the app is (`swarmed-phone`), and callers of the tests' own, through iroh's
//! relay on loopback, against the loop `follow_remote` runs. What the user does is asked of the core,
//! as the command that shows the code asks it.

use std::time::Duration;

use iroh::endpoint::{Connection, RecvStream, SendStream};
use iroh::{Endpoint, EndpointAddr, RelayMap, SecretKey};
use swarmed_core::{PhoneConnection, PhonePairingStage, PhonePairingTimes};
use swarmed_phone::{Code, Pair, PairError, Pairing, Phone, PhoneKey, ReachError};
use swarmed_protocol::{
    ALPN, Answer, Claim, CloseCode, Hello, PairingCode, PairingWord, SPOKEN, frame,
};
use tokio::time::timeout;

use super::phone_world::{
    Ending, PATIENCE, REFUSED, Relay, Running, StandIn, Valve, World, behind, beside, closed_with,
    ending_of, framed_body, hurried, limited, no_checks, opened, phone, raw, reached_soon, relay,
    through, until, until_told, world, world_with,
};
use crate::LOOK_EVERY;
use crate::phone::{Limits, Ways};

/// Long enough for a word to have come that is on its way.
const A_MOMENT: Duration = Duration::from_millis(700);

/// Long enough for the host to have looked at its settings again.
const A_LOOK: Duration = LOOK_EVERY.saturating_add(Duration::from_millis(500));

/// A host whose user has asked for a code, with its way in up. Nobody is paired.
struct Pairs {
    host: World,
    relay: Relay,
    shown: Shown,
    up: Running,
}

/// A code the user was shown, as if n0's relays were the one of the tests.
struct Shown {
    id: i64,
    code: PairingCode,
}

impl Shown {
    fn new(host: &World, relay: &Relay) -> Self {
        let mut shown = Self::as_it_is(host);
        shown.code.relays = vec![relay.url.to_string()];
        shown
    }

    /// The same, with the relays the user named.
    fn as_it_is(host: &World) -> Self {
        let started = host.core.phone_pairing_start().expect("starts");
        Self {
            id: started.id,
            code: PairingCode::read(&started.code).expect("a code"),
        }
    }

    /// The code as the app reads it.
    fn read(&self) -> Code {
        Code::read(&self.code.written()).expect("a code")
    }

    /// The key it holds the seed of.
    fn key(&self) -> SecretKey {
        SecretKey::from_bytes(&self.code.secret)
    }
}

async fn pairs() -> Pairs {
    Pairs::on(world(), no_checks()).await
}

/// The same, where the parts of a pairing last as long as `times` says.
async fn pairs_with(times: PhonePairingTimes) -> Pairs {
    Pairs::on(world_with(times), no_checks()).await
}

impl Pairs {
    async fn on(host: World, limits: Limits) -> Self {
        let relay = relay().await;
        let ways = limited(&relay.map, limits);
        Self::at_a_relay(host, relay, ways).await
    }

    /// The same, where the user may name `other` as the relay.
    async fn beside(other: &RelayMap) -> Self {
        let relay = relay().await;
        let ways = Ways {
            limits: hurried(),
            ..beside(&relay.map, &[other])
        };
        Self::at_a_relay(world(), relay, ways).await
    }

    async fn at_a_relay(host: World, relay: Relay, ways: Ways) -> Self {
        let shown = Shown::new(&host, &relay);
        let pairs = Self {
            up: host.up(ways).await,
            host,
            relay,
            shown,
        };
        // The pairing hears that a relay has answered a moment after the core does.
        let has_heard = |now: &_| {
            !matches!(
                now,
                PhonePairingStage::Unheard | PhonePairingStage::NoRelay(_)
            )
        };
        pairs.stands(has_heard).await;
        pairs
    }

    /// Has the user ask for another code, which ends the one before.
    fn shows_another(&mut self) {
        self.shown = Shown::new(&self.host, &self.relay);
    }

    /// The same, with a code that names the relays the user did.
    fn shows_as_it_is(&mut self) {
        self.shown = Shown::as_it_is(&self.host);
    }

    /// Whether the code can still be used.
    fn waits(&self) -> bool {
        matches!(self.stage(), PhonePairingStage::Waits { .. })
    }

    /// Has the user end it.
    fn ends(&self) {
        let ended = self.host.core.phone_pairing_end(self.shown.id);
        ended.expect("ends");
    }

    /// The user's answer. Says whether a phone was paired.
    fn answers(&self, yes: bool) -> bool {
        let answered = self.host.core.phone_pairing_answer(self.shown.id, yes);
        answered.expect("answers").is_some()
    }

    /// Has `app` scan the code, up to where the user is asked.
    async fn asked_by(&self, app: &Phone) -> Pairing {
        match app.pair(&self.shown.read(), "Phone").await {
            Ok(Pair::Asked(pairing)) => pairing,
            other => panic!("the user is not asked: {other:?}"),
        }
    }

    /// Has a caller of the tests' own claim the code for the phone of `key`.
    async fn claimed_for(&self, key: &PhoneKey) {
        let mut claiming = self.called(self.shown.key()).await;
        claiming.claims("Phone", key).await;
        assert_eq!(claiming.word().await, PairingWord::CallAgain);
    }

    /// Has `app` scan the code, which pairs nobody.
    async fn turned_away(&self, app: &Phone) -> PairError {
        let paired = app.pair(&self.shown.read(), "Phone").await;
        paired.expect_err("pairs nobody")
    }

    /// Nobody is on the list of paired devices.
    fn nobody_is_paired(&self) -> bool {
        self.host.core.paired_devices().expect("lists").is_empty()
    }

    /// Where callers of the tests' own find the host.
    fn at(&self) -> EndpointAddr {
        through(&self.relay, self.host.id())
    }

    fn stage(&self) -> PhonePairingStage {
        let stage = self.host.core.phone_pairing_look(self.shown.id);
        stage.expect("looks")
    }

    /// Waits until the pairing stands as `wanted` says.
    async fn stands(&self, wanted: impl Fn(&PhonePairingStage) -> bool) -> PhonePairingStage {
        until("the pairing to stand as it should", || {
            Some(self.stage()).filter(&wanted)
        })
        .await
    }

    /// Calls with `key`, by the relay alone, up to where the host has said that it may pair.
    async fn called(&self, key: SecretKey) -> Called {
        Called::by(&relayed(key, &self.relay).await, self.at()).await
    }
}

/// A caller that has no way but through `relay`, and is connected to it.
async fn relayed(key: SecretKey, relay: &Relay) -> Endpoint {
    let caller = opened(raw(key, Some(&relay.map)).clear_ip_transports()).await;
    let online = timeout(PATIENCE, caller.online()).await;
    online.expect("comes to the relay");
    caller
}

/// The key as iroh has it.
fn secret(key: &PhoneKey) -> SecretKey {
    SecretKey::from_bytes(&key.to_bytes())
}

/// A call of the tests' own to a host that said that it may pair.
struct Called {
    _caller: Endpoint,
    connection: Connection,
    ending: Ending,
    to_host: SendStream,
    from_host: RecvStream,
}

impl Called {
    async fn by(caller: &Endpoint, host: EndpointAddr) -> Self {
        let met = async {
            let connection = caller.connect(host, ALPN).await.expect("connects");
            let ending = ending_of(&connection);
            let (to_host, from_host) = connection.accept_bi().await.expect("a first word");
            Self {
                _caller: caller.clone(),
                connection,
                ending,
                to_host,
                from_host,
            }
        };
        let mut met = timeout(PATIENCE, met).await.expect("in time");
        let hello = Hello::read(&met.body().await);
        assert!(matches!(hello, Hello::Pair(_)), "{hello:?}");
        met
    }

    /// The body of what the host says next.
    async fn body(&mut self) -> Vec<u8> {
        let body = framed_body(&mut self.from_host, frame::FIRST_MESSAGE);
        timeout(PATIENCE, body).await.expect("in time")
    }

    async fn word(&mut self) -> PairingWord {
        PairingWord::read(&self.body().await)
    }

    /// Whether it still waits: the host says nothing more and stays, for longer than it takes to
    /// look at the core again.
    async fn still_waits(&mut self) -> bool {
        timeout(A_MOMENT, self.word()).await.is_err() && self.connection.close_reason().is_none()
    }

    async fn says(&mut self, frame: &[u8]) {
        self.to_host.write_all(frame).await.expect("says");
    }

    /// Answers the host as an app that speaks what it does.
    async fn answers(&mut self) {
        let answer = Answer::to(SPOKEN, "0.1.0 (tests)").framed();
        self.says(&answer.expect("fits")).await;
    }

    /// Answers as an app that speaks no number the host does, and is told so.
    async fn does_not_fit(&mut self) {
        let answer = Answer::to(&[u32::MAX], "9.9.9").framed();
        self.says(&answer.expect("fits")).await;
        let code = closed_with(&mut self.ending).await;
        assert_eq!(code, CloseCode::VersionsDoNotFit);
    }

    /// Claims the code for the phone of `key`.
    async fn claims(&mut self, name: &str, key: &PhoneKey) {
        self.answers().await;
        let claim = Claim {
            name: name.to_owned(),
            key: key.public(),
        };
        self.says(&claim.framed().expect("fits")).await;
    }
}

/// Limits under which no caller's time is over before a test has given up: what ends or is free by
/// then is so for another reason.
fn no_end() -> Limits {
    Limits {
        meeting: PATIENCE * 2,
        ..no_checks()
    }
}

/// Whether the pairing is that of the phone called `wanted`, whose user was not asked yet.
fn scanned_by(wanted: &str) -> impl Fn(&PhonePairingStage) -> bool {
    move |now| matches!(now, PhonePairingStage::Scanned { name, .. } if name == wanted)
}

/// How a pairing that asks its user ended for the phone.
async fn told(pairing: &Pairing) -> Result<(), PairError> {
    let told = timeout(PATIENCE, pairing.answered()).await;
    told.expect("hears how it ended")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stranger_is_refused_while_a_code_waits() {
    let pairs = pairs().await;
    assert!(pairs.waits());
    let at = pairs.host.host(&[&pairs.relay.url]);
    let stranger = phone(&PhoneKey::generate());
    assert_eq!(stranger.reach(&at).await.err(), Some(REFUSED));
    // So is one with a code of this host that is not the one that waits.
    let mut code = pairs.shown.code.clone();
    code.secret = PhoneKey::generate().to_bytes();
    let code = Code::read(&code.written()).expect("a code");
    let told = stranger.pair(&code, "Stranger").await;
    assert_eq!(told.err(), Some(PairError::NotKnown));
    assert!(pairs.waits());
}

/// Its key is still known from the first code, whose end it must not hear again.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_refused_on_one_code_pairs_with_the_next_one_right_after() {
    let mut pairs = pairs().await;
    let app = phone(&PhoneKey::generate());
    let refused = pairs.asked_by(&app).await;
    pairs.answers(false);
    assert_eq!(told(&refused).await, Err(PairError::Refused));

    pairs.shows_another();
    let waits = |now: &PhonePairingStage| matches!(now, PhonePairingStage::Waits { .. });
    pairs.stands(waits).await;
    let pairing = pairs.asked_by(&app).await;
    assert!(pairs.answers(true));
    assert_eq!(told(&pairing).await, Ok(()));
    let reached = app.reach(pairs.shown.read().host()).await;
    reached.expect("gets in");
}

/// An app calls with its own key before it claims a code, and hangs up when it hears that it may
/// pair. The user is asked only about a phone that has said that it fits.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_does_not_answer_the_host_makes_no_number() {
    let pairs = pairs().await;
    let key = PhoneKey::generate();
    pairs.claimed_for(&key).await;
    let caller = relayed(secret(&key), &pairs.relay).await;
    let hangs_up = Called::by(&caller, pairs.at()).await;
    hangs_up.connection.close(0_u32.into(), b"");
    let _silent = Called::by(&caller, pairs.at()).await;
    let mut newer = Called::by(&caller, pairs.at()).await;
    newer.does_not_fit().await;
    tokio::time::sleep(A_MOMENT).await;
    assert!(scanned_by("Phone")(&pairs.stage()), "{:?}", pairs.stage());

    let mut asking = Called::by(&caller, pairs.at()).await;
    asking.answers().await;
    let word = asking.word().await;
    assert!(matches!(word, PairingWord::Number { .. }), "{word:?}");
}

/// A relay passes what comes for a key to the endpoint alone that came with it last, and both
/// phones come with the code's.
#[tokio::test(flavor = "multi_thread")]
async fn of_two_phones_with_one_code_the_second_hears_used_and_the_first_gets_its_number() {
    let pairs = pairs().await;
    let (first, second) = (PhoneKey::generate(), PhoneKey::generate());
    let mut of_first = pairs.called(pairs.shown.key()).await;
    let for_second = relayed(pairs.shown.key(), &pairs.relay).await;
    of_first.claims("First", &first).await;
    pairs.stands(scanned_by("First")).await;
    let cut_off = timeout(A_MOMENT, of_first.word()).await;
    assert!(cut_off.is_err(), "it heard {cut_off:?}");

    let mut of_second = Called::by(&for_second, pairs.at()).await;
    of_second.claims("Second", &second).await;
    assert_eq!(of_second.word().await, PairingWord::Used);

    let mut asking = pairs.called(secret(&first)).await;
    asking.answers().await;
    let PairingWord::Number { number, .. } = asking.word().await else {
        panic!("no number");
    };
    let now = pairs.stage();
    let PhonePairingStage::Asks {
        name,
        number: asked,
        ..
    } = &now
    else {
        panic!("not asked: {now:?}");
    };
    assert_eq!((name.as_str(), asked), ("First", &number));
}

/// Neither hears a word of the other. Which one is first is anybody's guess.
#[tokio::test(flavor = "multi_thread")]
async fn of_two_phones_that_scan_one_code_at_once_one_is_asked_for_and_the_other_hears_used() {
    let pairs = pairs().await;
    let (one, other) = (phone(&PhoneKey::generate()), phone(&PhoneKey::generate()));
    let code = pairs.shown.read();
    let told = tokio::join!(one.pair(&code, "One"), other.pair(&code, "Other"));
    let (asked, (late, why)) = match told {
        (Ok(Pair::Asked(asked)), Err(why)) => (asked, (other, why)),
        (Err(why), Ok(Pair::Asked(asked))) => (asked, (one, why)),
        told => panic!("not one of the two: {told:?}"),
    };
    // Cut off by the first at the relay, it may have heard nothing.
    if why != PairError::Used {
        assert!(matches!(why, PairError::NotReached(_)), "{why:?}");
        assert_eq!(pairs.turned_away(&late).await, PairError::Used);
    }
    assert!(pairs.answers(true));
    assert_eq!(self::told(&asked).await, Ok(()));
}

/// The reply to a claim is lost where the way back is shut.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_heard_nothing_of_its_claim_claims_again_and_no_other_takes_its_place() {
    let pairs = pairs().await;
    let (key, other) = (PhoneKey::generate(), PhoneKey::generate());
    let valve = Valve::new().await;
    let caller = behind(&valve, &pairs.relay, pairs.shown.key()).await;
    let mut unheard = Called::by(&caller, pairs.at()).await;
    valve.turn(false);
    unheard.claims("Phone", &key).await;
    pairs.stands(scanned_by("Phone")).await;

    let mut of_other = pairs.called(pairs.shown.key()).await;
    of_other.claims("Other", &other).await;
    assert_eq!(of_other.word().await, PairingWord::Used);
    let mut again = pairs.called(pairs.shown.key()).await;
    again.claims("Phone", &key).await;
    assert_eq!(again.word().await, PairingWord::CallAgain);
    assert!(scanned_by("Phone")(&pairs.stage()));

    let app = phone(&key);
    let pairing = pairs.asked_by(&app).await;
    assert!(pairs.answers(true));
    assert_eq!(told(&pairing).await, Ok(()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_pairs_with_a_code_a_number_and_a_yes_and_then_gets_in() {
    let pairs = pairs().await;
    let app = phone(&PhoneKey::generate());
    let pairing = pairs.asked_by(&app).await;
    let now = pairs.stage();
    let PhonePairingStage::Asks { name, number, .. } = &now else {
        panic!("not asked: {now:?}");
    };
    assert_eq!(
        (name.as_str(), number.as_str()),
        ("Phone", pairing.number())
    );
    assert_ne!(pairing.host_name(), "");
    assert!(pairs.nobody_is_paired());

    assert!(pairs.answers(true));
    assert_eq!(told(&pairing).await, Ok(()));
    // Its app has said what it is as it paired, and nothing of that is kept before it gets in.
    let paired = pairs.host.core.paired_devices().expect("lists");
    assert!(matches!(&paired[..], [device] if device.app.is_none()));
    let link = app.reach(pairs.shown.read().host()).await;
    assert_eq!(link.expect("gets in").has_ended(), None);
    let now = pairs.stage();
    let PhonePairingStage::Paired(device) = &now else {
        panic!("not paired: {now:?}");
    };
    assert!(pairs.host.seen(device.id));
    // The yes was for that phone alone.
    let stranger = phone(&PhoneKey::generate());
    let reached = stranger.reach(pairs.shown.read().host()).await;
    assert_eq!(reached.err(), Some(REFUSED));
}

/// What ends a pairing whose user is asked, and what its phone hears.
type PairingEnd = (&'static str, fn(&mut Pairs), PairError);

const ENDINGS: [PairingEnd; 3] = [
    (
        "a no",
        |pairs| assert!(!pairs.answers(false)),
        PairError::Refused,
    ),
    ("its end", |pairs| pairs.ends(), PairError::Ended),
    ("another code", Pairs::shows_another, PairError::Ended),
];

/// With nobody paired, the way in would be shut by then but for the time a pairing stays known. That
/// is for its phone alone: a stranger is refused before the end and after it.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_nobody_said_yes_to_hears_why_and_is_not_in_and_no_stranger_is_either() {
    for (what, end, told_why) in ENDINGS {
        let mut pairs = pairs().await;
        let (app, stranger) = (phone(&PhoneKey::generate()), phone(&PhoneKey::generate()));
        let pairing = pairs.asked_by(&app).await;
        let host = pairs.shown.read().host().clone();
        let reached = stranger.reach(&host).await;
        assert_eq!(reached.err(), Some(REFUSED), "before {what}");

        end(&mut pairs);
        assert_eq!(told(&pairing).await, Err(told_why), "{what}");
        assert!(pairs.nobody_is_paired(), "{what}");
        let reached = stranger.reach(&host).await;
        assert_eq!(reached.err(), Some(REFUSED), "after {what}");
        // It is open still, or this one would be refused too.
        let reached = app.reach(&host).await;
        assert_eq!(reached.err(), Some(ReachError::TryAgain), "{what}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_code_that_was_ended_before_it_was_scanned_says_so() {
    let mut pairs = pairs().await;
    assert!(pairs.waits());
    let earlier = pairs.shown.read();
    pairs.shows_another();
    let app = phone(&PhoneKey::generate());
    let replaced = app.pair(&earlier, "Phone").await;
    assert_eq!(replaced.err(), Some(PairError::Ended));
    pairs
        .stands(|now| matches!(now, PhonePairingStage::Waits { .. }))
        .await;
    pairs.ends();
    assert_eq!(pairs.turned_away(&app).await, PairError::Ended);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_code_whose_time_is_over_pairs_nobody() {
    let pairs = pairs_with(PhonePairingTimes {
        code: 1,
        ..PhonePairingTimes::default()
    })
    .await;
    pairs
        .stands(|now| matches!(now, PhonePairingStage::Expired))
        .await;
    let key = PhoneKey::generate();
    assert_eq!(pairs.turned_away(&phone(&key)).await, PairError::Expired);
    let at = pairs.host.host(&[&pairs.relay.url]);
    assert_eq!(phone(&key).reach(&at).await.err(), Some(REFUSED));
    assert!(pairs.nobody_is_paired());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_whose_user_says_nothing_hears_that_nobody_said_yes_in_time() {
    let pairs = pairs_with(PhonePairingTimes {
        answer: 4,
        ..PhonePairingTimes::default()
    })
    .await;
    let app = phone(&PhoneKey::generate());
    let pairing = pairs.asked_by(&app).await;
    assert_eq!(told(&pairing).await, Err(PairError::Unanswered));
    let now = pairs.stage();
    assert!(
        matches!(&now, PhonePairingStage::Unanswered { name } if name == "Phone"),
        "{now:?}"
    );
    assert!(!pairs.answers(true), "a yes counts after its time");
    assert!(pairs.nobody_is_paired());
}

/// As when the command that asked was killed.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_whose_question_nobody_shows_any_more_hears_that_it_is_over() {
    let pairs = pairs_with(PhonePairingTimes {
        lease: 6,
        ..PhonePairingTimes::default()
    })
    .await;
    let app = phone(&PhoneKey::generate());
    let pairing = tokio::select! {
        pairing = pairs.asked_by(&app) => pairing,
        ended = pairs.stands(|now| *now == PhonePairingStage::Ended) => panic!("{ended:?}"),
    };
    assert_eq!(told(&pairing).await, Err(PairError::Ended));
    assert!(!pairs.answers(true), "a yes counts though nobody asked");
    assert!(pairs.nobody_is_paired());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_whose_protocol_does_not_fit_leaves_the_code_as_it_was() {
    let pairs = pairs().await;
    pairs.called(pairs.shown.key()).await.does_not_fit().await;
    assert!(pairs.waits());
    pairs.asked_by(&phone(&PhoneKey::generate())).await;
}

/// Each is met as one that pairs, which [`Called::by`] sees to, and as nothing more.
#[tokio::test(flavor = "multi_thread")]
async fn neither_the_codes_key_nor_that_of_a_phone_that_waits_gets_in() {
    let pairs = pairs().await;
    let at = pairs.host.host(&[&pairs.relay.url]);
    let of_code = phone(&PhoneKey::from_bytes(&pairs.shown.code.secret));
    let key = PhoneKey::generate();
    assert_eq!(of_code.reach(&at).await.err(), Some(ReachError::TryAgain));
    pairs.claimed_for(&key).await;
    for caller in [&of_code, &phone(&key)] {
        let reached = caller.reach(&at).await;
        assert_eq!(reached.err(), Some(ReachError::TryAgain));
    }
    assert!(pairs.nobody_is_paired());
}

/// Another phone is paired, so the way in stays open.
#[tokio::test(flavor = "multi_thread")]
async fn once_a_pairing_is_long_over_both_its_keys_are_strangers() {
    let host = world_with(PhonePairingTimes {
        // Long enough for the phone to hear the end, also on a busy machine.
        known: 4,
        ..PhonePairingTimes::default()
    });
    host.pair(&PhoneKey::generate());
    let pairs = Pairs::on(host, no_checks()).await;
    let app = phone(&PhoneKey::generate());
    let pairing = pairs.asked_by(&app).await;
    pairs.answers(false);
    assert_eq!(told(&pairing).await, Err(PairError::Refused));
    let at = pairs.host.host(&[&pairs.relay.url]);
    until_told(&app, &at, &REFUSED).await;
    let of_code = phone(&PhoneKey::from_bytes(&pairs.shown.code.secret));
    assert_eq!(of_code.reach(&at).await.err(), Some(REFUSED));
    assert_eq!(pairs.turned_away(&app).await, PairError::NotKnown);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_known_phone_is_in_with_no_question_and_uses_no_code_up() {
    let key = PhoneKey::generate();
    let host = world();
    let id = host.pair(&key);
    let pairs = Pairs::on(host, no_checks()).await;
    let app = phone(&key);
    let paired = app.pair(&pairs.shown.read(), "New name").await;
    let Ok(Pair::Known(link)) = paired else {
        panic!("not known: {paired:?}");
    };
    assert_eq!(link.has_ended(), None);
    assert!(pairs.waits());
    let devices = pairs.host.core.paired_devices().expect("lists");
    assert_eq!(devices.len(), 1);
    assert_eq!((devices[0].id, devices[0].name.as_str()), (id, "Phone"));
}

/// It takes the refusal for that of a host that does not know it, and claims the code as a new
/// phone would.
#[tokio::test(flavor = "multi_thread")]
async fn a_known_phone_that_found_no_room_claims_the_code_and_is_in_with_no_question() {
    let key = PhoneKey::generate();
    let host = world();
    host.pair(&key);
    let one_place = Limits {
        shared: 1,
        named: 0,
        refused: Duration::ZERO,
        ..no_end()
    };
    let pairs = Pairs::on(host, one_place).await;
    let app = phone(&key);
    let at = pairs.host.host(&[&pairs.relay.url]);
    let mut claiming = pairs.called(pairs.shown.key()).await;
    assert_eq!(app.reach(&at).await.err(), Some(REFUSED));

    claiming.claims("New name", &key).await;
    assert_eq!(claiming.word().await, PairingWord::CallAgain);
    // Until then it holds the one place.
    assert_eq!(closed_with(claiming.ending).await, CloseCode::Done);
    let link = reached_soon(&app, &at).await;
    assert_eq!(link.has_ended(), None);
    assert!(pairs.waits());
    let devices = pairs.host.core.paired_devices().expect("lists");
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].name, "Phone");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_revoked_phone_is_asked_for_again() {
    let host = world();
    let key = host.revoked();
    let pairs = Pairs::on(host, no_checks()).await;
    let app = phone(&key);
    let pairing = pairs.asked_by(&app).await;
    assert!(pairs.nobody_is_paired());
    assert!(pairs.answers(true));
    assert_eq!(told(&pairing).await, Ok(()));
    let reached = app.reach(pairs.shown.read().host()).await;
    reached.expect("gets in");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_claim_over_its_limit_is_refused_by_its_length_alone() {
    let pairs = Pairs::on(world(), no_end()).await;
    let mut caller = pairs.called(pairs.shown.key()).await;
    caller.answers().await;
    let long = vec![b' '; frame::CLAIM + 1];
    let long = frame::framed(&long, frame::FIRST_MESSAGE).expect("fits a first message");
    caller.says(&long[..frame::PREFIX]).await;
    assert_eq!(closed_with(caller.ending).await, CloseCode::NotUnderstood);
    assert!(pairs.waits());
}

#[tokio::test(flavor = "multi_thread")]
async fn who_has_a_code_and_claims_nothing_is_closed_after_its_time() {
    let limits = Limits {
        meeting: Duration::from_secs(1),
        ..no_checks()
    };
    let pairs = Pairs::on(world(), limits).await;
    let mut caller = pairs.called(pairs.shown.key()).await;
    caller.answers().await;
    assert_eq!(closed_with(caller.ending).await, CloseCode::NotUnderstood);
    assert!(pairs.waits());
}

#[tokio::test(flavor = "multi_thread")]
async fn who_pairs_shares_the_places_of_all_and_keeps_no_paired_phone_out() {
    let host = world();
    let (key, revoked) = (PhoneKey::generate(), host.revoked());
    host.pair(&key);
    let one_place = Limits {
        shared: 1,
        ..no_checks()
    };
    let pairs = Pairs::on(host, one_place).await;
    let at = pairs.host.host(&[&pairs.relay.url]);
    let _claiming = pairs.called(pairs.shown.key()).await;
    assert_eq!(phone(&revoked).reach(&at).await.err(), Some(REFUSED));
    phone(&key).reach(&at).await.expect("gets in");
}

/// Two places are what the app needs to pair: its first call may hold one still as it makes the
/// next. Afterwards both are free.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_waits_for_the_yes_holds_no_place() {
    let host = world();
    let revoked = phone(&host.revoked());
    let two_places = Limits {
        shared: 2,
        refused: Duration::ZERO,
        ..no_end()
    };
    let pairs = Pairs::on(host, two_places).await;
    let app = phone(&PhoneKey::generate());
    let pairing = pairs.asked_by(&app).await;
    let at = pairs.host.host(&[&pairs.relay.url]);
    until_told(&revoked, &at, &ReachError::NotPaired).await;
    let _holds_one = pairs.called(pairs.shown.key()).await;
    until_told(&revoked, &at, &ReachError::NotPaired).await;
    assert!(pairs.answers(true));
    assert_eq!(told(&pairing).await, Ok(()));
}

#[tokio::test(flavor = "multi_thread")]
async fn of_two_connections_that_wait_the_later_one_is_told() {
    let pairs = pairs().await;
    let key = PhoneKey::generate();
    pairs.claimed_for(&key).await;
    let caller = relayed(secret(&key), &pairs.relay).await;
    let mut numbers = Vec::new();
    let mut waiting = Vec::new();
    for _ in 0..2 {
        let mut asking = Called::by(&caller, pairs.at()).await;
        asking.answers().await;
        numbers.push(asking.word().await);
        waiting.push(asking);
    }
    assert!(matches!(numbers[0], PairingWord::Number { .. }));
    assert_eq!(numbers[0], numbers[1]);
    assert_eq!(closed_with(&mut waiting[0].ending).await, CloseCode::Done);
    assert!(pairs.answers(true));
    assert_eq!(waiting[1].word().await, PairingWord::Paired);
}

/// A store that is busy or a key that is away for a moment says nothing of what the user answered.
#[tokio::test(flavor = "multi_thread")]
async fn while_it_cannot_be_told_how_a_pairing_stands_its_phone_goes_on_waiting() {
    let pairs = pairs().await;
    let key = PhoneKey::generate();
    pairs.claimed_for(&key).await;
    let mut asking = pairs.called(secret(&key)).await;
    asking.answers().await;
    let word = asking.word().await;
    assert!(matches!(word, PairingWord::Number { .. }), "{word:?}");

    pairs.host.pairings_readable(false);
    assert!(asking.still_waits().await, "without the store");
    pairs.host.pairings_readable(true);

    let file = pairs.host.paths.phone_host_key();
    let whole = std::fs::read(&file).expect("reads");
    std::fs::write(&file, &whole[..7]).expect("cuts it short");
    let unusable = |now: &PhoneConnection| matches!(now, PhoneConnection::HostKey(_));
    pairs.host.stands(unusable).await;
    assert!(asking.still_waits().await, "without the host key");
    std::fs::write(&file, &whole).expect("puts it back");

    assert!(pairs.answers(true));
    assert_eq!(asking.word().await, PairingWord::Paired);
}

/// The time a pairing stays known after its end keeps nothing open against the user's switches.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_waits_is_cut_off_as_soon_as_either_switch_is_off() {
    for (access, app) in [(true, false), (false, true)] {
        let pairs = pairs().await;
        let key = PhoneKey::generate();
        pairs.claimed_for(&key).await;
        let mut asking = pairs.called(secret(&key)).await;
        asking.answers().await;
        let word = asking.word().await;
        assert!(matches!(word, PairingWord::Number { .. }), "{word:?}");
        pairs.host.set(access, app);
        assert_eq!(closed_with(asking.ending).await, CloseCode::Going);
        let off = |now: &PhoneConnection| *now == PhoneConnection::Off;
        pairs.host.stands(off).await;
    }
}

/// As when the Swarmed that keeps house is started anew while the user is asked.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_waits_is_told_also_when_the_way_in_was_shut_meanwhile() {
    let mut pairs = pairs().await;
    let app = phone(&PhoneKey::generate());
    let pairing = pairs.asked_by(&app).await;
    drop(pairs.up);
    let again = limited(&pairs.relay.map, no_checks());
    pairs.up = pairs.host.up(again).await;
    assert!(pairs.answers(true));
    assert_eq!(told(&pairing).await, Ok(()));
}

/// The code names the relays from before, so it leads nowhere from now on: scanned or not.
#[tokio::test(flavor = "multi_thread")]
async fn a_code_is_over_once_the_relays_are_others_and_the_next_one_names_them() {
    let new = relay().await;
    let mut pairs = Pairs::beside(&new.map).await;
    pairs.host.name_relays(&[new.url.as_str()]);
    let changed = |now: &PhonePairingStage| *now == PhonePairingStage::RelaysChanged;
    pairs.stands(changed).await;

    pairs.shows_as_it_is();
    assert_eq!(pairs.shown.code.relays, [new.url.to_string()]);
    let waits = |now: &PhonePairingStage| matches!(now, PhonePairingStage::Waits { .. });
    pairs.stands(waits).await;
    let app = phone(&PhoneKey::generate());
    let pairing = pairs.asked_by(&app).await;
    pairs.host.name_relays(&[]);
    pairs.stands(changed).await;
    assert_eq!(told(&pairing).await, Err(PairError::Ended));
    assert!(!pairs.answers(true), "a yes counts after the end");

    pairs.host.name_relays(&[new.url.as_str()]);
    tokio::time::sleep(A_LOOK).await;
    pairs.shows_as_it_is();
    pairs.stands(waits).await;
    let pairing = pairs.asked_by(&app).await;
    assert!(pairs.answers(true));
    assert_eq!(told(&pairing).await, Ok(()));
}

/// Nothing is open while nobody is paired and no code waits, and the code opens it: with the
/// relays there are, which it names.
#[tokio::test(flavor = "multi_thread")]
async fn a_code_shown_after_the_relays_changed_stays_also_where_nothing_was_open() {
    let (old, new) = (relay().await, relay().await);
    let host = world();
    let up = host.follow(beside(&old.map, &[&new.map]));
    tokio::time::sleep(A_LOOK).await;
    host.name_relays(&[new.url.as_str()]);
    tokio::time::sleep(A_LOOK).await;
    assert_eq!(host.core.phone_connection(), PhoneConnection::Off);

    let shown = Shown::as_it_is(&host);
    let pairs = Pairs {
        host,
        relay: new,
        shown,
        up,
    };
    pairs
        .stands(|now| matches!(now, PhonePairingStage::Waits { .. }))
        .await;
    tokio::time::sleep(A_LOOK).await;
    pairs.asked_by(&phone(&PhoneKey::generate())).await;
}

/// The host is still at the old relay then, which the code does not name.
#[tokio::test(flavor = "multi_thread")]
async fn a_code_has_no_relay_for_as_long_as_the_ones_it_names_take_nobody() {
    let nowhere = StandIn::new().await;
    let mut pairs = Pairs::beside(&nowhere.map).await;
    pairs.host.name_relays(&[nowhere.url().as_str()]);
    pairs
        .stands(|now| *now == PhonePairingStage::RelaysChanged)
        .await;
    pairs.shows_as_it_is();
    let connecting = PhonePairingStage::NoRelay(PhoneConnection::Connecting);
    pairs.stands(|now| *now == connecting).await;
    tokio::time::sleep(A_LOOK).await;
    assert_eq!(pairs.stage(), connecting);
    let stands = pairs.host.core.phone_connection();
    let old = PhoneConnection::Relay {
        relay: pairs.relay.url.to_string(),
    };
    assert_eq!(stands, old);
}
