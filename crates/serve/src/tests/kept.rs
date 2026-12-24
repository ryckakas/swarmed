//! What stays on the Mac never reaches the wire: Claude Code's screens while `remote_shell` is
//! off, as the server starts, in what `session_events` answers and in the event stream (whole
//! with it on: `shell.rs`), and an environment's variable values, always.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{Value, json};
use swarmed_core::Environment;

use super::client::{Asked, Next};
use super::served;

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

/// `screen` says which screen was shown, and nothing that was on it.
fn assert_blank(screen: &Value) {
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
