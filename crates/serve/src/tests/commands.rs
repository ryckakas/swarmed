//! Every command served, and every one served while `remote_shell` is on, called over HTTP
//! with the arguments `tauri.ts` sends, as the app's tests call them over IPC. A command the
//! core refuses for what the test asks (a question nobody holds, no browser to run, no device
//! picked) is still called with every argument: a name `tauri.ts` sends that the server does
//! not take is `400`, never the core's `422`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::client::Answer;
use super::{Served, git, polled, served};
use crate::table::{SERVED, SHELL};

#[test]
fn every_served_command_answers_over_http_with_the_arguments_tauri_ts_sends() {
    every_served_command_answers("HTTP", Served::paired);
}

#[test]
fn every_served_command_answers_over_iroh_with_the_arguments_tauri_ts_sends() {
    every_served_command_answers("iroh", Served::phone);
}

/// Has the device that `comes_in` lets in, by its token, call every one of them `over` its way in.
fn every_served_command_answers(over: &str, comes_in: impl Fn(&Served) -> String) {
    let served = served();
    let token = comes_in(&served);
    reads(&served, &token);
    reads_of_a_project(&served, &token);
    let id = served.session_in(&token, "one");
    reads_of_a_session(&served, &token, &id);
    answers(&served, &token, &id);
    queued(&served, &token, &id);
    questions(&served, &token, &id);
    started(&served, &token);
    tidied(&served, &token);
    changed(&served, &token);
    shown(&served, &token);

    let called = served.called.lock().expect("the list of calls").clone();
    let every: BTreeSet<String> = SERVED
        .iter()
        .map(|command| command.name.to_owned())
        .collect();
    let missed: Vec<_> = every.difference(&called).collect();
    assert!(missed.is_empty(), "never called over {over}: {missed:?}");
}

#[test]
fn every_shell_command_answers_over_http_with_the_arguments_tauri_ts_sends_while_served() {
    let served = served();
    served.shells(true);
    // No browser of the machine's is ever started here: the one named is not there.
    let mut settings = served.core.settings().expect("settings");
    let missing = served.repo.with_file_name("no-chrome");
    settings.browser_program = missing.display().to_string();
    served.core.set_settings(&settings).expect("saves");
    let token = served.paired();
    let id = served.session_in(&token, "one");
    let overview = served.ok(&token, "overview", json!({}));
    let task = overview[0]["tasks"][0]["id"].clone();
    assert_eq!(overview[0]["tasks"][0]["name"], "one");
    terminals(&served, &token, &id);
    browser(&served, &token, &id, &task);
    device(&served, &token, &task);

    let called = served.called.lock().expect("the list of calls").clone();
    let every: BTreeSet<String> = SHELL
        .iter()
        .map(|command| command.name.to_owned())
        .collect();
    let missed: Vec<_> = every.difference(&called).collect();
    assert!(missed.is_empty(), "never called over HTTP: {missed:?}");
}

/// What `command` answers with `arguments`: every one taken, whether the core then ran it
/// (`200`) or refused it for what the test asks (`422`).
fn taken(served: &Served, token: &str, command: &str, arguments: &Value) -> Answer {
    let answer = served.call(token, command, arguments);
    assert!(
        matches!(answer.status, 200 | 422),
        "`{command}`: {answer:?}"
    );
    answer
}

/// The session's terminal, Claude Code opened in one, and an interactive helper's.
fn terminals(served: &Served, token: &str, id: &Value) {
    let size = json!({ "id": id, "cols": 80, "rows": 24 });
    assert_eq!(
        served.ok(token, "terminal_open", size.clone()),
        json!({ "replay": "", "end": 0, "run": 0, "ended": false })
    );
    served.ok(
        token,
        "terminal_write",
        json!({ "id": id, "data": "true\n" }),
    );
    served.ok(token, "terminal_resize", size.clone());
    let mut open = size.clone();
    open["command"] = json!("vim");
    served.ok(token, "claude_terminal_open", open);
    // The scripted agent's Claude Code ends by itself: typed into, it may be gone already.
    taken(
        served,
        token,
        "claude_terminal_write",
        &json!({ "id": id, "data": "q" }),
    );
    taken(served, token, "claude_terminal_resize", &size);
    assert_eq!(
        served.ok(token, "claude_terminal_close", json!({ "id": id })),
        json!(null)
    );
    assert_eq!(
        served.refused(token, "helper_terminal_open", size),
        "that session is no interactive helper"
    );
}

