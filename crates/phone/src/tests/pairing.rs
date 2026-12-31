//! Pairing against the small host of these tests, which takes the phone's calls one by one and says
//! what a test has it say. The real host is tried in `crates/serve`.

use iroh::endpoint::{Connection, RecvStream, SendStream};
use iroh::{Endpoint, SecretKey};
use swarmed_protocol::{Answer, Claim, CloseCode, Hello, Numbers, PairingCode, PairingWord, frame};
use tokio::time::{Duration, Instant, sleep, timeout};

use super::{
    APP, APP_READ, Ending, PATIENCE, Relay, call, closed_with, connection, ending_of, endpoint_on,
    first_through, found_at, framed, hello, reaches, relay, welcome, welcomes,
};
use crate::call::Limits;
use crate::{
    BadCode, Code, Pair, PairError, Pairing, Phone, PhoneKey, ReachError, Side, Unreached,
};

/// What the phone calls itself.
const NAME: &str = "Pixel 9";

/// What the host is called, and the number it makes.
const STUDIO: &str = "Studio";
const NUMBER: &str = "4821";

/// The seed of the code's key.
const SECRET: [u8; 32] = [7; 32];

/// A phone, a host with a code, and the relay between them.
struct World {
    phone: Phone,
    key: PhoneKey,
    code: Code,
    endpoint: Endpoint,
    relay: Relay,
}

/// The host's end of a call it took.
struct Taken {
    connection: Connection,
    ending: Ending,
    to_phone: SendStream,
    from_phone: RecvStream,
    /// What the phone answered to the hello, if anything.
    answer: Option<Answer>,
}

/// What the host saw of a phone it shows a number to.
struct Shown {
    claimed: Taken,
    claim: Claim,
    /// The phone's own call, on which it waits.
    asked: Taken,
}

/// Quick where the phone would only wait, and patient with this machine.
fn limits() -> Limits {
    Limits {
        word: Duration::from_secs(2),
        pause: Duration::from_millis(20),
        ..Limits::default()
    }
}

async fn world() -> World {
    world_with(&limits()).await
}

async fn world_with(limits: &Limits) -> World {
    let relay = relay().await;
    let endpoint = endpoint_on(relay.map.clone(), SecretKey::generate()).await;
    let key = PhoneKey::generate();
    World {
        phone: Phone::new(key.clone(), APP).with_limits(limits),
        key,
        code: code_of(&endpoint, &relay),
        endpoint,
        relay,
    }
}

fn code_of(endpoint: &Endpoint, relay: &Relay) -> Code {
    let code = PairingCode {
        host: *endpoint.id().as_bytes(),
        secret: SECRET,
        relays: vec![relay.url.to_string()],
    };
    Code::read(&code.written()).expect("a code of a host on loopback")
}

impl World {
    /// The phone pairs while the host does `on_host`.
    async fn pairs<T>(&self, on_host: impl Future<Output = T>) -> (Result<Pair, PairError>, T) {
        let both = async { tokio::join!(self.phone.pair(&self.code, NAME), on_host) };
        timeout(PATIENCE, both).await.expect("both come to an end")
    }

    /// Why the phone was not paired by a host that does `on_host`.
    async fn fails<T>(&self, on_host: impl Future<Output = T>) -> (PairError, T) {
        let (pair, seen) = self.pairs(on_host).await;
        (pair.expect_err("the phone is not paired"), seen)
    }

    /// The phone pairs up to the number.
    async fn asked(&self) -> (Pairing, Shown) {
        let (pair, shown) = self.pairs(shows_a_number(&self.endpoint)).await;
        (waits(pair), shown)
    }

    async fn takes(&self, says: &Hello) -> Taken {
        takes(&self.endpoint, says).await
    }

    async fn refuses(&self) {
        refuses(&self.endpoint).await;
    }

