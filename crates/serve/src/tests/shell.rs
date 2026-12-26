//! What `remote_shell` lets through, and what it keeps on the Mac while it is off: the
//! commands of terminals and the tasks' browsers and emulators, listed and run or refused in
//! words that name the setting; what terminals print, on the event stream or not; Claude
//! Code's screens, whole or blank (blank in `kept.rs`'s test, with the setting off as it
//! starts); a picture dropped while a line waits; and an open stream ended by a change.

use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use http_body_util::BodyExt;
use http_body_util::channel::Channel;
use hyper::body::Bytes;
use serde_json::{Value, json};
use swarmed_core::{BrowserEvent, DeviceEvent, TerminalOutput};

use super::client::{Asked, Lines, Next};
use super::{Files, Served, WAIT_LIMIT, served};
use crate::desk::Desk;
use crate::events::{Line, sent};
use crate::table::{SERVED, SHELL};
use crate::{Serving, Wanted, moved, stopped, wanted};

/// What the scripted agent's screens hold.
pub(super) const ON_THE_SCREEN: &str = "Scripted";

/// The names of the commands `GET /api` lists to the device with `token`.
fn listed(served: &Served, token: &str) -> Vec<Value> {
    let listing = served.send(&Asked::new("GET", "/api").token(token)).json();
    listing["commands"].as_array().expect("a list").clone()
}

/// An event stream for the device with `token`, open.
pub(super) fn stream(served: &Served, token: &str) -> Lines {
    let (answer, lines) = Asked::new("GET", "/api/events")
        .token(token)
        .stream(served.address);
    assert_eq!(answer.status, 200, "{answer:?}");
    lines
}

/// The lines that come until those heard so far are `wanted`, or every line heard as the
/// error if the stream ended or went quiet first.
pub(super) fn until(
    lines: &mut Lines,
    wanted: impl Fn(&[Value]) -> bool,
) -> Result<Vec<Value>, Vec<Value>> {
    let mut heard = Vec::new();
    loop {
        let Next::Line(line) = lines.next_said(WAIT_LIMIT) else {
            return Err(heard);
        };
        heard.push(line);
        if wanted(&heard) {
            return Ok(heard);
        }
    }
}

/// Whether the last of the lines `heard` holds to `wanted`.
pub(super) fn last(wanted: impl Fn(&Value) -> bool) -> impl Fn(&[Value]) -> bool {
    move |heard| heard.last().is_some_and(&wanted)
}

/// What the lines heard of `kind` (`terminal` or `claude_terminal`) printed for session `id`.
pub(super) fn printed(heard: &[Value], kind: &str, id: &Value) -> String {
    heard
        .iter()
        .map(|line| &line[kind])
        .filter(|output| output["session_id"] == *id)
        .filter_map(|output| output["data"].as_str())
        .collect()
}

/// Waits until the terminals' bus has carried `text` for session `id`, from `output`.
fn carried(
    served: &Served,
    output: &mut tokio::sync::broadcast::Receiver<TerminalOutput>,
    id: i64,
    text: &str,
) {
    let deadline = Instant::now() + WAIT_LIMIT;
    let mut said = String::new();
    while !said.contains(text) {
        let left = deadline.saturating_duration_since(Instant::now());
        let piece = served
            .runtime
            .block_on(async { tokio::time::timeout(left, output.recv()).await });
        let piece = piece.expect("printed in time").expect("the bus is open");
        if piece.session_id == id {
            said.push_str(&piece.data);
        }
    }
}

#[test]
fn with_shells_off_none_is_listed_or_run_and_the_refusal_names_the_setting() {
    let served = served();
    let token = served.paired();
    let commands = listed(&served, &token);
    assert_eq!(commands.len(), SERVED.len());
    let id = served.session_in(&token, "one");
    for command in SHELL {
        let name = command.name;
        assert!(
            commands.iter().all(|listed| listed["name"] != name),
            "{name} is listed"
        );
        let arguments = json!({ "id": id, "cols": 80, "rows": 24, "data": "ls\n" });
        let answer = served.call(&token, name, &arguments);
        assert_eq!(answer.status, 404, "{name}: {answer:?}");
        assert_eq!(
            answer.error(),
            format!(
                "`{name}` is served only while the Mac serves terminals and the task's browser \
                 too: turn on Terminals and the task's browser in Settings → Remote access \
                 there, or set remote_shell = true in settings.toml."
            )
        );
    }
    // Nothing ran: no terminal was opened to type into.
    let id = id.as_i64().expect("an id");
    assert!(served.core.terminal_write(id, "ls\n").is_err());
}

