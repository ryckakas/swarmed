//! The stand-in against a real phone, the one of `swarmed-phone`, through iroh's own relay on
//! 127.0.0.1. Nothing here leaves the machine: both ends bind to loopback alone.

use std::net::Ipv4Addr;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iroh::Endpoint;
use iroh::test_utils::run_relay_server;
use iroh::tls::CaTlsConfig;
use serde_json::{Value, json};
use swarmed_phone::{
    Answer, AskError, CameOf, Code, Ended, Events, Fit, Host, Kept, Link, Pair, PairError, Phone,
    PhoneKey, Press, ReachError, Request, Side, Standing, Unpaired, Unreached, fit,
};
use swarmed_protocol::{Door, Method, PAGE_ADDRESS, VIEWS_ADDRESS};
use tokio::time::{sleep, timeout};

use crate::alike::{made_up, ui};
use crate::known::Known;
use crate::lots::{AT_ONCE, past};
use crate::made_up::MadeUp;
use crate::moods::Mood;
use crate::page::{PING_EVERY, Page};
use crate::reply::HUGE;
use crate::ui::Ui;
use crate::views::VIEW_POLICY;
use crate::{NAME, StandIn, bound, endpoint_on, named, takes_calls};

mod pushes;

/// Longer than anything here takes, so that a test that hangs fails.
const PATIENCE: Duration = Duration::from_secs(20);

/// The first of the made-up sessions, whose conversation can be made large.
const FIRST: i64 = 1;

/// The session of the made-up ones that waits with a permission request, and the one at work.
const WAITS: i64 = 2;
const WORKS: i64 = 3;

/// The session whose conversation has views and apps in it, and the app that reaches an address.
const DRAWS: i64 = 7;
const REACHES: &str = "/sample/attachments/7/app-0000000000000002.html";

/// The stand-in with a phone that it has paired with.
struct Paired {
    stand_in: Arc<StandIn>,
    phone: Phone,
    /// What the phone proves.
    key: [u8; 32],
    host: Host,
    _relay: Box<dyn std::any::Any>,
}

impl Paired {
    /// Pairs a phone, with a yes to the number that both show.
    async fn with(page: Option<Page>) -> Self {
        Self::called(NAME, page).await
    }

    /// The same with a stand-in of this `name`.
    async fn called(name: &str, page: Option<Page>) -> Self {
        let (relays, _, relay) = run_relay_server().await.expect("a relay on loopback");
        let builder = endpoint_on(relays.clone())
            .ca_tls_config(CaTlsConfig::insecure_skip_verify())
            .clear_ip_transports()
            .bind_addr((Ipv4Addr::LOCALHOST, 0))
            .expect("a loopback address");
        let endpoint: Endpoint = bound(builder).await.expect("a socket on loopback");
        within(endpoint.online()).await;
        let stand_in = Arc::new(StandIn::new(name.to_owned(), endpoint, relays, page));
        let runs = Arc::clone(&stand_in);
        tokio::spawn(async move {
            tokio::join!(takes_calls(&runs), runs.goes_on());
        });
        let code = Code::read(&stand_in.makes_a_code()).expect("a code");
        let key = PhoneKey::generate();
        let phone = Phone::new(key.clone(), "0.0.0 (tests)");
        let asked = within(phone.pair(&code, "Test phone")).await;
        let Ok(Pair::Asked(asked)) = asked else {
            panic!("the stand-in asks about the phone");
        };
        assert_eq!(asked.host_name(), name);
        stand_in.hears("yes");
        within(asked.answered()).await.expect("a yes");
        Self {
            stand_in,
            phone,
            key: key.public(),
            host: code.host().clone(),
            _relay: Box::new(relay),
        }
    }

    async fn link(&self) -> Link {
        within(self.phone.reach(&self.host)).await.expect("a link")
    }