    /// Takes a phone's own call and says these words, one after the other.
    async fn says(&self, words: &[PairingWord]) -> Taken {
        let mut taken = self.takes(&pair_with(&[1])).await;
        for word in words {
            taken.says(word).await;
        }
        taken
    }

    /// Says these words to every call, until the phone has gone.
    async fn says_each_time(&self, words: &[PairingWord]) {
        while !self.endpoint.is_closed() {
            self.says(words).await.connection.closed().await;
        }
    }

    /// Refuses a phone it does not know, and says `says` to it once it calls with the code's key.
    async fn takes_a_stranger(&self, says: &Hello) -> Taken {
        self.refuses().await;
        self.takes(says).await
    }

    /// Takes the claim of a phone it does not know, and says nothing.
    async fn hears_a_claim_alone(&self) -> Taken {
        let mut taken = self.takes_a_stranger(&pair_with(&[1])).await;
        taken.claim().await.expect("a claim");
        taken
    }

    /// Takes a claim that it says nothing to, going away at once or not, and then the phone's own
    /// call, through to the yes.
    async fn loses_its_reply(&self, goes: bool) -> [Taken; 2] {
        let lost = self.hears_a_claim_alone().await;
        if goes {
            lost.goes();
        }
        let asked = self.says(&[number(NUMBER), PairingWord::Paired]).await;
        [lost, asked]
    }

    /// Tells the phone that it is not paired, and pairs it again, through to the yes.
    async fn pairs_a_revoked(&self, in_words: bool) -> (Claim, [Taken; 2]) {
        revoked(&self.endpoint, in_words).await;
        let (claimed, claim) = claimed(&self.endpoint, &PairingWord::CallAgain).await;
        let asked = self.says(&[number(NUMBER), PairingWord::Paired]).await;
        (claim, [claimed, asked])
    }

    /// Takes the claim of a phone it does not know, and says `word` to it.
    async fn hears_a_claim(&self, word: &PairingWord) -> (Taken, Claim) {
        self.refuses().await;
        claimed(&self.endpoint, word).await
    }
}

fn waits(pair: Result<Pair, PairError>) -> Pairing {
    match pair {
        Ok(Pair::Asked(pairing)) => pairing,
        other => panic!("nobody is asked: {other:?}"),
    }
}

fn pair_with(speaks: &[u32]) -> Hello {
    Hello::Pair(Numbers {
        version: "0.4.40".into(),
        speaks: speaks.to_vec(),
    })
}

fn number(number: &str) -> PairingWord {
    PairingWord::Number {
        number: number.into(),
        host: STUDIO.into(),
    }
}

async fn refuses(endpoint: &Endpoint) {
    call(endpoint).await.refuse();
}

/// Refuses every call, however many there are.
async fn refuses_all(endpoint: &Endpoint) {
    while !endpoint.is_closed() {
        refuses(endpoint).await;
    }
}

/// Takes the next call, says `says`, and hears the phone's answer if there is one.
async fn takes(endpoint: &Endpoint, says: &Hello) -> Taken {
    let connection = connection(endpoint).await;
    let ending = ending_of(&connection);
    let (mut to_phone, mut from_phone) = connection.open_bi().await.expect("a stream");
    to_phone.write_all(&hello(says)).await.expect("the hello");
    let answer = heard(&mut from_phone, frame::FIRST_MESSAGE).await;
    Taken {
        connection,
        ending,
        to_phone,
        from_phone,
        answer: answer.map(|body| Answer::read(&body).expect("an answer")),
    }
}

/// The next message of the phone, or none if it says no more.
async fn heard(from_phone: &mut RecvStream, limit: usize) -> Option<Vec<u8>> {
    let mut prefix = [0; frame::PREFIX];
    from_phone.read_exact(&mut prefix).await.ok()?;
    let mut body = vec![0; frame::body_length(prefix, limit).expect("within the limit")];
    from_phone.read_exact(&mut body).await.expect("the message");
    Some(body)
}

