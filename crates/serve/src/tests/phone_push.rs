//! The phone's side of notices on a phone whose app is closed or locked: what it asks for at the
//! door `push` (`phone/requests/push.rs`), and what the host makes of an app that is put away
//! (`phone/meeting.rs`). Both ways in run, as `follow_remote` runs them, with the loop that sends
//! beside them and what stands in for Google's push service.

use std::sync::Arc;
use std::time::Duration;

use iroh::SecretKey;
use iroh::endpoint::QuicTransportConfig;
use serde_json::{Value, json};
use swarmed_core::PhonePush;
use swarmed_phone::{
    AskError, Link, Phone, PhoneKey, PushError, PushRegistration, PushStanding, PushTried, Pushed,
    Request, WaitingKind,
};
use swarmed_protocol::{CloseCode, EventLine};
use tokio::time::{sleep, timeout};

use super::client::Asked;
use super::phone_cut_off::all_heard;
use super::phone_listens::heard;
use super::phone_raw::{Answered, RawPhone, get};
use super::phone_world::{
    Relay, Running, Ui, Valve, World, behind, closed_with, core_on, ending_of, free_port, limited,
    no_checks, opened, phone, raw, relay, run, through,
};
use super::push_world::{
    ANOTHER, Came, GOOGLE, Google, Receiver, Says, host_key, listed, registers, signer, stands,
    telling_with_chats, turn, waits,
};
use super::served;
use crate::phone::Ways;

/// A host with both ways in, and a phone that is paired.
struct Home {
    host: World,
    relay: Relay,
    google: Google,
    key: PhoneKey,
    id: i64,
    /// What the phone registers with, once it does.
    phone: Receiver,
    _both: Running,
}

impl Home {
    async fn new() -> Self {
        let (host, relay) = (telling_with_chats().await, relay().await);
        let google = Google::new().await;
        let mut settings = host.core.settings().expect("reads");
        settings.remote_port = free_port();
        host.core.set_settings(&settings).expect("saves");
        let key = PhoneKey::generate();
        let id = host.pair(&key);
        let ways = Ways {
            pushes: google.service(),
            ..limited(&relay.map, no_checks())
        };
        let core = Arc::downgrade(&host.core);
        let both = run(crate::follow_both(core, Arc::new(Ui), ways));
        host.connected().await;
        Self {
            host,
            relay,
            google,
            key,
            id,
            phone: Receiver::new(1),
            _both: both,
        }
    }

    /// The app of the phone, and its link.
    async fn link(&self) -> (Phone, Link) {
        self.link_of(&self.key).await
    }

    async fn link_of(&self, key: &PhoneKey) -> (Phone, Link) {
        let app = phone(key);
        let link = app.reach(&self.host.host(&[&self.relay.url])).await;
        (app, link.expect("gets in"))
    }

    async fn raw(&self, key: &PhoneKey) -> RawPhone {
        RawPhone::new(&self.host, &self.relay, key).await
    }

    /// One more phone, which is paired and registered.
    fn another(&self, number: u8) -> (PhoneKey, Receiver) {
        let (key, phone) = (PhoneKey::generate(), Receiver::new(number));
        self.host.pair(&key);
        registers(&self.host.core, &key, &phone);
        (key, phone)
    }

    /// What the phone registers with.
    fn registration(&self) -> PushRegistration {
        self.phone.registration(signer(&self.host.core))
    }

    fn registered(&self) -> bool {
        let devices = self.host.core.paired_devices().expect("lists");
        let mut its_own = devices.iter().filter(|device| device.id == self.id);
        its_own.any(|device| device.push == Some(PhonePush::On))
    }
}

/// The head of a `POST` at the door for pushes.
fn post(path: &str, length: usize) -> Value {
    json!({ "door": "push", "method": "POST", "path": path, "length": length })
}

