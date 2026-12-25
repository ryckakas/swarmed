//! What goes out in gzip and what never does (#845): the UI's files and the answers to calls,
//! to a request that takes it, and nothing of the event stream, the listing or a pairing.

use std::collections::BTreeMap;
use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use flate2::read::GzDecoder;
use serde_json::{Value, json};
use swarmed_core::Environment;

use super::client::{Answer, Asked, Next};
use super::{INDEX, Served, polled, served, served_with};
use crate::Assets;
use crate::server::ui_policy;

/// What browsers send, but for the codings this server does not have.
const GZIP: &str = "gzip, deflate";

/// The body of `answer`, which must say it is in gzip, unpacked.
#[track_caller]
fn unpacked(answer: &Answer) -> Vec<u8> {
    assert_eq!(
        answer.header("Content-Encoding"),
        Some("gzip"),
        "{answer:?}"
    );
    assert_eq!(answer.header("Vary"), Some("Accept-Encoding"));
    assert_length(answer);
    let mut plain = Vec::new();
    GzDecoder::new(answer.body.as_slice())
        .read_to_end(&mut plain)
        .expect("gzip");
    plain
}

/// `answer` says the length of the body it came with. The tests' client reads until the
/// connection closes, so nothing else would notice another.
#[track_caller]
fn assert_length(answer: &Answer) {
    let length = answer.body.len().to_string();
    assert_eq!(answer.header("Content-Length"), Some(length.as_str()));
}

/// The UI's files, large enough to be worth compressing, with a font and a small script among
/// them.
struct Large;

/// The large files' script.
fn script() -> String {
    "export const said = \"again\";\n".repeat(200)
}

/// The font's bytes, which only their type keeps from being compressed.
fn font() -> Vec<u8> {
    b"wOF2".repeat(1000)
}

impl Assets for Large {
    fn get(&self, path: &str) -> Option<(Vec<u8>, String)> {
        match path {
            "large.js" => Some((
                script().into_bytes(),
                "text/javascript; charset=utf-8".to_owned(),
            )),
            "font.woff2" => Some((font(), "font/woff2".to_owned())),
            _ => super::Files.get(path),
        }
    }
}

#[test]
fn a_file_is_compressed_for_a_request_that_takes_it_and_plain_for_any_other() {
    let served = served_with(Arc::new(Large));
    let asked = || Asked::new("GET", "/large.js");
    let packed = served.send(&asked().header("Accept-Encoding", GZIP));
    assert_eq!(unpacked(&packed), script().as_bytes());
    assert!(packed.body.len() < script().len() / 10, "{packed:?}");
    let plain = [
        served.send(&asked()),
        served.send(&asked().header("Accept-Encoding", "gzip;q=0")),
        served.send(&asked().header("Accept-Encoding", "br")),
    ];
    for plain in &plain {
        assert_eq!(plain.header("Content-Encoding"), None, "{plain:?}");
        assert_eq!(plain.header("Vary"), Some("Accept-Encoding"));
        assert_length(plain);
        assert_eq!(plain.body, script().as_bytes());
    }
    // However it goes, it is the same file under the same policy.
    let policy = ui_policy(&format!("http://127.0.0.1:{}", served.views.port()));
    for answer in plain.iter().chain([&packed]) {
        assert_eq!(answer.status, 200);
        let mime = answer.header("Content-Type");
        assert_eq!(mime, Some("text/javascript; charset=utf-8"));
        let under = answer.header("Content-Security-Policy");
        assert_eq!(under, Some(policy.as_str()));
        assert_eq!(answer.header("X-Content-Type-Options"), Some("nosniff"));
        assert_eq!(answer.header("Cache-Control"), None);
    }
}

#[test]
fn a_small_file_and_a_font_go_as_they_are_whatever_is_asked() {
    let served = served_with(Arc::new(Large));
    let small = super::Files.get("app.js").expect("the script").0;
    for (path, bytes) in [("/app.js", small), ("/font.woff2", font())] {
        for takes in [GZIP, "*", "br"] {
            let file = served.send(&Asked::new("GET", path).header("Accept-Encoding", takes));
            assert_plain(&file);
            assert_eq!(file.body, bytes, "{path}");
        }
    }
}

/// What `command` answers the device with `token`, asked with these `Accept-Encoding`s.
fn called(
    served: &Served,
    token: &str,
    command: &str,
    arguments: &Value,
    takes: Option<&str>,
) -> Answer {
    let path = format!("/api/call/{command}");
    let asked = Asked::new("POST", &path).token(token).json(arguments);
    served.send(&match takes {
        Some(takes) => asked.header("Accept-Encoding", takes),
        None => asked,
    })
}

#[test]
fn a_long_conversation_is_compressed_and_unpacks_to_the_plain_answer() {
    let served = served();
    let token = served.paired();
    let id = served.session_in(&token, "one");
    let text = "a long message, ".repeat(500);
    let text = text.trim();
    served.ok(&token, "session_send", json!({ "id": id, "text": text }));
    served.wait_for_end_of(&token, &id, &format!("echo: {text}"));

    let history = |takes| {
        called(
            &served,
            &token,
            "session_events",
            &json!({ "id": id }),
            takes,
        )
    };
    // Asked again should an event have come between the two.
    let alike = polled(|| {
        let (plain, packed) = (history(None), history(Some(GZIP)));
        (unpacked(&packed) == plain.body).then_some((plain, packed))
    });
    let (plain, packed) = alike.expect("the same conversation both ways");
    assert_eq!(plain.header("Content-Encoding"), None, "{plain:?}");
    assert_eq!(plain.header("Vary"), Some("Accept-Encoding"));
    assert!(plain.json()["events"].to_string().contains(text));
    assert!(packed.body.len() < plain.body.len() / 4, "{packed:?}");
    for answer in [&plain, &packed] {
        assert_eq!(answer.status, 200);
        assert_eq!(answer.header("Content-Type"), Some("application/json"));
        assert_eq!(answer.header("Cache-Control"), Some("no-store"));
    }
}