/// Takes the claim of a phone that calls with the code's key, and says `word` to it.
async fn claimed(endpoint: &Endpoint, word: &PairingWord) -> (Taken, Claim) {
    let mut taken = takes(endpoint, &pair_with(&[1])).await;
    let claim = taken.claim().await.expect("a claim");
    taken.says(word).await;
    (taken, claim)
}

/// Does with a phone it does not know what a host does, up to the number.
async fn shows_a_number(endpoint: &Endpoint) -> Shown {
    refuses(endpoint).await;
    let (claimed, claim) = claimed(endpoint, &PairingWord::CallAgain).await;
    let mut asked = takes(endpoint, &pair_with(&[1])).await;
    asked.says(&number(NUMBER)).await;
    Shown {
        claimed,
        claim,
        asked,
    }
}

impl Taken {
    async fn claim(&mut self) -> Option<Claim> {
        let body = heard(&mut self.from_phone, frame::CLAIM).await?;
        Some(Claim::read(&body).expect("a claim"))
    }

    async fn says(&mut self, word: &PairingWord) {
        let frame = word.framed().expect("a word is short");
        self.to_phone.write_all(&frame).await.expect("the word");
    }

    /// Ends the connection without a word, as a host does that quits.
    fn goes(&self) {
        let code = CloseCode::Going.number();
        self.connection.close(code.into(), b"");
    }

    fn caller(&self) -> [u8; 32] {
        *self.connection.remote_id().as_bytes()
    }
}

/// Tells the next caller that it is not paired, in words too or by the code it closes with alone.
async fn revoked(endpoint: &Endpoint, in_words: bool) {
    let revoked = connection(endpoint).await;
    if in_words {
        let (mut to_phone, _) = revoked.open_bi().await.expect("a stream");
        let word = hello(&Hello::NotPaired);
        to_phone.write_all(&word).await.expect("the word");
        revoked.closed().await;
    }
    revoked.close(CloseCode::NotPaired.number().into(), b"");
}

async fn revoked_each_time(endpoint: &Endpoint) {
    while !endpoint.is_closed() {
        revoked(endpoint, false).await;
    }
}

/// What comes of the user being asked, by a host that does `on_host` without end.
async fn answered_by(
    pairing: &Pairing,
    on_host: impl Future<Output = ()>,
) -> Result<(), PairError> {
    tokio::select! {
        answer = answered(pairing) => answer,
        () = on_host => panic!("the host is open as long as the test runs"),
    }
}

/// What came of the user being asked.
async fn answered(pairing: &Pairing) -> Result<(), PairError> {
    let answered = timeout(PATIENCE, pairing.answered()).await;
    answered.expect("an answer in time")
}

#[tokio::test]
async fn a_phone_pairs_by_a_code_a_number_and_a_yes() {
    let world = world().await;
    let (pairing, mut shown) = world.asked().await;
    assert_eq!((pairing.number(), pairing.host_name()), (NUMBER, STUDIO));

    // The claim came by the code's key and names the phone's own, which then proved itself.
    let code_key = PhoneKey::from_bytes(&SECRET).public();
    assert_eq!(shown.claimed.caller(), code_key);
    assert_eq!(shown.claim.name, NAME);
    assert_eq!(shown.claim.key, world.key.public());
    assert_eq!(shown.asked.caller(), world.key.public());
    let answer = shown.asked.answer.as_ref().expect("the phone's answer");
    assert_eq!(
        (answer.version.as_str(), answer.agreed()),
        (APP_READ, Some(1))
    );
    let done = CloseCode::Done.number();
    assert_eq!(closed_with(shown.claimed.ending).await, done);

    let early = timeout(Duration::from_millis(100), pairing.answered()).await;
    assert!(early.is_err(), "nobody has said yes yet: {early:?}");
    shown.asked.says(&PairingWord::Paired).await;
    assert_eq!(answered(&pairing).await, Ok(()));
    assert_eq!(answered(&pairing).await, Ok(()), "the answer stays");
    assert_eq!(closed_with(shown.asked.ending).await, done);

    let host = world.code.host();
    let (link, _seen) = reaches(&world.phone, host, &world.endpoint, welcomes()).await;
    assert_eq!(link.expect("a welcome").number(), 1);
}

