//! The two ways in do not wait for each other or end each other: browsers over HTTP, phones over
//! iroh, both from `follow_remote`. Beside them it keeps the Mac awake for the phone app, here with
//! a stand-in, since no test may keep the machine it runs on awake. And a Swarmed that quits says so
//! to its phones, which then find another one on the same data. Until then that one leaves the first
//! one's pairings alone.

use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::json;
use swarmed_core::{PhoneConnection, PhonePairingStage};
use swarmed_phone::{PhoneKey, Request, Standing};
use swarmed_protocol::CloseCode;

use super::client::{Asked, Lines, Next};
use super::phone_listens::{happened, heard};
use super::phone_raw::RawPhone;
use super::phone_world::{
    Ending, Relay, Running, Ui, World, beside, closed_with, core_on, ending_of, free_port,
    held_port, name_relays, phone, relay, run, until, ways, world,
};
use super::shell::ended;
use crate::LOOK_EVERY;
use crate::desk::Desk;
use crate::phone::Ways;

/// Runs both ways in, as `follow_remote` does.
fn both(host: &World, ways: Ways) -> Running {
    run(crate::follow_both(
        Arc::downgrade(&host.core),
        Arc::new(Ui),
        ways,
    ))
}

/// Has the server for browsers listen at `port`, and says where that is.
fn at_port(host: &World, port: u16) -> SocketAddr {
    let mut settings = host.core.settings().expect("reads");
    settings.remote_port = port;
    host.core.set_settings(&settings).expect("saves");
    (Ipv4Addr::LOCALHOST, port).into()
}

/// Whether the page is served at `address`.
async fn served(address: SocketAddr) -> bool {
    let asked = tokio::task::spawn_blocking(move || {
        std::net::TcpStream::connect(address)
            .is_ok()
            .then(|| Asked::new("GET", "/").send(address).status)
    });
    asked.await.expect("asks") == Some(200)
}

