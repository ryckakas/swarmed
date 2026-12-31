//! The phone against a small host made here of raw iroh, through iroh's own relay on 127.0.0.1.
//! Nothing here leaves the machine: both ends bind to loopback alone, and `Host` takes no other
//! relay in this build. The real host is tried in `crates/serve`, whose tests dial with this crate.

mod asking;
mod at_rest;
mod coming_back;
mod gate;
mod kept;
mod names;
mod pairing;
mod push;
mod served;
mod unpair;
mod words;

use std::net::Ipv4Addr;
use std::pin::Pin;
use std::time::Duration;

use iroh::endpoint::{
    Closed, Connection, ConnectionError, Incoming, IncomingAddr, SendStream, VarInt, presets,
};
use iroh::test_utils::run_relay_server;
use iroh::tls::CaTlsConfig;
use iroh::{Endpoint, NetReportConfig, RelayMap, RelayMode, RelayUrl, SecretKey};
use swarmed_protocol::{ALPN, Answer, CloseCode, Hello, MOST_RELAYS, RELAY_LENGTH, Welcome, frame};
use tokio::runtime::Runtime;
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};
use tokio_stream::StreamExt;

use self::names::Book;
use crate::call::Limits;
use crate::earlier::Earlier;
use crate::names::LooksUp;
use crate::{BadHost, Ended, Host, Link, Phone, PhoneKey, ReachError, Side, Unreached};

/// The version the app says it has.
const APP: &str = "0.4.41 (tests)";
/// What a host reads of it.
const APP_READ: &str = "0.4.41";

/// Longer than anything here takes, so that a test that hangs fails.
const PATIENCE: Duration = Duration::from_secs(20);

/// A relay on 127.0.0.1, which runs as long as this is held.
struct Relay {
    map: RelayMap,
    url: RelayUrl,
    _server: Box<dyn std::any::Any>,
}

/// What the small host does with the phone that connects.
enum Does {
    /// Writes these bytes, reads the answer, and keeps the connection.
    Says(Vec<u8>),
    /// Writes these bytes and closes with this code as soon as they arrived.
    Refuses(Vec<u8>, u32),
    /// Closes with this code, without a word.
    Closes(u32),
    /// Connects, and says nothing.
    Nothing,
}

/// How a connection ends, heard by listening from its start.
///
/// Who asks later is told what came last, and that need not be the phone's code: a phone soon
/// forgets a connection it closed, and answers what still comes for it with a reset.
type Ending = Pin<Box<dyn Future<Output = Option<Closed>> + Send>>;

/// What the host saw of the phone.
struct Seen {
    connection: Connection,
    ending: Ending,
    answer: Option<Answer>,
    /// Kept, since dropping it would end the stream. A host says its words on it.
    to_phone: Option<SendStream>,
}

/// A phone that reached for a host, and all that keeps the two connected while a test looks.
struct Met {
    reached: Result<Link, ReachError>,
    seen: Seen,
    phone: Phone,
    _endpoint: Endpoint,
    _relay: Relay,
}

async fn relay() -> Relay {
    let (map, url, server) = run_relay_server().await.expect("a relay on loopback");
    Relay {
        map,
        url,
        _server: Box::new(server),
    }
}

/// A host connected to `relay`, and how a phone finds it there.
async fn host_on(relay: &Relay) -> (Endpoint, Host) {
    let endpoint = endpoint_on(relay.map.clone(), SecretKey::generate()).await;
    let host = found_at(&endpoint, &[relay]);
    (endpoint, host)
}

