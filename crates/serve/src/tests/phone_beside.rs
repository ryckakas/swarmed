//! The two ways in do not wait for each other or end each other: browsers over HTTP, phones over
//! iroh, both from `follow_remote`.

use std::net::{Ipv4Addr, SocketAddr, TcpListener, UdpSocket};
use std::sync::Arc;

use swarmed_core::PhoneConnection;
use swarmed_phone::PhoneKey;

use super::client::Asked;
use super::phone_world::{Running, Ui, World, phone, relay, run, until, ways, world};
use crate::phone::Ways;

/// Two ports in a row that are free over TCP: the UI's and the one agents' views have.
fn free_ports() -> u16 {
    let free = |port: u16| TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok();
    let found = (0..200).find_map(|_| {
        let first = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
        let port = first.local_addr().ok()?.port();
        drop(first);
        (free(port) && free(port.checked_add(1)?)).then_some(port)
    });
    found.expect("two free ports in a row")
}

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
    let page = at_port(&host, free_ports());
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
    let port = free_ports();
    let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).expect("the port");
    let page = at_port(&host, port);
    let relay = relay().await;
    let _both = both(&host, ways(&relay.map));

    until("the server's problem", || host.core.remote_status().problem).await;
    host.connected().await;
    let app = phone(&key);
    let link = app.reach(&host.host(&[&relay.url])).await.expect("gets in");

    // And stay in while the server begins to listen.
    drop(taken);
    until("the server to listen", || {
        host.core.remote_status().problem.is_none().then_some(())
    })
    .await;
    assert!(served(page).await);
    assert_eq!(link.has_ended(), None);
}