#[test]
fn with_shells_off_what_a_terminal_prints_never_reaches_the_stream() {
    let served = served();
    let token = served.paired();
    let mut lines = stream(&served, &token);
    let id = served.session_in(&token, "one");
    let session = id.as_i64().expect("an id");
    let mut output = served.core.subscribe_terminals();
    {
        // As the app opens it: on the runtime the core spawns the terminal's tasks on.
        let _runtime = served.runtime.enter();
        served.core.terminal_open(session, 80, 24).expect("opens");
    }
    served
        .core
        .terminal_write(session, "echo kept-$((40 + 2))\n")
        .expect("types");
    carried(&served, &mut output, session, "kept-42");
    // Printed on the Mac before this was sent, it would have come before the turn's end. What
    // went to the agent with the message (`terminal_shared`) is the conversation's.
    served.ok(&token, "session_send", json!({ "id": id, "text": "after" }));
    let answered = last(|line| line["session"]["event"]["type"] == "turn_done");
    let heard = until(&mut lines, answered).expect("the answer came");
    assert!(heard.iter().all(|line| !of_shells(line)), "{heard:?}");
    let quiet = lines.next(Duration::from_millis(300));
    assert!(
        !matches!(&quiet, Next::Line(line) if of_shells(line)),
        "{quiet:?}"
    );
}

/// Whether `line` is one only sent while shells are served.
pub(super) fn of_shells(line: &Value) -> bool {
    ["terminal", "claude_terminal", "browser", "device"]
        .iter()
        .any(|key| line.get(key).is_some())
}

#[test]
fn a_look_wants_shells_served_as_the_saved_settings_say_on_a_core_that_keeps_house() {
    let served = served();
    served.core.arrive_without_window().expect("arrives");
    assert!(served.core.house_here());
    let mut settings = served.core.settings().expect("settings");
    settings.remote_access = true;
    settings.remote_shell = true;
    served.core.set_settings(&settings).expect("saves");
    let looked = wanted(&served.core).expect("serving is wanted");
    assert!(looked.shell, "{looked:?}");
    settings.remote_shell = false;
    served.core.set_settings(&settings).expect("saves");
    let looked = wanted(&served.core).expect("serving is still wanted");
    assert!(!looked.shell, "{looked:?}");
}

#[test]
fn with_shells_on_they_are_listed_as_they_run_and_terminals_print_to_the_stream() {
    let served = served();
    served.shells(true);
    let token = served.paired();
    let commands = listed(&served, &token);
    assert_eq!(commands.len(), SERVED.len() + SHELL.len());
    let ordered = |name: &str| {
        let command = commands.iter().find(|command| command["name"] == name);
        command.map(|command| command["ordered"].clone())
    };
    // As the app runs them: typing, sizing and input in order, opening and the rest not.
    for name in [
        "terminal_write",
        "claude_terminal_resize",
        "browser_mouse",
        "browser_pick_end",
        "device_hide",
        "device_wheel",
    ] {
        assert_eq!(ordered(name), Some(json!(true)), "{name}");
    }
    for name in [
        "terminal_open",
        "helper_terminal_open",
        "browser_setup",
        "browser_show",
        "session_elements",
        "device_show",
    ] {
        assert_eq!(ordered(name), Some(json!(false)), "{name}");
    }

    let mut lines = stream(&served, &token);
    let id = served.session_in(&token, "one");
    let size = json!({ "id": id, "cols": 80, "rows": 24 });
    let opened = served.ok(&token, "terminal_open", size.clone());
    assert_eq!(opened["ended"], false, "{opened}");
    let typed = json!({ "id": id, "data": "echo shell-$((40 + 2))\n" });
    served.ok(&token, "terminal_write", typed);
    // The sum shows the command ran: its text alone would also match what the terminal echoes.
    let shown = |heard: &[Value]| printed(heard, "terminal", &id).contains("shell-42");
    let found = until(&mut lines, shown);
    assert!(found.is_ok(), "{found:?}");

    // The scripted agent's Claude Code prints the command it was opened on, and ends.
    let mut open = size;
    open["command"] = json!("vim");
    served.ok(&token, "claude_terminal_open", open);
    let shown = |heard: &[Value]| printed(heard, "claude_terminal", &id).contains("/vim");
    let found = until(&mut lines, shown);
    assert!(found.is_ok(), "{found:?}");
}

