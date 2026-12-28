//! No paired device puts a session in Bypass, whether it comes in over HTTP, while `remote_shell`
//! is on or off, or as a phone (`from_device.rs` in the core has the rule and why). Nor in Auto on
//! an agent that asks nothing in it, by the same ways in: `unasked_auto.rs`.
//!
//! What is served is held to it by the sources, read as `alike.rs` reads them. A command served
//! later fails here until it is dealt with, if it is one of these:
//!
//! - One that calls a method [`FromDevice`](swarmed_core::FromDevice) has too calls it by way of
//!   `core.from_device()`.
//! - One whose arguments can hold a supervision, however deep in them (`core_types.rs`), is one
//!   of [`CHOOSING`], each of which is called with Bypass here and refused.
//! - None calls a method of the core that puts a session in a supervision nobody names:
//!   [`that_carry_one`].
//!
//! The last is a list kept by hand, of methods read once from the core. A method the core gains,
//! or one there that comes to do such a thing, is found only if it is put on it.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::process::Command;

use serde_json::{Value, json};
use swarmed_core::agent::{Auth, Supervision};
use swarmed_core::{
    CHATS, Core, FirstSession, NewTaskOptions, SessionOptions, SessionSettings, SetupStatus, hooks,
};

use super::alike::{TABLE_RS, Way, every_served, served_shape};
use super::core_types::Types;
use super::{Served, served_with_agents};

/// What a paired device may do less of than the Mac itself.
const FROM_DEVICE_RS: &str = include_str!("../../../core/src/from_device.rs");

/// The commands with an argument of any JSON, which nothing here can look into: a tool call of an
/// MCP app's, whose `arguments` go to that app's own server.
const OF_ANY_JSON: &[&str] = &["session_app_call"];

/// A served command that chooses what a session runs with.
struct Choosing {
    command: &'static str,
    /// Arguments that choose `how` with it, for session `id` where it takes one, else on `agent`.
    asks: fn(agent: &Value, id: &Value, how: &Value) -> Vec<Value>,
}

/// Every one of them.
const CHOOSING: &[Choosing] = &[
    Choosing {
        command: "session_configure",
        asks: |_, id, how| vec![json!({ "id": id, "how": how })],
    },
    Choosing {
        command: "session_new",
        asks: |agent, _, how| {
            let with = |role: Value| json!({ "project": "demo", "task": "one", "agent": agent, "role": role, "how": how });
            vec![with(json!(null)), with(json!("planner"))]
        },
    },
    Choosing {
        command: "task_start",
        asks: |agent, _, how| {
            let with = |project: &str, role: Value| {
                let start = json!({
                    "branch": null, "environment": null, "agent": agent, "role": role, "how": how,
                    "title": null, "prompt": "hello",
                });
                json!({ "project": project, "name": "two", "start": start })
            };
            vec![
                with("demo", json!(null)),
                with("demo", json!("planner")),
                with(CHATS, json!(null)),
            ]
        },
    },
];

/// Every one of them with arguments that choose `how`, for session `id` or on its `agent`, which
/// is Claude Code for null.
pub(super) fn choosing(agent: &Value, id: &Value, how: &Value) -> Vec<(&'static str, Value)> {
    let of = |chooses: &Choosing| {
        let asked = (chooses.asks)(agent, id, how).into_iter();
        let command = chooses.command;
        asked.map(move |arguments| (command, arguments))
    };
    CHOOSING.iter().flat_map(of).collect()
}

/// The names of the methods of `FromDevice` in `source`.
fn methods_from_device(source: &str) -> BTreeSet<&str> {
    let (_, methods) = source
        .split_once("impl FromDevice<'_> {\n")
        .expect("its methods");
    let (methods, _) = methods.split_once("\n}\n").expect("their end");
    methods
        .lines()
        .filter_map(|line| {
            let line = line.strip_prefix("    pub ")?;
            let named = line.strip_prefix("async ").unwrap_or(line);
            named.strip_prefix("fn ")?.split('(').next()
        })
        .collect()
}