#[tokio::test(flavor = "multi_thread")]
async fn browsers_are_served_while_the_way_in_for_phones_cannot_open() {
    let host = world();
    let key = PhoneKey::generate();
    host.pair(&key);
    let page = at_port(&host, free_port());
    let taken = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let relay = relay().await;
    let mut ways = ways(&relay.map);
    ways.bind = Some(taken.local_addr().expect("an address"));
    let _both = both(&host, ways);

    let stands = host.stands(|now| matches!(now, PhoneConnection::CouldNotOpen(_)));
    let PhoneConnection::CouldNotOpen(why) = stands.await else {
        unreachable!("waited for it");
    };
    assert!(!why.contains("127.0.0.1"), "it names an address: {why}");
    until("the server to listen", || {
        host.core.remote_status().problem.is_none().then_some(())
    })
    .await;
    assert!(served(page).await);

    // It is tried again by itself.
    drop(taken);
    host.connected().await;
    let app = phone(&key);
    app.reach(&host.host(&[&relay.url])).await.expect("gets in");
    assert!(served(page).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn phones_get_in_while_the_server_for_browsers_cannot_listen() {
    let host = world();
    let key = PhoneKey::generate();
    host.pair(&key);
    let taken = held_port();
    let page = at_port(&host, taken.local_addr().expect("an address").port());
    let relay = relay().await;
    let _both = both(&host, ways(&relay.map));

    until("the server's problem", || host.core.remote_status().problem).await;
    host.connected().await;
    let app = phone(&key);
    let link = app.reach(&host.host(&[&relay.url])).await.expect("gets in");
    let answer = link.ask(&Request::call("overview", "{}")).await;
    assert_eq!(answer.expect("an answer").status, 200);

    // And stay in while the server begins to listen.
    drop(taken);
    until("the server to listen", || {
        host.core.remote_status().problem.is_none().then_some(())
    })
    .await;
    assert!(served(page).await);
    assert_eq!(link.has_ended(), None);
}

/// A browser that pairs at `page` with a code of `host`'s: its token.
async fn browser_at(host: &World, page: SocketAddr) -> String {
    let code = host.core.pairing_start().expect("a code").code;
    let pairing = json!({ "code": code, "name": "Browser" });
    let paired = tokio::task::spawn_blocking(move || {
        let asked = Asked::new("POST", "/api/pair").json(&pairing);
        asked.send(page).json()["token"].as_str().map(str::to_owned)
    });
    paired.await.expect("asks").expect("a token")
}

/// Its events, once the first of them has come.
async fn browser_listens(token: &str, page: SocketAddr) -> Lines {
    let token = token.to_owned();
    let listens = tokio::task::spawn_blocking(move || {
        let asked = Asked::new("GET", "/api/events").token(&token);
        let (answer, mut lines) = asked.stream(page);
        assert_eq!(answer.status, 200, "{answer:?}");
        let first = lines.next(super::WAIT_LIMIT);
        assert!(matches!(first, Next::Line(_)), "{first:?}");
        lines
    });
    listens.await.expect("listens")
}

/// What a browser is served changes with it, and nothing a phone is.
#[tokio::test(flavor = "multi_thread")]
async fn turning_shells_on_and_off_ends_a_browsers_events_and_never_a_phones() {
    let host = world();
    let key = PhoneKey::generate();
    host.pair(&key);
    let page = at_port(&host, free_port());
    let relay = relay().await;
    let _both = both(&host, ways(&relay.map));
    host.connected().await;
    until("the server to listen", || {
        host.core.remote_status().problem.is_none().then_some(())
    })
    .await;
    let app = phone(&key);
    let link = app.reach(&host.host(&[&relay.url])).await.expect("gets in");
    let mut events = link.events().await.expect("listens");
    let token = browser_at(&host, page).await;

    for shell in [true, false] {
        let mut lines = browser_listens(&token, page).await;
        let mut settings = host.core.settings().expect("reads");
        settings.remote_shell = shell;
        host.core.set_settings(&settings).expect("saves");
        let over = tokio::task::spawn_blocking(move || ended(&mut lines));
        assert_eq!(over.await.expect("listens"), Next::Ended);
        host.core
            .remote_problem_set(Some(format!("shells: {shell}")));
        heard(&mut events, happened).await;
    }
    assert_eq!(link.has_ended(), None);
}

/// Gives `host` a stand-in for the program that keeps a Mac awake, which lives only as long as the
/// process named after `-w`: where it is. Put there by a child process, since one this process held
/// open would be "Text file busy" to a test starting it on Linux.
fn awake_by_a_stand_in(host: &mut World) -> PathBuf {
    let program = host.paths.data_dir.join("stand-in");
    let source = program.with_extension("source");
    let script = "#!/bin/sh\nwhile kill -0 \"$3\" 2>/dev/null; do sleep 0.2; done\n";
    std::fs::write(&source, script).expect("writes");
    let installed = Command::new("install")
        .args(["-m", "755"])
        .args([&source, &program])
        .status();
    assert!(installed.expect("installs").success());
    let core = Arc::get_mut(&mut host.core).expect("nobody else has it yet");
    core.set_keep_awake_program(program.clone());
    program
}

/// Waits until as many of `program` run as `wanted` says.
async fn until_run(program: &std::path::Path, wanted: usize) {
    let own = program.to_str().expect("a path in UTF-8");
    until("the stand-in to run or to end", || {
        let listed = Command::new("ps")
            .args(["-A", "-ww", "-o", "args="])
            .output();
        let listed = String::from_utf8_lossy(&listed.expect("ps runs").stdout).into_owned();
        let running = listed.lines().filter(|line| line.contains(own)).count();
        (running == wanted).then_some(())
    })
    .await;
}

fn set_awake(host: &World, awake: bool) {
    let mut settings = host.core.settings().expect("reads");
    settings.remote_keep_awake = awake;
    host.core.set_settings(&settings).expect("saves");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_mac_is_kept_awake_until_the_setting_is_turned_off_or_the_last_phone_revoked() {
    let mut host = world();
    let program = awake_by_a_stand_in(&mut host);
    let phone = host.pair(&PhoneKey::generate());
    let relay = relay().await;
    let _both = both(&host, ways(&relay.map));
    set_awake(&host, true);
    until_run(&program, 1).await;
    set_awake(&host, false);
    until_run(&program, 0).await;
    set_awake(&host, true);
    until_run(&program, 1).await;
    host.core.pairing_revoke(phone).expect("revokes");
    until_run(&program, 0).await;
}

/// As after a panic in one of them, while the core lives on.
#[tokio::test(flavor = "multi_thread")]
async fn the_setting_still_lets_the_mac_sleep_once_the_ways_in_have_ended() {
    let mut host = world();
    let program = awake_by_a_stand_in(&mut host);
    host.pair(&PhoneKey::generate());
    let relay = relay().await;
    let both = both(&host, ways(&relay.map));
    set_awake(&host, true);
    until_run(&program, 1).await;

    drop(both);
    set_awake(&host, false);
    until_run(&program, 0).await;
}

/// The most quitting waits for the phones is a second (`swarmed-core`). This has room for a busy
/// machine, and is less than anything takes that quitting should not wait for: a store that is
/// locked (5 seconds), or an endpoint that closes while its relay is gone (3).
const SOON: Duration = Duration::from_millis(2500);

/// Has `host` quit, and sees that this takes no longer than it may.
async fn quits(host: &World, within: Duration) {
    let begun = Instant::now();
    host.core.leave().await;
    let took = begun.elapsed();
    assert!(took < within, "it took {took:?}");
}

/// What a phone is told whose connection ends so, and how long that takes from now on.
async fn told(ending: Ending) -> (CloseCode, Duration) {
    let begun = Instant::now();
    (closed_with(ending).await, begun.elapsed())
}

/// A host at a relay, and a phone that is in.
async fn with_a_phone_in() -> (World, Relay, Running, RawPhone) {
    let host = world();
    let key = PhoneKey::generate();
    host.pair(&key);
    let relay = relay().await;
    let up = host.up(ways(&relay.map)).await;
    let in_it = RawPhone::new(&host, &relay, &key).await;
    (host, relay, up, in_it)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_whose_swarmed_quits_hears_it_and_gets_in_at_the_next_one_by_itself() {
    let (host, relay, up, in_it) = with_a_phone_in().await;
    let next = Arc::new(core_on(&host.paths));
    next.arrive().expect("arrives");
    assert!(!next.house_here());
    let desk = Arc::new(Desk::new(Arc::downgrade(&next), Arc::new(Ui)));
    let _next_up = run(crate::phone::follow(desk, ways(&relay.map)));
    let key = PhoneKey::generate();
    host.pair(&key);
    let app = phone(&key);
    let kept = app.keep(&host.host(&[&relay.url]));
    let is_up = |up: bool| {
        let now = kept.standing();
        (matches!(now, Standing::Up { .. }) == up).then_some(())
    };
    until("a link", || is_up(true)).await;

    let ending = ending_of(&in_it.connection);
    let first = kept.events().await.expect("listens");
    quits(&host, SOON).await;
    assert_eq!(closed_with(ending).await, CloseCode::Going);
    until("its loop to end", || up.has_ended().then_some(())).await;
    super::phone_cut_off::all_heard(first).await;
    // Its events end a moment before the link is seen to go. Nobody takes the phone until the next one
    // keeps house.
    until("the link to go", || is_up(false)).await;
    // The house is let go of as its process ends.
    let World { core, .. } = host;
    assert_eq!(Arc::strong_count(&core), 1);
    drop(core);
    next.arrive().expect("arrives");
    assert!(next.house_here());
    until("a link to the next one", || is_up(true)).await;
    let answer = kept.ask(&Request::call("overview", "{}")).await;
    assert_eq!(answer.expect("an answer").status, 200);
}

/// As another program does that writes to it for long. A look, or a check, then waits for it with
/// the core's own connection held.
#[tokio::test(flavor = "multi_thread")]
async fn with_a_locked_store_quitting_takes_no_longer_and_the_phone_still_hears_it() {
    for after in [Duration::ZERO, LOOK_EVERY] {
        let (host, _relay, _up, in_it) = with_a_phone_in().await;
        let store = rusqlite::Connection::open(host.paths.db_file()).expect("opens");
        store.execute_batch("BEGIN IMMEDIATE").expect("locks it");
        tokio::time::sleep(after).await;
        let told = told(ending_of(&in_it.connection));
        let ((code, took), ()) = tokio::join!(told, quits(&host, SOON));
        assert_eq!(code, CloseCode::Going);
        assert!(took < Duration::from_secs(1), "it took {took:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn with_its_relay_gone_quitting_takes_no_longer() {
    let (host, relay, _up, _in_it) = with_a_phone_in().await;
    relay.stop().await;
    host.stands(|now| matches!(now, PhoneConnection::NoRelay { .. }))
        .await;
    quits(&host, SOON).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn quitting_waits_for_no_phones_where_nothing_is_open_for_them() {
    let (host, relay, up, _in_it) = with_a_phone_in().await;
    host.set(true, false);
    host.stands(|now| *now == PhoneConnection::Off).await;
    quits(&host, Duration::from_millis(500)).await;
    until("its loop to end", || up.has_ended().then_some(())).await;

    // Nor does anything open for them any more.
    host.set(true, true);
    let _again = host.follow(ways(&relay.map));
    tokio::time::sleep(LOOK_EVERY).await;
    assert_eq!(host.core.phone_connection(), PhoneConnection::Off);
}

/// Every Swarmed on the data looks at the list. One the system slows down may find a change long after
/// it was made, with a code open by then that names the new relays.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_swarmed_that_keeps_house_ends_a_pairing_as_the_relays_change() {
    let a_look = LOOK_EVERY + Duration::from_millis(500);
    let (old, new) = (relay().await, relay().await);
    let host = world();
    let other = Arc::new(core_on(&host.paths));
    other.arrive().expect("arrives");
    assert!(!other.house_here());
    let desk = Arc::new(Desk::new(Arc::downgrade(&other), Arc::new(Ui)));
    let _up = run(crate::phone::follow(desk, beside(&old.map, &[&new.map])));
    tokio::time::sleep(a_look).await;
    host.name_relays(&[new.url.as_str()]);
    let shown = host.core.phone_pairing_start().expect("starts").id;
    let stage = || other.phone_pairing_look(shown).expect("looks");
    tokio::time::sleep(a_look).await;
    assert_eq!(stage(), PhonePairingStage::Unheard);

    // It keeps house from now on, and goes by the list it noted.
    let World { core, .. } = host;
    drop(core);
    other.arrive().expect("arrives");
    assert!(other.house_here());
    let waits = |now: &PhonePairingStage| matches!(now, PhonePairingStage::Waits { .. });
    until("the code to wait", || waits(&stage()).then_some(())).await;
    tokio::time::sleep(a_look).await;
    assert!(waits(&stage()), "{:?}", stage());

    name_relays(&other, &[]);
    until("the code to be over", || {
        (stage() == PhonePairingStage::RelaysChanged).then_some(())
    })
    .await;
}
