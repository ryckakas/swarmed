//! Reads every recorded example with today's code: as it is, and again as a newer version of the
//! other side might send it, with fields and kinds this one does not know.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};
use swarmed_protocol::{
    Answer, Claim, Hello, Numbers, PairingCode, PairingWord, SPOKEN, Welcome, frame,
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
    let studio = || "Studio".to_string();
    let number = PairingWord::Number {
        number: "482 913".into(),
        host: studio(),
    };
    let known = PairingWord::Known { host: studio() };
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
        ("host-pairing-known.json", word(known)),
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
        Said::ByCode(_) => {
            let text = example["code"].as_str().expect("a code is text");
            Said::ByCode(PairingCode::read(text).expect("a code"))
        }
        Said::Claimed(_) => Said::Claimed(Claim::read(body.as_bytes()).expect("a claim")),
        Said::Word(_) => Said::Word(PairingWord::read(body.as_bytes())),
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
    };
    let frame = frame.expect("each of these is short");
    serde_json::from_slice(&frame[frame::PREFIX..]).expect("a body is JSON")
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

/// Taken for "paired", any of these would have the app show a pairing that is none.
#[test]
fn a_word_nobody_knows_counts_as_try_again() {
    for unknown in [
        json!({ "pairing": "paired_for_a_day" }),
        json!({ "pairing": "wait", "seconds": 5 }),
        json!({ "pairing": 7 }),
        json!({ "said": "paired" }),
        json!("paired"),
        json!({ "pairing": "known" }),
        json!({ "pairing": "number", "number": "482 913" }),
        json!({ "pairing": "number", "number": 482_913, "host": "Studio" }),
    ] {
        let read = PairingWord::read(unknown.to_string().as_bytes());
        assert_eq!(read, PairingWord::TryAgain, "{unknown}");
    }
    assert_eq!(PairingWord::read(b""), PairingWord::TryAgain);
    assert_eq!(PairingWord::read(b"paired"), PairingWord::TryAgain);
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

/// A phone's name is asked about in a terminal, and the host's stands on the phone's screen.
#[test]
fn names_and_the_number_are_kept_to_one_line() {
    let body = json!({ "name": "Pixel\u{1b}[2J\n9\u{202e}", "key": "5566".repeat(16) });
    let claim = Claim::read(body.to_string().as_bytes()).expect("a claim");
    assert_eq!(claim.name, "Pixel[2J 9");

    let host = "Studio \u{200b}".repeat(3000);
    let word = json!({ "pairing": "number", "number": "482\n913".repeat(9), "host": host });
    let PairingWord::Number { number, host } = PairingWord::read(word.to_string().as_bytes())
    else {
        panic!("not read as a number");
    };
    assert_eq!(number, "4829134829134829");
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