    /// Why there is no link once the stand-in has heard `word`, which ends the one that there is.
    async fn no_link_after(&self, word: &str) -> ReachError {
        self.stand_in.hears("usual");
        let link = self.link().await;
        self.stand_in.hears(word);
        assert_eq!(within(link.ended()).await, Ended::Going, "{word}");
        let reached = within(self.phone.reach(&self.host)).await;
        reached.expect_err(word)
    }
}

async fn within<T>(waits: impl Future<Output = T>) -> T {
    timeout(PATIENCE, waits).await.expect("in time")
}

/// A page of two small UIs and the made-up answers of the repository. The folders are gone when it
/// is there, so that whatever it gives out was read before.
fn page() -> Page {
    let read = |digit: &str| Ui::read(ui(digit).path()).expect("a UI");
    let made_up = MadeUp::read(&made_up(), crate::life::seconds()).expect("the answers");
    Page::new(read("a"), Some(read("b")), made_up).expect("a page")
}

async fn asks(link: &Link, request: Request) -> Answer {
    within(link.ask(&request)).await.expect("an answer")
}

/// Calls `command`, and gives the status and the answer.
async fn calls(link: &Link, command: &str, arguments: Value) -> (u16, Value) {
    let answer = asks(link, Request::call(command, arguments.to_string())).await;
    (answer.status, json_of(&answer))
}

fn json_of(answer: &Answer) -> Value {
    serde_json::from_slice(&answer.body).expect("JSON")
}

/// What the session `id` waits for the user with.
async fn waits(link: &Link, id: i64) -> Value {
    let (status, history) =
        calls(link, "session_events", json!({ "id": id, "waiting": true })).await;
    assert_eq!(status, 200);
    history["events"].clone()
}

async fn next_line(events: &mut Events) -> Value {
    let line = within(events.next()).await.expect("a line");
    serde_json::from_str(&line).expect("JSON")
}

