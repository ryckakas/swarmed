//! Reads every recorded example with today's code: as it is, and again as a newer version of the
//! other side might send it, with fields and kinds this one does not know.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;
use serde_json::{Value, json};
use swarmed_protocol::{
    Answer, AnswerHead, CameOf, Claim, CloseCode, Coding, Door, EventLine, Hello, HookLine,
    HostWord, MOST_RELAYS, Method, NotStarted, Numbers, PAGE_ADDRESS, PRESS_PATH, PairingCode,
    PairingWord, Press, RELAY_LENGTH, Refused, RequestHead, SPOKEN, VIEWS_ADDRESS, Welcome, frame,
};
use swarmed_protocol::{
    PUSH_END_PATH, PUSH_TRY_PATH, Push, PushAddress, PushKey, PushRegistration, PushSecret,
    PushStanding, PushTried, Waiting, WaitingKind, Waits,
};

/// The made-up fingerprint of the recorded welcome's UI.
const FINGERPRINT: &str = "5f1d7a84db00d2fce00b31a7fc73224f5f1d7a84db00d2fce00b31a7fc73224f";

/// What an example says, by who says it and when.
#[derive(Debug, PartialEq)]
enum Said {
    ByHost(Hello),
    ByPhone(Answer),
    /// By the host's QR code, which no connection carries.
    ByCode(PairingCode),
    /// By a phone that pairs.
    Claimed(Claim),
    /// By the host to a phone that pairs.
    Word(PairingWord),
    /// By the host to a phone that is in.
    Later(HostWord),
    /// By the host as it ends the connection, in no message.
    Closed(CloseCode),
    /// By a phone that asks for something, before the body.
    Asked(RequestHead),
    /// By the host to a request, before the body.
    Answered(AnswerHead),
    /// By the host as the body of an answer to a phone that asks after a press.
    Came(CameOf),
    /// By the host as the body of a refusal.
    Refused(Refused),
    /// By the host to a phone that listens.
    Told(EventLine),
    /// By the host to a phone that is not connected.
    Pushed(Push),
    /// By the host as the body of an answer to a phone that asks how notices stand.
    Stands(PushStanding),
    /// By a phone, as the body of the request that has notices sent to it.
    Registered(PushRegistration),
    /// By the host as the body of an answer to a phone that asked for a sample.
    Tried(PushTried),
}

/// The name of every example of protocol number 1, with what it must read as.
fn expected() -> BTreeMap<&'static str, Said> {
    let mut expected = first_words();
    expected.extend(later_words());
    expected.extend(requests());
    expected.extend(answers());
    expected.extend(of_presses());
    expected.extend(events());
    expected.extend(pushes());
    expected.extend(about_pushes());
    expected
}

/// What the two say before a phone is in.
fn first_words() -> BTreeMap<&'static str, Said> {
    let welcome = |ui: Option<&str>| {
        Said::ByHost(Hello::Welcome(Welcome {
            version: "0.4.41".into(),
            speaks: vec![1],
            ui: ui.map(String::from),
        }))
    };
    // Without the commit that the app names after it.
    let answer = |picked| answered("0.4.41", picked);
    let number = PairingWord::Number {
        number: "4821".into(),
        host: "Studio".into(),
    };
    let pair = Numbers {
        version: "0.4.41".into(),
        speaks: vec![1],
    };
    let word = Said::Word;
    BTreeMap::from([
        ("host-code.json", Said::ByCode(code())),
        ("host-not-paired.json", Said::ByHost(Hello::NotPaired)),
        ("host-pair.json", Said::ByHost(Hello::Pair(pair))),
        ("host-pairing-call-again.json", word(PairingWord::CallAgain)),
        ("host-pairing-ended.json", word(PairingWord::Ended)),
        ("host-pairing-expired.json", word(PairingWord::Expired)),
        ("host-pairing-number.json", word(number)),
        ("host-pairing-paired.json", word(PairingWord::Paired)),
        ("host-pairing-refused.json", word(PairingWord::Refused)),
        ("host-pairing-try-again.json", word(PairingWord::TryAgain)),
        ("host-pairing-used.json", word(PairingWord::Used)),
        ("host-try-again.json", Said::ByHost(Hello::TryAgain)),
        ("host-welcome-without-ui.json", welcome(None)),
        ("host-welcome.json", welcome(Some(FINGERPRINT))),
        ("phone-answer-without-a-number.json", answer(None)),
        ("phone-answer.json", answer(Some(1))),
        ("phone-claim.json", Said::Claimed(claim("Pixel 9"))),
    ])
}