/// Each of the `served` commands that calls one of `methods` on the core itself, as `table`
/// writes them, or that could not be read.
fn past_the_rule(table: &str, served: &[(&str, Way)], methods: &BTreeSet<&str>) -> Vec<String> {
    let mut found = Vec::new();
    for &(name, way) in served {
        match served_shape(table, name, way) {
            Ok(shape) => {
                let past = shape.calls.iter().filter(|call| !call.from_device);
                let past = past.filter(|call| methods.contains(call.method.as_str()));
                found.extend(past.map(|call| format!("`{name}`: `core.{}`", call.method)));
            }
            Err(error) => found.push(format!("`{name}`: {error}")),
        }
    }
    found
}

/// The core's methods named, each with why. One the core does not have fails to build, so that
/// none is passed over once it is renamed.
macro_rules! of_the_core {
    ($($method:ident: $why:literal,)*) => {{
        $(let _ = Core::$method;)*
        BTreeMap::from([$((stringify!($method), $why)),*])
    }};
}

/// The methods of the core that put a session in a supervision without being told which, as one
/// that asks nothing may be: each with where it takes it from. What a device may ask of one would
/// have to be decided first, in `from_device.rs`.
fn that_carry_one() -> BTreeMap<&'static str, &'static str> {
    of_the_core! {
        session_set_agent: "the session keeps its own on another agent, which may ask nothing in it",
        session_set_role: "a role brings its own, and without it the one before it is back",
        session_fork: "the new session has its source's",
        session_fork_into: "the new session has its source's",
        session_side_keep: "the new session has its source's",
        session_take_in: "the new session has the settings' default",
        session_take_in_setting_up: "the new session has the settings' default",
        schedule_run_now: "a session it starts has the schedule's",
        schedule_pause: "let go on, a session it starts has the schedule's",
        schedules_due: "a session it starts has the schedule's",
        watch_pause: "let go on, a session it starts has the watch's",
        watches_due: "a session it starts has the watch's",
        switch_due: "the session on the other account has its source's",
        peer_spawn: "the new session has what its starter was started in",
        peer_spawn_asked: "the new session has what its starter was started in",
        peer_start_task: "the new session has what its starter was started in",
    }
}