/// The next line about the session `id`, whatever comes of the others.
async fn next_of(events: &mut Events, id: i64) -> Value {
    loop {
        let line = next_line(events).await;
        if line["session"]["session_id"] == id {
            return line["session"].clone();
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn without_folders_nothing_is_there() {
    let paired = Paired::with(None).await;
    let link = paired.link().await;
    assert_eq!(link.welcome().ui, None);
    for request in [
        Request::file("/"),
        Request::listing(),
        Request::call("overview", "{}"),
        Request::view("/1"),
    ] {
        let answer = asks(&link, request).await;
        assert_eq!((answer.status, answer.headers.len()), (404, 0));
        assert_eq!(answer.body, b"");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn it_can_be_a_host_whose_version_does_not_fit() {
    let paired = Paired::with(None).await;
    for (word, older, version, speaks) in [
        ("older", Side::Host, "0.0.1", 0),
        ("newer", Side::App, "99.0.0", u32::MAX),
    ] {
        let host_version = || version.to_owned();
        let reached = paired.no_link_after(word).await;
        let fits_not = ReachError::VersionsDoNotFit {
            older,
            host_version: host_version(),
            host_speaks: vec![speaks],
        };
        assert_eq!(reached, fits_not);

        let code = Code::read(&paired.stand_in.makes_a_code()).expect("a code");
        let another = Phone::new(PhoneKey::generate(), "0.0.0");
        let pairs = within(another.pair(&code, "Another phone")).await;
        let fits_not = PairError::VersionsDoNotFit {
            older,
            host_version: host_version(),
        };
        assert_eq!(pairs.err(), Some(fits_not));
    }
    paired.stand_in.hears("usual");
    paired.link().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn it_can_be_a_host_one_break_ahead_that_works_all_the_same() {
    let paired = Paired::with(None).await;
    paired.stand_in.hears("ahead");
    let link = paired.link().await;
    assert_eq!(link.welcome().version, "98.0.0");
    assert_eq!(fit(&link.welcome().speaks), Fit::Behind(Side::App));
}

#[tokio::test(flavor = "multi_thread")]
async fn it_can_be_a_host_that_refuses_every_call_or_cannot_say_now() {
    let paired = Paired::with(None).await;
    let refused = ReachError::NotReached(Unreached::Refused);
    assert_eq!(paired.no_link_after("refuse").await, refused);
    assert_eq!(paired.no_link_after("later").await, ReachError::TryAgain);
    paired.stand_in.hears("usual");
    paired.link().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn it_can_be_a_host_whose_answers_are_huge() {
    let paired = Paired::with(Some(page())).await;
    let first = paired.link().await;
    paired.stand_in.hears("huge");
    assert_eq!(within(first.ended()).await, Ended::Going);
    let link = paired.link().await;
    let overview = Request::call("overview", "{}");
    let answer = asks(&link, overview.clone()).await;
    assert_eq!(answer.body.len(), HUGE);
    assert!(json_of(&answer).is_array(), "it says what it always does");
    let too_large = within(link.ask(&overview.at_most(HUGE - 1))).await;
    assert_eq!(too_large.err(), Some(AskError::TooLarge));

    let script = asks(&link, Request::file("/assets/app.js")).await;
    assert_eq!(script.body.len(), HUGE);
    for small in [Request::file("/"), Request::listing()] {
        assert!(asks(&link, small).await.body.len() < 100_000);
    }
}

/// So that the app can be ended in between, and its next page asks what came of the press.
#[tokio::test(flavor = "multi_thread")]
async fn it_can_be_a_host_that_does_a_press_at_once_and_answers_it_late() {
    let paired = Paired::with(Some(page())).await;
    let link = paired.link().await;
    let run = json_of(&asks(&link, Request::listing()).await)["run"].clone();
    let press = Press {
        key: "s".repeat(16),
        run: run.as_str().expect("a run").to_owned(),
    };
    let message = json!({ "id": WAITS, "text": "Not yet." }).to_string();
    let sent = Request::call("session_send", message).with_press(press.clone());
    paired.stand_in.hears("slow");
    assert_eq!(within(link.ended()).await, Ended::Going);
    let link = paired.link().await;
    let answered = timeout(Duration::from_secs(1), link.ask(&sent)).await;
    assert!(answered.is_err(), "it takes a while");
    let done = CameOf::Done {
        status: 200,
        answer: Value::Null,
    };
    assert_eq!(within(link.came_of(&press)).await.expect("a word"), done);
    let (_, history) = calls(&link, "session_events", json!({ "id": WAITS })).await;
    assert_eq!(history.to_string().matches("Not yet.").count(), 1);

    paired.stand_in.hears("usual");
    assert_eq!(within(link.ended()).await, Ended::Going);
    let link = paired.link().await;
    let again = timeout(Duration::from_secs(1), link.ask(&sent)).await;
    assert_eq!(again.expect("at once").expect("an answer").status, 200);
}

/// Has a phone take itself off the list of a stand-in with this `page`.
async fn takes_itself_off(page: Option<Page>) {
    let paired = Paired::with(page).await;
    let link = paired.link().await;
    let leave = |method, path: &str| Request::new(Door::Leave, method, path);
    for (request, status) in [
        (leave(Method::Get, "/"), 405),
        (leave(Method::Post, "/1"), 404),
        (leave(Method::Post, "/").with_body("{}"), 400),
    ] {
        assert_eq!(asks(&link, request).await.status, status);
    }

    let unpaired = within(paired.phone.unpair(&paired.host)).await;
    assert_eq!(unpaired, Unpaired::OffTheList);
    let key = paired.key;
    let is_off = move |known: &Known| !known.is_paired(&key);
    within(paired.stand_in.comes_to(is_off)).await;
    let reached = within(paired.phone.reach(&paired.host)).await;
    let refused = ReachError::NotReached(Unreached::Refused);
    assert_eq!(reached.err(), Some(refused), "it is not told again");
}

/// Each has its own way to answer.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_takes_itself_off_the_list_is_one_nobody_knows_with_a_page_or_without() {
    tokio::join!(takes_itself_off(None), takes_itself_off(Some(page())));
}

#[tokio::test(flavor = "multi_thread")]
async fn it_can_be_a_host_from_before_a_phone_could_take_itself_off_the_list() {
    for page in [None, Some(page())] {
        let paired = Paired::with(page).await;
        paired.stand_in.hears("keep");
        let unpaired = within(paired.phone.unpair(&paired.host)).await;
        assert_eq!(unpaired, Unpaired::NotConfirmed);
        // It is paired as before, and its host is an ordinary one otherwise.
        paired.link().await;
        paired.stand_in.hears("usual");
        let unpaired = within(paired.phone.unpair(&paired.host)).await;
        assert_eq!(unpaired, Unpaired::OffTheList);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn it_is_called_what_it_is_told_to_be() {
    let paired = Paired::called("Second host", None).await;
    paired.link().await;
}

#[test]
fn its_name_is_taken_from_among_the_other_arguments() {
    let named = |arguments: &[&str]| named(arguments.iter().map(Into::into));
    assert_eq!(named(&[]), Ok((NAME.to_owned(), vec![])));
    let others = || ["--ui", "a", "--calls", "b"].map(Into::into).to_vec();
    let given = ["--ui", "a", "--name", "Second host", "--calls", "b"];
    assert_eq!(named(&given), Ok(("Second host".to_owned(), others())));
    assert_eq!(named(&["--name"]), Err(crate::page::USAGE));
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_page_no_answer_can_be_huge_or_late() {
    let paired = Paired::with(None).await;
    for word in ["huge", "slow", "nolist"] {
        paired.stand_in.hears(word);
        assert_eq!(*paired.stand_in.mood.borrow(), Mood::Usual, "{word}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_page_and_its_files_are_given_as_a_real_host_does() {
    let paired = Paired::with(Some(page())).await;
    let link = paired.link().await;
    assert_eq!(link.welcome().ui, Some("a".repeat(64)));
    let root = asks(&link, Request::file("/")).await;
    assert_eq!(root.body, b"<!doctype html><title>a</title>");
    let header = |answer: &Answer, name: &str| answer.headers.get(name).cloned();
    assert_eq!(header(&root, "Cache-Control").as_deref(), Some("no-cache"));
    let script = asks(&link, Request::file("/assets/app.js")).await;
    assert_eq!(script.status, 200);
    assert_eq!(script.body, "// a\n".repeat(500).as_bytes());
    let mime = header(&script, "Content-Type");
    assert_eq!(mime.as_deref(), Some("text/javascript; charset=utf-8"));
    for answer in [&root, &script] {
        let policy = header(answer, "Content-Security-Policy").expect("a policy");
        assert!(policy.contains(VIEWS_ADDRESS), "{policy}");
        assert_eq!(
            header(answer, "X-Content-Type-Options").as_deref(),
            Some("nosniff")
        );
        assert_eq!(
            header(answer, "Referrer-Policy").as_deref(),
            Some("no-referrer")
        );
    }
}

/// What a phone would ask for that wants something of this computer.
#[tokio::test(flavor = "multi_thread")]
async fn no_request_leads_out_of_what_was_read() {
    let paired = Paired::with(Some(page())).await;
    let link = paired.link().await;
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let source = source.to_str().expect("a path");
    let up = format!("/{}{source}", "../".repeat(20));
    for path in [
        source,
        &up,
        "/assets/../index.html",
        "/assets",
        "/assets/",
        "/overview.json",
    ] {
        let answer = asks(&link, Request::file(path)).await;
        assert_eq!(answer.status, 404, "{path}");
        assert_eq!(json_of(&answer), json!({ "error": "Nothing is here." }));
    }
    for command in [
        "session_new",
        "terminal_open",
        "../overview",
        "overview.json",
        "",
    ] {
        let (status, said) = calls(&link, command, json!({})).await;
        let error = format!("There is no command `{command}`.");
        assert_eq!((status, said), (404, json!({ "error": error })));
    }
    for (request, status) in [
        (Request::view("/1"), 404),
        (Request::new(Door::Unknown, Method::Get, "/"), 404),
        (Request::new(Door::File, Method::Post, "/"), 405),
        (Request::new(Door::Call, Method::Get, "/api/pair"), 404),
        (Request::call("roles", "no JSON"), 400),
    ] {
        assert_eq!(asks(&link, request).await.status, status);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn all_that_is_listed_can_be_called() {
    let paired = Paired::with(Some(page())).await;
    let link = paired.link().await;
    let listing = json_of(&asks(&link, Request::listing()).await);
    assert_eq!(listing["ui"], "a".repeat(64));
    assert_eq!(
        (&listing["views"], &listing["views_address"]),
        (&Value::Null, &json!(VIEWS_ADDRESS))
    );
    let commands = listing["commands"].as_array().expect("commands");
    assert!(commands.contains(&json!({ "name": "session_allow", "ordered": true })));
    assert!(commands.contains(&json!({ "name": "overview", "ordered": false })));
    // That waits for the user, in a test of its own.
    let waits = |command: &&Value| command["name"] == "session_app_call";
    assert_eq!(commands.iter().filter(waits).count(), 1);
    for command in commands.iter().filter(|command| !waits(command)) {
        let name = command["name"].as_str().expect("a name");
        let asked = json!({
            "id": WAITS, "name": "cart-total", "task": "dark-mode", "path": "src/cart/total.ts",
            "text": "Hello", "project": "sample-garden", "document": REACHES, "found": "somewhere",
        });
        let (status, said) = calls(&link, name, asked).await;
        assert_eq!(status, 200, "{name}: {said}");
    }
}

/// What the document `id` comes with.
async fn shown(link: &Link, id: &Value) -> Answer {
    let path = format!("/{}", id.as_str().expect("an id"));
    asks(link, Request::view(path)).await
}

fn header<'a>(answer: &'a Answer, name: &str) -> Option<&'a str> {
    answer.headers.get(name).map(String::as_str)
}

/// Sees that the document `id` begins with `starts`, and comes with its `own` policy and its `list`.
async fn comes_with(link: &Link, id: &Value, starts: &str, own: &str, list: &str) {
    let shown = shown(link, id).await;
    assert_eq!(shown.status, 200, "{starts}");
    assert!(shown.body.starts_with(starts.as_bytes()), "{starts}");
    let policy = format!("{own}; sandbox allow-scripts; frame-ancestors {PAGE_ADDRESS}");
    for (name, value) in [
        ("Content-Type", "text/html; charset=utf-8"),
        ("Content-Security-Policy", &policy),
        ("Connection-Allowlist", list),
        ("Cache-Control", "no-store"),
    ] {
        assert_eq!(header(&shown, name), Some(value), "{name} of {starts}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_view_and_an_app_come_as_from_a_real_host() {
    let paired = Paired::with(Some(page())).await;
    let link = paired.link().await;
    let (_, view) = calls(&link, "view_put", json!({ "document": "<p>Hello</p>" })).await;
    comes_with(&link, &view, "<p>Hello</p>", VIEW_POLICY, "()").await;

    let csp = json!({ "connect": [], "resources": [], "frames": [], "base_uris": [] });
    let app = json!({ "id": DRAWS, "toolUseId": "a", "document": REACHES, "csp": csp });
    let (_, app) = calls(&link, "app_put", app).await;
    assert_eq!(app["reaches"], json!(["https://tides.example"]));
    let own = app["policy"].as_str().expect("a policy");
    let list = "(\"https://tides.example\")";
    comes_with(&link, &app["id"], "<!doctype html>", own, list).await;

    let nothing = Request::view(format!("/{}", "0".repeat(32)));
    let another_way = Request::new(Door::View, Method::Post, "/");
    for (refused, status) in [(nothing, 404), (another_way, 405)] {
        let refused = asks(&link, refused).await;
        assert_eq!(refused.status, status);
        assert_eq!(header(&refused, "Connection-Allowlist"), Some("()"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_check_comes_as_from_a_real_host_and_its_word_makes_the_rule() {
    let paired = Paired::with(Some(page())).await;
    let link = paired.link().await;
    let (_, told) = calls(&link, "view_rule", json!({ "found": "somewhere" })).await;
    let own = format!("{VIEW_POLICY}; connect-src {VIEWS_ADDRESS}");
    let starts = "<!doctype html><script>";
    comes_with(&link, &told["check"], starts, &own, "()").await;
    let said = |held: bool| json!({ "checked": { "swarmedViewListHeld": held } });
    for (found, rule) in [
        (json!("nowhere"), "not_shown"),
        (said(true), "held"),
        (said(false), "after_press"),
        (json!({ "checked": null }), "after_press"),
    ] {
        let told = calls(&link, "view_rule", json!({ "found": found })).await;
        assert_eq!(told, (200, json!({ "rule": rule })));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn it_can_be_a_host_that_sends_no_list_with_a_view() {
    let paired = Paired::with(Some(page())).await;
    let link = paired.link().await;
    let (_, view) = calls(&link, "view_put", json!({ "document": "<p>Hello</p>" })).await;
    for (word, list) in [("nolist", None), ("usual", Some("()"))] {
        let link = paired.link().await;
        paired.stand_in.hears(word);
        assert_eq!(within(link.ended()).await, Ended::Going);
        // It is still there on another link of the same phone.
        let link = paired.link().await;
        let shown = shown(&link, &view).await;
        assert_eq!(shown.status, 200, "{word}");
        assert_eq!(header(&shown, "Connection-Allowlist"), list);
        assert!(header(&shown, "Content-Security-Policy").is_some());
        let refused = asks(&link, Request::view("/1")).await;
        assert_eq!(header(&refused, "Connection-Allowlist"), list);
    }
}

/// Answers the first request that the session `id` waits with by `command`, and gives that.
async fn says(link: &Link, id: i64, command: &str) -> Value {
    let mut open = waits(link, id).await;
    while open == json!([]) {
        sleep(Duration::from_millis(20)).await;
        open = waits(link, id).await;
    }
    let answer = json!({ "id": id, "requestId": open[0]["request_id"] });
    assert_eq!(calls(link, command, answer).await.0, 200);
    open[0].take()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tool_that_an_app_calls_waits_for_the_user() {
    let paired = Paired::with(Some(page())).await;
    let link = paired.link().await;
    let run = json_of(&asks(&link, Request::listing()).await)["run"].clone();
    let press = |key: &str| Press {
        key: key.repeat(16),
        run: run.as_str().expect("a run").to_owned(),
    };
    let call = |tool: &str| {
        let asked =
            json!({ "id": DRAWS, "toolUseId": "a", "tool": tool, "arguments": { "days": 7 } });
        Request::call("session_app_call", asked.to_string())
    };
    for (command, key, status) in [("session_allow", "y", 200), ("session_deny", "n", 422)] {
        let called = call("refresh").with_press(press(key));
        let (called, request) = tokio::join!(asks(&link, called), says(&link, DRAWS, command));
        assert_eq!(request["tool_name"], "mcp__tides__refresh");
        assert_eq!(request["input"], json!({ "days": 7 }));
        assert_eq!(called.status, status, "{command}");
        // A page that lost the answer asks what came of the press.
        let answer = json_of(&called);
        let came = within(link.came_of(&press(key))).await.expect("a word");
        assert_eq!(came, CameOf::Done { status, answer });
    }
    let other = asks(&link, call("drop_tables")).await;
    assert_eq!(other.status, 422);
    assert_eq!(waits(&link, DRAWS).await, json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_that_is_allowed_goes() {
    let paired = Paired::with(Some(page())).await;
    let link = paired.link().await;
    let mut events = within(link.events()).await.expect("events");
    let open = waits(&link, WAITS).await;
    let request = open[0]["request_id"].clone();
    let answer = json!({ "id": WAITS, "requestId": request });
    assert_eq!(
        calls(&link, "session_allow", answer).await,
        (200, Value::Null)
    );
    assert_eq!(waits(&link, WAITS).await, json!([]));
    let answered = next_of(&mut events, WAITS).await;
    assert_eq!(answered["event"]["type"], "permission_answered");
    paired.stand_in.hears("ask");
    let (_, overview) = calls(&link, "overview", json!({})).await;
    let waiting = overview
        .to_string()
        .matches("\"status\":\"waiting\"")
        .count();
    assert_eq!(waiting, 1, "{overview}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_is_sent_once_for_one_press() {
    let paired = Paired::with(Some(page())).await;
    let link = paired.link().await;
    let run = json_of(&asks(&link, Request::listing()).await)["run"].clone();
    let press = |key: &str| Press {
        key: key.repeat(16),
        run: run.as_str().expect("a run").to_owned(),
    };
    let message = json!({ "id": WAITS, "text": "Not yet." }).to_string();
    let sent = Request::call("session_send", message).with_press(press("s"));
    for _ in 0..2 {
        assert_eq!(asks(&link, sent.clone()).await.status, 200);
    }
    let (_, history) = calls(&link, "session_events", json!({ "id": WAITS })).await;
    assert_eq!(history.to_string().matches("Not yet.").count(), 1);
    let done = CameOf::Done {
        status: 200,
        answer: Value::Null,
    };
    assert_eq!(
        within(link.came_of(&press("s"))).await.expect("a word"),
        done
    );
    let late = press("l");
    assert_eq!(
        within(link.came_of(&late)).await.expect("a word"),
        CameOf::NotDone
    );
    let late = asks(&link, sent.with_press(late)).await;
    assert_eq!(
        (late.status, &json_of(&late)["press"]),
        (409, &json!("void"))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pictures_of_a_message_are_taken() {
    let paired = Paired::with(Some(page())).await;
    let link = paired.link().await;
    // As large as a page makes a call at most.
    let large = "A".repeat(8 * 1024 * 1024 - 1024);
    for pictures in [vec!["AAAA", "AAA="], vec![large.as_str()]] {
        let paths: Vec<String> = (1..=pictures.len())
            .map(|number| format!("/sample/attachments/{WAITS}/pasted-{number}.jpg"))
            .collect();
        let asked = json!({ "id": WAITS, "images": pictures });
        let kept = calls(&link, "session_images_keep", asked).await;
        assert_eq!(kept, (200, json!(paths)));
    }
    for (asked, error) in [
        (
            json!({ "id": WAITS, "images": ["no base64"] }),
            "A picture is not in base64.",
        ),
        (
            json!({ "id": 999, "images": ["AAAA"] }),
            "There is no such session.",
        ),
    ] {
        let refused = calls(&link, "session_images_keep", asked).await;
        assert_eq!(refused, (422, json!({ "error": error })));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_ping_comes_at_once() {
    let paired = Paired::with(Some(page())).await;
    let link = paired.link().await;
    let mut events = within(link.events()).await.expect("events");
    let begun = Instant::now();
    while !next_line(&mut events).await["ping"].is_u64() {}
    assert!(begun.elapsed() < PING_EVERY / 2, "it was the next one");
}

/// The first piece may come before the ping, as an event may at a real host: the timer of the pings
/// is not up yet as the phone begins to listen, and what waits by then goes first.
#[tokio::test(flavor = "multi_thread")]
async fn a_conversation_goes_on_in_small_pieces() {
    let paired = Paired::with(Some(page())).await;
    let link = paired.link().await;
    let mut events = within(link.events()).await.expect("events");
    let first = next_line(&mut events).await;
    let mut said = if first["ping"].is_u64() {
        next_of(&mut events, WORKS).await
    } else {
        first["session"].clone()
    };
    let mut written = String::new();
    while said["event"]["type"] == "text_delta" {
        assert_eq!(said["event_id"], Value::Null);
        written.push_str(said["event"]["text"].as_str().expect("a text"));
        said = next_of(&mut events, WORKS).await;
    }
    assert_eq!(said["status"], "working");
    let whole = json!({ "type": "text", "text": written });
    assert_eq!(said["event"], whole);
    let (_, history) = calls(&link, "session_events", json!({ "id": WORKS })).await;
    let last = history["events"]
        .as_array()
        .and_then(|events| events.last());
    assert_eq!(last, Some(&whole));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_thousand_events_at_once_all_come() {
    let paired = Paired::with(Some(page())).await;
    let link = paired.link().await;
    let mut events = within(link.events()).await.expect("events");
    // So that the phone listens before anything is said.
    within(events.next()).await.expect("a line");
    paired.stand_in.hears("many");
    for number in 1..=AT_ONCE {
        let said = next_of(&mut events, FIRST).await;
        assert_eq!(
            said["event"]["text"],
            format!("Number {number} of {AT_ONCE}.")
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_conversation_of_several_megabytes_comes_whole() {
    let paired = Paired::with(Some(page())).await;
    paired.stand_in.hears("large");
    let link = paired.link().await;
    let (status, history) = calls(&link, "session_events", json!({ "id": FIRST })).await;
    let events = history["events"].as_array().expect("events");
    assert_eq!((status, &events[0]), (200, &past()[0]));
    assert!(events.len() > past().len());
}

/// Waits until `kept` has a link to a host with this UI.
async fn up_with(kept: &Kept, digit: &str) {
    let mut standing = kept.standing();
    loop {
        if let Standing::Up { welcome, .. } = &standing
            && welcome.ui == Some(digit.repeat(64))
        {
            return;
        }
        standing = within(kept.standing_after(&standing)).await;
    }
}

/// Reads `events` to their end.
async fn over(events: &mut Events) {
    while events.next().await.is_some() {}
}

#[tokio::test(flavor = "multi_thread")]
async fn a_link_that_is_dropped_comes_again() {
    let paired = Paired::with(Some(page())).await;
    let kept = paired.phone.keep(&paired.host);
    up_with(&kept, "a").await;
    let mut events = within(kept.events()).await.expect("events");
    paired.stand_in.hears("drop");
    within(over(&mut events)).await;
    // The events are not asked for again on the next link, as this is.
    let page = within(kept.ask(&Request::file("/"))).await.expect("a page");
    assert_eq!(page.body, b"<!doctype html><title>a</title>");
    assert!(within(kept.events()).await.is_ok(), "the phone is back");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_link_ends_early_once_as_the_overview_is_asked_for() {
    let paired = Paired::with(Some(page())).await;
    let link = paired.link().await;
    paired.stand_in.hears("early");
    assert_eq!(asks(&link, Request::listing()).await.status, 200);
    let overview = Request::call("overview", "{}");
    assert!(within(link.ask(&overview)).await.is_err());
    assert_eq!(within(link.ended()).await, Ended::Going);
    let link = paired.link().await;
    assert_eq!(asks(&link, overview).await.status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_update_ends_the_links_and_brings_the_other_ui() {
    let paired = Paired::with(Some(page())).await;
    let link = paired.link().await;
    let run = json_of(&asks(&link, Request::listing()).await)["run"].clone();
    paired.stand_in.hears("update");
    assert_eq!(within(link.ended()).await, Ended::Going);
    let kept = paired.phone.keep(&paired.host);
    up_with(&kept, "b").await;
    let root = within(kept.ask(&Request::file("/"))).await.expect("a page");
    assert_eq!(root.body, b"<!doctype html><title>b</title>");
    let listing = within(kept.ask(&Request::listing()))
        .await
        .expect("a listing");
    assert_ne!(json_of(&listing)["run"], run);
}