/// The endpoint of a host with this key, connected to its relay.
async fn endpoint_on(relays: RelayMap, key: SecretKey) -> Endpoint {
    let mut report = NetReportConfig::default();
    report.captive_portal_check = false;
    let builder = Endpoint::builder(presets::Minimal)
        .secret_key(key)
        .alpns(vec![ALPN.to_vec()])
        .relay_mode(RelayMode::Custom(relays))
        .ca_tls_config(CaTlsConfig::insecure_skip_verify())
        .net_report_config(report)
        .clear_ip_transports()
        .bind_addr((Ipv4Addr::LOCALHOST, 0))
        .expect("a loopback address");
    // On the heap, as the phone's own is: nearly every test would hold the room for it otherwise.
    #[expect(clippy::disallowed_methods, reason = "a small host of these tests")]
    let bound = Box::pin(builder.bind()).await;
    let endpoint = bound.expect("a socket on loopback");
    timeout(PATIENCE, endpoint.online())
        .await
        .expect("the host is on its relay");
    endpoint
}

fn found_at(endpoint: &Endpoint, relays: &[&Relay]) -> Host {
    let relays: Vec<String> = relays.iter().map(|relay| relay.url.to_string()).collect();
    Host::new(endpoint.id().as_bytes(), &relays).expect("a host on loopback")
}

/// The next call that begins at a relay. The real host takes no other either, and answers none.
async fn call(endpoint: &Endpoint) -> Incoming {
    loop {
        let incoming = endpoint.accept().await.expect("the endpoint is open");
        if matches!(incoming.remote_addr(), IncomingAddr::Relay { .. }) {
            return incoming;
        }
        incoming.ignore();
    }
}

/// The connection of the next call that a phone goes through with.
///
/// A phone's first message is longer than one packet. When the host refuses the call by the first
/// packet, the second now and then looks like another call, which nobody goes through with. So
/// this takes calls side by side, as the real host does.
async fn connection(endpoint: &Endpoint) -> Connection {
    let connection = timeout(PATIENCE, first_through(endpoint)).await;
    connection.expect("the phone calls")
}

async fn first_through(endpoint: &Endpoint) -> Connection {
    let mut handshakes = JoinSet::new();
    loop {
        tokio::select! {
            incoming = call(endpoint) => {
                handshakes.spawn(incoming.into_future());
            }
            Some(Ok(Ok(connection))) = handshakes.join_next() => return connection,
        }
    }
}

/// Takes one phone and does with it as told.
async fn takes(endpoint: &Endpoint, does: Does) -> Seen {
    let connection = connection(endpoint).await;
    let ending = ending_of(&connection);
    let (answer, to_phone) = match does {
        Does::Says(bytes) => {
            let (to_phone, answer) = says(&connection, &bytes).await;
            (answer, Some(to_phone))
        }
        Does::Refuses(bytes, code) => {
            let (mut to_phone, _) = connection.open_bi().await.expect("a stream");
            to_phone.write_all(&bytes).await.expect("the hello");
            to_phone.finish().expect("the end of the hello");
            let _arrived = to_phone.stopped().await;
            connection.close(VarInt::from_u32(code), b"");
            (None, None)
        }
        Does::Closes(code) => {
            connection.close(VarInt::from_u32(code), b"");
            (None, None)
        }
        Does::Nothing => (None, None),
    };
    Seen {
        connection,
        ending,
        answer,
        to_phone,
    }
}

/// Writes `bytes` on a stream of the host's and reads the answer, if one comes.
async fn says(connection: &Connection, bytes: &[u8]) -> (SendStream, Option<Answer>) {
    let (mut to_phone, mut from_phone) = connection.open_bi().await.expect("a stream");
    to_phone.write_all(bytes).await.expect("the hello");
    let mut prefix = [0; frame::PREFIX];
    if from_phone.read_exact(&mut prefix).await.is_err() {
        return (to_phone, None);
    }
    let length = frame::body_length(prefix, frame::FIRST_MESSAGE).expect("a short answer");
    let mut body = vec![0; length];
    from_phone.read_exact(&mut body).await.expect("the answer");
    (to_phone, Some(Answer::read(&body).expect("an answer")))
}

fn phone() -> Phone {
    Phone::new(PhoneKey::generate(), APP)
}