/// Whether an argument of the command `name`, as `table` writes it, can hold a supervision.
fn can_choose(table: &str, name: &str, way: Way, types: &Types) -> Result<bool, String> {
    for typed in served_shape(table, name, way)?.arguments.values() {
        if types.can_hold(typed, "Supervision")? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The names of the `served` commands with an argument that can hold a supervision, as `table`
/// writes them.
fn that_choose<'a>(
    table: &str,
    served: &[(&'a str, Way)],
    types: &Types,
) -> Result<BTreeSet<&'a str>, String> {
    let mut found = BTreeSet::new();
    let known = served
        .iter()
        .filter(|(name, _)| !OF_ANY_JSON.contains(name));
    for &(name, way) in known {
        let chooses = can_choose(table, name, way, types);
        if chooses.map_err(|error| format!("`{name}`: {error}"))? {
            found.insert(name);
        }
    }
    Ok(found)
}

#[test]
fn what_a_device_may_do_less_of_is_served_by_way_of_from_device() {
    let methods = methods_from_device(FROM_DEVICE_RS);
    for method in ["task_start", "session_allow", "config_answer"] {
        assert!(methods.contains(method), "{methods:?}");
    }
    let found = past_the_rule(TABLE_RS, &every_served(), &methods);
    assert!(
        found.is_empty(),
        "called on the core itself, where a paired device has to go through \
         `core.from_device()`:\n{}",
        found.join("\n")
    );

    // Without the way through it, each one is found.
    let past = TABLE_RS.replace("core.from_device()", "core");
    let found = past_the_rule(&past, &every_served(), &methods);
    assert_eq!(found.len(), methods.len(), "{found:?}");
}

#[test]
fn nothing_served_puts_a_session_in_a_supervision_that_nobody_names() {
    let carrying = that_carry_one();
    let methods: BTreeSet<&str> = carrying.keys().copied().collect();
    let found = past_the_rule(TABLE_RS, &every_served(), &methods);
    assert!(
        found.is_empty(),
        "a paired device could put a session in a mode in which its agent asks nothing:\n{}\n\
         where that comes from: {carrying:#?}",
        found.join("\n")
    );

    // Called by a command that is served, whatever that is named, each one is found.
    let renames = "core.session_rename(";
    assert_eq!(TABLE_RS.matches(renames).count(), 1);
    for method in methods {
        let served = TABLE_RS.replace(renames, &format!("core.{method}("));
        let found = past_the_rule(&served, &every_served(), &BTreeSet::from([method]));
        assert_eq!(found, [format!("`session_rename`: `core.{method}`")]);
    }
}

#[test]
fn every_served_command_that_can_choose_a_supervision_is_refused_bypass_here() {
    let types = Types::of_core();
    let refused: BTreeSet<&str> = CHOOSING.iter().map(|choosing| choosing.command).collect();
    let found = that_choose(TABLE_RS, &every_served(), &types).expect("read");
    assert_eq!(
        found, refused,
        "a served command whose arguments can hold a supervision goes through \
         `core.from_device()`, and into `CHOOSING` here"
    );

    // One that takes a schedule could, as the session it starts runs in one.
    let query = "    query: String,";
    assert_eq!(TABLE_RS.matches(query).count(), 1);
    let wider = TABLE_RS.replace(query, "    query: Option<Vec<NewSchedule>>,");
    let found = that_choose(&wider, &every_served(), &types).expect("read");
    let more: Vec<_> = found.difference(&refused).copied().collect();
    assert_eq!(more, ["sessions_search"]);
}

/// Runs `check` as every device: a browser, while `remote_shell` is off and while it is on, and a
/// phone, for which that says nothing. Each has a thread of its name, which a failure says, and a
/// core with an agent that asks in Auto, one that does not, and one set up by hand.
pub(super) fn as_every_device(check: fn(&Served, &str)) {
    let browser: fn(&Served) -> String = Served::paired;
    for (name, shell, comes_in) in [
        ("a browser without `remote_shell`", false, browser),
        ("a browser with `remote_shell`", true, browser),
        ("a phone without `remote_shell`", false, Served::phone),
        ("a phone with `remote_shell`", true, Served::phone),
    ] {
        let comes = move || {
            let served = served_with_agents(&["codex", "grok", "goose"]);
            let mut settings = served.core.settings().expect("reads");
            settings.remote_shell = shell;
            served.core.set_settings(&settings).expect("saves");
            served.shells(shell);
            let token = comes_in(&served);
            check(&served, &token);
        };
        let thread = std::thread::Builder::new().name(name.to_owned());
        let ended = thread.spawn(comes).expect("a thread").join();
        assert!(ended.is_ok(), "as {name}");
    }
}

/// `supervision` with a model, in each form serde reads it from.
pub(super) fn forms(supervision: &str) -> [Value; 4] {
    let by_name = json!({ supervision: null });
    [
        json!({ "model": "opus", "supervision": supervision, "effort": null }),
        json!({ "model": "opus", "supervision": by_name, "effort": null }),
        json!(["opus", supervision, null, false, null]),
        json!(["opus", by_name, null, false, null]),
    ]
}

/// Has new sessions start in Bypass on the Mac.
fn default_is_bypass(served: &Served) {
    let mut settings = served.core.settings().expect("reads");
    settings.default_supervision = Supervision::Bypass;
    served.core.set_settings(&settings).expect("saves");
}

/// A session of task `one`, which is made if it is not there, that the user started in Bypass on
/// the Mac.
fn bypassing(served: &Served, token: &str) -> Value {
    let id = served.session_in(token, "one");
    let session = id.as_i64().expect("an id");
    let settings = SessionSettings {
        model: None,
        supervision: Supervision::Bypass,
        effort: None,
        fast: false,
        compact_window: None,
    };
    let now = served.core.session_configure(session, &settings);
    assert_eq!(now.expect("the Mac may").supervision, Supervision::Bypass);
    id
}

pub(super) fn supervision_of(served: &Served, id: &Value) -> Supervision {
    let session = served.core.session(id.as_i64().expect("an id"));
    session.expect("reads").supervision
}

/// Every project, task and session there is, and every branch of the repository.
pub(super) fn all_there_is(served: &Served, token: &str) -> (Value, String) {
    let branches = Command::new("git")
        .arg("-C")
        .arg(&served.repo)
        .args(["branch", "--list"])
        .output()
        .expect("git runs");
    let branches = String::from_utf8(branches.stdout).expect("text");
    (served.ok(token, "overview", json!({})), branches)
}

/// Asserts that a device is refused `arguments` because the agent would ask nothing.
#[track_caller]
pub(super) fn assert_refused(served: &Served, token: &str, command: &str, arguments: &Value) {
    let answer = served.call(token, command, arguments);
    assert_eq!(answer.status, 422, "`{command}` {arguments}: {answer:?}");
    let said = answer.error();
    assert!(
        said.contains("only on the Mac itself: nothing was changed"),
        "`{command}` {arguments}: {said}"
    );
}

#[test]
fn a_device_starts_and_puts_nothing_in_bypass_however_it_writes_it() {
    as_every_device(|served, token| {
        let id = served.session_in(token, "one");
        let before = all_there_is(served, token);
        let bypassing = forms("bypass");
        for (command, arguments) in bypassing
            .iter()
            .flat_map(|how| choosing(&Value::Null, &id, how))
        {
            assert_refused(served, token, command, &arguments);
        }
        assert_eq!(all_there_is(served, token), before);
        assert_eq!(supervision_of(served, &id), Supervision::Ask);

        // It was Bypass that was refused, not the form it came in.
        let deciding = forms("auto");
        for (command, arguments) in deciding
            .iter()
            .flat_map(|how| choosing(&Value::Null, &id, how))
        {
            served.ok(token, command, arguments);
        }
        assert_eq!(supervision_of(served, &id), Supervision::Auto);
    });
}

/// What a session that was to ask is in with `role`: a planner's holds it in plan mode.
fn held_in(role: &Value) -> &'static str {
    if role == "planner" { "plan" } else { "ask" }
}

#[test]
fn where_new_sessions_start_in_bypass_a_device_starts_its_own_in_ask() {
    as_every_device(|served, token| {
        default_is_bypass(served);
        let there = served.session_in(token, "one");
        // The page starts one in what it is told the default is.
        let told = served.ok(token, "settings", json!({}))["default_supervision"].take();
        assert_eq!(told, "ask");
        let how = json!({ "model": null, "supervision": told, "effort": null });
        for (command, arguments) in choosing(&Value::Null, &there, &how) {
            let now = served.ok(token, command, arguments);
            let session = now.get("session").unwrap_or(&now);
            let expected = held_in(&session["role"]);
            assert_eq!(session["supervision"], expected, "`{command}`: {session}");
        }
    });
}

#[test]
fn a_session_in_bypass_stays_in_it_as_a_device_changes_it_until_that_takes_it_out() {
    as_every_device(|served, token| {
        let id = bypassing(served, token);
        let configured = |how: &Value| json!({ "id": id, "how": how });
        for how in &forms("bypass") {
            let now = served.ok(token, "session_configure", configured(how));
            assert_eq!(
                (&now["model"], &now["supervision"]),
                (&json!("opus"), &json!("bypass"))
            );
        }
        let ask = json!({ "model": "sonnet", "supervision": "ask", "effort": null });
        let now = served.ok(token, "session_configure", configured(&ask));
        assert_eq!(now["supervision"], "ask");

        let before = all_there_is(served, token);
        for how in &forms("bypass") {
            assert_refused(served, token, "session_configure", &configured(how));
        }
        assert_eq!(all_there_is(served, token), before);
    });
}

/// What a session on Claude Code in plan mode goes on in once its plan is answered by `answers`,
/// called with its id and the request's.
fn after_its_plan(served: &Served, token: &str, answers: impl Fn(i64, &str)) -> Supervision {
    after_the_plan_of(served, token, (None, None), answers)
}

/// The same of one on the agent and with the role that `runs` names.
pub(super) fn after_the_plan_of(
    served: &Served,
    token: &str,
    runs: (Option<&str>, Option<&str>),
    answers: impl Fn(i64, &str),
) -> Supervision {
    let (agent, role) = runs;
    let how = json!({ "model": null, "supervision": "plan", "effort": null });
    let options =
        json!({ "project": "demo", "task": "one", "agent": agent, "role": role, "how": how });
    let id = served.ok(token, "session_new", options)["id"].take();
    let plan = json!({ "id": id, "text": "add a login page" });
    served.ok(token, "session_send", plan);
    let request = served.wait_for_event(token, &id, "permission_request");
    assert_eq!(request["tool_name"], swarmed_core::agent::PLAN_TOOL);
    let request = request["request_id"].as_str().expect("an id");
    answers(id.as_i64().expect("an id"), request);
    served.wait_for_event(token, &id, "turn_done");
    supervision_of(served, &id)
}

#[test]
fn a_plan_approved_on_a_device_goes_on_asking_where_new_sessions_start_in_bypass() {
    as_every_device(|served, token| {
        default_is_bypass(served);
        served.session_in(token, "one");
        let allowed = after_its_plan(served, token, |id, request| {
            let allow = json!({ "id": id, "requestId": request });
            served.ok(token, "session_allow", allow);
        });
        assert_eq!(allowed, Supervision::Ask);
        // Answered as a question is, it stays in plan mode, as on the Mac.
        let answered = after_its_plan(served, token, |id, request| {
            let answer = json!({ "id": id, "requestId": request, "answers": {} });
            served.ok(token, "session_answer", answer);
        });
        assert_eq!(answered, Supervision::Plan);
        let on_the_mac = after_its_plan(served, token, |id, request| {
            served.core.session_allow(id, request).expect("approves");
        });
        assert_eq!(on_the_mac, Supervision::Bypass);
    });
}

/// Has session `id` propose the change `arguments` with the `configure` tool, and gives the
/// proposal's id.
fn proposed(served: &Served, token: &str, id: &Value, arguments: &Value) -> String {
    let within = served.runtime.enter();
    let socket = served.core.serve_session_tools().expect("serves");
    drop(within);
    let request = json!({ "session": id, "tool": "configure", "arguments": arguments });
    let mut stream = UnixStream::connect(&socket).expect("connects");
    writeln!(stream, "{request}").expect("writes");
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).expect("reads");
    let reply: Value = serde_json::from_str(&line).expect("JSON");
    assert_eq!(reply["ok"], true, "{reply}");
    let last = waiting(served, token, id).pop();
    last.expect("it waits for the user")
}

