//! What a paired browser is given: the UI under its policy, what is served, the events as they
//! happen, and the commands whose order matters in their order.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::client::{Asked, Next};
use super::{INDEX, served};
use crate::ordered::Ordered;
use crate::server::ui_policy;
use crate::table::{Refusal, SERVED};

#[test]
fn the_ui_comes_under_its_policy_and_says_what_it_is() {
    let served = served();
    let page = served.send(&Asked::new("GET", "/"));
    assert_eq!(page.status, 200);
    assert_eq!(page.body, INDEX.as_bytes());
    assert_eq!(page.header("Content-Type"), Some("text/html"));
    // Frames only from the views port, at the name the page was reached by.
    let policy = ui_policy(&format!("http://127.0.0.1:{}", served.views.port()));
    assert_eq!(
        page.header("Content-Security-Policy"),
        Some(policy.as_str())
    );
    assert_eq!(page.header("X-Content-Type-Options"), Some("nosniff"));
    assert_eq!(page.header("Referrer-Policy"), Some("no-referrer"));
    // Asked again each time, so that after an update no page asks for assets that are gone.
    assert_eq!(page.header("Cache-Control"), Some("no-cache"));
    // Agents write links in it, whose names are not to be looked up while nobody touches them.
    assert_eq!(page.header("X-DNS-Prefetch-Control"), Some("off"));
    let script = served.send(&Asked::new("GET", "/app.js"));
    assert_eq!(script.header("Content-Type"), Some("text/javascript"));
    assert_eq!(
        script.header("Content-Security-Policy"),
        Some(policy.as_str())
    );
    assert_eq!(script.header("Cache-Control"), None);
}

#[test]
fn what_is_served_is_listed_with_whether_it_runs_in_order() {
    let served = served();
    let token = served.paired();
    let listing = served.send(&Asked::new("GET", "/api").token(&token));
    assert_eq!(listing.header("Cache-Control"), Some("no-store"));
    assert_eq!(listing.header("X-Content-Type-Options"), Some("nosniff"));
    assert_eq!(listing.header("Referrer-Policy"), Some("no-referrer"));
    assert_eq!(listing.header("Access-Control-Allow-Origin"), None);
    let listing = listing.json();
    assert_eq!(listing["version"], env!("CARGO_PKG_VERSION"));
    let commands = listing["commands"].as_array().expect("a list");
    assert_eq!(commands.len(), SERVED.len());
    let ordered = |name: &str| {
        let command = commands.iter().find(|command| command["name"] == name);
        command.map(|command| command["ordered"].clone())
    };
    // As the app runs them: a plain command in order, an `async` one or an `async fn` not.
    assert_eq!(ordered("session_enqueue"), Some(json!(true)));
    assert_eq!(ordered("session_allow"), Some(json!(true)));
    assert_eq!(ordered("overview"), Some(json!(false)));
    assert_eq!(ordered("session_send"), Some(json!(false)));
    assert_eq!(ordered("view_put"), Some(json!(true)));
    assert_eq!(ordered("set_settings"), None);
}

#[test]
fn a_session_event_reaches_the_stream_as_it_happens() {
    let served = served();
    let token = served.paired();
    let (answer, mut lines) = Asked::new("GET", "/api/events")
        .token(&token)
        .stream(served.address);
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(answer.header("Content-Type"), Some("application/x-ndjson"));
    assert_eq!(answer.header("Cache-Control"), Some("no-store"));
    let id = served.session_in(&token, "one");
    served.ok(
        &token,
        "session_send",
        json!({ "id": id, "text": "hello there" }),
    );
    let echoed = |line: &Value| {
        line["session"]["session_id"] == id
            && line["session"]["event"]["type"] == "text"
            && line["session"]["event"]["text"] == "echo: hello there"
    };
    let found = std::iter::from_fn(|| match lines.next_said(Duration::from_secs(10)) {
        Next::Line(line) => Some(line),
        Next::Ended | Next::Quiet => None,
    })
    .find(echoed);
    assert!(found.is_some(), "the agent's answer never came");
}

#[test]
fn a_tasks_hook_lines_reach_the_stream() {
    let served = served();
    let token = served.paired();
    let config = served
        .repo
        .with_file_name("data")
        .join("projects")
        .join("demo.toml");
    std::fs::write(&config, "[hooks]\nsetup = \"echo made it\"\n").expect("config");
    let (_, mut lines) = Asked::new("GET", "/api/events")
        .token(&token)
        .stream(served.address);
    served.ok(
        &token,
        "task_new",
        json!({ "project": "demo", "name": "hooked", "branch": null }),
    );
    let hook = json!({ "hook": { "project": "demo", "task": "hooked", "line": "made it" } });
    let found = std::iter::from_fn(|| match lines.next_said(Duration::from_secs(10)) {
        Next::Line(line) => Some(line),
        Next::Ended | Next::Quiet => None,
    })
    .find(|line| *line == hook);
    assert!(found.is_some(), "the hook's line never came");
}

#[test]
fn ordered_calls_take_effect_in_the_order_they_were_sent() {
    let served = served();
    let token = served.paired();
    let id = served.session_in(&token, "one");
    // Held in a turn that asks first, so that what is queued stays queued.
    served.ok(
        &token,
        "session_send",
        json!({ "id": id, "text": "run: ls" }),
    );
    served.wait_for_event(&token, &id, "permission_request");
    let texts: Vec<String> = (1..=12).map(|n| format!("message {n}")).collect();
    for text in &texts {
        served.ok(&token, "session_enqueue", json!({ "id": id, "text": text }));
    }
    let queue = served.ok(&token, "session_queue", json!({ "id": id }));
    let queued: Vec<&str> = queue
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|message| message["text"].as_str())
        .collect();
    assert_eq!(queued, texts);
}

#[test]
fn the_ordered_thread_runs_one_command_at_a_time_in_the_order_handed_over_with_no_runtime() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let ordered = Ordered::start().expect("starts");
    let ran = Arc::new(Mutex::new(Vec::new()));
    let busy = Arc::new(AtomicBool::new(false));
    let answers: Vec<_> = (0..40)
        .map(|n| {
            let (ran, busy) = (Arc::clone(&ran), Arc::clone(&busy));
            ordered.run(
                move || {
                    assert!(!busy.swap(true, Ordering::SeqCst), "two at once");
                    assert!(tokio::runtime::Handle::try_current().is_err());
                    let thread = std::thread::current();
                    assert_eq!(thread.name(), Some("swarmed-serve-ordered"));
                    std::thread::sleep(Duration::from_millis(1));
                    ran.lock().expect("the list").push(n);
                    busy.store(false, Ordering::SeqCst);
                    Ok(json!(n))
                },
                || Refusal::failed("test"),
            )
        })
        .collect();
    // Waited for last first: the order is the order they were handed over in.
    let mut answered = Vec::new();
    for answer in answers.into_iter().rev() {
        answered.push(runtime.block_on(answer).expect("answers"));
    }
    answered.reverse();
    assert_eq!(answered, (0..40).map(|n| json!(n)).collect::<Vec<_>>());
    assert_eq!(*ran.lock().expect("the list"), (0..40).collect::<Vec<_>>());

    // A command that panics fails alone.
    let panicked = runtime.block_on(ordered.run(|| panic!("on purpose"), || Refusal::failed("x")));
    assert_eq!(panicked.expect_err("failed").status, 500);
    let next = runtime.block_on(ordered.run(|| Ok(json!("still here")), || Refusal::failed("y")));
    assert_eq!(next.expect("answers"), json!("still here"));
}