/// The task's browser, which has nothing to run on: what reads says so, and what drives it is
/// refused by the core.
fn browser(served: &Served, token: &str, id: &Value, task: &Value) {
    let setup = served.ok(token, "browser_setup", json!({}));
    let said = (&setup["name"], &setup["chosen"]);
    assert_eq!(said, (&json!(null), &json!(true)), "{setup}");
    let which = json!({ "taskId": task });
    let state = served.ok(token, "browser_state", which.clone());
    assert_eq!(state["running"], false, "{state}");
    served.refused(token, "browser_open", which.clone());
    let viewport = json!({ "width": 640, "height": 480, "scale": 2.0 });
    let held = json!({ "alt": false, "ctrl": false, "meta": false, "shift": false });
    let click = json!({ "kind": "down", "x": 1.5, "y": 2.0, "button": "left", "buttons": 1,
        "click_count": 1, "delta_x": 0.0, "delta_y": 0.0, "modifiers": held });
    let key = json!({ "kind": "down", "key": "a", "code": "KeyA", "key_code": 65,
        "modifiers": held, "repeat": false });
    let tab = |more: Value| {
        let mut arguments = json!({ "taskId": task, "tab": "tab-1" });
        arguments
            .as_object_mut()
            .expect("an object")
            .extend(more.as_object().expect("an object").clone());
        arguments
    };
    for (command, arguments) in [
        (
            "browser_show",
            json!({ "taskId": task, "tab": null, "viewport": viewport }),
        ),
        ("browser_mouse", json!({ "taskId": task, "input": click })),
        ("browser_key", json!({ "taskId": task, "input": key })),
        ("browser_text", json!({ "taskId": task, "text": "pasted" })),
        (
            "browser_go",
            tab(json!({ "go": { "address": "localhost:3000" } })),
        ),
        ("browser_go", tab(json!({ "go": "back" }))),
        (
            "browser_tab_new",
            json!({ "taskId": task, "url": "example.com" }),
        ),
        ("browser_tab_close", tab(json!({}))),
        (
            "browser_dialog",
            tab(json!({ "accept": true, "text": null })),
        ),
        ("browser_console", tab(json!({}))),
        ("browser_pick", json!({ "taskId": task, "sessionId": id })),
        ("browser_pick_end", which.clone()),
        ("browser_hide", which.clone()),
        ("browser_stop", which.clone()),
    ] {
        taken(served, token, command, &arguments);
    }
    let elements = json!({ "id": id, "numbers": [] });
    assert_eq!(served.ok(token, "session_elements", elements), json!([]));
}

