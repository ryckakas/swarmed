//! Reads every recorded example with today's code: as it is, and again as a newer version of the
//! other side might send it, with fields and kinds this one does not know.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};
use swarmed_protocol::{Answer, Hello, SPOKEN, Welcome};

/// The made-up fingerprint of the recorded welcome's UI.
const FINGERPRINT: &str = "5f1d7a84db00d2fce00b31a7fc73224f5f1d7a84db00d2fce00b31a7fc73224f";

/// What an example says, by the side that reads it.
#[derive(Debug, PartialEq)]
enum Said {
    ByHost(Hello),
    ByPhone(Answer),
}

/// The name of every example of protocol number 1, with what it must read as.
fn expected() -> BTreeMap<&'static str, Said> {
    let welcome = |ui: Option<&str>| {
        Said::ByHost(Hello::Welcome(Welcome {
            version: "0.4.41".into(),
            speaks: vec![1],
            ui: ui.map(String::from),
        }))
    };
    let answer = |picked| {
        Said::ByPhone(Answer {
            version: "0.4.41 (7eba9140)".into(),
            speaks: vec![1],
            picked,
        })
    };
    BTreeMap::from([
        ("host-not-paired.json", Said::ByHost(Hello::NotPaired)),
        ("host-try-again.json", Said::ByHost(Hello::TryAgain)),
        ("host-welcome-without-ui.json", welcome(None)),
        ("host-welcome.json", welcome(Some(FINGERPRINT))),
        ("phone-answer-without-a-number.json", answer(None)),
        ("phone-answer.json", answer(Some(1))),
    ])
}

/// The recorded examples of protocol number 1, by their file's name.
fn recorded() -> BTreeMap<String, Value> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("recorded/1");
    std::fs::read_dir(folder)
        .expect("the examples are in the crate")
        .map(|entry| {
            let path = entry.expect("a file of the folder").path();
            let name = path.file_name().expect("a file has a name");
            let text = std::fs::read_to_string(&path).expect("an example is text");
            (
                name.to_string_lossy().into_owned(),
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
    }
}

/// What today's code sends for `said`, as JSON.
fn sent(said: &Said) -> Value {
    let frame = match said {
        Said::ByHost(hello) => hello.framed(),
        Said::ByPhone(answer) => answer.framed(),
    };
    let frame = frame.expect("a first message is short");
    serde_json::from_slice(&frame[swarmed_protocol::frame::PREFIX..]).expect("a body is JSON")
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

/// An older phone or host out there reads what today's code sends as it read the example: every
/// field of the example is still sent, by its name and with its value. More may be sent.
#[test]
fn what_is_sent_today_still_has_all_an_example_has() {
    let recorded = recorded();
    for (name, said) in expected() {
        let sent = sent(&said);
        for (field, value) in recorded[name].as_object().expect("a message is an object") {
            assert_eq!(sent.get(field), Some(value), "{name}: {field}");
        }
    }
}

/// Nothing more: a stranger who finds the port must not learn which version runs there.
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

/// Both are shown in lists and in a terminal, and the fingerprint names what the app keeps.
#[test]
fn what_the_other_side_wrote_is_kept_to_its_kind() {
    let welcome = |version: &str, ui: Value| {
        let message = json!({ "hello": "welcome", "version": version, "speaks": [1], "ui": ui });
        match Hello::read(message.to_string().as_bytes()) {
            Hello::Welcome(welcome) => welcome,
            other => panic!("read as {other:?}"),
        }
    };
    let escape = welcome("0.4\u{1b}[31m.41\n\u{202e}", json!("../../somewhere"));
    assert_eq!(escape.version, "0.4[31m.41");
    assert_eq!(escape.ui, None);

    let long = welcome(&"9".repeat(3000), json!(FINGERPRINT.to_uppercase()));
    assert_eq!(long.version.len(), 64);
    assert_eq!(long.ui, None);

    assert_eq!(welcome("0.4.41", json!(12)).ui, None);
    assert_eq!(
        welcome("0.4.41", json!(FINGERPRINT)).ui.as_deref(),
        Some(FINGERPRINT)
    );
}
