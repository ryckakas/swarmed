//! Every command served, called over HTTP with the arguments `tauri.ts` sends, as the app's
//! tests call them over IPC. A command the core refuses for what the test asks (a question
//! nobody holds) is still called with every argument: a name `tauri.ts` sends that the server
//! does not take is `400`, never the core's `422`.

use serde_json::{Value, json};

use super::{Served, served};
use crate::table::SERVED;

#[test]
fn every_served_command_answers_over_http_with_the_arguments_tauri_ts_sends() {
    let served = served();
    let token = served.paired();
    reads(&served, &token);
    reads_of_a_project(&served, &token);
    let id = served.session_in(&token, "one");
    reads_of_a_session(&served, &token, &id);
    answers(&served, &token, &id);
    queued(&served, &token, &id);
    questions(&served, &token, &id);
    started(&served, &token);
    shown(&served, &token);

    let called = served.called.lock().expect("the list of calls").clone();
    let every: std::collections::BTreeSet<String> = SERVED
        .iter()
        .map(|command| command.name.to_owned())
        .collect();
    let missed: Vec<_> = every.difference(&called).collect();
    assert!(missed.is_empty(), "never called over HTTP: {missed:?}");
}

/// What the window reads as it starts and as the user looks around.
fn reads(served: &Served, token: &str) {
    let overview = served.ok(token, "overview", json!({}));
    assert_eq!(overview[0]["name"], "demo");
    assert_eq!(served.ok(token, "agents", json!({}))[0]["id"], "claude");
    assert!(
        served
            .ok(token, "roles", json!({}))
            .as_array()
            .is_some_and(|roles| !roles.is_empty())
    );
    assert!(served.ok(token, "accounts", json!({})).is_array());
    assert_eq!(
        served.ok(token, "settings", json!({}))["remote_access"],
        false
    );
    assert_eq!(served.ok(token, "config_problems", json!({})), json!([]));
    assert!(served.ok(token, "custom_layout", json!({})).is_object());
    assert!(served.ok(token, "stylesheet", json!({})).is_object());
    assert!(served.ok(token, "terminal_config", json!({})).is_object());
    assert!(served.ok(token, "templates", json!({})).is_array());
    assert!(served.ok(token, "account_usages", json!({})).is_array());
}

/// What the window reads of a project, and what is found across them.
fn reads_of_a_project(served: &Served, token: &str) {
    let demo = json!({ "project": "demo" });
    assert_eq!(
        served.ok(token, "account_default", demo.clone()),
        json!(null)
    );
    let effort = json!({ "agent": "claude", "model": null });
    served.ok(token, "effort_default", effort);
    assert!(served.ok(token, "agent_setups", json!({})).is_array());
    assert!(served.ok(token, "environments", demo.clone()).is_object());
    assert_eq!(
        served.ok(token, "environment_default", demo.clone()),
        json!(null)
    );
    let choices = served.ok(token, "branch_choices", demo.clone());
    assert_eq!(choices["base"], "main");
    assert!(served.ok(token, "project_reachable", demo).is_array());
    let commands = served.ok(token, "slash_commands", json!({ "id": null }));
    assert!(
        commands
            .as_array()
            .is_some_and(|commands| !commands.is_empty())
    );
    assert!(
        served
            .ok(token, "sessions_search", json!({ "query": "hello" }))
            .is_array()
    );
    assert!(
        served
            .ok(token, "find", json!({ "words": "hello" }))
            .is_array()
    );
}

/// What the window reads of a session and its task.
fn reads_of_a_session(served: &Served, token: &str, id: &Value) {
    let one = json!({ "project": "demo", "name": "one" });
    assert!(served.ok(token, "task_setup_log", one)["text"].is_string());
    let closed = json!({ "project": "demo", "task": "one" });
    assert_eq!(served.ok(token, "sessions_closed", closed), json!([]));
    assert_eq!(
        served.ok(token, "session_events", json!({ "id": id })),
        json!([])
    );
    assert_eq!(
        served.ok(token, "session_queue", json!({ "id": id })),
        json!([])
    );
    assert!(
        served
            .ok(token, "session_reachable", json!({ "id": id }))
            .is_array()
    );
    assert_eq!(
        served.ok(token, "status_line", json!({ "id": id })),
        json!(null)
    );
    let descendants = json!({ "id": id, "closed": false });
    assert_eq!(
        served.ok(token, "session_descendants", descendants),
        json!([])
    );
    assert!(
        served
            .ok(token, "slash_commands", json!({ "id": id }))
            .is_array()
    );
}