fn hello(hello: &Hello) -> Vec<u8> {
    hello.framed().expect("a hello is short")
}

fn framed(body: &[u8]) -> Vec<u8> {
    frame::framed(body, frame::FIRST_MESSAGE).expect("a short body")
}

fn welcomes() -> Does {
    Does::Says(hello(&Hello::Welcome(welcome(&[1]))))
}

fn welcome(speaks: &[u32]) -> Welcome {
    Welcome {
        version: "0.4.40".into(),
        speaks: speaks.to_vec(),
        ui: Some("c0de".repeat(16)),
    }
}

/// `phone` reaches for `host` while the host at `endpoint` does as told.
async fn reaches(
    phone: &Phone,
    host: &Host,
    endpoint: &Endpoint,
    does: Does,
) -> (Result<Link, ReachError>, Seen) {
    let both = async { tokio::join!(phone.reach(host), takes(endpoint, does)) };
    timeout(PATIENCE, both).await.expect("both come to an end")
}

/// A new phone reaches for a new host that does as told.
async fn met(does: Does) -> Met {
    met_by(phone(), does).await
}

/// `phone` reaches for a new host that does as told.
async fn met_by(phone: Phone, does: Does) -> Met {
    let relay = relay().await;
    let (endpoint, host) = host_on(&relay).await;
    let (reached, seen) = reaches(&phone, &host, &endpoint, does).await;
    Met {
        reached,
        seen,
        phone,
        _endpoint: endpoint,
        _relay: relay,
    }
}

/// What the phone makes of a host that does as told and does not welcome it.
async fn refused(does: Does) -> ReachError {
    let met = met(does).await;
    met.reached.expect_err("the host did not welcome the phone")
}

#[tokio::test]
async fn a_welcomed_phone_has_a_link_and_the_host_its_key_and_answer() {
    let relay = relay().await;
    let (endpoint, host) = host_on(&relay).await;
    let key = PhoneKey::generate();
    let phone = Phone::new(PhoneKey::from_bytes(&key.to_bytes()), APP);
    let (link, seen) = reaches(&phone, &host, &endpoint, welcomes()).await;

    let link = link.expect("a welcome");
    assert_eq!(link.welcome(), &welcome(&[1]));
    assert_eq!(link.number(), 1);
    assert_eq!(link.has_ended(), None);

    assert_eq!(*seen.connection.remote_id().as_bytes(), key.public());
    let answer = seen.answer.expect("the phone's answer");
    assert_eq!(answer.version, APP_READ);
    assert_eq!(answer.agreed(), Some(1));
}

#[tokio::test]
async fn not_paired_is_told_by_the_hosts_word_and_by_its_code_alone() {
    let word = Does::Refuses(hello(&Hello::NotPaired), CloseCode::NotPaired.number());
    let code = Does::Closes(CloseCode::NotPaired.number());
    let (word, code) = tokio::join!(refused(word), refused(code));
    assert_eq!(word, ReachError::NotPaired);
    assert_eq!(code, ReachError::NotPaired);
}

#[tokio::test]
async fn try_again_is_told_by_the_hosts_word_and_by_its_code_alone() {
    let word = Does::Refuses(hello(&Hello::TryAgain), CloseCode::TryAgain.number());
    let code = Does::Closes(CloseCode::TryAgain.number());
    let (word, code) = tokio::join!(refused(word), refused(code));
    assert_eq!(word, ReachError::TryAgain);
    assert_eq!(code, ReachError::TryAgain);
}