#[tokio::test]
async fn a_code_that_does_not_pair_says_why() {
    let endings = [
        (PairingWord::Used, PairError::Used),
        (PairingWord::Expired, PairError::Expired),
        (PairingWord::Refused, PairError::Refused),
        (PairingWord::Ended, PairError::Ended),
        (PairingWord::TryAgain, PairError::TryAgain),
        // Out of place: the phone has not called with its own key.
        (PairingWord::Paired, PairError::TryAgain),
        (number(NUMBER), PairError::TryAgain),
    ];
    let world = world().await;
    for (word, ending) in endings {
        let (error, _claimed) = world.fails(world.hears_a_claim(&word)).await;
        assert_eq!(error, ending, "{word:?} to the claim");
    }
}

/// "The code has expired" and "nobody said yes in time" are one word of the host's.
#[tokio::test]
async fn a_pairing_that_ends_after_the_number_says_why() {
    let endings = [
        (PairingWord::Expired, PairError::Unanswered),
        (PairingWord::Refused, PairError::Refused),
        (PairingWord::Ended, PairError::Ended),
    ];
    let world = world().await;
    for (word, ending) in endings {
        let (pairing, mut shown) = world.asked().await;
        shown.asked.says(&word).await;
        assert_eq!(answered(&pairing).await, Err(ending), "{word:?}");
    }
}

#[tokio::test]
async fn a_known_phone_is_in_at_once_and_goes_by_the_codes_relays() {
    let mut world = world().await;
    let known = Hello::Welcome(welcome(&[1]));
    let (pair, taken) = world.pairs(world.takes(&known)).await;
    let Ok(Pair::Known(link)) = pair else {
        panic!("not known: {pair:?}");
    };
    assert_eq!(link.welcome(), &welcome(&[1]));
    assert_eq!(taken.caller(), world.key.public());

    // The same host, on a relay the phone has not heard of.
    let other = relay().await;
    let key = world.endpoint.secret_key().clone();
    world.endpoint.close().await;
    world.endpoint = endpoint_on(other.map.clone(), key).await;
    world.code = code_of(&world.endpoint, &other);
    let (pair, _taken) = world.pairs(world.takes(&known)).await;
    assert!(matches!(pair, Ok(Pair::Known(_))), "{pair:?}");
}

/// As when the host had no room for its first call. The claim proves nothing of the phone's key, so
/// the host cannot say then that it knows the phone.
#[tokio::test]
async fn a_phone_that_claims_although_it_is_paired_is_in_as_it_calls_again() {
    let world = world().await;
    let on_host = async {
        let claimed = world.hears_a_claim(&PairingWord::CallAgain).await;
        let in_now = world.takes(&Hello::Welcome(welcome(&[1]))).await;
        (claimed, in_now)
    };
    let (pair, _seen) = world.pairs(on_host).await;
    assert!(matches!(pair, Ok(Pair::Known(_))), "{pair:?}");
}

/// The claim used the code up, so the phone would otherwise never see its number.
#[tokio::test]
async fn a_phone_that_hears_nothing_back_from_its_claim_still_gets_its_number() {
    let world = world().await;
    for goes in [true, false] {
        let (pair, _seen) = world.pairs(world.loses_its_reply(goes)).await;
        let pairing = waits(pair);
        assert_eq!(pairing.number(), NUMBER);
        assert_eq!(answered(&pairing).await, Ok(()));
    }
}