#[test]
fn a_long_refusal_of_a_call_is_compressed_and_a_short_answer_is_not() {
    let served = served();
    let token = served.paired();
    let unknown = "x".repeat(2000);
    let refused = called(&served, &token, &unknown, &json!({}), Some(GZIP));
    assert_eq!(refused.status, 404, "{refused:?}");
    let said: Value = serde_json::from_slice(&unpacked(&refused)).expect("JSON");
    let expected = format!("There is no command `{unknown}`.");
    assert_eq!(said, json!({ "error": expected }));

    let short = json!({ "project": "demo" });
    let short = called(&served, &token, "environments", &short, Some(GZIP));
    assert_plain(&short);
    assert_eq!(short.json(), json!({}));
}

#[test]
fn an_environments_values_are_blank_in_a_compressed_answer_too() {
    let served = served();
    let token = served.paired();
    let names: Vec<String> = (0..100).map(|n| format!("VARIABLE_{n}")).collect();
    let valued = |value: &str| -> BTreeMap<String, String> {
        let names = names.iter().cloned();
        names.map(|name| (name, value.to_owned())).collect()
    };
    let staging = Environment {
        env: valued("kept on the Mac"),
        ..Environment::default()
    };
    served
        .core
        .environment_save("demo", "staging", &staging)
        .expect("saves");
    let asked = json!({ "project": "demo" });
    let environments = called(&served, &token, "environments", &asked, Some(GZIP));
    let environments = String::from_utf8(unpacked(&environments)).expect("text");
    assert!(!environments.contains("kept on the Mac"), "{environments}");
    let environments: Value = serde_json::from_str(&environments).expect("JSON");
    assert_eq!(environments["staging"]["env"], json!(valued("")));
}

/// The UI's files, with another root page at every read, as the app has it once the page holds
/// an inline style: Tauri then puts a new nonce into it each time. The page is made larger than
/// the real one, which is too small to be compressed at all.
#[derive(Default)]
struct Renewed {
    read: Mutex<Vec<String>>,
}

impl Renewed {
    /// Every page read so far.
    fn pages(&self) -> Vec<String> {
        self.read.lock().expect("the pages").clone()
    }
}

impl Assets for Renewed {
    fn get(&self, path: &str) -> Option<(Vec<u8>, String)> {
        if path != "index.html" {
            return super::Files.get(path);
        }
        let mut read = self.read.lock().expect("the pages");
        let nonce = read.len();
        let page = format!(
            "{INDEX}<script nonce={nonce}>{}</script>",
            "f();".repeat(500)
        );
        read.push(page.clone());
        Some((page.into_bytes(), "text/html".to_owned()))
    }
}

/// The page at `path`, sent compressed.
fn page(served: &Served, path: &str) -> String {
    let asked = Asked::new("GET", path).header("Accept-Encoding", GZIP);
    String::from_utf8(unpacked(&served.send(&asked))).expect("text")
}

#[test]
fn a_page_that_is_another_at_every_read_is_sent_as_it_was_read_for_that_request() {
    let assets = Arc::new(Renewed::default());
    let files: Arc<dyn Assets> = Arc::<Renewed>::clone(&assets);
    let served = served_with(files);
    for path in ["/", "/index.html", "/", "/"] {
        assert_eq!(Some(page(&served, path)), assets.pages().pop());
    }
    // Asked for by many at once, each is still sent a page of its own.
    let before = assets.pages().len();
    let mut sent: Vec<String> = std::thread::scope(|scope| {
        let asking: Vec<_> = (0..8).map(|_| scope.spawn(|| page(&served, "/"))).collect();
        let sent = asking.into_iter().map(|one| one.join().expect("a page"));
        sent.collect()
    });
    let mut read = assets.pages().split_off(before);
    sent.sort();
    read.sort();
    assert_eq!(sent, read);
}

#[test]
fn the_event_stream_the_listing_and_a_pairing_are_never_compressed() {
    let served = served();
    let code = served.core.pairing_start().expect("a code").code;
    let pairing = json!({ "code": code, "name": "Phone" });
    let paired = Asked::new("POST", "/api/pair").json(&pairing);
    let paired = served.send(&paired.header("Accept-Encoding", GZIP));
    assert_plain(&paired);
    let token = paired.json()["token"].as_str().expect("a token").to_owned();

    let listing = Asked::new("GET", "/api").token(&token);
    let listing = served.send(&listing.header("Accept-Encoding", GZIP));
    assert_plain(&listing);
    assert_eq!(listing.json()["version"], env!("CARGO_PKG_VERSION"));

    let events = Asked::new("GET", "/api/events").token(&token);
    let events = events.header("Accept-Encoding", GZIP);
    let (answer, mut lines) = events.stream(served.address);
    assert_plain(&answer);
    // Its first line is there at once, not once a compressor has enough of them.
    let Next::Line(first) = lines.next(Duration::from_secs(5)) else {
        panic!("no line came");
    };
    assert!(first["ping"].is_i64(), "{first}");
}

/// `answer` succeeded, and says nothing of being compressed or of what decides it.
#[track_caller]
fn assert_plain(answer: &Answer) {
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(answer.header("Content-Encoding"), None);
    assert_eq!(answer.header("Vary"), None);
}
