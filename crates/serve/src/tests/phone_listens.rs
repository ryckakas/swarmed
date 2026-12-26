//! What a phone hears while it listens: the lines it is given, one stream for a connection, and
//! what becomes of it when it falls behind.

use std::time::{Duration, Instant};

use swarmed_phone::{Events, Link, Phone, PhoneKey, Request};
use swarmed_protocol::EventLine;
use tokio::time::timeout;

use super::phone_raw::{RawPhone, get};
use super::phone_world::{PATIENCE, Relay, Running, Ui, World, asking, phone, relay, ways, world};
use crate::events::{HookLine, Line, PING_EVERY, encoded};
use crate::phone::{RequestLimits, Ways};

/// A host on a relay, with a paired phone.
struct Heard {
    host: World,
    relay: Relay,
    key: PhoneKey,
    _up: Running,
}

impl Heard {
    async fn new(ways: impl FnOnce(&Relay) -> Ways) -> Self {
        let host = world();
        let key = PhoneKey::generate();
        host.pair(&key);
        let relay = relay().await;
        let up = host.up_with(&host.desk(Ui), ways(&relay)).await;
        Self {
            host,
            relay,
            key,
            _up: up,
        }
    }

    async fn link(&self) -> (Phone, Link) {
        let app = phone(&self.key);
        let link = app.reach(&self.host.host(&[&self.relay.url])).await;
        (app, link.expect("gets in"))
    }

    /// Has the core publish an event.
    fn happens(&self, count: usize) {
        for nth in 0..count {
            let problem = Some(format!("a problem of the tests, the {nth}th"));
            self.host.core.remote_problem_set(problem);
        }
        self.host.core.remote_problem_set(None);
    }
}

/// The next line that `wanted` holds to.
async fn heard(events: &mut Events, wanted: impl Fn(&EventLine) -> bool) -> EventLine {
    loop {
        let line = timeout(PATIENCE, events.next()).await.expect("in time");
        let line = line.expect("a line before the end");
        let line = EventLine::read(line.as_bytes()).expect("a line it knows");
        if wanted(&line) {
            return line;
        }
    }
}

/// Reads `events` to their end.
async fn all_heard(mut events: Events) {
    while timeout(PATIENCE, events.next())
        .await
        .expect("in time")
        .is_some()
    {}
}

/// Whether it is what [`Heard::happens`] has published, and not that a phone is connected, which
/// every window and every phone is told as well.
fn happened(line: &EventLine) -> bool {
    matches!(line, EventLine::Session(event) if event["event"]["kind"] == "remote_access")
}

#[test]
fn every_line_a_phone_is_given_is_one_it_reads() {
    let host = world();
    let mut events = host.core.subscribe();
    host.core.remote_problem_set(Some("a problem".to_owned()));
    let event = events.try_recv().expect("an event");
    let said = serde_json::to_value(&event).expect("JSON");
    let hook = HookLine {
        project: "demo".to_owned(),
        task: "one".to_owned(),
        line: "made it".to_owned(),
    };
    let read_hook = swarmed_protocol::HookLine {
        project: "demo".to_owned(),
        task: "one".to_owned(),
        line: "made it".to_owned(),
    };
    for (line, read) in [
        (Line::Session(Box::new(event)), EventLine::Session(said)),
        (Line::Lagged(true), EventLine::Lagged(true)),
        (Line::Hook(hook), EventLine::Hook(read_hook)),
        (
            Line::Ping(1_700_000_000_000),
            EventLine::Ping(1_700_000_000_000),
        ),
    ] {
        assert_eq!(EventLine::read(&encoded(&line)), Some(read));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_hears_a_ping_at_once_and_what_happens_after_it() {
    let host = Heard::new(|relay| ways(&relay.map)).await;
    let (_app, link) = host.link().await;
    let mut events = link.events().await.expect("listens");
    let begun = Instant::now();
    heard(&mut events, |line| matches!(line, EventLine::Ping(_))).await;
    assert!(begun.elapsed() < PING_EVERY / 2, "it came with the next");
    host.happens(1);
    heard(&mut events, happened).await;

    // A browser's stream ends with this change, since what it is served changes.
    let mut settings = host.host.core.settings().expect("reads");
    settings.remote_shell = true;
    host.host.core.set_settings(&settings).expect("saves");
    tokio::time::sleep(crate::LOOK_EVERY + Duration::from_millis(500)).await;
    host.happens(1);
    heard(&mut events, happened).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_stream_of_events_ends_the_first() {
    let host = Heard::new(|relay| ways(&relay.map)).await;
    let (_app, link) = host.link().await;
    let mut before = link.events().await.expect("listens");
    // Over and over: each time the one before is over, and gives its stream back.
    for _ in 0..5 {
        let after = link.events().await.expect("listens anew");
        all_heard(std::mem::replace(&mut before, after)).await;
    }
    host.happens(1);
    heard(&mut before, happened).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn listening_takes_no_place_from_requests() {
    let one = RequestLimits {
        of_connection: 1,
        of_phone: 1,
        in_all: 1,
        ..RequestLimits::default()
    };
    let host = Heard::new(|relay| asking(&relay.map, one)).await;
    let (_app, link) = host.link().await;
    let mut events = link.events().await.expect("listens");
    heard(&mut events, |_| true).await;
    for _ in 0..3 {
        let answer = link.ask(&Request::file("/")).await.expect("an answer");
        assert_eq!(answer.status, 200);
    }
    host.happens(1);
    heard(&mut events, happened).await;
}

/// It has to read everything again then, so it has to be told.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_falls_behind_is_told_that_lines_are_missing() {
    let host = Heard::new(|relay| ways(&relay.map)).await;
    let caller = RawPhone::taking(&host.host, &host.relay, &host.key, 2048).await;
    let mut exchange = caller.begins(&get("call", "/api/events")).await;
    let head = exchange.heard().await.expect("begins").head;
    assert_eq!((head.status, head.length), (200, None));

    let published = 2 * swarmed_core::EVENT_BUFFER;
    host.happens(published);
    let mut said = Vec::new();
    let lagged = b"{\"lagged\":true}\n";
    while !said.windows(lagged.len()).any(|part| part == lagged) {
        said.extend(exchange.next().await.expect("it goes on"));
    }
    let lines = said.split(|byte| *byte == b'\n').count();
    assert!(
        lines < published,
        "{lines} lines came, so none were missing"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn events_nobody_takes_are_over_after_a_while() {
    let short = RequestLimits {
        events_silence: Duration::from_millis(500),
        ..RequestLimits::default()
    };
    let host = Heard::new(|relay| asking(&relay.map, short)).await;
    let caller = RawPhone::taking(&host.host, &host.relay, &host.key, 1024).await;
    let mut exchange = caller.begins(&get("call", "/api/events")).await;
    assert_eq!(exchange.heard().await.expect("begins").head.status, 200);
    host.happens(100);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(
        exchange.breaks_off().await,
        "it was ended as if it were whole"
    );
    // The connection stays, and the phone may listen anew.
    let mut again = caller.begins(&get("call", "/api/events")).await;
    assert_eq!(again.heard().await.expect("begins").head.status, 200);
}
