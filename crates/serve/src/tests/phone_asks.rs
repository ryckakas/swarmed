//! What a paired phone is given at the doors to files, documents and commands, and what it is
//! refused: through the app's own side (`swarmed-phone`), and by a caller that writes what the app
//! never does. The door off the list is in `phone_leaves.rs`.

use serde_json::{Value, json};
use swarmed_core::{NO_CONNECTIONS, VIEW_CHECK, VIEW_POLICY};
use swarmed_phone::{Answer, Door, Link, Method, Phone, PhoneKey, Request};
use swarmed_protocol::{PAGE_ADDRESS, Press, VIEWS_ADDRESS, frame};

use super::kept::{RELAYS, assert_without_relays, write_relays};
use super::phone_raw::{RawPhone, framed, get, header, press, pressed};
use super::phone_world::{Relay, Running, UI, Ui, World, phone, relay, ways, world};
use super::views::DOCUMENT;
use super::{Served, served};
use crate::Assets;
use crate::server::ui_policy;
use crate::table::{NOT_SERVED, SERVED, SHELL};

/// How long a script is that is worth compressing.
const LARGE: usize = 5000;

/// The UI's files, with a large one.
struct More;

impl Assets for More {
    fn get(&self, path: &str) -> Option<(Vec<u8>, String)> {
        match path {
            "large.js" => Some((vec![b' '; LARGE], "text/javascript".to_owned())),
            _ => Ui.get(path),
        }
    }
}

/// A host on a relay with a phone that is in.
struct Asked {
    host: World,
    relay: Relay,
    link: Link,
    desk: std::sync::Arc<crate::desk::Desk>,
    _app: Phone,
    _up: Running,
}

impl Asked {
    async fn new() -> Self {
        let host = world();
        let key = PhoneKey::generate();
        host.pair(&key);
        let relay = relay().await;
        let desk = host.desk(More);
        let up = host.up_with(&desk, ways(&relay.map)).await;
        let app = phone(&key);
        let link = app.reach(&host.host(&[&relay.url])).await.expect("gets in");
        Self {
            host,
            relay,
            link,
            desk,
            _app: app,
            _up: up,
        }
    }

    async fn ask(&self, request: &Request) -> Answer {
        self.link.ask(request).await.expect("an answer")
    }

    /// What `command` answers, which must not be a refusal.
    async fn ok(&self, command: &str, arguments: &Value) -> Value {
        let call = Request::call(command, arguments.to_string());
        let answer = self.ask(&call).await;
        assert_eq!(answer.status, 200, "{command}: {}", error(&answer));
        serde_json::from_slice(&answer.body).expect("JSON")
    }

    /// Another paired phone, in the hands of a caller that writes what it likes.
    async fn raw(&self) -> RawPhone {
        let key = PhoneKey::generate();
        self.host.pair(&key);
        RawPhone::new(&self.host, &self.relay, &key).await
    }
}