/// The status and the words of a refusal.
#[track_caller]
fn refusal<T: std::fmt::Debug>(asked: Result<T, PushError>) -> (u16, String) {
    match asked {
        Err(PushError::Asked(AskError::Refused { status, error })) => (status, error),
        other => panic!("no refusal: {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_registers_gets_a_sample_and_ends_it_again() {
    let home = Home::new().await;
    let (_app, link) = home.link().await;
    let standing = link.push_standing().await.expect("is told");
    assert!(standing.on && standing.key.is_some() && !standing.registered);
    assert_eq!(refusal(link.push_try().await).0, 409, "not registered yet");

    let to = home.registration();
    link.push_register(&to).await.expect("registers");
    link.push_register(&to).await.expect("registers again");
    let now = link.push_standing().await.expect("is told");
    assert_eq!(
        now,
        PushStanding {
            registered: true,
            ..standing
        }
    );
    assert_eq!(link.push_try().await, Ok(PushTried::Sent));
    let came = home.google.next(0).await;
    assert_eq!(home.phone.reads(&came), Pushed::Sample);
    assert_eq!(came.header("Urgency"), "high");
    let (status, words) = refusal(link.push_try().await);
    assert_eq!(status, 429);
    assert_ne!(words, "");

    link.push_end().await.expect("ends");
    link.push_end().await.expect("is ended");
    assert!(!link.push_standing().await.expect("is told").registered);
    assert_eq!(refusal(link.push_try().await).0, 409);
    assert_eq!(home.google.asked(), (vec![GOOGLE.to_owned()], 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn while_notices_are_off_a_phone_is_told_so_and_can_still_end_them() {
    let home = Home::new().await;
    registers(&home.host.core, &home.key, &home.phone);
    let to = home.registration();
    turn(&home.host.core, [true, true, false]);
    let (_app, link) = home.link().await;
    let standing = link.push_standing().await.expect("is told");
    assert!(!standing.on && standing.key.is_none());
    assert!(standing.registered, "it is kept for when they are on again");
    let (status, words) = refusal(link.push_register(&to).await);
    assert_eq!(status, 409);
    assert_ne!(words, "");
    assert_eq!(refusal(link.push_try().await).0, 409);
    link.push_end().await.expect("ends");
    turn(&home.host.core, [true; 3]);
    assert!(!home.registered());
    home.google.is_left_alone("notices were off");
}

/// As the file of the key was deleted, and an app sends the address that it still has.
#[tokio::test(flavor = "multi_thread")]
async fn an_address_for_the_key_before_is_refused_as_what_the_phone_has_to_ask_about_again() {
    let home = Home::new().await;
    let (_app, link) = home.link().await;
    let before = home.registration();
    link.push_register(&before).await.expect("registers");
    std::fs::remove_file(home.host.paths.phone_push_key()).expect("is there");
    assert_eq!(refusal(link.push_register(&before).await).0, 409);

    let standing = link.push_standing().await.expect("is told");
    assert!(standing.on && !standing.registered);
    let (status, words) = refusal(link.push_register(&before).await);
    assert_eq!(status, 409);
    assert!(!words.contains(&before.signer.written()) && !words.contains(GOOGLE));
    assert!(!home.registered());

    let to = home.phone.registration(standing.key.expect("is on"));
    link.push_register(&to).await.expect("registers");
    assert!(home.registered());
}

/// The app waits for as long as the host is there, however long Google takes.
#[tokio::test(flavor = "multi_thread")]
async fn a_sample_is_answered_once_google_has_also_when_that_takes_long() {
    let home = Home::new().await;
    registers(&home.host.core, &home.key, &home.phone);
    let app = phone(&home.key);
    let kept = app.keep(&home.host.host(&[&home.relay.url]));
    kept.push_standing().await.expect("is told");
    home.google.says([Says::Slowly(Duration::from_secs(7))]);
    assert_eq!(kept.push_try().await, Ok(PushTried::Sent));

    // The address turns out to be gone, and the list of devices says so.
    let (another, _) = home.another(2);
    home.google.says([Says::Status(410)]);
    let (_app, link) = home.link_of(&another).await;
    assert_eq!(link.push_try().await, Ok(PushTried::Gone));
    assert!(!link.push_standing().await.expect("is told").registered);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_door_does_not_take_is_refused_in_words_that_repeat_nothing() {
    let home = Home::new().await;
    let caller = home.raw(&home.key).await;
    let head = |method: &str, path: &str| {
        let mut head = post(path, 0);
        head["method"] = json!(method);
        head
    };
    for (head, status) in [
        (head("PUT", "/"), 405),
        (head("DELETE", "/"), 405),
        (head("GET", "/end"), 405),
        (head("GET", "/try"), 405),
        (head("GET", "/nothing"), 404),
        (head("POST", "/register"), 404),
        (head("POST", ""), 404),
        (head("POST", "/try/"), 404),
    ] {
        let refused = caller.asks(&head).await;
        assert_eq!(refused.head.status, status, "{head}");
        assert_ne!(refused.error(), "", "{head}");
    }

    let longest = format!("https://{GOOGLE}/{}", "a".repeat(2048));
    for address in [
        "",
        "http://fcm.googleapis.com/wp/a",
        "https://127.0.0.1/wp/a",
        "https://[::1]/wp/a",
        "https://push.test/wp/a",
        "https://fcm.googleapis.com.push.test/wp/a",
        "https://fcm.googleapis.com@push.test/wp/a",
        "https://user:word@fcm.googleapis.com/wp/a",
        "https://fcm.googleapis.com:8443/wp/a",
        "https://FCM.googleapis.com/wp/a",
        "https://fcm.googleapis.com./wp/a",
        "https://fcm.googleapis.com/wp/a\r\nHost: push.test",
        &longest,
    ] {
        let to = home.phone.registration_at(address, signer(&home.host.core));
        let body = serde_json::to_vec(&to).expect("JSON");
        let refused = caller.asks_with(&post("/", body.len()), &body).await;
        assert_eq!(refused.head.status, 400, "{address}");
        let words = refused.error();
        assert!(
            !words.contains("wp/a") && !words.contains(ANOTHER),
            "{words}"
        );
    }

    let mut short = serde_json::to_value(home.registration()).expect("JSON");
    short["key"] = json!("AAAA");
    let short = short.to_string();
    for (body, status) in [
        (b"".to_vec(), 400),
        (b"{}".to_vec(), 400),
        (b"\xff\xfe".to_vec(), 400),
        (short.into_bytes(), 400),
        (vec![b' '; 8 * 1024], 400),
    ] {
        let refused = caller.asks_with(&post("/", body.len()), &body).await;
        assert_eq!(refused.head.status, status, "{} bytes", body.len());
        assert!(!refused.error().contains("AAAA"));
    }
    // Refused by the length alone, before any of it came.
    let refused = caller.asks(&post("/", 8 * 1024 + 1)).await;
    assert_eq!(refused.head.status, 413);
    assert!(!home.registered());
    home.google.is_left_alone("nothing was registered");
}

/// Sees that the host says that the fault is on its side, and nothing of what it is.
#[track_caller]
fn is_the_hosts_fault(home: &Home, refused: &Answered) {
    assert_eq!(refused.head.status, 500);
    let words = refused.error();
    let folder = home.host.paths.data_dir.to_string_lossy().into_owned();
    for told in [folder.as_str(), "key", ".pk8", "phone-", GOOGLE] {
        assert!(!words.contains(told), "{told}: {words}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_fault_of_the_hosts_says_nothing_of_a_key_or_an_address() {
    let home = Home::new().await;
    registers(&home.host.core, &home.key, &home.phone);
    let caller = home.raw(&home.key).await;
    let body = serde_json::to_vec(&home.registration()).expect("JSON");
    std::fs::write(home.host.paths.phone_push_key(), "no key").expect("writes");
    is_the_hosts_fault(&home, &caller.asks(&get("push", "/")).await);
    is_the_hosts_fault(&home, &caller.asks(&post("/try", 0)).await);
    let registers = caller.asks_with(&post("/", body.len()), &body).await;
    is_the_hosts_fault(&home, &registers);
    home.google.is_left_alone("there is no key to sign with");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_was_revoked_meanwhile_registers_nothing() {
    let home = Home::new().await;
    let caller = home.raw(&home.key).await;
    let ending = ending_of(&caller.connection);
    let body = serde_json::to_vec(&home.registration()).expect("JSON");
    let (first, rest) = body.split_at(body.len() / 2);
    let mut exchange = caller.begins(&post("/", body.len())).await;
    exchange.says(first).await;
    assert!(exchange.is_silent().await, "it waits for the rest");
    // By another Swarmed on the data, of which this one hears nothing.
    let elsewhere = core_on(&home.host.paths);
    elsewhere.pairing_revoke(home.id).expect("revokes");
    exchange.says(rest).await;
    assert_eq!(closed_with(ending).await, CloseCode::NotPaired);
    let (under, key) = (host_key(&home.host.core), home.key.public());
    let standing = home.host.core.phone_push_standing(&under, &key);
    assert!(!standing.is_ok_and(|standing| standing.registered));
    home.google.is_left_alone("nobody is paired");
}

/// The page asks for nothing here, so the server for browsers has no such door, by whatever path.
#[test]
fn a_browser_finds_no_such_door() {
    let served = served();
    turn(&served.core, [true; 3]);
    let token = served.paired();
    let key = PhoneKey::generate();
    served
        .core
        .phone_app_add("Phone", &key.public())
        .expect("pairs");
    let to =
        serde_json::to_value(Receiver::new(1).registration(signer(&served.core))).expect("JSON");
    let asks = |method: &'static str, path: &str| {
        let asked = Asked::new(method, path).token(&token);
        let asked = if method == "POST" {
            asked.json(&to)
        } else {
            asked
        };
        asked.send(served.address).status
    };
    for (path, unknown) in [
        ("/push", "/nothing"),
        ("/push/try", "/nothing/try"),
        ("/api/push", "/api/nothing"),
        ("/api/push/try", "/api/nothing/try"),
        ("/api/push/end", "/api/nothing/end"),
        ("/api/call/push", "/api/call/nothing"),
        ("/api/call/phone_push_register", "/api/call/nothing"),
    ] {
        for method in ["GET", "POST"] {
            assert_eq!(asks(method, path), asks(method, unknown), "{method} {path}");
        }
        assert!(matches!(asks("POST", path), 404 | 405), "{path}");
    }
    let listing = Asked::new("GET", "/api").token(&token).send(served.address);
    assert_eq!(listing.status, 200);
    let listing = String::from_utf8(listing.body).expect("is text");
    assert!(!listing.contains("push_"), "{listing}");
    let devices = served.core.paired_devices().expect("lists");
    assert!(devices.iter().all(|device| device.push.is_none()));
}

/// The app of the phone with this key, once it listens to the events, as one that is shown does.
async fn shown(home: &Home, key: &PhoneKey) -> (Phone, Link) {
    let (app, link) = home.link_of(key).await;
    let mut events = link.events().await.expect("listens");
    heard(&mut events, |line| matches!(line, EventLine::Ping(_))).await;
    tokio::spawn(all_heard(events));
    (app, link)
}

/// What a caller of the tests' own does to listen to the events.
async fn listens(caller: &RawPhone) {
    let mut events = caller.begins(&get("call", "/api/events")).await;
    events.next().await.expect("a first line");
}

/// A caller that is gone without a word: nothing keeps its connection open, and it ends by itself once
/// nothing has come for a second.
async fn goes_silent(home: &Home, key: &PhoneKey) -> RawPhone {
    let soon = Duration::from_secs(1).try_into().expect("is short");
    let lost = QuicTransportConfig::builder().max_idle_timeout(Some(soon));
    let caller = raw(
        SecretKey::from_bytes(&key.to_bytes()),
        Some(&home.relay.map),
    );
    let endpoint = opened(caller.transport_config(lost.build())).await;
    let host = through(&home.relay, home.host.id());
    let caller = RawPhone::with(endpoint, host).await;
    listens(&caller).await;
    caller
}

/// Which of what waits is told without a sound, and how urgent the push is.
fn quiet<'a>(phone: &Receiver, came: &'a Came) -> (Vec<(String, bool)>, &'a str) {
    let waits = phone.waits(came).waits.into_iter();
    let quiet = waits.map(|one| (one.title, one.quiet)).collect();
    (quiet, came.header("Urgency"))
}

fn titled(waits: &[(&str, bool)]) -> Vec<(String, bool)> {
    let titled = waits
        .iter()
        .map(|(title, quiet)| ((*title).to_owned(), *quiet));
    titled.collect()
}

/// Side by side, since each has to wait for its push.
#[tokio::test(flavor = "multi_thread")]
async fn only_what_waited_as_the_app_was_put_away_is_told_without_a_sound() {
    let home = Home::new().await;
    let [put_away, asked_only, ended, lost, stays] = [1, 2, 3, 4, 5].map(|nth| home.another(nth));
    let (_app, shows) = shown(&home, &put_away.0).await;
    let (_app, in_background) = home.link_of(&asked_only.0).await;
    let ends_otherwise = home.raw(&ended.0).await;
    listens(&ends_otherwise).await;
    let (_app, remains) = shown(&home, &stays.0).await;
    let _silent = goes_silent(&home, &lost.0).await;

    let before = waits(&home.host, "before", "waiting");
    shows.end();
    let asked = in_background.ask(&Request::listing()).await;
    assert_eq!(asked.expect("is answered").status, 200);
    in_background.end();
    let code = CloseCode::NotUnderstood.number();
    ends_otherwise.connection.close(code.into(), b"");

    let was_seen = home.google.next_for(&put_away.1, 0).await;
    let seen = (titled(&[("before", true)]), "normal");
    assert_eq!(quiet(&put_away.1, &was_seen), seen);
    for (phone, why) in [
        (&asked_only.1, "nobody looked at it"),
        (&ended.1, "it did not say goodbye"),
        (&lost.1, "it was lost"),
    ] {
        let came = home.google.next_for(phone, 0).await;
        let new = (titled(&[("before", false)]), "high");
        assert_eq!(quiet(phone, &came), new, "{why}");
    }
    // One that is there hears it from its events alone, until it goes too.
    let stay = format!("POST {}", stays.1.path());
    assert!(home.google.came().iter().all(|came| came.asked != stay));
    remains.end();
    let came = home.google.next_for(&stays.1, 0).await;
    assert_eq!(quiet(&stays.1, &came), seen);

    // What comes after the goodbye makes a sound.
    stands(&home.host, before, "waiting");
    waits(&home.host, "after", "errored");
    let came = home.google.next_for(&put_away.1, 1).await;
    assert_eq!(came.header("Urgency"), "high");
    let all = put_away.1.waits(&came);
    assert!(listed(&all).contains(&("after", WaitingKind::Failed)));
    let after = all.waits.iter().find(|one| one.title == "after");
    assert!(after.is_some_and(|one| !one.quiet));
}

/// As Google gives the phone another address while its app is closed or locked: a job of the system's
/// tells the host, and nobody has looked at anything.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_tells_another_address_at_rest_has_seen_nothing_and_is_told_there() {
    let home = Home::new().await;
    let app = phone(&home.key);
    let kept = app.keep_at_rest(&home.host.host(&[&home.relay.url]));
    waits(&home.host, "before", "waiting");
    let new = (titled(&[("before", false)]), "high");
    let addresses = [home.phone, Receiver::new(2)];
    for receiver in &addresses {
        let to = receiver.registration(signer(&home.host.core));
        let told = kept.push_register_at_rest(&to);
        assert_eq!(told.answered().await, Ok(()));
        // Far sooner than a phone counts as gone that ended without a goodbye.
        let came = home.google.next_for(receiver, 0);
        let came = timeout(Duration::from_secs(5), came).await;
        let came = came.expect("the host knows that the phone is gone");
        assert_eq!(quiet(receiver, &came), new);
    }
    assert_eq!(home.google.came().len(), addresses.len());
}

/// An app that calls anew before its connection of before has ended is still shown.
#[tokio::test(flavor = "multi_thread")]
async fn a_goodbye_on_one_connection_says_nothing_while_another_is_open() {
    let home = Home::new().await;
    registers(&home.host.core, &home.key, &home.phone);
    // With no way but through the relay, by which a phone can call while it is in.
    let valve = Valve::new().await;
    let caller = SecretKey::from_bytes(&home.key.to_bytes());
    let caller = behind(&valve, &home.relay, caller).await;
    let first = RawPhone::with(caller, through(&home.relay, home.host.id())).await;
    listens(&first).await;
    let second = first.again().await;
    waits(&home.host, "asks", "waiting");
    first.connection.close(CloseCode::Done.number().into(), b"");
    sleep(Duration::from_secs(1)).await;
    let code = CloseCode::NotUnderstood.number();
    second.connection.close(code.into(), b"");
    let came = home.google.next(0).await;
    let new = (titled(&[("asks", false)]), "high");
    assert_eq!(quiet(&home.phone, &came), new);
}