/// The host does not know the phone, but that says nothing of the code, which may still wait.
#[tokio::test]
async fn a_claim_that_was_lost_on_the_way_is_not_a_code_the_host_does_not_know() {
    let world = world().await;
    let on_host = async {
        world.hears_a_claim_alone().await.goes();
        world.refuses().await;
    };
    let (error, ()) = world.fails(on_host).await;
    assert_eq!(error, PairError::TryAgain);
}

#[tokio::test]
async fn the_same_phone_claims_the_same_code_again_and_gets_the_same_number() {
    let world = world().await;
    let (first, shown) = world.asked().await;
    let on_host = async {
        // The host knows the phone as one that waits for the yes.
        let own = world.takes(&pair_with(&[1])).await;
        let (_claimed, claim) = claimed(&world.endpoint, &PairingWord::CallAgain).await;
        (own, claim, world.says(&[number(NUMBER)]).await)
    };
    let (pair, (own, claim, mut asked)) = world.pairs(on_host).await;
    assert_eq!(
        own.answer, None,
        "that call was only to see who the host knows"
    );
    assert_eq!(claim, shown.claim);
    let second = waits(pair);
    assert_eq!(second.number(), first.number());
    assert_eq!(answered(&first).await, Err(PairError::Stopped));

    asked.says(&PairingWord::Paired).await;
    assert_eq!(answered(&second).await, Ok(()));
}

/// The app forgets the host at "not paired", and with it the key that is just being paired again.
#[tokio::test]
async fn a_revoked_phone_pairs_again_and_never_hears_not_paired() {
    let world = world().await;
    for in_words in [true, false] {
        let (pair, (claim, _seen)) = world.pairs(world.pairs_a_revoked(in_words)).await;
        assert_eq!(claim.key, world.key.public(), "its key stays the same");
        assert_eq!(answered(&waits(pair)).await, Ok(()));
    }

    // Once its new pairing is long over, the host knows it as revoked alone.
    let (pairing, shown) = world.asked().await;
    shown.asked.goes();
    let answer = answered_by(&pairing, revoked_each_time(&world.endpoint)).await;
    assert_eq!(answer, Err(PairError::NotKnown));
}

#[tokio::test]
async fn a_connection_lost_while_the_user_is_asked_is_made_again() {
    let world = world().await;
    let (pairing, shown) = world.asked().await;
    shown.asked.goes();
    let again = world.says(&[number(NUMBER)]).await;
    assert_eq!(again.caller(), world.key.public());
    again.goes();
    // Another reason than a refusal, and refusals that are not enough of them in a row.
    let ill = world.takes(&Hello::TryAgain).await;
    ill.goes();
    world.refuses().await;
    world.refuses().await;
    let _last = world.says(&[number(NUMBER), PairingWord::Paired]).await;
    assert_eq!(answered(&pairing).await, Ok(()));
}

/// The user went to the host and said yes there, while the system had cut the app off: its
/// connection is dead, and neither side knows.
#[tokio::test]
async fn a_pairing_hears_its_yes_at_once_when_the_app_is_back() {
    let young = Duration::from_millis(300);
    let limits = Limits {
        young,
        // So long that nothing here waits for it.
        pause: PATIENCE * 2,
        ..limits()
    };
    let world = world_with(&limits).await;
    let (pairing, _dead) = world.asked().await;
    let first = world.phone.caller.bound().await;
    pairing.try_now();
    let called = timeout(young / 2, first_through(&world.endpoint)).await;
    assert!(called.is_err(), "it has only just called");

    sleep(young).await;
    let since = Instant::now();
    pairing.try_now();
    pairing.try_now();
    let mut again = world.says(&[number(NUMBER)]).await;
    assert_ne!(world.phone.caller.bound().await, first, "a new endpoint");
    again.says(&PairingWord::Paired).await;
    assert_eq!(answered(&pairing).await, Ok(()));
    assert!(since.elapsed() < Duration::from_secs(2));
}

