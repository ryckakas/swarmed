//! What stays on the Mac never reaches the wire: Claude Code's screens while `remote_shell` is
//! off, as the server starts, in what `session_events` answers and in the event stream (whole
//! with it on: `shell.rs`), whether the whole history is asked for or only what waits, and an
//! environment's variable values and the relays the user names, always.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{Value, json};
use swarmed_core::{Core, Environment};

use super::client::{Asked, Next};
use super::served;

/// The server's commands.
const TABLE_RS: &str = include_str!("../table.rs");

/// What the scripted agent's screens hold, which the Mac shows and no browser elsewhere is sent.
const ON_THE_SCREEN: &str = "Scripted";

#[test]
fn a_screen_reaches_a_browser_by_its_name_alone_both_ways() {
    let served = served();
    let token = served.paired();
    let (_, mut lines) = Asked::new("GET", "/api/events")
        .token(&token)
        .stream(served.address);
    let id = served.session_in(&token, "one");
    served.ok(
        &token,
        "session_send",
        json!({ "id": id, "text": "/usage" }),
    );

    let mut heard = Vec::new();
    let screen = loop {
        let Next::Line(line) = lines.next_said(Duration::from_secs(10)) else {
            panic!("the screen never came: {heard:?}");
        };
        heard.push(line.to_string());
        if line["session"]["event"]["type"] == "screen" {
            break line["session"]["event"].clone();
        }
    };
    assert_blank(&screen);
    assert!(
        heard.iter().all(|line| !line.contains(ON_THE_SCREEN)),
        "{heard:?}"
    );

    let mut history = served.ok(&token, "session_events", json!({ "id": id }));
    // How far the read went is passed on as it is.
    assert!(history["upto"].as_i64() > Some(0), "{history}");
    let events = history["events"].take();
    let screens: Vec<&Value> = events
        .as_array()
        .expect("a list")
        .iter()
        .filter(|event| event["type"] == "screen")
        .collect();
    assert_eq!(screens.len(), 1, "{events}");
    assert_blank(screens[0]);
    assert!(!events.to_string().contains(ON_THE_SCREEN), "{events}");
    // The Mac has it whole.
    let kept = served
        .core
        .session_events(id.as_i64().expect("an id"))
        .expect("events");
    let kept = serde_json::to_string(&kept).expect("JSON");
    assert!(kept.contains(ON_THE_SCREEN), "{kept}");
}

#[test]
fn a_browser_reads_what_waits_alone_and_nothing_of_a_screen_before_it() {
    let served = served();
    let token = served.paired();
    let id = served.session_in(&token, "one");
    let send = |text: &str| {
        served.ok(&token, "session_send", json!({ "id": id, "text": text }));
    };
    send("/usage");
    served.wait_for_event(&token, &id, "screen");
    send("run: ls");
    let request = served.wait_for_event(&token, &id, "permission_request");

    let read = |waiting: Value| {
        let asked = json!({ "id": id, "waiting": waiting });
        served.ok(&token, "session_events", asked)
    };
    let whole = served.ok(&token, "session_events", json!({ "id": id }));
    assert_eq!(read(json!(false)), whole);
    assert_eq!(read(json!(null)), whole);
    let waiting = read(json!(true));
    assert_eq!(
        waiting,
        json!({ "events": [request], "upto": whole["upto"] })
    );
}

/// No event that waits is a screen, so no answer could show one left whole. The entry itself is
/// held to its one way out: whatever is read of a history, it leaves through what blanks it.
#[test]
fn whatever_is_read_of_a_history_leaves_through_what_blanks_its_screens() {
    let entries = TABLE_RS.lines();
    let entries: Vec<&str> = entries
        .filter(|line| line.contains("name: \"session_events\""))
        .collect();
    let [entry] = entries[..] else {
        panic!("not one entry: {entries:?}");
    };
    let (read, then) = entry
        .split_once(".map(")
        .expect("what is read is passed on");
    assert!(
        read.contains("a.waiting") && read.matches("core.").count() == 1,
        "{entry}"
    );
    assert!(
        then.starts_with("|history| kept::history_passed(history, shell))"),
        "{entry}"
    );
}