/// The proposals of session `id` that wait for the user, by their ids.
fn waiting(served: &Served, token: &str, id: &Value) -> Vec<String> {
    let asked = json!({ "id": id, "waiting": true });
    let events = served.ok(token, "session_events", asked)["events"].take();
    let events = events.as_array().expect("a list").iter();
    events
        .filter(|event| event["type"] == "config_proposed")
        .map(|event| event["request_id"].as_str().expect("an id").to_owned())
        .collect()
}

/// How many schedules and watches there are.
fn repeating(served: &Served) -> usize {
    let schedules = served.core.schedules().expect("lists").len();
    schedules + served.core.watches().expect("lists").len()
}

/// Asserts that a schedule and a watch which session `id` proposes, each of which starts others as
/// it is, are refused to a device, stay open and can be accepted on the Mac.
pub(super) fn assert_proposals_wait_for_the_mac(served: &Served, token: &str, id: &Value) {
    let schedule = json!({
        "kind": "schedule", "op": "save", "text": "Run the flaky tests", "new_task": true,
        "rule": { "kind": "once", "at": "2099-01-01 09:00" },
    });
    let watch = json!({
        "kind": "watch", "op": "save", "text": "Triage {{issue.title}}", "new_task": true,
        "watch": { "kind": "issues", "label": "bug" },
    });
    for (made, asked) in [schedule, watch].iter().enumerate() {
        let request = proposed(served, token, id, asked);
        let answer = |accepted: bool| json!({ "requestId": request, "accepted": accepted });
        assert_refused(served, token, "config_answer", &answer(true));
        assert_eq!(repeating(served), made);
        assert_eq!(waiting(served, token, id), [request.as_str()]);
        served.ok(token, "config_answer", answer(false));
        assert_eq!(waiting(served, token, id), Vec::<String>::new());
        assert_eq!(repeating(served), made);

        let request = proposed(served, token, id, asked);
        let yes = json!({ "requestId": request, "accepted": true });
        assert_refused(served, token, "config_answer", &yes);
        served.core.config_answer(&request, true).expect("accepts");
        assert_eq!(repeating(served), made + 1);
    }
}