/// Taken for "not paired", any of these would make the app forget the host.
#[tokio::test]
async fn what_the_phone_does_not_understand_is_try_again() {
    let (kind, code, no_json, too_much, cut_short) = tokio::join!(
        refused(Does::Says(framed(br#"{"hello":"moved"}"#))),
        refused(Does::Closes(4711)),
        refused(Does::Says(framed(b"HTTP/1.1 200 OK"))),
        refused(Does::Says(vec![0xff; 64])),
        refused(Does::Refuses(b"\0\0\0\x40{".to_vec(), 0)),
    );
    assert_eq!(kind, ReachError::TryAgain);
    assert_eq!(code, ReachError::TryAgain);
    assert_eq!(no_json, ReachError::TryAgain);
    assert_eq!(too_much, ReachError::TryAgain);
    assert_eq!(cut_short, ReachError::TryAgain);
}

#[tokio::test]
async fn a_host_that_says_nothing_is_not_waited_for_without_end() {
    let hasty = || {
        phone().with_limits(&Limits {
            word: Duration::from_secs(1),
            ..Limits::default()
        })
    };
    let (nothing, half) = tokio::join!(
        met_by(hasty(), Does::Nothing),
        // The length of a hello, and never the hello.
        met_by(hasty(), Does::Says(b"\0\0\0\x40".to_vec())),
    );
    for met in [nothing, half] {
        let error = met.reached.expect_err("the host said nothing");
        assert_eq!(error, ReachError::NotReached(Unreached::Silent));
    }
}

#[tokio::test]
async fn a_host_that_is_not_there_is_not_reached() {
    let relay = relay().await;
    let nobody = PhoneKey::generate().public();
    let host = Host::new(&nobody, &[relay.url.to_string()]).expect("a host on loopback");
    let phone = phone().with_limits(&Limits {
        connect: Duration::from_secs(1),
        ..Limits::default()
    });
    let reached = timeout(PATIENCE, phone.reach(&host)).await.expect("an end");
    assert_eq!(
        reached.expect_err("nobody is there"),
        ReachError::NotReached(Unreached::NoAnswer)
    );
}

/// As the host does with a phone it does not know. The app could not offer to pair again if this
/// looked like a host that is asleep, and would forget the host if it looked like "not paired".
#[tokio::test]
async fn a_host_that_refuses_the_call_is_told_from_one_that_is_not_there() {
    let relay = relay().await;
    let (endpoint, host) = host_on(&relay).await;
    let phone = phone();
    let refuses = async { call(&endpoint).await.refuse() };
    let both = async { tokio::join!(phone.reach(&host), refuses) };
    let (reached, ()) = timeout(PATIENCE, both).await.expect("an end");
    assert_eq!(
        reached.expect_err("the host refused"),
        ReachError::NotReached(Unreached::Refused)
    );
    let (link, _seen) = reaches(&phone, &host, &endpoint, welcomes()).await;
    assert_eq!(link.expect("a welcome after all").has_ended(), None);
}

#[tokio::test]
async fn versions_that_do_not_fit_say_which_side_is_older() {
    let newer = Does::Says(hello(&Hello::Welcome(welcome(&[91, 90]))));
    let older = Does::Says(hello(&Hello::Welcome(welcome(&[0]))));
    let (newer, older) = tokio::join!(met(newer), met(older));
    let does_not_fit = |older, host_speaks: &[u32]| ReachError::VersionsDoNotFit {
        older,
        host_version: "0.4.40".into(),
        host_speaks: host_speaks.to_vec(),
    };
    let error = newer.reached.expect_err("a newer host");
    assert_eq!(error, does_not_fit(Side::App, &[91, 90]));
    let error = older.reached.expect_err("an older host");
    assert_eq!(error, does_not_fit(Side::Host, &[0]));

    // The host hears of it too, with the app's version for its list of devices.
    let answer = newer.seen.answer.expect("the phone still answers");
    assert_eq!((answer.version.as_str(), answer.agreed()), (APP_READ, None));
    assert_eq!(
        closed_with(newer.seen.ending).await,
        CloseCode::VersionsDoNotFit.number()
    );
}

/// Why `link` ended, which it has to within the time.
async fn end_of(link: &Link) -> Ended {
    timeout(PATIENCE, link.ended()).await.expect("an end")
}

fn ending_of(connection: &Connection) -> Ending {
    Box::pin(connection.weak_handle().closed())
}

/// The code the phone closed a connection with, by how that ended.
async fn closed_with(ending: impl Future<Output = Option<Closed>>) -> u32 {
    let closed = timeout(PATIENCE, ending).await.expect("an end");
    match closed.map(|closed| closed.reason) {
        Some(ConnectionError::ApplicationClosed(close)) => {
            u32::try_from(close.error_code.into_inner()).expect("a small code")
        }
        other => panic!("the phone did not close it: {other:?}"),
    }
}

#[tokio::test]
async fn a_link_says_why_it_ended() {
    let ended = |code: CloseCode| async move {
        let met = met(welcomes()).await;
        let link = met.reached.expect("a welcome");
        let code = VarInt::from_u32(code.number());
        met.seen.connection.close(code, b"");
        let ended = end_of(&link).await;
        // It stays the reason once the app closes the phone, which ends nothing more here.
        met.phone.close().await;
        assert_eq!(link.has_ended(), Some(ended));
        ended
    };
    let (revoked, going, other) = tokio::join!(
        ended(CloseCode::NotPaired),
        ended(CloseCode::Going),
        ended(CloseCode::NotUnderstood),
    );
    assert_eq!(revoked, Ended::NotPaired);
    assert_eq!(going, Ended::Going);
    assert_eq!(other, Ended::ByHost);
}

#[tokio::test]
async fn a_link_the_phone_ends_or_drops_ends_for_the_host_too() {
    let (ends, drops) = tokio::join!(met(welcomes()), met(welcomes()));
    let link = ends.reached.expect("a welcome");
    link.end();
    assert_eq!(link.ended().await, Ended::ByPhone);
    drop(drops.reached.expect("a welcome"));
    let done = CloseCode::Done.number();
    assert_eq!(closed_with(ends.seen.ending).await, done);
    assert_eq!(closed_with(drops.seen.ending).await, done);
}

/// What a pairing code names: every relay the host may be on, while it is on one.
#[tokio::test]
async fn a_host_on_one_of_several_relays_is_found() {
    let (one, two) = tokio::join!(relay(), relay());
    for on in [&one, &two] {
        let (endpoint, _) = host_on(on).await;
        let host = found_at(&endpoint, &[&one, &two]);
        let (link, _seen) = reaches(&phone(), &host, &endpoint, welcomes()).await;
        assert_eq!(link.expect("a welcome").number(), 1);
    }
}

#[tokio::test]
async fn the_same_phone_reaches_a_host_again_on_other_relays_and_after_closing() {
    let (one, two) = tokio::join!(relay(), relay());
    let phone = phone();
    for on in [&one, &two] {
        let (endpoint, host) = host_on(on).await;
        let (link, _seen) = reaches(&phone, &host, &endpoint, welcomes()).await;
        assert_eq!(link.expect("a welcome").has_ended(), None);
    }

    let (endpoint, host) = host_on(&two).await;
    let (link, _seen) = reaches(&phone, &host, &endpoint, welcomes()).await;
    let link = link.expect("a welcome");
    phone.close().await;
    assert_eq!(link.has_ended(), Some(Ended::ByPhone));
    assert_eq!(link.ended().await, Ended::ByPhone);
    let (link, _seen) = reaches(&phone, &host, &endpoint, welcomes()).await;
    assert_eq!(link.expect("a welcome after closing").number(), 1);
}

/// Waits until `connection` goes straight to the other side, past the relay it began at.
async fn direct(connection: &Connection) {
    let is_direct = || {
        let paths = connection.paths();
        paths.iter().any(|path| path.is_ip() && path.is_selected())
    };
    let turned = async {
        while !is_direct() {
            sleep(Duration::from_millis(5)).await;
        }
    };
    timeout(PATIENCE, turned).await.expect("a direct path");
}

/// `phone` calls again while `link` is open, which `seen` is the host's end of.
async fn calls_again(
    phone: &Phone,
    host: &Host,
    endpoint: &Endpoint,
    (link, seen): (Link, Seen),
) -> (Link, Seen) {
    assert_eq!(link.has_ended(), None);
    let (again, seen_again) = reaches(phone, host, endpoint, welcomes()).await;
    let again = again.expect("a welcome beside an open connection");
    assert_eq!(end_of(&link).await, Ended::ByPhone);
    let done = CloseCode::Done.number();
    assert_eq!(closed_with(seen.ending).await, done);
    assert_eq!(again.has_ended(), None);
    (again, seen_again)
}

/// While a connection is open and direct, iroh would send the next call straight to the host too.
#[tokio::test]
async fn calling_again_beside_an_open_connection_gets_in_and_ends_the_earlier() {
    let relay = relay().await;
    let (endpoint, host) = host_on(&relay).await;
    let phone = phone();
    let (link, seen) = reaches(&phone, &host, &endpoint, welcomes()).await;
    let mut last = (link.expect("a welcome"), seen);
    direct(last.0.connection()).await;
    for _ in 0..4 {
        last = calls_again(&phone, &host, &endpoint, last).await;
    }
    // iroh looks for a direct path again only 5 s after it last did, so not every call waits.
    direct(last.0.connection()).await;
    calls_again(&phone, &host, &endpoint, last).await;
}

/// The tests around this one would mostly pass without the wait too, since iroh is quick: here
/// nothing else has run yet when `end` returns, unless it waited.
#[tokio::test]
async fn an_earlier_connection_is_let_go_of_before_the_next_call_goes_out() {
    let met = met(welcomes()).await;
    let link = met.reached.expect("a welcome");
    let mut earlier = Earlier::of(link.connection());
    earlier.end(PATIENCE).await;
    let after = timeout(Duration::ZERO, link.connection().path_events().next()).await;
    assert!(matches!(after, Ok(None)), "iroh still holds it");
    assert_eq!(end_of(&link).await, Ended::ByPhone);
}

/// A host's runtime of its own, which can stop between two moments, as a machine does that loses
/// its power: nothing in it runs again, so nobody is told.
fn machine() -> Runtime {
    let mut builder = tokio::runtime::Builder::new_multi_thread();
    let machine = builder.worker_threads(1).enable_all().build();
    machine.expect("a runtime")
}

#[tokio::test]
async fn calling_again_after_the_host_went_without_a_word_gets_in() {
    let relay = relay().await;
    let (key, machine) = (SecretKey::generate(), machine());
    let started = machine.spawn(endpoint_on(relay.map.clone(), key.clone()));
    let endpoint = started.await.expect("a host");
    let host = found_at(&endpoint, &[&relay]);
    let phone = phone();
    let (link, _seen) = reaches(&phone, &host, &endpoint, welcomes()).await;
    let link = link.expect("a welcome");
    direct(link.connection()).await;

    machine.shutdown_background();
    let back = endpoint_on(relay.map.clone(), key).await;
    assert_eq!(link.has_ended(), None, "the phone cannot know yet");
    let (again, _seen_again) = reaches(&phone, &host, &back, welcomes()).await;
    assert_eq!(again.expect("a welcome").has_ended(), None);
    assert_eq!(end_of(&link).await, Ended::ByPhone);
}

#[tokio::test]
async fn of_two_calls_at_once_the_later_waits_and_ends_what_the_earlier_opened() {
    let relay = relay().await;
    let (endpoint, host) = host_on(&relay).await;
    let phone = phone();
    let host_takes = async {
        let first = takes(&endpoint, welcomes()).await;
        (first, takes(&endpoint, welcomes()).await)
    };
    let all = Box::pin(async { tokio::join!(phone.reach(&host), phone.reach(&host), host_takes) });
    let (earlier, later, _seen) = timeout(PATIENCE, all).await.expect("both have an answer");
    let (earlier, later) = (earlier.expect("a welcome"), later.expect("a welcome"));
    assert_eq!(end_of(&earlier).await, Ended::ByPhone);
    assert_eq!(later.has_ended(), None);
}

/// As the app does with a call it no longer wants: the next one neither waits for it nor is lost
/// on the path it had found.
#[tokio::test]
async fn a_call_that_is_dropped_halfway_leaves_the_way_free() {
    let relay = relay().await;
    let (endpoint, host) = host_on(&relay).await;
    let phone = phone();
    let connected = async {
        let seen = takes(&endpoint, Does::Nothing).await;
        direct(&seen.connection).await;
        seen
    };
    let seen = tokio::select! {
        reached = phone.reach(&host) => panic!("the host said nothing yet: {reached:?}"),
        seen = connected => seen,
    };
    let (link, _seen_again) = reaches(&phone, &host, &endpoint, welcomes()).await;
    assert_eq!(link.expect("a welcome").has_ended(), None);
    assert_eq!(closed_with(seen.ending).await, CloseCode::Done.number());
}

/// An endpoint as the phone opens it, for `relay`.
async fn phones_endpoint(relay: &RelayUrl, looks_up: &LooksUp) -> Endpoint {
    let relays = std::slice::from_ref(relay);
    let opened = crate::endpoint::open(&PhoneKey::generate(), relays, looks_up).await;
    opened.expect("an endpoint on loopback")
}

#[tokio::test]
async fn the_app_is_asked_for_the_names_of_the_relays_and_for_no_other() {
    let relay = relay().await;
    let port = relay.url.port().expect("a port of its own");
    let named = format!("https://relay.test:{port}").parse();
    let book = Book::with(&[Ipv4Addr::LOCALHOST.into()]);
    let endpoint = phones_endpoint(&named.expect("a relay by its name"), &book.looks_up()).await;
    let online = timeout(PATIENCE, endpoint.online()).await;
    assert!(online.is_ok(), "the phone is on the relay the app found");
    endpoint.close().await;
    let asked = book.asked();
    assert!(!asked.is_empty(), "the app was asked");
    for (name, _) in asked {
        assert_eq!(name, "relay.test");
    }
}

/// Every one of these is on in an endpoint of iroh's own making, or would be with its `N0` preset.
#[tokio::test]
async fn the_endpoint_looks_nobody_up_and_binds_where_it_is_told() {
    let relay = relay().await;
    let endpoint = phones_endpoint(&relay.url, &LooksUp::Iroh).await;
    let lookups = endpoint.address_lookup().expect("an open endpoint");
    assert!(lookups.is_empty(), "n0's DNS is never asked nor told");
    let bound = endpoint.bound_sockets();
    assert_eq!(bound.len(), 1, "one socket, on IPv4 alone");
    assert!(
        bound.iter().all(|socket| socket.ip().is_loopback()),
        "{bound:?}"
    );
    endpoint.close().await;
}

#[test]
fn a_host_is_an_id_and_relays_on_https() {
    let id = PhoneKey::generate().public();
    let host = |relays: &[&str]| {
        let relays: Vec<String> = relays.iter().map(ToString::to_string).collect();
        Host::new(&id, &relays).map(|_| ())
    };
    assert_eq!(host(&["https://127.0.0.1:4433"]), Ok(()));
    assert_eq!(host(&[]), Err(BadHost::NoRelay));
    assert_eq!(host(&["http://127.0.0.1"]), Err(BadHost::Relay));
    assert_eq!(host(&["127.0.0.1"]), Err(BadHost::Relay));
    let good_and_bad = ["https://127.0.0.1:4433", "nonsense"];
    assert_eq!(host(&good_and_bad), Err(BadHost::Relay));
    assert_eq!(
        host(&["https://relay.example"]),
        Err(BadHost::Relay),
        "this build does not check a relay's certificate, so it takes none elsewhere"
    );
    let relays = ["https://127.0.0.1:4433".to_string()];
    // 2 is the height of no point on the curve, so no key has it.
    let mut no_key = [0; 32];
    no_key[0] = 2;
    assert_eq!(Host::new(&no_key, &relays), Err(BadHost::Id));
}

/// What a host at one relay is found at once it was told `list`, if that changes anything.
fn told(list: &[&str]) -> Option<Vec<String>> {
    let id = PhoneKey::generate().public();
    let host = Host::new(&id, &["https://127.0.0.1:1/".into()]).expect("a host on loopback");
    let list: Vec<String> = list.iter().map(ToString::to_string).collect();
    let told = host.told(&list)?;
    assert_eq!(told.id(), id, "no word makes it another host");
    Some(told.relay_addresses())
}

#[test]
fn a_list_of_which_nothing_can_be_used_or_nothing_is_new_changes_no_host() {
    let long = format!("https://127.0.0.1:2/{}/", "a".repeat(RELAY_LENGTH));
    for list in [
        &[][..],
        &["http://127.0.0.1:2/", "ws://127.0.0.1:2/"],
        &[&long, &long],
        &["", "nonsense", "https://"],
        &["https://me@127.0.0.1:2/", "https://:word@127.0.0.1:2/"],
        &["https://relay.example/"],
        // The one it has, in two spellings and beside one that cannot be used.
        &[
            "https://127.0.0.1:1",
            "http://127.0.0.1:2/",
            "https://127.0.0.1:1/",
        ],
    ] {
        assert_eq!(told(list), None, "{list:?}");
    }
}

#[test]
fn the_same_relays_in_another_order_are_no_other_host() {
    let relays = ["https://127.0.0.1:1/", "https://127.0.0.1:2/"].map(String::from);
    let host = Host::new(&PhoneKey::generate().public(), &relays).expect("a host on loopback");
    let [one, two] = relays;
    assert_eq!(host.told(&[two.clone(), one.clone()]), None);
    let fewer = host.told(&[two]).expect("one of the two is gone");
    assert_eq!(fewer.relay_addresses(), ["https://127.0.0.1:2/"]);
    assert!(fewer.told(&[one]).is_some());
}

#[test]
fn the_first_good_relays_of_a_list_are_taken_and_a_bad_one_costs_only_itself() {
    let good = |port: usize| format!("https://127.0.0.1:{port}/");
    let longest = format!(
        "{}{}/",
        good(10),
        "a".repeat(RELAY_LENGTH - good(10).len() - 1)
    );
    assert_eq!(longest.len(), RELAY_LENGTH);
    let bad = "http://127.0.0.1:9/";
    assert_eq!(told(&[bad, &longest, bad]), Some(vec![longest.clone()]));

    let ten: Vec<String> = (10..20).map(good).collect();
    // Each twice, so that a double does not take the place of a good one.
    let list: Vec<&str> = ten.iter().flat_map(|good| [good.as_str(), good]).collect();
    let taken = told(&[&[bad], list.as_slice()].concat());
    assert_eq!(taken.as_deref(), Some(&ten[..MOST_RELAYS]));
}

#[test]
fn debug_shows_no_key_id_or_relay() {
    let key = PhoneKey::generate();
    let relay = "https://127.0.0.1:4433".to_string();
    let host = Host::new(&key.public(), &[relay]).expect("a host on loopback");
    let phone = Phone::new(key.clone(), APP);
    assert_eq!(format!("{key:?}"), "PhoneKey { .. }");
    assert_eq!(format!("{host:?}"), "Host { .. }");
    assert_eq!(
        format!("{phone:?}"),
        format!("Phone {{ version: {APP:?}, .. }}")
    );
}
