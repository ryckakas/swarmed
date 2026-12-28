//! A way to a relay that can be shut, as a phone finds it that has no network for a while: a port of
//! its own on loopback, through which the phone goes to the relay.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use iroh::{Endpoint, RelayUrl};
use tokio::io::{AsyncReadExt, AsyncWriteExt, copy_bidirectional};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::{Duration, Instant, sleep, timeout};

use super::{PATIENCE, Relay};
use crate::Host;

/// The way to one relay.
pub(super) struct Gate {
    address: SocketAddr,
    open: watch::Sender<bool>,
    /// How many connections go through it now, and how many were turned away while it was shut.
    passing: Arc<AtomicUsize>,
    turned_away: watch::Receiver<Vec<Instant>>,
    task: AbortHandle,
}

impl Gate {
    pub(super) async fn to(relay: &Relay) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await;
        let listener = listener.expect("a port");
        let address = listener.local_addr().expect("an address");
        let port = relay.url.port().expect("a port of its own");
        let (open, opens) = watch::channel(true);
        let (turns_away, turned_away) = watch::channel(Vec::new());
        let passing = Arc::default();
        let keeps = keeps(
            listener,
            (Ipv4Addr::LOCALHOST, port).into(),
            opens,
            (Arc::clone(&passing), turns_away),
        );
        Self {
            address,
            open,
            passing,
            turned_away,
            task: tokio::spawn(keeps).abort_handle(),
        }
    }

    /// Where a phone finds the host at `endpoint` that comes this way.
    pub(super) fn leads_to(&self, endpoint: &Endpoint) -> Host {
        let relay = format!("https://{}", self.address);
        Host::new(endpoint.id().as_bytes(), &[relay]).expect("a host on loopback")
    }

    /// Cuts off all that goes through it, and whatever comes from now on.
    pub(super) fn shuts(&self) {
        self.open.send_replace(false);
    }

    pub(super) fn opens(&self) {
        self.open.send_replace(true);
    }

    pub(super) fn passing(&self) -> usize {
        self.passing.load(Ordering::SeqCst)
    }

    /// Waits until who comes to the shut gate waits longer than `pause` between two attempts, and
    /// has just made one, so that the next is as far away as it gets.
    pub(super) async fn is_tried_less_often_than(&self, pause: Duration) {
        let mut turned_away = self.turned_away.clone();
        let seldom = |times: &Vec<Instant>| match times.as_slice() {
            [.., before, last] => *last - *before > pause,
            _ => false,
        };
        let seldom = timeout(PATIENCE, turned_away.wait_for(seldom)).await;
        seldom.expect("in time").expect("the gate is kept");
    }
}

impl Drop for Gate {
    fn drop(&mut self) {
        self.task.abort();
    }
}

type Counts = (Arc<AtomicUsize>, watch::Sender<Vec<Instant>>);

async fn keeps(
    listener: TcpListener,
    relay: SocketAddr,
    open: watch::Receiver<bool>,
    (passing, turns_away): Counts,
) {
    // Dropped with this, which cuts off what goes through.
    let mut through = JoinSet::new();
    while let Ok((phone, _)) = listener.accept().await {
        if !*open.borrow() {
            turns_away.send_modify(|times| times.push(Instant::now()));
            continue;
        }
        through.spawn(passes(phone, relay, open.clone(), Arc::clone(&passing)));
    }
}

/// Lets `phone` through to `relay`, for as long as the gate is open.
async fn passes(
    mut phone: TcpStream,
    relay: SocketAddr,
    mut open: watch::Receiver<bool>,
    passing: Arc<AtomicUsize>,
) {
    let mut relay = TcpStream::connect(relay).await.expect("the relay");
    passing.fetch_add(1, Ordering::SeqCst);
    tokio::select! {
        _ended = copy_bidirectional(&mut phone, &mut relay) => {}
        _shut = open.wait_for(|open| !open) => {}
    }
    passing.fetch_sub(1, Ordering::SeqCst);
}

/// The address of a relay that takes no version of the protocol which this iroh speaks. It answers
/// a probe that it is well, or it would never be taken for the nearest.
pub(super) async fn refusing_relay() -> RelayUrl {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await;
    let listener = listener.expect("a port");
    let address = listener.local_addr().expect("an address");
    tokio::spawn(async move {
        while let Ok((asks, _)) = listener.accept().await {
            tokio::spawn(refuses(asks));
        }
    });
    format!("http://{address}").parse().expect("an address")
}

async fn refuses(mut asks: TcpStream) {
    let mut request = [0; 4096];
    let read = asks.read(&mut request).await.unwrap_or_default();
    let probes = request[..read].starts_with(b"GET /ping");
    let status = if probes {
        "200 OK"
    } else {
        "426 Upgrade Required"
    };
    let answer = format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    let _gone = asks.write_all(answer.as_bytes()).await;
}

/// Whether `is` stays true for `time`.
pub(super) async fn stays(time: Duration, is: impl Fn() -> bool) -> bool {
    let until = Instant::now() + time;
    while Instant::now() < until && is() {
        sleep(Duration::from_millis(5)).await;
    }
    is()
}