/// Sending, allowing, denying, stopping, and how the session runs.
fn answers(served: &Served, token: &str, id: &Value) {
    let sent = json!({
        "id": id, "text": "run: ls", "files": [], "sessions": [], "github": [], "elements": [],
    });
    served.ok(token, "session_send", sent);
    let request = served.wait_for_event(token, id, "permission_request");
    let allow = json!({ "id": id, "requestId": request["request_id"] });
    assert_eq!(served.ok(token, "session_allow", allow), json!(null));
    assert_eq!(
        served.wait_for_event(token, id, "tool_result")["is_error"],
        false
    );
    served.wait_for_event(token, id, "turn_done");
    assert_eq!(
        served.ok(token, "session_mark_read", json!({ "id": id })),
        json!(null)
    );

    let request = asked_anew(served, token, id);
    let deny = json!({ "id": id, "requestId": request["request_id"], "reason": "no" });
    served.ok(token, "session_deny", deny);
    served.wait_for(token, id, |e| {
        e["type"] == "tool_result" && e["is_error"] == true
    });

    let how = json!({
        "model": "opus", "supervision": "ask", "effort": "high", "fast": false,
        "compact_window": null,
    });
    let changed = served.ok(token, "session_configure", json!({ "id": id, "how": how }));
    assert_eq!(changed["model"], "opus");
    served.ok(token, "session_send", json!({ "id": id, "text": "slow" }));
    served.wait_for(token, id, |e| {
        e["type"] == "user_message" && e["text"] == "slow"
    });
    assert_eq!(
        served.ok(token, "session_interrupt", json!({ "id": id })),
        json!(null)
    );
    served.wait_for(token, id, |e| {
        e["type"] == "turn_done" && e["is_error"] == true
    });
}

/// The queue: waiting messages changed, held, let go, sent now, told now.
fn queued(served: &Served, token: &str, id: &Value) {
    let request = asked_anew(served, token, id);
    let queue = served.ok(
        token,
        "session_enqueue",
        json!({ "id": id, "text": "then", "files": [] }),
    );
    assert_eq!(queue[0]["text"], "then");
    let edit = json!({ "id": id, "message": queue[0]["id"], "text": "next", "files": [] });
    assert_eq!(
        served.ok(token, "session_queue_edit", edit)[0]["text"],
        "next"
    );
    let held = json!({ "id": id, "message": queue[0]["id"] });
    assert_eq!(
        served.ok(token, "session_queue_hold", held.clone()),
        json!(true)
    );
    assert_eq!(served.ok(token, "session_queue_let_go", held), json!(null));
    let allow = json!({ "id": id, "requestId": request["request_id"] });
    served.ok(token, "session_allow", allow);
    served.wait_for_end_of(token, id, "echo: next");
    // With nothing waiting, sending the next one is not an error.
    served.ok(token, "session_send_queued", json!({ "id": id }));

    served.ok(token, "session_send", json!({ "id": id, "text": "slow" }));
    let queue = served.ok(token, "session_enqueue", json!({ "id": id, "text": "now" }));
    let now = json!({ "id": id, "message": queue[0]["id"] });
    served.ok(token, "session_send_now", now);
    served.wait_for_end_of(token, id, "echo: now");

    served.ok(token, "session_send", json!({ "id": id, "text": "slow" }));
    let typed = json!({ "id": id, "text": "typed", "files": [] });
    served.ok(token, "session_message_now", typed);
    served.wait_for_end_of(token, id, "echo: typed");

    let request = asked_anew(served, token, id);
    let queue = served.ok(
        token,
        "session_enqueue",
        json!({ "id": id, "text": "a hint" }),
    );
    let told = json!({ "id": id, "message": queue[0]["id"] });
    assert_eq!(served.ok(token, "session_tell_now", told), json!(null));
    let allow = json!({ "id": id, "requestId": request["request_id"] });
    served.ok(token, "session_allow", allow);
    served.wait_for_end_of(token, id, "heard: a hint");
}

/// Sends `run: ls` to session `id` and waits for the permission request it brings, a new one.
fn asked_anew(served: &Served, token: &str, id: &Value) -> Value {
    let events = served.ok(token, "session_events", json!({ "id": id }));
    let seen = events.as_array().map_or(0, Vec::len);
    served.ok(
        token,
        "session_send",
        json!({ "id": id, "text": "run: ls" }),
    );
    served.wait_for_after(token, id, seen, |e| e["type"] == "permission_request")
}