/// An app that is opened again and again would otherwise wait for a host that knows nothing of it
/// until the time for the yes is over.
#[tokio::test]
async fn refusals_count_however_often_the_app_wants_a_call() {
    let world = world().await;
    let (pairing, shown) = world.asked().await;
    shown.asked.goes();
    let on_host = async {
        tokio::join!(refuses_all(&world.endpoint), wants_for_long(&pairing));
    };
    let answer = answered_by(&pairing, on_host).await;
    assert_eq!(answer, Err(PairError::NotKnown));
}

async fn wants_for_long(pairing: &Pairing) {
    for _ in 0..200 {
        pairing.try_now();
        sleep(Duration::from_millis(100)).await;
    }
}

/// The host still asks its user, whose yes would otherwise pair a phone that has given up.
#[tokio::test]
async fn a_host_that_cannot_say_while_its_user_is_asked_is_called_again() {
    let world = world().await;
    let of_a_later_version = br#"{"pairing":"wait","seconds":5}"#;
    for word in [&br#"{"pairing":"try_again"}"#[..], of_a_later_version] {
        let (pairing, mut shown) = world.asked().await;
        let said = shown.asked.to_phone.write_all(&framed(word)).await;
        said.expect("the word");
        // It says so to the next call too, and then has its store back.
        let _still = world.says(&[PairingWord::TryAgain]).await;
        let _last = world.says(&[number(NUMBER), PairingWord::Paired]).await;
        assert_eq!(answered(&pairing).await, Ok(()));
    }
}

#[tokio::test]
async fn a_phone_that_missed_the_answer_learns_it_as_it_calls_again() {
    let world = world().await;
    let (pairing, shown) = world.asked().await;
    shown.asked.goes();
    let _in_now = world.takes(&Hello::Welcome(welcome(&[1]))).await;
    assert_eq!(answered(&pairing).await, Ok(()), "welcomed is paired");

    let words = [
        (PairingWord::Paired, Ok(())),
        (PairingWord::Refused, Err(PairError::Refused)),
        (PairingWord::Expired, Err(PairError::Unanswered)),
    ];
    for (word, answer) in words {
        let (pairing, shown) = world.asked().await;
        shown.asked.goes();
        let on_host = world.says_each_time(std::slice::from_ref(&word));
        let heard = answered_by(&pairing, on_host).await;
        assert_eq!(heard, answer, "{word:?}");
    }
}

/// As when the phone has claimed another code since. Nobody is asked about the number on its screen
/// any more, and each further call would cut off the connection that waits with the other number.
#[tokio::test]
async fn a_phone_that_hears_another_number_does_not_call_again() {
    let world = world().await;
    let (pairing, shown) = world.asked().await;
    shown.asked.goes();
    let _other = world.says(&[number("1284")]).await;
    assert_eq!(answered(&pairing).await, Err(PairError::Ended));
    let more = timeout(Duration::from_millis(300), first_through(&world.endpoint)).await;
    assert!(more.is_err(), "the pairing is over");
}

#[tokio::test]
async fn a_host_that_refuses_the_codes_key_does_not_know_the_code() {
    let world = world().await;
    let pair = tokio::select! {
        pair = timeout(PATIENCE, world.phone.pair(&world.code, NAME)) => pair,
        () = refuses_all(&world.endpoint) => panic!("the host is open as long as the test runs"),
    };
    let error = pair.expect("an end").expect_err("the host knows no code");
    assert_eq!(error, PairError::NotKnown);

    // And one that goes on refusing while the phone waits has let go of the pairing.
    let (pairing, shown) = world.asked().await;
    shown.asked.goes();
    let answer = answered_by(&pairing, refuses_all(&world.endpoint)).await;
    assert_eq!(answer, Err(PairError::NotKnown));
}