/// `screen` says which screen was shown, and nothing that was on it.
pub(super) fn assert_blank(screen: &Value) {
    assert_eq!(
        (&screen["command"], &screen["title"]),
        (&json!("usage"), &json!("Usage"))
    );
    assert_eq!(
        (&screen["note"], &screen["sections"]),
        (&json!(""), &json!([]))
    );
}

#[test]
fn an_environment_reaches_a_browser_with_its_variables_named_and_their_values_empty() {
    let served = served();
    let token = served.paired();
    let staging = Environment {
        setup: "make setup".to_owned(),
        env: BTreeMap::from([
            ("GREETING".to_owned(), "kept on the Mac".to_owned()),
            ("REGION".to_owned(), "eu-north".to_owned()),
        ]),
        ..Environment::default()
    };
    served
        .core
        .environment_save("demo", "staging", &staging)
        .expect("saves");
    let environments = served.ok(&token, "environments", json!({ "project": "demo" }));
    let env = &environments["staging"]["env"];
    assert_eq!(
        env,
        &json!({ "GREETING": "", "REGION": "" }),
        "{environments}"
    );
    assert_eq!(environments["staging"]["setup"], "make setup");
    let said = environments.to_string();
    assert!(
        !said.contains("kept on the Mac") && !said.contains("eu-north"),
        "{said}"
    );
}

/// What the user may have written for the relays: ones that are used, ones that are left out, and
/// what is no list. Wherever a password is, it is `hunter2`.
pub(super) const RELAYS: [&str; 5] = [
    r#"["https://relay.example"]"#,
    r#"["https://relay.example", "https://me:hunter2@relay.example", 7]"#,
    r#"["https://me:hunter2@relay.example"]"#,
    r#""https://me:hunter2@relay.example""#,
    r#"{ at = "https://me:hunter2@relay.example" }"#,
];

/// Has `written` as the relays in the settings of `core`, where paired devices may reach it.
///
/// Put in place whole, as the core saves them: a host that looks at a file which is only emptied yet
/// takes it for the user's no, and sends its phones away.
pub(super) fn write_relays(core: &Core, written: &str) {
    let settings =
        format!("remote_access = true\nremote_phone = true\nremote_relays = {written}\n");
    let kept = core.paths().settings();
    let new = kept.with_extension("new");
    std::fs::write(&new, settings).expect("writes");
    std::fs::rename(new, kept).expect("puts them in place");
}

/// `answered`, the settings a paired device was given, are those of `core` without the relays,
/// which are among them there.
pub(super) fn assert_without_relays(answered: &Value, core: &Core) {
    let mut kept = serde_json::to_value(core.settings().expect("settings")).expect("JSON");
    let relays = kept.as_object_mut().expect("an object");
    let relays = relays.remove("remote_relays").expect("are there");
    assert!(relays.to_string().contains("relay.example"), "{relays}");
    assert_eq!(*answered, kept);
    assert!(!answered.to_string().contains("relay"), "{answered}");
}

#[test]
fn the_settings_reach_a_browser_without_the_relays_whatever_the_user_wrote() {
    let served = served();
    let token = served.paired();
    for written in RELAYS {
        write_relays(&served.core, written);
        let settings = served.ok(&token, "settings", json!({}));
        assert_without_relays(&settings, &served.core);
        // What cannot be used is said, and no password with it.
        let problems = served.ok(&token, "config_problems", json!({})).to_string();
        assert!(!problems.contains("hunter2"), "{problems}");
    }
}

/// Whichever command reads the settings for a paired device, they leave through what takes the
/// relays out.
#[test]
fn whatever_is_served_of_the_settings_leaves_without_the_relays() {
    let read = TABLE_RS.matches("core.settings()").count();
    let filtered = TABLE_RS
        .matches("core.settings().map(kept::settings_passed)")
        .count();
    assert_ne!(read, 0);
    assert_eq!(read, filtered);
}
