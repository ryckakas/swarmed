//! The two ways in do not wait for each other or end each other: browsers over HTTP, phones over
//! iroh, both from `follow_remote`. Beside them it keeps the Mac awake for the phone app, here with
//! a stand-in, since no test may keep the machine it runs on awake.

use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;

use serde_json::json;
use swarmed_core::PhoneConnection;
use swarmed_phone::{PhoneKey, Request};

use super::client::{Asked, Lines, Next};
use super::phone_listens::{happened, heard};
use super::phone_world::{
    Running, Ui, World, free_port, held_port, phone, relay, run, until, ways, world,
};
use super::shell::ended;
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