#[test]
fn a_schedule_or_watch_that_starts_sessions_in_bypass_waits_for_the_mac() {
    as_every_device(|served, token| {
        let id = bypassing(served, token);
        assert_proposals_wait_for_the_mac(served, token, &id);
    });
}

#[test]
fn what_a_device_is_told_the_default_is_never_takes_the_place_of_the_mac_s() {
    as_every_device(|served, token| {
        default_is_bypass(served);
        let told = served.ok(token, "settings", json!({}));
        assert_eq!(told["default_supervision"], "ask");
        // It saves no settings itself, but it accepts what an agent proposes, which does.
        let saved = served.call(token, "set_settings", &json!({ "settings": told }));
        assert_eq!(saved.status, 404, "{saved:?}");
        let id = served.session_in(token, "one");
        let rule = json!({ "kind": "rule", "op": "save", "text": "Write tests first" });
        let request = proposed(served, token, &id, &rule);
        let yes = json!({ "requestId": request, "accepted": true });
        served.ok(token, "config_answer", yes);

        let settings = served.core.settings().expect("reads");
        assert!(
            settings.rules.contains("Write tests first"),
            "{}",
            settings.rules
        );
        assert_eq!(settings.default_supervision, Supervision::Bypass);
        let written = served.core.paths().data_dir.join("settings.toml");
        let written = std::fs::read_to_string(written).expect("reads");
        let line = "default_supervision = \"bypass\"";
        assert!(written.lines().any(|written| written == line), "{written}");
    });
}