#[tokio::test]
async fn a_host_that_is_not_there_or_cannot_say_hears_no_claim() {
    let world = world().await;
    let (error, taken) = world.fails(world.takes(&Hello::TryAgain)).await;
    assert_eq!(error, PairError::TryAgain);
    assert_eq!(taken.answer, None);

    let limits = Limits {
        connect: Duration::from_secs(1),
        ..limits()
    };
    let gone = world_with(&limits).await;
    gone.endpoint.close().await;
    let (error, ()) = gone.fails(async {}).await;
    assert_eq!(error, PairError::NotReached(Unreached::NoAnswer));
}

#[tokio::test]
async fn versions_that_do_not_fit_leave_the_code_usable() {
    // This host leaves it to the phone to close, which first gives it the time to.
    let limits = Limits {
        farewell: Duration::from_millis(300),
        ..limits()
    };
    let world = world_with(&limits).await;
    let does_not_fit = |older| PairError::VersionsDoNotFit {
        older,
        host_version: "0.4.40".into(),
    };
    let closed = CloseCode::VersionsDoNotFit.number();
    for (speaks, older) in [(&[91, 90][..], Side::App), (&[0][..], Side::Host)] {
        let hello = pair_with(speaks);
        let (error, mut taken) = world.fails(world.takes_a_stranger(&hello)).await;
        assert_eq!(error, does_not_fit(older));
        assert_eq!(closed_with(&mut taken.ending).await, closed);
        let claim = taken.claim().await;
        assert_eq!(claim, None, "a claim would have used the code up");
        let answer = taken.answer.expect("the phone still says its version");
        assert_eq!(answer.agreed(), None);
    }

    // A phone the host knows hears it too.
    let known = Hello::Welcome(welcome(&[91]));
    let (error, _taken) = world.fails(world.takes(&known)).await;
    assert_eq!(error, does_not_fit(Side::App));

    let (pairing, _shown) = world.asked().await;
    assert_eq!(pairing.number(), NUMBER);
}

#[tokio::test]
async fn nobody_is_waited_for_without_end() {
    let quick = Limits {
        yes: Duration::from_millis(1500),
        ..limits()
    };
    let (silent, gone, cannot_say) =
        tokio::join!(world_with(&quick), world_with(&quick), world_with(&quick));
    let (waits, _shown) = silent.asked().await;
    assert_eq!(
        answered(&waits).await,
        Err(PairError::NotReached(Unreached::Silent)),
        "the host is there and never says how it ended"
    );
    let (waits, shown) = gone.asked().await;
    shown.asked.goes();
    assert_eq!(
        answered(&waits).await,
        Err(PairError::NotReached(Unreached::NoAnswer)),
        "nobody takes the phone's calls any more"
    );
    let (waits, mut shown) = cannot_say.asked().await;
    let try_again = [PairingWord::TryAgain];
    shown.asked.says(&try_again[0]).await;
    let answer = answered_by(&waits, cannot_say.says_each_time(&try_again)).await;
    assert_eq!(answer, Err(PairError::TryAgain));
}

#[tokio::test]
async fn whatever_else_the_app_asks_for_ends_the_wait() {
    let limits = Limits {
        pause: Duration::from_millis(200),
        ..limits()
    };
    let world = world_with(&limits).await;
    let done = CloseCode::Done.number();

    let (dropped, shown) = world.asked().await;
    drop(dropped);
    assert_eq!(closed_with(shown.asked.ending).await, done);

    let (closes, shown) = world.asked().await;
    world.phone.close().await;
    assert_eq!(answered(&closes).await, Err(PairError::Stopped));
    assert_eq!(closed_with(shown.asked.ending).await, done);

    // The wait is about to call again, which would cut off the connection the app asked for.
    let (waits, shown) = world.asked().await;
    shown.asked.goes();
    shown.asked.connection.closed().await;
    let host = found_at(&world.endpoint, &[&world.relay]);
    let (link, _seen) = reaches(&world.phone, &host, &world.endpoint, welcomes()).await;
    assert_eq!(answered(&waits).await, Err(PairError::Stopped));
    sleep(Duration::from_millis(500)).await;
    assert_eq!(link.expect("a welcome").has_ended(), None);
}