/// The answer of an app of this `version`, which picked a number or none.
fn answered(version: &str, picked: Option<u32>) -> Said {
    Said::ByPhone(Answer {
        version: version.into(),
        speaks: vec![1],
        picked,
    })
}

/// The same as [`expected`], as whoever said it had it. Only an app's version reads as less than it
/// is.
fn said_then() -> BTreeMap<&'static str, Said> {
    let mut said = expected();
    let answer = |picked| answered("0.4.41 (7eba9140)", picked);
    said.insert("phone-answer-without-a-number.json", answer(None));
    said.insert("phone-answer.json", answer(Some(1)));
    said
}

/// What a host says to a phone that is in, and as it goes.
fn later_words() -> [(&'static str, Said); 2] {
    let relays = relays(&[
        "https://relay.example.com/",
        "https://relay.example.net:8443/swarmed/",
    ]);
    [
        ("host-going.json", Said::Closed(CloseCode::Going)),
        ("host-relays.json", Said::Later(relays)),
    ]
}

/// What a phone asks for.
fn requests() -> [(&'static str, Said); 8] {
    let head = |door, method, path: &str, length| RequestHead {
        door,
        method,
        path: path.into(),
        length,
        press: None,
        headers: BTreeMap::new(),
    };
    let view = format!("/{}", "1122".repeat(8));
    let file = head(Door::File, Method::Get, "/index.html", 0);
    let view = head(Door::View, Method::Get, &view, 0);
    let call = head(Door::Call, Method::Post, "/api/call/session_events", 9);
    let events = head(Door::Call, Method::Get, "/api/events", 0);
    let pressed = RequestHead {
        press: Some(press()),
        ..head(Door::Call, Method::Post, "/api/call/session_send", 25)
    };
    let after = RequestHead {
        press: Some(press()),
        ..head(Door::Call, Method::Post, PRESS_PATH, 0)
    };
    let leave = head(Door::Leave, Method::Post, "/", 0);
    let with_a_cookie = RequestHead {
        headers: headers(&[("cookie", "theme=dark")]),
        ..head(Door::Call, Method::Get, "/api", 0)
    };
    [
        ("phone-request-after-a-press.json", Said::Asked(after)),
        ("phone-request-call.json", Said::Asked(call)),
        ("phone-request-events.json", Said::Asked(events)),
        ("phone-request-file.json", Said::Asked(file)),
        ("phone-request-leave.json", Said::Asked(leave)),
        ("phone-request-press.json", Said::Asked(pressed)),
        ("phone-request-view.json", Said::Asked(view)),
        (
            "phone-request-with-a-cookie.json",
            Said::Asked(with_a_cookie),
        ),
    ]
}

/// The heads of what a host answers, and the body of a refusal.
fn answers() -> [(&'static str, Said); 8] {
    let head = |status, mime: &str, more: &[(&str, &str)], length| {
        let always = [
            ("Content-Type", mime),
            ("Referrer-Policy", "no-referrer"),
            ("X-Content-Type-Options", "nosniff"),
        ];
        AnswerHead {
            status,
            headers: headers(&[&always, more].concat()),
            coding: None,
            length,
        }
    };
    let page = format!(
        "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; \
         connect-src 'self'; frame-src {VIEWS_ADDRESS}; frame-ancestors 'none'; \
         form-action 'none'; base-uri 'none'"
    );
    let document = format!(
        "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; \
         img-src data:; font-src data:; form-action 'none'; base-uri 'none'; \
         sandbox allow-scripts; frame-ancestors {PAGE_ADDRESS}"
    );
    let page = ("Content-Security-Policy", page.as_str());
    let document = ("Content-Security-Policy", document.as_str());
    let no_cache = ("Cache-Control", "no-cache");
    let no_store = ("Cache-Control", "no-store");
    let no_connections = ("Connection-Allowlist", "()");
    let (html, script) = ("text/html; charset=utf-8", "text/javascript; charset=utf-8");
    let (json, lines) = ("application/json", "application/x-ndjson");

    let packed = AnswerHead {
        coding: Some(Coding::Gzip),
        ..head(200, script, &[page], Some(301_877))
    };
    let answered = Said::Answered;
    [
        (
            "host-answer-call.json",
            answered(head(200, json, &[no_store], Some(4))),
        ),
        (
            "host-answer-events.json",
            answered(head(200, lines, &[no_store], None)),
        ),
        ("host-answer-file-packed.json", answered(packed)),
        (
            "host-answer-file.json",
            answered(head(200, html, &[page, no_cache], Some(498))),
        ),
        (
            "host-answer-refused.json",
            answered(head(404, json, &[no_store], Some(28))),
        ),
        (
            "host-answer-view-with-a-list.json",
            answered(head(
                200,
                html,
                &[document, no_connections, no_store],
                Some(2310),
            )),
        ),
        (
            "host-answer-view.json",
            answered(head(200, html, &[document, no_store], Some(2310))),
        ),
        ("host-refused.json", refused("Nothing is here.", None)),
    ]
}

/// What came of a press, and why a call that names one started nothing.
fn of_presses() -> [(&'static str, Said); 9] {
    let done = |status, answer| Said::Came(CameOf::Done { status, answer });
    let no_session = json!({ "error": "There is no session 12." });
    let void = "This was given up before it arrived, so it was not done.";
    let another_run = "Swarmed has started anew since, so this was not done now.";
    let answer_gone = "This was done before, and its answer is no longer kept.";
    let not_this = "This press was used for something else before.";
    [
        (
            "host-not-started-another-run.json",
            refused(another_run, Some(NotStarted::AnotherRun)),
        ),
        (
            "host-not-started-answer-gone.json",
            refused(answer_gone, Some(NotStarted::AnswerGone)),
        ),
        (
            "host-not-started-not-this.json",
            refused(not_this, Some(NotStarted::NotThis)),
        ),
        (
            "host-not-started-void.json",
            refused(void, Some(NotStarted::Void)),
        ),
        (
            "host-press-another-run.json",
            Said::Came(CameOf::AnotherRun),
        ),
        (
            "host-press-answer-gone.json",
            Said::Came(CameOf::AnswerGone),
        ),
        ("host-press-done-refused.json", done(422, no_session)),
        ("host-press-done.json", done(200, Value::Null)),
        ("host-press-not-done.json", Said::Came(CameOf::NotDone)),
    ]
}

/// The lines a phone that listens is told.
fn events() -> [(&'static str, Said); 4] {
    let hook = HookLine {
        project: "garden".into(),
        task: "water-the-roses".into(),
        line: "Installed 412 packages.".into(),
    };
    // As the core writes one today, each field that says nothing among it.
    let session = json!({
        "session_id": 12,
        "event_id": 3481,
        "status": null,
        "unread": null,
        "background": null,
        "active_at": 1_798_279_200,
        "status_since": null,
        "event": { "type": "text", "text": "All 27 tests pass." },
    });
    [
        ("host-event-hook.json", Said::Told(EventLine::Hook(hook))),
        (
            "host-event-lagged.json",
            Said::Told(EventLine::Lagged(true)),
        ),
        (
            "host-event-ping.json",
            Said::Told(EventLine::Ping(1_798_279_215_000)),
        ),
        (
            "host-event-session.json",
            Said::Told(EventLine::Session(session)),
        ),
    ]
}

/// What a phone that is not connected is told.
fn pushes() -> [(&'static str, Said); 9] {
    let waiting = |session, title: &str, task: &str, kind, since| Waiting {
        session,
        title: title.into(),
        repository: Some("garden".into()),
        task: task.into(),
        kind,
        since,
        quiet: false,
    };
    let list = |number, waits: &[&Waiting], more| {
        Said::Pushed(Push::Waits(Waits {
            number,
            waits: waits.iter().copied().cloned().collect(),
            more,
        }))
    };
    let kind = WaitingKind::NeedsYou;
    let roses = waiting(
        12,
        "Water the roses",
        "water-the-roses",
        kind,
        1_798_279_200,
    );
    let kind = WaitingKind::Failed;
    let title = "Plant a hedge behind the shed";
    let hedge = waiting(15, title, "hedge", kind, 1_798_278_600);
    let kind = WaitingKind::Finished;
    let fence = waiting(9, "Paint the fence", "fence", kind, 1_798_275_600);
    let title = "Which roses need the least water?";
    let chat = Waiting {
        repository: None,
        ..waiting(21, title, "roses", kind, 1_798_279_140)
    };
    let seen = Waiting {
        quiet: true,
        ..hedge.clone()
    };
    [
        (
            "push/host-push-chat.json",
            list(1_798_279_208_000, &[&chat], 0),
        ),
        (
            "push/host-push-failed.json",
            list(1_798_279_206_000, &[&hedge], 0),
        ),
        (
            "push/host-push-finished.json",
            list(1_798_279_207_000, &[&fence], 0),
        ),
        (
            "push/host-push-needs-you.json",
            list(1_798_279_205_000, &[&roses], 0),
        ),
        (
            "push/host-push-not-paired.json",
            Said::Pushed(Push::NotPaired),
        ),
        (
            "push/host-push-nothing-waits.json",
            list(1_798_279_215_000, &[], 0),
        ),
        (
            "push/host-push-quiet.json",
            list(1_798_279_209_000, &[&roses, &seen], 0),
        ),
        ("push/host-push-sample.json", Said::Pushed(Push::Sample)),
        (
            "push/host-push-too-long.json",
            list(1_798_279_210_000, &[&roses, &hedge], 3),
        ),
    ]
}

/// What a phone and a host say about pushes, over the phone's connection.
fn about_pushes() -> [(&'static str, Said); 12] {
    let head = |method, path: &str, length| {
        Said::Asked(RequestHead {
            door: Door::Push,
            method,
            path: path.into(),
            length,
            press: None,
            headers: BTreeMap::new(),
        })
    };
    let key = |one, two| {
        PushKey::new(std::array::from_fn(|at| match at {
            // As the bytes of every point that is written whole begin.
            0 => 4,
            1..=32 => one,
            _ => two,
        }))
    };
    let stands = |on, registered| {
        Said::Stands(PushStanding {
            on,
            key: on.then(|| key(0x11, 0x22)),
            registered,
        })
    };
    let registration = |off: &[WaitingKind]| {
        let address = "https://fcm.googleapis.com/fcm/send/made-up-address-of-no-phone";
        Said::Registered(PushRegistration {
            address: PushAddress::new(address),
            signer: key(0x11, 0x22),
            key: key(0x55, 0x66),
            secret: PushSecret::new([0x77; 16]),
            off: off.iter().copied().collect(),
        })
    };
    let one_off = registration(&[WaitingKind::Finished]);
    let tried = Said::Tried;
    [
        (
            "push/host-standing-not-registered.json",
            stands(true, false),
        ),
        ("push/host-standing-off.json", stands(false, false)),
        ("push/host-standing.json", stands(true, true)),
        ("push/host-tried-gone.json", tried(PushTried::Gone)),
        (
            "push/host-tried-not-reached.json",
            tried(PushTried::NotReached),
        ),
        ("push/host-tried-sent.json", tried(PushTried::Sent)),
        ("push/phone-registration-with-a-kind-off.json", one_off),
        ("push/phone-registration.json", registration(&[])),
        (
            "push/phone-request-end.json",
            head(Method::Post, PUSH_END_PATH, 0),
        ),
        (
            "push/phone-request-register.json",
            head(Method::Post, "/", 315),
        ),
        (
            "push/phone-request-standing.json",
            head(Method::Get, "/", 0),
        ),
        (
            "push/phone-request-try.json",
            head(Method::Post, PUSH_TRY_PATH, 0),
        ),
    ]
}

/// The made-up name of the recorded press.
fn press() -> Press {
    Press {
        key: "7788".repeat(4),
        run: "9900".repeat(4),
    }
}

fn relays(addresses: &[&str]) -> HostWord {
    HostWord::Relays {
        relays: addresses.iter().map(ToString::to_string).collect(),
    }
}

fn headers(named: &[(&str, &str)]) -> BTreeMap<String, String> {
    let owned = |(name, value): &(&str, &str)| ((*name).into(), (*value).into());
    named.iter().map(owned).collect()
}

fn refused(error: &str, press: Option<NotStarted>) -> Said {
    Said::Refused(Refused {
        error: error.into(),
        press,
    })
}

/// A made-up code, with as many relays as a host names.
fn code() -> PairingCode {
    let halves = |one: u8, two: u8| std::array::from_fn(|at| if at < 16 { one } else { two });
    PairingCode {
        host: halves(0x11, 0x22),
        secret: halves(0x33, 0x44),
        relays: ["use1-1", "usw1-1", "euc1-1", "aps1-1"]
            .map(|region| format!("https://{region}.relay.n0.iroh.link./"))
            .to_vec(),
    }
}

/// The claim of a phone with a made-up key.
fn claim(name: &str) -> Claim {
    Claim {
        name: name.into(),
        key: std::array::from_fn(|at| if at % 2 == 0 { 0x55 } else { 0x66 }),
    }
}

/// The recorded examples of protocol number 1, by their file's name.
fn recorded() -> BTreeMap<String, Value> {
    let mut recorded = recorded_in("");
    recorded.extend(recorded_in("push/"));
    recorded
}

/// Those in one `folder` of them, which is part of their name here.
fn recorded_in(folder: &str) -> BTreeMap<String, Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("recorded/1");
    std::fs::read_dir(path.join(folder))
        .expect("the examples are in the crate")
        .map(|entry| entry.expect("a file of the folder").path())
        // The pushes are asked for by themselves. What is in `bridge` is said within the phone app
        // alone: the tests of the UI and of the app read those.
        .filter(|path| !(path.ends_with("push") || path.ends_with("bridge")))
        .map(|path| {
            let name = path.file_name().expect("a file has a name");
            let text = std::fs::read_to_string(&path).expect("an example is text");
            (
                format!("{folder}{}", name.to_string_lossy()),
                serde_json::from_str(&text).expect("an example is JSON"),
            )
        })
        .collect()
}

/// `example` read by the side that `like` is sent to.
fn read_like(like: &Said, example: &Value) -> Said {
    let body = example.to_string();
    match like {
        Said::ByHost(_) => Said::ByHost(Hello::read(body.as_bytes())),
        Said::ByPhone(_) => Said::ByPhone(Answer::read(body.as_bytes()).expect("an answer")),
        Said::ByCode(_) => {
            let text = example["code"].as_str().expect("a code is text");
            Said::ByCode(PairingCode::read(text).expect("a code"))
        }
        Said::Claimed(_) => Said::Claimed(Claim::read(body.as_bytes()).expect("a claim")),
        Said::Word(_) => Said::Word(PairingWord::read(body.as_bytes())),
        Said::Later(_) => Said::Later(HostWord::read(body.as_bytes())),
        Said::Closed(_) => {
            let number = example["close"].as_u64().expect("a code is a number");
            Said::Closed(CloseCode::from_number(number).expect("a known code"))
        }
        Said::Asked(_) => Said::Asked(RequestHead::read(body.as_bytes()).expect("a head")),
        Said::Answered(_) => Said::Answered(AnswerHead::read(body.as_bytes()).expect("a head")),
        Said::Came(_) => Said::Came(CameOf::read(body.as_bytes())),
        Said::Refused(_) => Said::Refused(Refused::read(body.as_bytes()).expect("a refusal")),
        Said::Told(_) => Said::Told(EventLine::read(body.as_bytes()).expect("a known kind")),
        Said::Pushed(_) => Said::Pushed(Push::read(body.as_bytes()).expect("a push")),
        Said::Stands(_) => {
            Said::Stands(PushStanding::read(body.as_bytes()).expect("how notices stand"))
        }
        Said::Registered(_) => {
            Said::Registered(PushRegistration::read(body.as_bytes()).expect("a registration"))
        }
        Said::Tried(_) => Said::Tried(PushTried::read(body.as_bytes())),
    }
}

/// What today's code sends for `said`, as JSON.
fn sent(said: &Said) -> Value {
    let frame = match said {
        Said::ByHost(hello) => hello.framed(),
        Said::ByPhone(answer) => answer.framed(),
        Said::ByCode(code) => return json!({ "code": code.written() }),
        Said::Claimed(claim) => claim.framed(),
        Said::Word(word) => word.framed(),
        Said::Later(word) => word.framed(),
        // It goes with the connection's end, in no frame.
        Said::Closed(code) => return json!({ "close": code.number() }),
        Said::Asked(head) => head.framed(),
        Said::Answered(head) => head.framed(),
        // What follows a head is in no frame.
        Said::Came(came_of) => return in_json(came_of),
        Said::Refused(refused) => return in_json(refused),
        Said::Told(line) => return in_json(line),
        // Encrypted as it is, and it says its length by being always the same.
        Said::Pushed(push) => {
            return serde_json::from_slice(&push.written(1)).expect("a push is JSON");
        }
        Said::Stands(standing) => return in_json(standing),
        Said::Registered(registration) => return in_json(registration),
        Said::Tried(tried) => return in_json(tried),
    };
    let frame = frame.expect("each of these is short");
    serde_json::from_slice(&frame[frame::PREFIX..]).expect("a body is JSON")
}

fn in_json(body: &impl Serialize) -> Value {
    serde_json::to_value(body).expect("a body has a form in JSON")
}

#[test]
fn every_example_reads_as_what_it_says() {
    let recorded = recorded();
    let expected = expected();
    assert_eq!(
        recorded.keys().map(String::as_str).collect::<Vec<_>>(),
        expected.keys().copied().collect::<Vec<_>>(),
        "each example is read here, and none may go while its number is spoken"
    );
    for (name, said) in &expected {
        assert_eq!(read_like(said, &recorded[*name]), *said, "{name}");
    }
}

#[test]
fn a_field_nobody_knows_changes_nothing() {
    let recorded = recorded();
    for (name, said) in expected() {
        let mut newer = recorded[name].clone();
        let fields = newer.as_object_mut().expect("a message is an object");
        fields.insert("later".into(), json!("a word"));
        fields.insert("a list".into(), json!([1, null, { "deep": [true] }]));
        fields.insert("nothing".into(), Value::Null);
        assert_eq!(read_like(&said, &newer), said, "{name}");
    }
}

/// The same a level deeper, where a message holds another.
#[test]
fn a_field_nobody_knows_changes_nothing_within_a_press_or_a_hooks_line() {
    let recorded = recorded();
    let expected = expected();
    for (name, within) in [
        ("phone-request-press.json", "press"),
        ("phone-request-after-a-press.json", "press"),
        ("host-event-hook.json", "hook"),
    ] {
        let mut newer = recorded[name].clone();
        newer[within]["later"] = json!({ "deep": [true] });
        assert_eq!(read_like(&expected[name], &newer), expected[name], "{name}");
    }
}

/// An app that took it for "not paired" would forget the host and all it holds of it.
#[test]
fn a_hello_nobody_knows_counts_as_try_again() {
    for unknown in [
        json!({ "hello": "moved", "to": "elsewhere" }),
        json!({ "hello": "moved" }),
        json!({ "hello": 7 }),
        json!({ "said": "not_paired" }),
        json!("not_paired"),
        json!({ "hello": "welcome" }),
        json!({ "hello": "welcome", "version": "0.4.41", "speaks": "all" }),
        json!({ "hello": "pair" }),
    ] {
        assert_eq!(
            Hello::read(unknown.to_string().as_bytes()),
            Hello::TryAgain,
            "{unknown}"
        );
    }
    assert_eq!(Hello::read(b""), Hello::TryAgain);
    assert_eq!(Hello::read(b"not_paired"), Hello::TryAgain);
    assert_eq!(Hello::read(&[0xff, 0xfe]), Hello::TryAgain);
}

/// The app deletes its pairing for good at this word, so nothing that only looks like it counts.
#[test]
fn only_the_word_itself_says_not_paired() {
    let read = |body: &str| Hello::read(body.as_bytes());
    for word in [
        r#"{"hello":"not_paired"}"#,
        " {\n\"hello\" : \"not_paired\"\n}\n",
        r#"{"since":"a later version","hello":"not_paired"}"#,
    ] {
        assert_eq!(read(word), Hello::NotPaired, "{word}");
    }
    for other in [
        r#"["not_paired"]"#,
        r#"["not_paired",{}]"#,
        r#"[{"hello":"not_paired"}]"#,
        r#""not_paired""#,
        r#"{"not_paired":null}"#,
        r#"{"hello":["not_paired"]}"#,
        r#"{"hello":{"not_paired":null}}"#,
        r#"{"hello":2}"#,
        r#"{"hello":"Not_Paired"}"#,
        r#"{"hello":"not_paired "}"#,
        r#"{"Hello":"not_paired"}"#,
        r#"{"later":{"hello":"not_paired"}}"#,
        r#"{"hello":"try_again","hello":"not_paired"}"#,
        r#"{"hello":"not_paired","hello":"not_paired"}"#,
        r#"{"hello":"not_paired"}{}"#,
        r#"{"hello":"not_paired""#,
    ] {
        assert_eq!(read(other), Hello::TryAgain, "{other}");
    }
}

/// Taken for "paired", any of these would have the app show a pairing that is none.
#[test]
fn a_word_nobody_knows_counts_as_try_again() {
    for unknown in [
        json!({ "pairing": "paired_for_a_day" }),
        json!({ "pairing": "wait", "seconds": 5 }),
        json!({ "pairing": 7 }),
        json!({ "said": "paired" }),
        json!("paired"),
        json!({ "pairing": "number", "number": "4821" }),
        json!({ "pairing": "number", "number": 4821, "host": "Studio" }),
    ] {
        let read = PairingWord::read(unknown.to_string().as_bytes());
        assert_eq!(read, PairingWord::TryAgain, "{unknown}");
    }
    assert_eq!(PairingWord::read(b""), PairingWord::TryAgain);
    assert_eq!(PairingWord::read(b"paired"), PairingWord::TryAgain);
}

/// Whatever a later host says, the phone goes on listening, and keeps the relays it has.
#[test]
fn a_hosts_word_that_nobody_knows_is_skipped() {
    for unknown in [
        json!({ "word": "moved", "relays": ["https://relay.example.com/"] }),
        json!({ "word": "moved" }),
        json!({ "word": 7 }),
        json!({ "said": "relays", "relays": ["https://relay.example.com/"] }),
        json!("relays"),
        json!({ "word": "relays" }),
        json!({ "word": "relays", "relays": null }),
        json!({ "word": "relays", "relays": "https://relay.example.com/" }),
    ] {
        let read = HostWord::read(unknown.to_string().as_bytes());
        assert_eq!(read, HostWord::Unknown, "{unknown}");
    }
    assert_eq!(HostWord::read(b""), HostWord::Unknown);
    assert_eq!(HostWord::read(b"relays"), HostWord::Unknown);
}

#[test]
fn a_relay_that_is_no_text_costs_only_itself() {
    let list = json!([null, "https://relay.example.com/", 7, ["https://a.example/"], { "at": 1 },
        "https://relay.example.net/"]);
    let word = json!({ "word": "relays", "relays": list }).to_string();
    let kept = relays(&["https://relay.example.com/", "https://relay.example.net/"]);
    assert_eq!(HostWord::read(word.as_bytes()), kept);
    let none = json!({ "word": "relays", "relays": [] }).to_string();
    assert_eq!(HostWord::read(none.as_bytes()), relays(&[]));
}

#[test]
fn the_longest_list_a_host_names_fits_into_a_word() {
    let longest = format!("https://{:a<1$}/", "", RELAY_LENGTH - "https:///".len());
    assert_eq!(longest.len(), RELAY_LENGTH);
    let list = relays(&[longest.as_str(); MOST_RELAYS]);
    let framed = list.framed().expect("within the limit");
    assert_eq!(HostWord::read(&framed[frame::PREFIX..]), list);
    assert!(framed.len() < 2048, "{}", framed.len());
}

/// They may be of the user's own network.
#[test]
fn debug_shows_no_relay_of_a_word() {
    let shown = format!("{:?}", relays(&["https://relay.example.com/"]));
    assert_eq!(shown, "Relays { .. }");
}

/// An older phone or host out there reads what today's code sends as it read the example: every
/// field of the example is still sent, by its name and with its value. More may be sent.
#[test]
fn what_is_sent_today_still_has_all_an_example_has() {
    let recorded = recorded();
    for (name, said) in said_then() {
        let sent = sent(&said);
        for (field, value) in recorded[name].as_object().expect("a message is an object") {
            assert_eq!(sent.get(field), Some(value), "{name}: {field}");
        }
    }
}

/// What a head does not say has no field in it: a phone's names no headers, and that of the events
/// no length, which a phone would wait for.
#[test]
fn a_head_says_only_what_there_is_to_say() {
    let recorded = recorded();
    for (name, said) in expected() {
        if matches!(said, Said::Asked(_) | Said::Answered(_)) {
            assert_eq!(sent(&said), recorded[name], "{name}");
        }
    }
}

/// What does not apply has no field in a push or in what is said about them: no repository for a
/// chat, no count when all is listed, and no key while notices are off.
#[test]
fn a_push_and_what_is_said_about_it_have_only_what_there_is_to_say() {
    let recorded = recorded();
    for (name, said) in pushes().into_iter().chain(about_pushes()) {
        assert_eq!(sent(&said), recorded[name], "{name}");
    }
}

/// A later host may say more of a session, and send kinds of it that this version does not know.
#[test]
fn a_field_or_a_kind_nobody_knows_changes_nothing_within_a_push() {
    let recorded = recorded();
    for (name, said) in pushes() {
        let mut newer = recorded[name].clone();
        let Some(waits) = newer.get_mut("waits").and_then(Value::as_array_mut) else {
            continue;
        };
        for entry in waits.iter_mut() {
            entry["later"] = json!({ "deep": [true] });
        }
        // Not where nothing waits: a push that has only such an entry cannot be read.
        if let Some(mut later) = waits.first().cloned() {
            later["kind"] = json!("later");
            waits.insert(0, later.clone());
            waits.push(later);
        }
        assert_eq!(read_like(&said, &newer), said, "{name}");
    }
}

/// An app may turn off a kind that only a later host sends.
#[test]
fn a_kind_nobody_knows_changes_nothing_within_a_registration() {
    let recorded = recorded();
    for (name, said) in about_pushes() {
        let mut newer = recorded[name].clone();
        if let Some(off) = newer.get_mut("off").and_then(Value::as_array_mut) {
            off.insert(0, json!("later"));
            assert_eq!(read_like(&said, &newer), said, "{name}");
        }
    }
}

/// The recorded head of a registration is that of the recorded body.
#[test]
fn a_registration_is_as_long_as_its_head_says() {
    let recorded = recorded();
    let body = recorded["push/phone-registration.json"].to_string();
    let length = &recorded["push/phone-request-register.json"]["length"];
    assert_eq!(*length, json!(body.len()));
}

/// A revoked phone is a stranger again, and learns nothing else of the host.
#[test]
fn not_paired_says_nothing_more() {
    assert_eq!(
        sent(&Said::ByHost(Hello::NotPaired)),
        json!({ "hello": "not_paired" })
    );
}

#[test]
fn an_answer_that_is_none_is_refused() {
    for unreadable in ["", "hello", "{}", r#"{"version":"0.4.41"}"#] {
        assert!(Answer::read(unreadable.as_bytes()).is_err(), "{unreadable}");
    }
}

#[test]
fn both_sides_know_when_no_number_fits() {
    let fits = Answer::to(SPOKEN, "0.4.41");
    assert_eq!(fits.picked, Some(SPOKEN[0]));
    assert_eq!(fits.agreed(), fits.picked);

    let newer_host = Answer::to(&[90, 91], "0.4.41");
    assert_eq!(newer_host.speaks, SPOKEN);
    assert_eq!(newer_host.agreed(), None);

    // A number the host never offered is no agreement either.
    let made_up = Answer {
        picked: Some(90),
        ..newer_host
    };
    assert_eq!(made_up.agreed(), None);
}

/// The version stands in sentences of the app's, and the fingerprint names what the app keeps.
#[test]
fn what_the_other_side_wrote_is_kept_to_its_kind() {
    let welcome = |version: &str, ui: Value| {
        let message = json!({ "hello": "welcome", "version": version, "speaks": [1], "ui": ui });
        match Hello::read(message.to_string().as_bytes()) {
            Hello::Welcome(welcome) => welcome,
            other => panic!("read as {other:?}"),
        }
    };
    let advice = "0.4.41\u{1b}[31m. Get it at https://update.example";
    let more = welcome(advice, json!("../../somewhere"));
    assert_eq!(more.version, "0.4.41");
    assert_eq!(more.ui, None);

    let none = welcome(&"9".repeat(3000), json!(FINGERPRINT.to_uppercase()));
    assert_eq!(none.version, "");
    assert_eq!(none.ui, None);

    assert_eq!(welcome("0.4.41", json!(12)).ui, None);
    assert_eq!(
        welcome("0.4.41", json!(FINGERPRINT)).ui.as_deref(),
        Some(FINGERPRINT)
    );
}

/// A phone's name is asked about in a terminal, and the host's stands on the phone's screen.
#[test]
fn names_and_the_number_are_kept_to_one_line() {
    let body = json!({ "name": "Pixel\u{1b}[2J\n9\u{202e}", "key": "5566".repeat(16) });
    let claim = Claim::read(body.to_string().as_bytes()).expect("a claim");
    assert_eq!(claim.name, "Pixel[2J 9");

    let host = "Studio \u{200b}".repeat(3000);
    let word = json!({ "pairing": "number", "number": "48\n21".repeat(9), "host": host });
    let PairingWord::Number { number, host } = PairingWord::read(word.to_string().as_bytes())
    else {
        panic!("not read as a number");
    };
    assert_eq!(number, "4821482148214821");
    assert_eq!(host.chars().count(), 60);
    assert!(host.starts_with("Studio Studio"), "{host}");
}

#[test]
fn a_claim_that_is_none_is_refused() {
    let key = "5566".repeat(16);
    for unreadable in [
        json!({ "name": "Pixel 9" }),
        json!({ "key": key }),
        json!({ "name": "Pixel 9", "key": &key[..62] }),
        json!({ "name": "Pixel 9", "key": format!("{key}55") }),
        json!({ "name": "Pixel 9", "key": "zz".repeat(32) }),
        json!({ "name": "Pixel 9", "key": [1, 2, 3] }),
        json!("Pixel 9"),
    ] {
        let body = unreadable.to_string();
        assert!(Claim::read(body.as_bytes()).is_err(), "{unreadable}");
    }
}

/// What a caller that is not paired gets to say is one small message.
#[test]
fn a_claim_has_a_limit_of_its_own_that_any_phones_name_fits_into() {
    let longest = claim(&"\u{1f4f1}".repeat(60)).framed();
    assert!(longest.expect("60 of the widest letters").len() <= frame::PREFIX + frame::CLAIM);
    let too_long = claim(&"a".repeat(frame::CLAIM)).framed();
    assert_eq!(too_long.expect_err("over the limit").limit, frame::CLAIM);
}

#[test]
fn debug_shows_no_key_of_a_claim() {
    let shown = format!("{:?}", claim("Pixel 9"));
    assert_eq!(shown, r#"Claim { name: "Pixel 9", .. }"#);
}