#[test]
fn a_session_the_user_set_to_bypass_takes_everything_else_from_a_device() {
    as_every_device(|served, token| {
        let id = bypassing(served, token);
        let of = json!({ "id": id });
        // Its agent runs what it is sent without asking.
        served.ok(
            token,
            "session_send",
            json!({ "id": id, "text": "settings" }),
        );
        let said = served.wait_for_event(token, &id, "text");
        let said = said["text"].as_str().expect("text");
        assert!(said.contains("bypass"), "{said}");
        served.wait_for_event(token, &id, "turn_done");
        served.ok(token, "session_send", json!({ "id": id, "text": "slow" }));
        let queued = json!({ "id": id, "text": "then this" });
        served.ok(token, "session_enqueue", queued);
        served.ok(token, "session_interrupt", of.clone());
        served.wait_for(token, &id, |e| {
            e["type"] == "turn_done" && e["is_error"] == true
        });
        let closed = json!({ "id": id, "withWorkers": false });
        served.ok(token, "session_close", closed);
        served.ok(token, "session_reopen", of);
        assert_eq!(supervision_of(served, &id), Supervision::Bypass);
    });
}

#[test]
fn a_task_the_user_started_in_bypass_is_set_up_again_and_sent_off_from_a_device() {
    as_every_device(|served, token| {
        let config = served.core.paths().project_config("demo");
        std::fs::create_dir_all(config.parent().expect("a folder")).expect("makes it");
        std::fs::write(&config, "[hooks]\nsetup = \"exit 3\"\n").expect("writes");
        let first = FirstSession {
            options: SessionOptions {
                supervision: Supervision::Bypass,
                ..SessionOptions::default()
            },
            prompt: "settings".to_owned(),
            ..FirstSession::default()
        };
        let started = served.runtime.block_on(async {
            let options = NewTaskOptions::default();
            let sink = &hooks::discard;
            let auth = Auth::Subscription;
            let starting = served
                .core
                .task_start("demo", "login", options, first, auth, sink);
            let (started, going) = starting.await.expect("starts");
            going.finished().await.expect_err("its setup fails");
            started
        });
        let id = json!(started.session.id);
        let of = json!({ "project": "demo", "name": "login" });
        served.refused(token, "task_setup", of.clone());
        let (_, task) = served.core.task("demo", "login").expect("reads");
        assert_eq!(task.setup, SetupStatus::Failed);
        let sent = served.ok(token, "task_start_anyway", of);
        assert_eq!(sent, json!([id]));
        let said = served.wait_for_event(token, &id, "text");
        assert!(
            said["text"].as_str().is_some_and(|s| s.contains("bypass")),
            "{said}"
        );
        assert_eq!(supervision_of(served, &id), Supervision::Bypass);
    });
}