/// The phone's own call follows the claim, which goes out over an endpoint of its own.
#[tokio::test]
async fn a_phone_that_is_closed_while_it_claims_a_code_opens_nothing_after_it() {
    let world = world().await;
    let host = async {
        let mut claimed = world.hears_a_claim_alone().await;
        world.phone.close().await;
        claimed.says(&PairingWord::CallAgain).await;
        claimed
    };
    let (error, _claimed) = world.fails(host).await;
    assert_eq!(world.phone.caller.bound().await, None);
    assert_eq!(error, PairError::NotReached(Unreached::Phone));
}

#[tokio::test]
async fn a_pairing_the_app_ends_is_stopped_unless_its_answer_had_come() {
    let world = world().await;
    let (ends, shown) = world.asked().await;
    let (answer, ()) = tokio::join!(answered(&ends), async { ends.end() });
    assert_eq!(answer, Err(PairError::Stopped));
    assert_eq!(
        closed_with(shown.asked.ending).await,
        CloseCode::Done.number()
    );

    let (ends, mut shown) = world.asked().await;
    shown.asked.says(&PairingWord::Paired).await;
    assert_eq!(answered(&ends).await, Ok(()));
    ends.end();
    assert_eq!(answered(&ends).await, Ok(()));
}

/// As when the app was started anew while the user is asked: it is neither in nor revoked.
#[tokio::test]
async fn a_phone_that_reaches_for_the_host_before_the_yes_is_not_in() {
    let world = world().await;
    let host = world.code.host();
    let hello = pair_with(&[1]);
    let both = async { tokio::join!(world.phone.reach(host), world.takes(&hello)) };
    let (reached, taken) = timeout(PATIENCE, both).await.expect("an end");
    assert_eq!(reached.expect_err("nobody said yes"), ReachError::TryAgain);
    assert_eq!(taken.answer, None);
}

#[tokio::test]
async fn a_long_name_is_cut_and_not_refused() {
    let world = world().await;
    let name = "\u{1f4f1}".repeat(500);
    let on_host = world.hears_a_claim(&PairingWord::Used);
    let both = async { tokio::join!(world.phone.pair(&world.code, &name), on_host) };
    let (_used, (_, claim)) = timeout(PATIENCE, both).await.expect("an end");
    assert_eq!(claim.name, "\u{1f4f1}".repeat(60));
}

fn read(host: [u8; 32], relay: &str) -> Result<Code, BadCode> {
    let code = PairingCode {
        host,
        secret: SECRET,
        relays: vec![relay.into()],
    };
    Code::read(&code.written())
}

#[test]
fn a_code_says_which_host_it_is_and_where() {
    let id = PhoneKey::generate().public();
    let code = read(id, "https://127.0.0.1:4433/").expect("a host on loopback");
    assert_eq!(code.host().id(), id);
    assert_eq!(code.host().relay_addresses(), ["https://127.0.0.1:4433/"]);

    assert_eq!(read(id, "http://127.0.0.1/").err(), Some(BadCode::NotOne));
    // 2 is the height of no point on the curve, so no key has it.
    let mut no_key = [0; 32];
    no_key[0] = 2;
    let nobody = read(no_key, "https://127.0.0.1:4433/");
    assert_eq!(nobody.err(), Some(BadCode::NotOne));
    assert_eq!(Code::read("K7PQ3MWX").err(), Some(BadCode::ForBrowser));
    assert_eq!(Code::read("SWARMED2-A").err(), Some(BadCode::Newer));
}

#[test]
fn debug_shows_nothing_of_a_code_that_was_read() {
    let id = PhoneKey::generate().public();
    let code = read(id, "https://127.0.0.1:4433/").expect("a host on loopback");
    assert_eq!(format!("{code:?}"), "Code { .. }");
}