/// Questions of the agent, of its own commands, of a proposal and of the task's browser.
fn questions(served: &Served, token: &str, id: &Value) {
    served.ok(token, "session_send", json!({ "id": id, "text": "/model" }));
    let asked = served.wait_for_event(token, id, "command_asked");
    let question = asked["questions"][0]["question"]
        .as_str()
        .expect("a question");
    let answer =
        json!({ "id": id, "requestId": asked["request_id"], "answers": { question: "opus" } });
    served.ok(token, "session_command_answer", answer);
    let answered = served.wait_for_event(token, id, "command_answered");
    assert_eq!(answered["said"], "This session's model is now opus.");

    let request = asked_anew(served, token, id);
    let answers = json!({ "Which one?": "The second" });
    let answer = json!({ "id": id, "requestId": request["request_id"], "answers": answers });
    assert_eq!(served.ok(token, "session_answer", answer), json!(null));
    let said = r#"answered: {"Which one?": "The second"}"#;
    served.wait_for(token, id, |e| {
        e["type"] == "tool_result" && e["content"] == said
    });
    let gone = json!({ "requestId": "config-0-0", "accepted": true });
    served.refused(token, "config_answer", gone);
    let site = json!({ "sessionId": 999, "requestId": "site-1-2-3-1", "choice": "once" });
    let said = served.refused(token, "browser_site_answer", site);
    assert!(said.contains("no longer waits"), "{said}");
}

/// A task started from a prompt, its setup run again, stopped and gone past, and a name asked.
fn started(served: &Served, token: &str) {
    let asked =
        json!({ "project": "demo", "prompt": "fix the login", "agent": null, "account": null });
    assert_eq!(served.ok(token, "task_name_for", asked), json!(null));
    let start = json!({
        "branch": null, "environment": null, "agent": null, "role": null,
        "how": { "model": null, "supervision": "auto", "effort": null, "fast": false },
        "title": "Fix the login", "prompt": "fix the login", "files": [], "images": [],
        "sessions": [], "github": [],
    });
    let started = served.ok(
        token,
        "task_start",
        json!({ "project": "demo", "name": "login", "start": start }),
    );
    assert_eq!(started["task"]["name"], "login");
    assert_eq!(started["session"]["title"], "Fix the login");
    let target = json!({ "project": "demo", "name": "login" });
    served.ok(token, "task_setup_stop", target.clone());
    assert_eq!(
        served.ok(token, "task_setup", target.clone())["setup"],
        "ok"
    );
    let said = served.refused(token, "task_start_anyway", target);
    assert_eq!(said, "nothing of `login`'s sessions waits for its setup");
}

/// The bytes a PNG begins with, in base64: an image as far as the core looks.
const PNG: &str = "iVBORw0KGgo=";

/// Views, an MCP app and its tool calls, and images pasted and shown, in a session of their own.
fn shown(served: &Served, token: &str) {
    let id = served.session_in(token, "two");
    let view = served.ok(token, "view_put", json!({ "document": "<p>hi</p>" }));
    assert_eq!(view.as_str().map(str::len), Some(32), "{view}");
    let root = served.ok(token, "attachments_root", json!({}));
    assert_eq!(root, json!(served.core.attachments_root()));

    let kept = served.ok(
        token,
        "session_images_keep",
        json!({ "id": id, "images": [PNG] }),
    );
    let path = &kept[0];
    let folder = served.core.attachments_root().join(id.to_string());
    assert_eq!(path, &json!(folder.join("pasted-1.png")));
    let image = served.ok(token, "session_image", json!({ "id": id, "path": path }));
    assert_eq!(image, json!(format!("data:image/png;base64,{PNG}")));

    served.ok(token, "session_send", json!({ "id": id, "text": "app" }));
    let app = served.wait_for_event(token, &id, "app");
    let csp = json!({ "connect": [], "resources": [], "frames": [], "base_uris": [] });
    let put = json!({ "id": id, "toolUseId": "tool-app", "document": app["document"], "csp": csp });
    let shown = served.ok(token, "app_put", put);
    assert_eq!(shown["id"].as_str().map(str::len), Some(32), "{shown}");
    let call =
        json!({ "id": id, "toolUseId": "tool-app", "tool": "refresh", "arguments": { "page": 2 } });
    let called = served.ok(token, "session_app_call", call);
    assert_eq!(called["structuredContent"], json!({ "page": 2 }));
    let refused =
        json!({ "id": id, "toolUseId": "tool-app", "tool": "drop_tables", "arguments": {} });
    assert_eq!(
        served.refused(token, "session_app_call", refused),
        "this app may not call the tool `drop_tables`"
    );
}

#[test]
fn a_name_the_server_does_not_take_is_said_and_runs_nothing() {
    let served = served();
    let token = served.paired();
    let answer = served.call(
        &token,
        "session_send",
        &json!({ "session": 1, "words": "hi" }),
    );
    assert_eq!(answer.status, 400, "{answer:?}");
    assert!(answer.error().contains("missing field `id`"), "{answer:?}");
    let answer = served.call(&token, "overview", &json!([1, 2]));
    assert_eq!(answer.status, 400, "{answer:?}");
}