/// The task's devices, none picked: the state says so, and the Device pane's emulator does not
/// run.
fn device(served: &Served, token: &str, task: &Value) {
    let android = json!({ "taskId": task, "platform": "android" });
    let state = served.ok(token, "device_state", android.clone());
    let said = (&state["made"], &state["running"]);
    assert_eq!(said, (&json!(false), &json!(false)), "{state}");
    let said = served.refused(token, "device_open", android.clone());
    assert!(said.contains("pick one in Settings"), "{said}");
    taken(served, token, "device_stop", &android);
    let viewport = json!({ "width": 412, "height": 915, "scale": 2.0 });
    let finger = json!({ "id": 0, "x": 0.5, "y": 0.5, "down": true });
    let key = json!({ "key": "GoHome", "down": true });
    let wheel = json!({ "x": 0.5, "y": 0.5, "dx": 0.0, "dy": 0.1 });
    for (command, arguments) in [
        (
            "device_show",
            json!({ "taskId": task, "viewport": viewport }),
        ),
        ("device_touch", json!({ "taskId": task, "input": finger })),
        ("device_key", json!({ "taskId": task, "input": key })),
        ("device_text", json!({ "taskId": task, "text": "hi" })),
        ("device_wheel", json!({ "taskId": task, "input": wheel })),
    ] {
        let said = served.refused(token, command, arguments);
        assert!(said.contains("it does not run"), "{command}: {said}");
    }
    let hidden = served.ok(token, "device_hide", json!({ "taskId": task }));
    assert_eq!(hidden, json!(null));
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
        served.ok(token, "session_events", json!({ "id": id }))["events"].take(),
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
    // An effort changed during a turn stops the agent as that turn ends, and a message sent
    // straight in meanwhile would go with it: the window queues one until then.
    served.wait_for_end_of(token, id, "not allowed");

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
    let events = served.ok(token, "session_events", json!({ "id": id }))["events"].take();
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

/// Task `name` of `demo` with its sessions, as the sidebar reads it.
fn task_named(served: &Served, token: &str, name: &str) -> Value {
    let overview = served.ok(token, "overview", json!({}));
    let tasks = overview[0]["tasks"].as_array().expect("a list of tasks");
    let found = tasks.iter().find(|task| task["name"] == name);
    found
        .unwrap_or_else(|| panic!("no task `{name}`: {overview}"))
        .clone()
}

/// Tidying that can be undone: a session renamed, pinned, snoozed, closed while at work and
/// reopened, and its task put away, with the session of another task that works for it, and brought
/// back.
fn tidied(served: &Served, token: &str) {
    let id = served.session_in(token, "tidy");
    let session = || task_named(served, token, "tidy")["sessions"][0].clone();
    let rename = json!({ "id": id, "title": "Tidy up" });
    assert_eq!(
        served.ok(token, "session_rename", rename)["title"],
        "Tidy up"
    );
    assert_eq!(session()["title"], "Tidy up");
    for pinned in [true, false] {
        let pin = json!({ "id": id, "pinned": pinned });
        assert_eq!(served.ok(token, "session_pin", pin), json!(null));
        assert_eq!(session()["pinned"], pinned);
    }
    // Some day in 2100, and then awake again.
    for until in [json!(4_102_444_800_i64), json!(null)] {
        let snooze = json!({ "id": id, "until": until });
        assert_eq!(served.ok(token, "session_snooze", snooze), json!(null));
        assert_eq!(session()["snoozed_until"], until);
    }
    closed_at_work(served, token, &id);
    put_away(served, token, &id);
}

/// Session `id` of task `tidy` closed in the middle of a turn, which stops its agent, and
/// reopened.
fn closed_at_work(served: &Served, token: &str, id: &Value) {
    let running = |ids: Value| {
        let runs = || task_named(served, token, "tidy")["running"] == ids;
        assert!(polled(|| runs().then_some(())).is_some(), "never {ids}");
    };
    served.ok(token, "session_send", json!({ "id": id, "text": "slow" }));
    running(json!([id]));
    let close = json!({ "id": id, "withWorkers": false });
    assert_eq!(served.ok(token, "session_close", close), json!([id]));
    assert_eq!(
        task_named(served, token, "tidy")["sessions"],
        json!([]),
        "closed, it is in no list"
    );
    let closed = json!({ "project": "demo", "task": "tidy" });
    assert_eq!(served.ok(token, "sessions_closed", closed)[0]["id"], *id);
    let reopened = served.ok(token, "session_reopen", json!({ "id": id }));
    assert_eq!(reopened["id"], *id);
    assert_eq!(task_named(served, token, "tidy")["sessions"][0]["id"], *id);
    running(json!([]));
}

/// Task `tidy` put away with the session of another task that works for its session `id`, and
/// brought back.
fn put_away(served: &Served, token: &str, id: &Value) {
    let worker = served.session_in(token, "tidy-worker");
    let ids = (worker.as_i64().expect("an id"), id.as_i64());
    served
        .core
        .session_set_parent(ids.0, ids.1)
        .expect("works for it");
    let tidy = json!({ "project": "demo", "name": "tidy" });
    let elsewhere = served.ok(token, "task_descendants_elsewhere", tidy.clone());
    assert_eq!(elsewhere[0]["session"]["id"], worker);
    assert_eq!(elsewhere.as_array().map(Vec::len), Some(1));

    let done = json!({ "project": "demo", "name": "tidy", "closeWorkers": true });
    assert_eq!(served.ok(token, "task_done", done), json!([]));
    let task = task_named(served, token, "tidy");
    assert!(task["done_at"].is_i64(), "{task}");
    assert_eq!(
        task_named(served, token, "tidy-worker")["sessions"],
        json!([])
    );
    assert_eq!(served.ok(token, "task_undone", tidy), json!(null));
    assert_eq!(task_named(served, token, "tidy")["done_at"], json!(null));
}

/// What a task has changed and what one turn of its session did: the files, and each one's diff.
fn changed(served: &Served, token: &str) {
    let id = served.session_in(token, "changed");
    let write = json!({ "id": id, "text": "write: notes.txt = first" });
    served.ok(token, "session_send", write);
    served.wait_for_event(token, &id, "turn_done");
    let files = json!([{ "path": "notes.txt", "kind": "added", "added": 1, "removed": 0 }]);

    let task = json!({ "project": "demo", "name": "changed" });
    assert_eq!(served.ok(token, "task_changes", task), files);
    let file = json!({ "project": "demo", "name": "changed", "path": "notes.txt" });
    let whole = served.ok(token, "task_diff", file);

    let turns = served.ok(token, "session_turns", json!({ "id": id }));
    assert_eq!(turns.as_array().map(Vec::len), Some(1), "{turns}");
    let said = (&turns[0]["message"], &turns[0]["words"], &turns[0]["ended"]);
    let words = json!("write: notes.txt = first");
    assert_eq!(said, (&json!(0), &words, &json!(true)));
    let turn = json!({ "id": id, "message": 0 });
    assert_eq!(
        served.ok(token, "session_turn_changes", turn),
        json!({ "files": files, "skipped": [], "ended": true })
    );
    let file = json!({ "id": id, "message": 0, "path": "notes.txt" });
    let of_turn = served.ok(token, "session_turn_diff", file);
    for diff in [whole, of_turn] {
        let text = diff["text"].as_str().expect("a diff");
        assert!(text.contains("\n+++ b/notes.txt\n@@ -0,0 +1"), "{text}");
        assert!(text.ends_with("\n+first\n"), "{text}");
        let said = (&diff["truncated"], &diff["ignored"]);
        assert_eq!(said, (&json!(false), &json!(false)), "{diff}");
    }
}

/// The bytes a PNG begins with, in base64: an image as far as the core looks.
const PNG: &str = "iVBORw0KGgo=";

/// Views, an MCP app and its tool calls, and images pasted and shown, in a session of their own.
fn shown(served: &Served, token: &str) {
    let id = served.session_in(token, "two");
    let view = served.ok(token, "view_put", json!({ "document": "<p>hi</p>" }));
    assert_eq!(view.as_str().map(str::len), Some(32), "{view}");
    let rule = served.ok(token, "view_rule", json!({ "found": "nowhere" }));
    assert_eq!(rule, json!({ "rule": "not_shown" }));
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

/// Has the app in the session `id` call a tool that the user is asked about, answers by `command`, and
/// gives what the app hears then.
fn asked_about(served: &Served, token: &str, id: &Value, command: &str) -> Answer {
    let call =
        json!({ "id": id, "toolUseId": "tool-app", "tool": "clear", "arguments": { "page": 2 } });
    std::thread::scope(|scope| {
        let called = scope.spawn(|| served.call(token, "session_app_call", &call));
        let request = served.wait_for_event(token, id, "permission_request");
        assert_eq!(request["tool_name"], "mcp__demo__clear");
        assert_eq!(request["input"], json!({ "page": 2 }));
        assert!(!called.is_finished(), "it did not wait");
        let answer = json!({ "id": id, "requestId": request["request_id"], "reason": "no" });
        served.ok(token, command, answer);
        called.join().expect("an answer")
    })
}

/// Whichever way in the app's page came.
#[test]
fn a_tool_that_an_app_calls_waits_for_the_user_over_http_and_from_a_phone() {
    let served = served();
    for (name, token) in [("browser", served.paired()), ("phone", served.phone())] {
        let id = served.session_in(&token, name);
        served.ok(&token, "session_send", json!({ "id": id, "text": "app" }));
        served.wait_for_event(&token, &id, "app");
        let refused = asked_about(&served, &token, &id, "session_deny");
        assert_eq!(refused.status, 422, "{refused:?}");
        let said = refused.error();
        assert!(said.contains("the user did not allow it"), "{said}");

        let id = served.session_in(&token, &format!("{name}-again"));
        served.ok(&token, "session_send", json!({ "id": id, "text": "app" }));
        served.wait_for_event(&token, &id, "app");
        let called = asked_about(&served, &token, &id, "session_allow");
        assert_eq!(called.status, 200, "{called:?}");
        assert_eq!(called.json()["structuredContent"], json!({ "page": 2 }));
    }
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

#[test]
fn what_cannot_be_undone_is_never_served() {
    let served = served();
    let token = served.paired();
    let id = served.session_in(&token, "one");
    let task = json!({ "project": "demo", "name": "one", "force": true, "deleteBranch": true });
    for shell in [false, true] {
        served.shells(shell);
        for (command, arguments) in [
            ("session_delete", json!({ "id": id })),
            ("task_remove", task.clone()),
        ] {
            let refused = served.call(&token, command, &arguments);
            assert_eq!(refused.status, 404, "`{command}`: {refused:?}");
            assert!(
                refused.error().contains("done only on the Mac itself"),
                "`{command}`: {refused:?}"
            );
        }
        let kept = task_named(&served, &token, "one");
        assert_eq!(kept["archived"], false, "{kept}");
        assert_eq!(kept["sessions"][0]["id"], id, "{kept}");
    }
}

/// Task `name` of `demo`, whose session's only turn had `work` done in its worktree: the
/// session's id and the worktree.
fn worked_in(
    served: &Served,
    token: &str,
    name: &str,
    work: impl FnOnce(&Path),
) -> (Value, PathBuf) {
    let id = served.session_in(token, name);
    let task = task_named(served, token, name);
    let worktree = PathBuf::from(task["worktree_path"].as_str().expect("a path"));
    served.ok(token, "session_send", json!({ "id": id, "text": "slow" }));
    // Its first words come once the turn's beginning is kept.
    served.wait_for_event(token, &id, "text");
    work(&worktree);
    served.ok(token, "session_interrupt", json!({ "id": id }));
    served.wait_for_event(token, &id, "turn_done");
    (id, worktree)
}

/// The calls that read the diff of `path` in task `name` and in the only turn of its session
/// `id`.
fn diffs_of(name: &str, id: &Value, path: &str) -> [(&'static str, Value); 2] {
    [
        (
            "task_diff",
            json!({ "project": "demo", "name": name, "path": path }),
        ),
        (
            "session_turn_diff",
            json!({ "id": id, "message": 0, "path": path }),
        ),
    ]
}

/// The calls that list what task `name` and the only turn of its session `id` changed.
fn lists_of(name: &str, id: &Value) -> [(&'static str, Value); 3] {
    [
        ("task_changes", json!({ "project": "demo", "name": name })),
        ("session_turns", json!({ "id": id })),
        ("session_turn_changes", json!({ "id": id, "message": 0 })),
    ]
}

#[test]
fn a_diff_of_a_path_that_leaves_the_worktree_is_refused() {
    let served = served();
    let token = served.paired();
    let (id, worktree) = worked_in(&served, &token, "one", |worktree| {
        std::fs::write(worktree.join("notes.txt"), "a\n").expect("writes");
    });
    let beside = worktree.with_file_name("beside.txt");
    std::fs::write(&beside, "beside\n").expect("writes");
    let absolute = worktree.join("notes.txt").display().to_string();
    let out = [
        "../beside.txt",
        "../demo/README.md",
        "src/../../demo/README.md",
        &absolute,
        "",
    ];
    for path in out {
        for (command, arguments) in diffs_of("one", &id, path) {
            assert_eq!(
                served.refused(&token, command, arguments),
                format!("`{path}` is not a path inside the worktree"),
                "`{command}`"
            );
        }
    }
}

#[test]
fn a_diff_through_a_link_out_of_the_worktree_gives_nothing_of_the_file_outside() {
    let served = served();
    let token = served.paired();
    // A folder the base tracks, which the branch replaces by a link, and a link of its own.
    std::fs::create_dir(served.repo.join("docs")).expect("a folder");
    std::fs::write(served.repo.join("docs/guide.txt"), "ours\n").expect("writes");
    git(&served.repo, &["add", "docs"]);
    git(&served.repo, &["commit", "--quiet", "-m", "docs"]);
    let outside = served.repo.with_file_name("outside");
    std::fs::create_dir(&outside).expect("a folder");
    std::fs::write(outside.join("guide.txt"), "theirs\n").expect("writes");
    let (id, _) = worked_in(&served, &token, "one", |worktree| {
        std::fs::remove_dir_all(worktree.join("docs")).expect("removes");
        for link in ["docs", "elsewhere"] {
            std::os::unix::fs::symlink(&outside, worktree.join(link)).expect("links");
        }
    });

    let changes = served.ok(
        &token,
        "task_changes",
        json!({ "project": "demo", "name": "one" }),
    );
    let paths: Vec<_> = (changes.as_array().expect("a list").iter())
        .map(|file| (file["path"].as_str(), file["kind"].as_str()))
        .collect();
    let links = [
        (Some("docs"), Some("added")),
        (Some("docs/guide.txt"), Some("deleted")),
        (Some("elsewhere"), Some("added")),
    ];
    assert_eq!(paths, links);
    for link in ["docs", "elsewhere"] {
        for (command, arguments) in diffs_of("one", &id, link) {
            let diff = served.ok(&token, command, arguments);
            let text = diff["text"].as_str().expect("a diff");
            let target = format!("+{}\n", outside.display());
            assert!(text.contains(&target), "`{command}` of {link}: {text}");
        }
    }
    let through = ["docs", "docs/guide.txt", "elsewhere", "elsewhere/guide.txt"];
    let diffs = through.map(|path| diffs_of("one", &id, path));
    let every = lists_of("one", &id).into_iter();
    for (command, arguments) in every.chain(diffs.into_iter().flatten()) {
        let answer = taken(&served, &token, command, &arguments);
        let said = String::from_utf8_lossy(&answer.body);
        assert!(
            !said.contains("theirs"),
            "`{command}` with {arguments}: {said}"
        );
    }
    // What the folder held in the repository is still read as deleted.
    for (command, arguments) in diffs_of("one", &id, "docs/guide.txt") {
        let diff = served.ok(&token, command, arguments);
        let text = diff["text"].as_str().expect("a diff");
        assert!(text.trim_end().ends_with("\n-ours"), "`{command}`: {text}");
    }
}

#[test]
fn a_file_git_ignores_is_in_nothing_a_tasks_changes_answer() {
    let served = served();
    let token = served.paired();
    std::fs::write(served.repo.join(".gitignore"), ".env\n").expect("writes");
    git(&served.repo, &["add", ".gitignore"]);
    git(&served.repo, &["commit", "--quiet", "-m", "ignore"]);
    let (id, _) = worked_in(&served, &token, "one", |worktree| {
        std::fs::write(worktree.join(".env"), "NAME=made-up-value\n").expect("writes");
        std::fs::write(worktree.join("notes.txt"), "a\n").expect("writes");
    });

    for (command, arguments) in lists_of("one", &id) {
        let answer = served.ok(&token, command, arguments).to_string();
        assert!(!answer.contains(".env"), "`{command}`: {answer}");
    }
    let changes = served.ok(
        &token,
        "session_turn_changes",
        json!({ "id": id, "message": 0 }),
    );
    assert_eq!(changes["files"][0]["path"], "notes.txt", "{changes}");
    // Asked for by its name, there is nothing of it either.
    for (command, arguments) in diffs_of("one", &id, ".env") {
        let nothing = json!({ "text": "", "truncated": false, "ignored": true });
        assert_eq!(
            served.ok(&token, command, arguments),
            nothing,
            "`{command}`"
        );
    }
}

#[test]
fn whole_files_pictures_and_who_wrote_a_line_are_never_served() {
    let served = served();
    let token = served.paired();
    let (id, worktree) = worked_in(&served, &token, "one", |worktree| {
        std::fs::write(worktree.join("notes.txt"), "a\n").expect("writes");
    });
    let file = json!({ "project": "demo", "name": "one", "path": "notes.txt" });
    let mut version = file.clone();
    version["side"] = json!("new");
    let of_turn = json!({ "id": id, "message": 0, "path": "notes.txt", "side": "new" });
    let image = json!({ "id": id, "path": worktree.join("notes.txt") });
    for shell in [false, true] {
        served.shells(shell);
        for (command, arguments) in [
            ("task_change_version", &version),
            ("session_turn_version", &of_turn),
            ("session_worktree_image", &image),
            ("task_line_authors", &file),
        ] {
            let refused = served.call(&token, command, arguments);
            assert_eq!(refused.status, 404, "`{command}`: {refused:?}");
            assert!(
                refused.error().contains("done only on the Mac itself"),
                "`{command}`: {refused:?}"
            );
        }
    }
}