/// The words of a refusal, or none.
fn error(answer: &Answer) -> String {
    let body: Value = serde_json::from_slice(&answer.body).unwrap_or_default();
    body["error"].as_str().unwrap_or_default().to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_listing_says_what_is_served_to_a_phone_and_where_agents_documents_are() {
    let asked = Asked::new().await;
    let answer = asked.ask(&Request::listing()).await;
    assert_eq!(answer.status, 200);
    let kept = header(&answer.headers, "Cache-Control");
    assert_eq!(kept, Some("no-store"));
    let listing: Value = serde_json::from_slice(&answer.body).expect("JSON");
    assert_eq!(listing["views"], Value::Null);
    assert_eq!(listing["views_address"], VIEWS_ADDRESS);
    assert_eq!(listing["ui"], UI);
    assert_eq!(listing["run"], json!(asked.desk.presses().run()));
    let commands = listing["commands"].as_array().expect("a list");
    let named = |name: &str| commands.iter().any(|command| command["name"] == name);
    assert_eq!(commands.len(), SERVED.len());
    assert!(SERVED.iter().all(|command| named(command.name)));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_settings_reach_a_phone_without_the_relays_whatever_the_user_wrote() {
    let asked = Asked::new().await;
    for written in RELAYS {
        write_relays(&asked.host.core, written);
        let settings = asked.ok("settings", &json!({})).await;
        assert_without_relays(&settings, &asked.host.core);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_of_the_ui_comes_as_over_http_with_the_phones_addresses() {
    let asked = Asked::new().await;
    let root = asked.ask(&Request::file("/")).await;
    assert_eq!(root.status, 200);
    assert_eq!(root.body, super::INDEX.as_bytes());
    let policy = ui_policy(VIEWS_ADDRESS);
    for (name, value) in [
        ("Content-Type", "text/html"),
        ("Cache-Control", "no-cache"),
        ("Content-Security-Policy", &policy),
        ("Referrer-Policy", "no-referrer"),
        ("X-Content-Type-Options", "nosniff"),
    ] {
        assert_eq!(header(&root.headers, name), Some(value), "{name}");
    }

    // Compressed on its way, as the caller sees, and unpacked for the page.
    let large = asked.ask(&Request::file("/large.js")).await;
    assert_eq!(large.body, vec![b' '; LARGE]);
    assert_eq!(header(&large.headers, "Cache-Control"), None);
    let packed = asked.raw().await.asks(&get("file", "/large.js")).await;
    assert_eq!(packed.head.coding, Some(swarmed_protocol::Coding::Gzip));
    assert!(packed.body.len() < LARGE / 10, "{}", packed.body.len());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_document_is_shown_to_the_phone_it_was_handed_to_and_to_no_other() {
    let asked = Asked::new().await;
    let arguments = json!({ "document": DOCUMENT });
    let id = asked.ok("view_put", &arguments).await;
    let path = format!("/{}", id.as_str().expect("an id"));
    let shown = asked.ask(&Request::view(&path)).await;
    assert_eq!(shown.status, 200);
    assert_eq!(shown.body, DOCUMENT.as_bytes());
    let policy = format!("{VIEW_POLICY}; sandbox allow-scripts; frame-ancestors {PAGE_ADDRESS}");
    for (name, value) in [
        ("Content-Type", "text/html; charset=utf-8"),
        ("Cache-Control", "no-store"),
        ("Content-Security-Policy", &policy),
        ("Connection-Allowlist", NO_CONNECTIONS),
    ] {
        assert_eq!(header(&shown.headers, name), Some(value), "{name}");
    }

    let other = PhoneKey::generate();
    asked.host.pair(&other);
    let app = phone(&other);
    let at = asked.host.host(&[&asked.relay.url]);
    let link = app.reach(&at).await.expect("gets in");
    let elsewhere = link.ask(&Request::view(&path)).await.expect("an answer");
    let nowhere = Request::view(format!("/{}", "0".repeat(32)));
    let nowhere = link.ask(&nowhere).await.expect("an answer");
    assert_eq!(elsewhere.status, 404);
    assert_eq!(connects_to(&elsewhere), Some(NO_CONNECTIONS));
    // Nor does it learn that there is one.
    assert_eq!(elsewhere, nowhere);
}

/// What anything in the document that this answer gives may connect to.
fn connects_to(answer: &Answer) -> Option<&str> {
    header(&answer.headers, "Connection-Allowlist")
}

#[tokio::test(flavor = "multi_thread")]
async fn the_check_and_an_app_come_with_both_headers_too() {
    let asked = Asked::new().await;
    let framed = format!("sandbox allow-scripts; frame-ancestors {PAGE_ADDRESS}");
    let told = asked
        .ok("view_rule", &json!({ "found": "somewhere" }))
        .await;
    let path = format!("/{}", told["check"].as_str().expect("an id"));
    let check = asked.ask(&Request::view(&path)).await;
    assert_eq!(check.body, VIEW_CHECK.as_bytes());
    let policy = format!("{VIEW_POLICY}; connect-src {VIEWS_ADDRESS}; {framed}");
    let sent = header(&check.headers, "Content-Security-Policy");
    assert_eq!(sent, Some(&*policy));
    assert_eq!(connects_to(&check), Some(NO_CONNECTIONS));

    // An app as the core kept it, in the folder of a session that need not be there.
    let folder = asked.host.paths.attachments(7);
    std::fs::create_dir_all(&folder).expect("a folder");
    let kept = folder.join("app-0123456789abcdef.html");
    std::fs::write(&kept, "<h1>Chart</h1>").expect("writes");
    let declares = |connect: &[&str]| {
        json!({
            "id": 7, "toolUseId": "tool-app", "document": kept,
            "csp": { "connect": connect, "resources": [], "frames": [], "base_uris": [] },
        })
    };
    let reaching = ["https://api.example.com", "wss://live.example.com"];
    let list = r#"("https://api.example.com" "https://live.example.com")"#;
    for (connect, list) in [(&reaching[..], list), (&[], NO_CONNECTIONS)] {
        let shown = asked.ok("app_put", &declares(connect)).await;
        let path = format!("/{}", shown["id"].as_str().expect("an id"));
        let app = asked.ask(&Request::view(&path)).await;
        assert_eq!(app.body, b"<h1>Chart</h1>");
        let own = shown["policy"].as_str().expect("its policy");
        let policy = format!("{own}; {framed}");
        let sent = header(&app.headers, "Content-Security-Policy");
        assert_eq!(sent, Some(&*policy));
        assert_eq!(connects_to(&app), Some(list));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn whatever_is_refused_at_the_door_to_documents_connects_to_nothing_and_says_so() {
    let asked = Asked::new().await;
    let caller = asked.raw().await;
    let with = |mut head: Value, name: &str, value: Value| {
        head[name] = value;
        head
    };
    let nowhere = get("view", "/0123456789abcdef0123456789abcdef");
    for (head, status) in [
        (nowhere.clone(), 404),
        (get("view", ""), 404),
        (with(nowhere.clone(), "method", json!("POST")), 405),
        (
            with(nowhere, "headers", json!({ "Origin": PAGE_ADDRESS })),
            403,
        ),
    ] {
        let refused = caller.asks(&head).await;
        assert_eq!(refused.head.status, status, "{head}");
        let list = header(&refused.head.headers, "Connection-Allowlist");
        assert_eq!(list, Some(NO_CONNECTIONS), "{head}");
    }
    // It is said of documents alone.
    let file = caller.asks(&get("file", "/nothing.js")).await;
    assert_eq!(header(&file.head.headers, "Connection-Allowlist"), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_command_is_run_and_what_it_refuses_is_an_answer() {
    let asked = Asked::new().await;
    asked.ok("overview", &json!({})).await;
    let refused = Request::call("session_reachable", json!({ "id": 1 }).to_string());
    let refused = asked.ask(&refused).await;
    assert_eq!(refused.status, 422, "{}", error(&refused));
    assert_ne!(error(&refused), "");
    let no_json = asked.ask(&Request::call("overview", "{")).await;
    assert_eq!(no_json.status, 400);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_press_is_done_once_and_can_be_asked_after() {
    let asked = Asked::new().await;
    let named = |key: &str| press(&asked.desk, key);
    let view = |key: &str| {
        let document = json!({ "document": DOCUMENT }).to_string();
        Request::call("view_put", document).with_press(named(key))
    };
    let first = asked.ask(&view("pressed-by-a-thumb")).await;
    assert_eq!(first.status, 200);
    assert_eq!(asked.ask(&view("pressed-by-a-thumb")).await, first);

    let done = asked.link.came_of(&named("pressed-by-a-thumb")).await;
    let done = done.expect("an answer");
    let answer = serde_json::from_slice(&first.body).expect("JSON");
    let status = 200;
    assert_eq!(done, swarmed_phone::CameOf::Done { status, answer });
    // One that never came is void from then on.
    let never = asked.link.came_of(&named("lost-on-the-way-here")).await;
    assert_eq!(never, Ok(swarmed_phone::CameOf::NotDone));
    let late = asked.ask(&view("lost-on-the-way-here")).await;
    assert_eq!(late.status, 409);
}

/// By iroh a phone is known by its key alone. Whatever a page's own request says of who asks is no
/// phone's word, and is refused before the path is looked at.
#[tokio::test(flavor = "multi_thread")]
async fn an_origin_a_cookie_and_a_token_are_refused_at_every_door_in_any_letters() {
    let asked = Asked::new().await;
    let caller = asked.raw().await;
    let names = [
        "Origin",
        "ORIGIN",
        "cookie",
        "Cookie",
        "authorization",
        "aUTHORIZATION",
        " Cookie ",
    ];
    let doors = [
        get("file", "/"),
        get("view", "/"),
        get("call", "/api"),
        get("call", "/api/events"),
        get("push", "/"),
        get("no such door", "/"),
    ];
    let with = |mut head: Value, name: &str| {
        head["headers"] = json!({ name: PAGE_ADDRESS });
        head
    };
    let each = names
        .iter()
        .flat_map(|name| doors.clone().map(|head| with(head, name)));
    for head in each {
        let refused = caller.asks(&head).await;
        assert_eq!(refused.head.status, 403, "{head}");
        assert_ne!(refused.error(), "");
    }
    // Any other says nothing, and changes nothing.
    let mut head = get("file", "/");
    head["headers"] = json!({ "Accept": "*/*", "X-Origin": "a", "Cookies": "b" });
    assert_eq!(caller.asks(&head).await.head.status, 200);
}

/// All that a command could have changed: the sessions and tasks as `token` reads them, how many
/// documents are handed out, and the settings' files.
fn stands(served: &Served, token: &str) -> (Value, usize, Vec<(std::path::PathBuf, Vec<u8>)>) {
    let entries = std::fs::read_dir(served.repo.with_file_name("data")).expect("reads");
    let files = entries.map(|entry| entry.expect("an entry").path());
    let settings = files.filter(|file| file.extension().is_some_and(|end| end == "toml"));
    let mut written: Vec<_> = settings
        .map(|file| (file.clone(), std::fs::read(file).expect("reads")))
        .collect();
    written.sort();
    let overview = served.ok(token, "overview", json!({}));
    (overview, served.desk.documents().count(), written)
}

#[test]
fn no_path_at_the_doors_to_files_and_documents_leads_to_a_command() {
    let served = served();
    let browser = served.paired();
    let session = served.session_in(&browser, "one");
    served.view_put(&browser, DOCUMENT);
    let phone = served.phone();
    let before = stands(&served, &browser);
    // What the commands that put away, close, rename and hand out documents need.
    let arguments = json!({
        "project": "demo", "name": "one", "id": session, "title": "Another", "document": DOCUMENT,
    });
    let of_api = ["/api", "/api/events", "/api/press", "/api/pair"].map(str::to_owned);
    let names = SERVED.iter().chain(SHELL).map(|command| command.name);
    let calls = names.flat_map(|name| [format!("/api/call/{name}"), format!("/{name}")]);
    let doors = [Door::File, Door::View];
    let each = calls
        .chain(of_api)
        .flat_map(|path| doors.map(|door| (door, path.clone())));
    for (door, path) in each {
        for (method, status) in [(Method::Get, 404), (Method::Post, 405)] {
            let request = Request::new(door, method, &path).with_body(arguments.to_string());
            let answer = served.phone_asks(&request);
            assert_eq!(answer.status, status, "{method:?} {path} at {door:?}");
            assert_ne!(answer.error(), "");
        }
    }
    assert_eq!(stands(&served, &browser), before);

    // The same at the door that does lead to them: it was no fault of the arguments.
    let renamed = served.call(&phone, "session_rename", &arguments);
    assert_eq!(renamed.status, 200, "{renamed:?}");
    assert_ne!(stands(&served, &browser), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_there_is_not_is_refused_alone_and_in_words() {
    let asked = Asked::new().await;
    let caller = asked.raw().await;
    let head = |door: &str, method: &str, path: &str| json!({ "door": door, "method": method, "path": path, "length": 0 });
    for (head, status) in [
        (head("shell", "GET", "/"), 404),
        (head("file", "GET", "/nothing.js"), 404),
        (head("file", "GET", "/../settings.toml"), 404),
        (head("file", "HEAD", "/"), 405),
        (head("view", "GET", "/"), 404),
        (head("view", "GET", ""), 404),
        (head("view", "DELETE", "/"), 405),
        (head("call", "GET", "/"), 404),
        (head("call", "GET", "/api/"), 404),
        (head("call", "POST", "/api"), 404),
        (head("call", "GET", "/api/call/overview"), 404),
        (head("call", "POST", "/api/call/"), 404),
        (head("call", "POST", "/api/call/no_such_command"), 404),
        (head("call", "PUT", "/api/call/overview"), 405),
        (head("call", "GET", "/api/pair"), 404),
        (head("call", "POST", "/api/pair"), 404),
        (head("call", "POST", "/api/press"), 400),
    ] {
        let refused = caller.asks(&head).await;
        assert_eq!(refused.head.status, status, "{head}");
        assert_ne!(refused.error(), "", "{head}");
        let kept = header(&refused.head.headers, "Cache-Control");
        assert_eq!(kept, Some("no-store"));
    }
    // None of a shell, and none that is done on the Mac alone, by the words for a phone.
    let shells = SHELL.iter().map(|command| command.name);
    for name in shells.chain(NOT_SERVED.iter().copied()) {
        let answer = asked.ask(&Request::call(name, "{}")).await;
        assert_eq!(answer.status, 404, "{name}");
        assert!(error(&answer).contains("only on the Mac"), "{name}");
    }
    assert_eq!(caller.asks(&get("call", "/api")).await.head.status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_head_that_cannot_be_read_costs_its_own_stream_and_nothing_is_run() {
    let asked = Asked::new().await;
    let caller = asked.raw().await;
    let body = json!({ "document": DOCUMENT }).to_string();
    let good: Press = press(&asked.desk, "a-key-that-is-long-enough");
    let head = |press: Value| {
        let mut head = pressed("view_put", body.len(), &good);
        head["press"] = press;
        head
    };
    for unsound in [
        json!({ "key": good.key }),
        json!("a key"),
        json!({}),
        json!(7),
    ] {
        let refused = caller
            .asks_with(&head(unsound.clone()), body.as_bytes())
            .await;
        assert_eq!(refused.head.status, 400, "{unsound}");
        assert_ne!(refused.error(), "");
    }
    // One that is read and whose key no host takes.
    let short = json!({ "key": "short", "run": good.run });
    let refused = caller.asks_with(&head(short), body.as_bytes()).await;
    assert_eq!(refused.head.status, 400);

    let too_long = u32::try_from(frame::REQUEST_HEAD + 1).expect("a length");
    let no_heads = [
        framed(&json!("no head")),
        framed(&json!({ "door": "file" })),
        b"\0\0\0\x04{\"do".to_vec(),
        too_long.to_be_bytes().to_vec(),
    ];
    for bytes in no_heads {
        let mut exchange = caller.stream().await;
        exchange.says(&bytes).await;
        assert_eq!(exchange.answer().await.head.status, 400, "{bytes:?}");
    }
    // The key was not used up, and the connection is as it was.
    let done = caller.asks_with(&head(json!(good)), body.as_bytes()).await;
    assert_eq!(done.head.status, 200);
}