#[test]
fn with_shells_on_a_screen_reaches_a_browser_whole_both_ways() {
    let served = served();
    served.shells(true);
    let token = served.paired();
    let mut lines = stream(&served, &token);
    let id = served.session_in(&token, "one");
    served.ok(
        &token,
        "session_send",
        json!({ "id": id, "text": "/usage" }),
    );
    let screened = last(|line| line["session"]["event"]["type"] == "screen");
    let heard = until(&mut lines, screened).expect("the screen came");
    let screen = &heard[heard.len() - 1]["session"]["event"];
    assert_eq!(screen["command"], "usage");
    assert!(screen.to_string().contains(ON_THE_SCREEN), "{screen}");
    assert_ne!(screen["sections"], json!([]), "{screen}");

    let events = served.ok(&token, "session_events", json!({ "id": id }))["events"].take();
    let screens: Vec<&Value> = events
        .as_array()
        .expect("a list")
        .iter()
        .filter(|event| event["type"] == "screen")
        .collect();
    assert_eq!(screens.len(), 1, "{events}");
    assert_eq!(screens[0], screen);
}

#[test]
fn a_picture_waits_for_nothing_and_every_other_line_is_sent() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a runtime");
    let (mut lines, mut body) = Channel::<Bytes>::new(4);
    let browser = Line::Browser(BrowserEvent::Frame {
        task_id: 1,
        tab: "tab".to_owned(),
        data: String::new(),
        width: 1,
        height: 1,
    });
    let device = Line::Device(DeviceEvent::Frame {
        task_id: 1,
        data: String::new(),
        width: 1,
        height: 1,
    });
    let hidden = Line::Device(DeviceEvent::Hidden { task_id: 1 });
    let ping = Line::Ping(1);
    // Nothing waits: a picture goes.
    for line in [&browser, &device, &hidden, &ping] {
        assert!(sent(line, &mut lines));
    }
    // A line waits for the browser: a picture is dropped, and every other line still goes.
    runtime
        .block_on(lines.send_data(Bytes::from_static(b"{}\n")))
        .expect("sends");
    assert!(!sent(&browser, &mut lines));
    assert!(!sent(&device, &mut lines));
    assert!(sent(&hidden, &mut lines));
    assert!(sent(&ping, &mut lines));
    // Once the browser took it, pictures go again.
    runtime
        .block_on(body.frame())
        .expect("a frame")
        .expect("data");
    assert!(sent(&browser, &mut lines));
    assert!(sent(&device, &mut lines));
}

#[test]
fn a_change_of_shells_served_ends_every_open_stream_and_the_same_value_none() {
    let served = served();
    let token = served.paired();
    let mut off = stream(&served, &token);
    let first = off.next(Duration::from_secs(5));
    assert!(
        matches!(&first, Next::Line(line) if line["ping"].is_u64()),
        "{first:?}"
    );
    served.shells(true);
    assert_eq!(ended(&mut off), Next::Ended);

    let mut on = stream(&served, &token);
    let first = on.next(Duration::from_secs(5));
    assert!(
        matches!(&first, Next::Line(line) if line["ping"].is_u64()),
        "{first:?}"
    );
    served.shells(true);
    assert_eq!(on.next(Duration::from_millis(300)), Next::Quiet);
    served.shells(false);
    assert_eq!(ended(&mut on), Next::Ended);
}

/// What `lines` came to once no more lines came: ended, or quiet.
pub(super) fn ended(lines: &mut Lines) -> Next {
    let mut next = lines.next(Duration::from_secs(5));
    while matches!(next, Next::Line(_)) {
        next = lines.next(Duration::from_secs(5));
    }
    next
}

#[test]
fn each_look_tells_the_server_whether_shells_are_served_even_where_it_listens_still() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let desk = Arc::new(Desk::new(Weak::new(), Arc::new(Files)));
    let loopback = "127.0.0.1:0".parse().expect("an address");
    let wanted = |shell| {
        Some(Wanted {
            addresses: vec![loopback],
            shell,
        })
    };
    runtime.block_on(async {
        let serving = moved(Serving::Off, wanted(false), &desk).await;
        let Serving::On(listening) = &serving else {
            panic!("not listening: {serving:?}");
        };
        let bound = listening.bound().to_vec();
        assert!(!listening.shells());
        let serving = moved(serving, wanted(true), &desk).await;
        let Serving::On(listening) = &serving else {
            panic!("not listening: {serving:?}");
        };
        // The same server, at the same port the system chose, now serving shells too.
        assert_eq!(listening.bound(), bound.as_slice());
        assert!(listening.shells());
        stopped(serving).await;
    });
}
