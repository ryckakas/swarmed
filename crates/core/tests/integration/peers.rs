//! What sessions can do about each other, against the scripted agent.

use std::os::unix::fs::PermissionsExt;
use std::sync::{Arc, mpsc};

use swarmed_core::agent::{
    AgentBackend, AgentCommand, AgentEvent, AgentHandle, Auth, FakeBackend, SessionSpec,
};
use swarmed_core::mcp::McpTransport;
use swarmed_core::{
    CHATS, Core, Delivery, Environment, Error, FirstSession, Layout, LimitWarnings, MAX_SPAWNED,
    MathShown, NewTaskOptions, NoticeKind, NotifyLevel, Palette, QueuedMessage, Session,
    SessionEvent, SessionOptions, Settings, ToolCalls, hooks,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::TryRecvError;

use crate::common::{self, core_with_project, fixture, next, turn, write_config};

async fn core_with_task(fx: &common::Fixture) -> Core {
    let core = core_with_project(fx).await;
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    core
}

fn new_session(core: &Core) -> Session {
    core.session_new("demo", "one", &SessionOptions::default())
        .expect("creates")
}

/// One request to the core as the tool server makes it, and the core's answer.
async fn asked(socket: std::path::PathBuf, request: serde_json::Value) -> serde_json::Value {
    let mut stream = UnixStream::connect(&socket).await.expect("connects");
    stream
        .write_all(format!("{request}\n").as_bytes())
        .await
        .expect("writes");
    let mut line = String::new();
    BufReader::new(stream)
        .read_line(&mut line)
        .await
        .expect("reads");
    serde_json::from_str(&line).expect("json")
}

#[tokio::test]
async fn sessions_see_each_other_and_read_what_was_said() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let (first, second) = (new_session(&core), new_session(&core));
    core.session_start(second.id, Auth::Subscription)
        .expect("starts");
    core.session_send(second.id, "hello").expect("sends");
    turn(&mut bus, second.id).await;

    let listed = core.peer_sessions(first.id).expect("lists");
    let lines: Vec<&str> = listed.lines().collect();
    assert_eq!(lines.len(), 3, "{listed}");
    assert!(
        lines[1].starts_with(&format!("{} (you)\tidle\ttask one", first.id)),
        "{listed}"
    );
    // The other one has answered and nobody has looked.
    assert!(
        lines[2].contains("finished, not yet read by the user"),
        "{listed}"
    );
    assert!(lines[2].ends_with("hello"), "{listed}");

    let digest = core
        .peer_digest(first.id, second.id, None, None)
        .expect("reads");
    assert_eq!(digest, "User: hello\n\nAgent: echo: hello");
    // Where that is not all of it, it says which messages these are, and how to read others.
    assert_eq!(
        core.peer_digest(first.id, second.id, Some(1), None)
            .expect("reads"),
        "(Messages 2 to 2 of 2; earlier ones are read with `from`.)\n\nAgent: echo: hello"
    );
    assert!(
        core.peer_digest(second.id, first.id, None, None)
            .expect("reads")
            .starts_with("Nothing")
    );
    assert!(matches!(
        core.peer_sessions(404),
        Err(Error::SessionNotFound(404))
    ));
}

#[tokio::test]
async fn a_long_conversation_is_read_from_where_the_reader_asks() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let (reader, long) = (new_session(&core), new_session(&core));
    core.session_start(long.id, Auth::Subscription)
        .expect("starts");
    for said in ["one", "two", "three"] {
        core.session_send(long.id, said).expect("sends");
        turn(&mut bus, long.id).await;
    }

    // From its start, a few at a time, saying where to read on.
    let start = core
        .peer_digest(reader.id, long.id, Some(2), Some(1))
        .expect("reads");
    assert_eq!(
        start,
        "(Messages 1 to 2 of 6; read on with `from` 3.)\n\nUser: one\n\nAgent: echo: one"
    );
    let middle = core
        .peer_digest(reader.id, long.id, Some(2), Some(3))
        .expect("reads");
    assert!(
        middle.starts_with(
            "(Messages 3 to 4 of 6; earlier ones are read with `from`; read on with `from` 5.)"
        ),
        "{middle}"
    );
    assert!(
        middle.ends_with("User: two\n\nAgent: echo: two"),
        "{middle}"
    );
    // To its end, all of it from there.
    let end = core
        .peer_digest(reader.id, long.id, None, Some(5))
        .expect("reads");
    assert!(end.ends_with("User: three\n\nAgent: echo: three"), "{end}");
    // Past its end, it says so.
    assert_eq!(
        core.peer_digest(reader.id, long.id, None, Some(9))
            .expect("reads"),
        "That session has fewer than 9 messages."
    );
}

#[tokio::test]
async fn a_message_reaches_an_idle_session_at_once_and_a_busy_one_when_it_is_done() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let (first, second) = (new_session(&core), new_session(&core));
    core.session_start(first.id, Auth::Subscription)
        .expect("starts");
    core.session_send(first.id, "my own work").expect("sends");
    turn(&mut bus, first.id).await;

    // Idle, and not even running: it is started and gets the message, marked with its sender.
    let sent = core.peer_message(first.id, second.id, "the API changed");
    assert_eq!(sent.expect("delivers"), Delivery::Sent);
    let events = turn(&mut bus, second.id).await;
    let Some(AgentEvent::UserMessage { text: got, .. }) = events.first() else {
        panic!("no message: {events:?}");
    };
    assert!(got.starts_with(&format!(
        "Message from session {} (\"my own work\")",
        first.id
    )));
    assert!(got.ends_with("the API changed"), "{got}");

    // Busy: the message waits in its queue.
    core.session_send(second.id, "slow").expect("sends");
    next(&mut bus).await;
    let queued = core.peer_message(first.id, second.id, "one more thing");
    assert_eq!(queued.expect("queues"), Delivery::Queued);
    assert_eq!(core.session_queue(second.id).expect("reads").len(), 1);

    assert!(matches!(
        core.peer_message(first.id, first.id, "hi"),
        Err(Error::Peers(_))
    ));
    assert!(matches!(
        core.peer_message(first.id, second.id, "  "),
        Err(Error::EmptyMessage)
    ));
}

#[tokio::test]
async fn a_session_starts_others_beside_itself_within_limits() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let parent = new_session(&core);

    let child = core
        .peer_spawn(parent.id, "write the tests", Some("Tests"), None)
        .expect("spawns");
    assert_eq!(child.task_id, parent.task_id);
    assert_eq!((child.parent, child.spawned), (Some(parent.id), true));
    assert_eq!(child.title, "Tests");
    // It is running on its prompt, and knows whom to report to.
    let events = turn(&mut bus, child.id).await;
    let Some(AgentEvent::UserMessage { text: prompt, .. }) = events.first() else {
        panic!("no prompt: {events:?}");
    };
    assert!(prompt.starts_with("write the tests\n\n(You were started by session"));
    assert!(
        prompt.contains(&format!("to session {}", parent.id)),
        "{prompt}"
    );
    assert!(
        events
            .iter()
            .any(|event| matches!(event, AgentEvent::Text { .. }))
    );

    // Not a tree that grows by itself: one level, and a handful at a time.
    assert!(matches!(
        core.peer_spawn(child.id, "more", None, None),
        Err(Error::Peers(reason)) if reason.contains("cannot start sessions")
    ));
    for _ in 1..MAX_SPAWNED {
        core.peer_spawn(parent.id, "another part", None, None)
            .expect("spawns");
    }
    assert!(matches!(
        core.peer_spawn(parent.id, "one too many", None, None),
        Err(Error::Peers(reason)) if reason.contains("most allowed")
    ));
    // Closing one makes room again.
    core.session_close(child.id, false).expect("closes");
    core.peer_spawn(parent.id, "room again", None, None)
        .expect("spawns");
}

/// Sets how many open sessions may work for one session.
fn workers(core: &Core, max_workers: usize) {
    let settings = Settings {
        max_workers,
        ..core.settings().expect("reads")
    };
    core.set_settings(&settings).expect("saves");
}

/// Whether `result` is the refusal of one more session working for another, naming the
/// setting and how many it lets work for one.
fn refused_for_workers<T: std::fmt::Debug>(result: Result<T, Error>, most: usize) -> bool {
    let reason = match result {
        Err(Error::Peers(reason)) => reason,
        other => panic!("not refused: {other:?}"),
    };
    reason.contains("the most allowed")
        && reason.contains(&format!("let {most} work for one session"))
        && reason.contains("`max_workers`")
        && reason.contains("Workers per session")
}

#[tokio::test]
async fn how_many_may_work_for_one_session_is_the_users_setting() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let parent = new_session(&core);
    assert_eq!(core.settings().expect("reads").max_workers, MAX_SPAWNED);

    // Fewer than the default.
    workers(&core, 2);
    for _ in 0..2 {
        core.peer_spawn(parent.id, "a part", None, None)
            .expect("spawns");
    }
    assert!(refused_for_workers(
        core.peer_spawn(parent.id, "one too many", None, None),
        2
    ));

    // More than the default: those already open count, and the rest go up to the new limit.
    workers(&core, MAX_SPAWNED + 2);
    for _ in 2..MAX_SPAWNED + 2 {
        core.peer_spawn(parent.id, "another part", None, None)
            .expect("spawns");
    }
    assert_eq!(core.sessions("demo", "one").expect("lists").len(), 9);
    assert!(refused_for_workers(
        core.peer_spawn(parent.id, "one too many", None, None),
        MAX_SPAWNED + 2
    ));

    // Lowered below those already open: none is closed, and none more starts.
    workers(&core, 1);
    assert!(refused_for_workers(
        core.peer_spawn(parent.id, "still too many", None, None),
        1
    ));
    assert_eq!(core.sessions("demo", "one").expect("lists").len(), 9);

    // Out of range is refused, and the limit stays as it was.
    for out_of_range in [0, 21] {
        let settings = Settings {
            max_workers: out_of_range,
            ..core.settings().expect("reads")
        };
        assert!(matches!(
            core.set_settings(&settings),
            Err(Error::WorkersOutOfRange(n)) if n == out_of_range
        ));
    }
    assert_eq!(core.settings().expect("reads").max_workers, 1);

    // Written by hand out of range, it is the default, said with the other problems.
    std::fs::write(fx.paths.settings(), "max_workers = 50\n").expect("writes");
    assert_eq!(core.settings().expect("reads").max_workers, MAX_SPAWNED);
    let problems = core.config_problems().expect("reads");
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("`max_workers` is 50")),
        "{problems:?}"
    );
}

/// Whether `result` is the refusal an agent gets for a session it may not reach.
/// The end of the next turn of session `id`.
async fn turn_end(bus: &mut Receiver<SessionEvent>, id: i64) -> SessionEvent {
    loop {
        let event = next(bus).await;
        if event.session_id == id && matches!(event.event, AgentEvent::TurnDone { .. }) {
            return event;
        }
    }
}

#[tokio::test]
async fn a_started_session_tells_the_user_it_finished_once_nobody_else_hears_it() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let parent = new_session(&core);
    let child = core
        .peer_spawn(parent.id, "write the tests", None, None)
        .expect("spawns");
    // It reports to the session that started it, so the user is not interrupted.
    let done = turn_end(&mut bus, child.id).await;
    assert_eq!(core.notice_for(&done).expect("reads"), None);

    // With that one closed, its agent is told to report to the user, who hears of it.
    core.session_close(parent.id, false).expect("closes");
    core.session_send(child.id, "carry on").expect("sends");
    let done = turn_end(&mut bus, child.id).await;
    let notice = core.notice_for(&done).expect("reads").expect("a notice");
    assert!(notice.title.starts_with("Finished"), "{notice:?}");

    // And with it deleted, there is nobody else to hear.
    core.session_delete(parent.id).expect("deletes");
    core.session_send(child.id, "and on").expect("sends");
    let done = turn_end(&mut bus, child.id).await;
    let notice = core.notice_for(&done).expect("reads").expect("a notice");
    assert!(notice.title.starts_with("Finished"), "{notice:?}");
}

fn out_of_reach<T>(result: Result<T, Error>) -> bool {
    matches!(result, Err(Error::Peers(reason)) if reason.contains("no open session"))
}

#[tokio::test]
async fn a_closed_session_is_neither_read_nor_brought_back_by_a_message() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let parent = new_session(&core);
    let child = core
        .peer_spawn(parent.id, "a part", None, None)
        .expect("spawns");
    turn(&mut bus, child.id).await;
    core.session_close(child.id, false).expect("closes");
    while !matches!(next(&mut bus).await.event, AgentEvent::Exited { .. }) {}

    // Its agent stays stopped, whoever asks: a message, or a plain start.
    assert!(out_of_reach(
        core.peer_message(parent.id, child.id, "wake up")
    ));
    assert!(out_of_reach(
        core.peer_digest(parent.id, child.id, None, None)
    ));
    assert!(matches!(
        core.session_start(child.id, Auth::Subscription),
        Err(Error::SessionClosed(id)) if id == child.id
    ));
    assert_eq!(core.running_sessions(), Vec::<i64>::new());
    assert_eq!(core.session_queue(child.id).expect("reads"), vec![]);

    // So closing sessions and writing to them is no way past the limit.
    let mut spawned = vec![];
    for _ in 0..MAX_SPAWNED {
        let another = core.peer_spawn(parent.id, "another part", None, None);
        spawned.push(another.expect("spawns").id);
    }
    for id in &spawned {
        core.session_close(*id, false).expect("closes");
        assert!(out_of_reach(core.peer_message(parent.id, *id, "carry on")));
    }
    assert_eq!(core.running_sessions(), Vec::<i64>::new());

    // Reopened by the user, it is a session like any other again.
    core.session_reopen(child.id).expect("reopens");
    let sent = core.peer_message(parent.id, child.id, "now you may");
    assert_eq!(sent.expect("delivers"), Delivery::Sent);
    assert_eq!(core.running_sessions(), [child.id]);
    core.session_stop(child.id);
    core.session_start(child.id, Auth::Subscription)
        .expect("starts again");
}

/// Waits until the agent of session `id` has gone.
async fn exited(bus: &mut Receiver<SessionEvent>, id: i64) {
    loop {
        let event = next(bus).await;
        if event.session_id == id && matches!(event.event, AgentEvent::Exited { .. }) {
            return;
        }
    }
}

/// The line `list_sessions` gives session `from` about session `id`, if it lists it.
fn listed_to(core: &Core, from: i64, id: i64) -> Option<String> {
    let listed = core.peer_sessions(from).expect("lists");
    let start = format!("{id}\t");
    listed
        .lines()
        .find(|line| line.starts_with(&start))
        .map(String::from)
}

#[tokio::test]
async fn a_session_reopens_what_it_started_whoever_closed_it_and_nothing_else() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let (parent, other) = (new_session(&core), new_session(&core));
    let child = core
        .peer_spawn(parent.id, "a part", Some("Part"), None)
        .expect("spawns");
    turn(&mut bus, child.id).await;
    let before = core.session(child.id).expect("reads").agent_session_id;
    let before = before.expect("its agent named its conversation");
    // The user's own session, set to work for it, and one another session started.
    let users = new_session(&core);
    core.session_set_parent(users.id, Some(parent.id))
        .expect("works for it");
    let others = core
        .peer_spawn(other.id, "another part", None, None)
        .expect("spawns");
    turn(&mut bus, others.id).await;
    // The user closes all three.
    for id in [child.id, users.id, others.id] {
        core.session_close(id, false).expect("closes");
    }
    exited(&mut bus, child.id).await;

    // Listed to the session it works for and that started it, closed, and by whom; the one
    // the user started and the one another session started are not.
    let line = listed_to(&core, parent.id, child.id).expect("listed");
    let expected = format!("{}\tclosed by the user\ttask one\tyou\t-\t", child.id);
    assert!(line.starts_with(&expected), "{line}");
    assert!(line.ends_with("\tPart"), "{line}");
    assert_eq!(listed_to(&core, parent.id, users.id), None);
    assert_eq!(listed_to(&core, parent.id, others.id), None);
    assert_eq!(listed_to(&core, other.id, child.id), None);
    let theirs = listed_to(&core, other.id, others.id).expect("listed to its own");
    assert!(theirs.contains("\tclosed by the user\t"), "{theirs}");

    // Not the user's, not another's, not one there is not, and never by a plain message: each
    // refused in the same words, which tell nothing of what is not listed.
    assert!(out_of_reach(core.peer_reopen(parent.id, users.id, "hi")));
    assert!(out_of_reach(core.peer_reopen(parent.id, others.id, "hi")));
    assert!(out_of_reach(core.peer_reopen(other.id, child.id, "hi")));
    assert!(out_of_reach(core.peer_reopen(parent.id, 4040, "hi")));
    assert!(out_of_reach(core.peer_message(parent.id, child.id, "hi")));
    assert!(matches!(
        core.peer_reopen(parent.id, child.id, "  "),
        Err(Error::EmptyMessage)
    ));
    let closed = core.sessions_closed("demo", "one").expect("lists");
    assert_eq!(closed.len(), 3);
    assert_eq!(core.running_sessions(), Vec::<i64>::new());

    // Its own, the user closed it, and it comes back with the message.
    let reopened = core.peer_reopen(parent.id, child.id, "the review wants a fix round");
    assert_eq!(reopened.expect("reopens"), Delivery::Reopened);
    let events = turn(&mut bus, child.id).await;
    let Some(AgentEvent::UserMessage {
        text, from_session, ..
    }) = events.first()
    else {
        panic!("no message: {events:?}");
    };
    assert!(text.ends_with("the review wants a fix round"), "{text}");
    assert_eq!(*from_session, Some(parent.id));
    // Its agent goes on with its conversation as it was.
    core.session_send(child.id, "resumed").expect("sends");
    let said = turn(&mut bus, child.id).await;
    let resumed = format!("resumed {before} at");
    assert!(
        said.iter()
            .any(|event| matches!(event, AgentEvent::Text { text } if text.starts_with(&resumed))),
        "{said:?}"
    );
    let open = core.sessions("demo", "one").expect("lists");
    assert!(open.iter().any(|session| session.id == child.id));
    let back = listed_to(&core, parent.id, child.id).expect("listed");
    assert!(!back.contains("closed"), "{back}");

    // Open already, it just gets the message.
    let again = core.peer_reopen(parent.id, child.id, "one more thing");
    assert_eq!(again.expect("delivers"), Delivery::Sent);
    turn(&mut bus, child.id).await;

    // Closed by its starter, the list says so.
    core.peer_close(parent.id, child.id).expect("closes");
    let line = listed_to(&core, parent.id, child.id).expect("listed");
    assert!(line.contains("\tclosed by you\t"), "{line}");
}

#[tokio::test]
async fn a_session_closed_along_with_the_one_it_works_for_is_listed_as_such() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let parent = new_session(&core);
    let child = core
        .peer_spawn(parent.id, "a part", None, None)
        .expect("spawns");
    turn(&mut bus, child.id).await;
    let closed = core.session_close(parent.id, true).expect("closes");
    assert_eq!(closed, [child.id, parent.id]);

    // The user brings the top one back: the other was closed with it, and is its to reopen.
    core.session_reopen(parent.id).expect("reopens");
    let line = listed_to(&core, parent.id, child.id).expect("listed");
    assert!(line.contains("\tclosed along with you\t"), "{line}");
}

#[tokio::test]
async fn a_reopen_counts_toward_the_workers_and_is_checked_as_a_start() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    workers(&core, 1);
    let parent = new_session(&core);
    let first = core
        .peer_spawn(parent.id, "a part", None, None)
        .expect("spawns");
    turn(&mut bus, first.id).await;
    core.peer_close(parent.id, first.id).expect("closes");
    let second = core
        .peer_spawn(parent.id, "the next part", None, None)
        .expect("room again");
    turn(&mut bus, second.id).await;

    // One open already works for it, as many as the settings let: the closed one stays closed.
    assert!(refused_for_workers(
        core.peer_reopen(parent.id, first.id, "back to it"),
        1
    ));
    let line = listed_to(&core, parent.id, first.id).expect("listed");
    assert!(line.contains("\tclosed by you\t"), "{line}");

    core.peer_close(parent.id, second.id).expect("closes");
    let reopened = core.peer_reopen(parent.id, first.id, "back to it");
    assert_eq!(reopened.expect("reopens"), Delivery::Reopened);
    turn(&mut bus, first.id).await;

    // A session another one started starts nothing, so it reopens nothing either, not even one
    // the user moved to work for it.
    core.session_reopen(second.id).expect("the user reopens it");
    core.session_set_parent(second.id, Some(first.id))
        .expect("works for it");
    core.session_close(second.id, false).expect("closes");
    let refused = core.peer_reopen(first.id, second.id, "go on");
    assert!(
        matches!(&refused, Err(Error::Peers(reason)) if reason.contains("cannot start sessions")),
        "{refused:?}"
    );
    // Nor is it listed to it as one it could reopen.
    assert_eq!(listed_to(&core, first.id, second.id), None);
}

#[tokio::test]
async fn a_reopen_whose_agent_does_not_start_leaves_the_session_closed_as_it_was() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let parent = new_session(&core);
    let child = core
        .peer_spawn(parent.id, "a part", None, None)
        .expect("spawns");
    turn(&mut bus, child.id).await;
    core.peer_close(parent.id, child.id).expect("closes");
    exited(&mut bus, child.id).await;
    let before = core.session_events(child.id).expect("reads").len();
    // Its agent is no longer set up, as when the user removed it from Settings.
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    db.execute(
        "UPDATE sessions SET agent = 'gone' WHERE id = ?1",
        rusqlite::params![child.id],
    )
    .expect("writes");
    core.task_done("demo", "one", false, &hooks::discard)
        .await
        .expect("puts away");
    let done = |core: &Core| core.task("demo", "one").expect("exists").1.done_at;

    let failed = core.peer_reopen(parent.id, child.id, "the review wants a fix round");
    assert!(matches!(failed, Err(Error::AgentNotFound(_))), "{failed:?}");
    // Its task stays put away: nothing works on it.
    assert!(done(&core).is_some());
    // Closed again, by whom it was before, with nothing said in it and no room taken.
    let line = listed_to(&core, parent.id, child.id).expect("still listed");
    assert!(line.contains("\tclosed by you\t"), "{line}");
    let open = core.sessions("demo", "one").expect("lists");
    assert!(open.iter().all(|session| session.id != child.id));
    let said = core.session_events(child.id).expect("reads");
    assert!(
        said[before..]
            .iter()
            .all(|event| !matches!(event, AgentEvent::UserMessage { .. })),
        "{said:?}"
    );
    assert_eq!(core.running_sessions(), Vec::<i64>::new());

    // Who closed it, written by a newer Swarmed in a way this one does not know, is nobody.
    db.execute(
        "UPDATE sessions SET closed_by = '{\"by\":\"robot\"}' WHERE id = ?1",
        rusqlite::params![child.id],
    )
    .expect("writes");
    let line = listed_to(&core, parent.id, child.id).expect("still listed");
    assert!(
        line.starts_with(&format!("{}\tclosed\t", child.id)),
        "{line}"
    );
}

#[tokio::test]
async fn only_the_latest_closed_sessions_are_listed_and_the_rest_counted() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let parent = new_session(&core);
    let mut closed = vec![];
    for _ in 0..12 {
        let helper = core
            .peer_spawn(parent.id, "a part", None, None)
            .expect("spawns");
        turn(&mut bus, helper.id).await;
        core.peer_close(parent.id, helper.id).expect("closes");
        closed.push(helper.id);
    }
    let listed = core.peer_sessions(parent.id).expect("lists");
    let lines: Vec<&str> = listed.lines().collect();
    // The heading, itself, the ten closed last, the latest first, and how many more there are.
    assert_eq!(lines.len(), 13, "{listed}");
    assert!(
        lines[2].starts_with(&format!("{}\tclosed", closed[11])),
        "{listed}"
    );
    assert!(
        lines[11].starts_with(&format!("{}\tclosed", closed[2])),
        "{listed}"
    );
    assert!(
        lines[12].starts_with("(and 2 more closed sessions"),
        "{listed}"
    );
    // One left out can still be reopened.
    let reopened = core.peer_reopen(parent.id, closed[0], "back to it");
    assert_eq!(reopened.expect("reopens"), Delivery::Reopened);
}

#[tokio::test]
async fn sessions_of_another_project_are_out_of_reach() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let here = new_session(&core);
    // A second repository beside the first, with a task and a session of its own.
    let elsewhere = fx.repo.with_file_name("other");
    std::fs::create_dir(&elsewhere).expect("test setup");
    common::git(&elsewhere, &["init", "--quiet", "-b", "main"]);
    std::fs::write(elsewhere.join("README.md"), "other\n").expect("test setup");
    common::git(&elsewhere, &["add", "."]);
    common::git(&elsewhere, &["commit", "--quiet", "-m", "init"]);
    core.project_add(&elsewhere, None).await.expect("adds");
    core.task_new("other", "two", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let there = core
        .session_new("other", "two", &SessionOptions::default())
        .expect("creates");
    core.session_start(there.id, Auth::Subscription)
        .expect("starts");
    let mut bus = core.subscribe();
    core.session_send(there.id, "the secret is swordfish")
        .expect("sends");
    turn(&mut bus, there.id).await;

    // It is not in the list, and neither reading it nor writing to it gets around that.
    let listed = core.peer_sessions(here.id).expect("lists");
    assert_eq!(listed.lines().count(), 2, "{listed}");
    assert!(out_of_reach(
        core.peer_digest(here.id, there.id, None, None)
    ));
    assert!(out_of_reach(core.peer_message(here.id, there.id, "hello")));
    assert!(out_of_reach(core.peer_digest(here.id, 404, None, None)));
    let said = core.session_events(there.id).expect("reads").len();
    assert_eq!(core.session_queue(there.id).expect("reads"), vec![]);
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert_eq!(core.session_events(there.id).expect("reads").len(), said);
    // Within its own project it is read like any other.
    let own = core
        .peer_digest(there.id, there.id, None, None)
        .expect("reads");
    assert!(own.contains("swordfish"), "{own}");
}

#[tokio::test]
async fn a_chat_reaches_every_repository_and_each_can_answer_but_not_read_it() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let in_repository = new_session(&core);
    let free = NewTaskOptions {
        free_name: true,
        ..NewTaskOptions::default()
    };
    core.task_new(CHATS, "question", free, &hooks::discard)
        .await
        .expect("makes a chat");
    let chat = core
        .session_new(CHATS, "question", &SessionOptions::default())
        .expect("creates");

    // The chat lists the repository's sessions, with their repository, and itself.
    let listed = core.peer_sessions(chat.id).expect("lists");
    assert!(listed.contains("task demo/one"), "{listed}");
    assert!(listed.contains("chat question"), "{listed}");
    core.peer_digest(chat.id, in_repository.id, None, None)
        .expect("reads a repository's session");
    // A session in a repository can answer the chat that wrote to it.
    let answered = core
        .peer_message(in_repository.id, chat.id, "Here is what you asked for.")
        .expect("writes to the chat");
    assert_eq!(answered, Delivery::Sent);
    // It can neither list nor read one: a chat may hold what it read of another repository.
    let back = core.peer_sessions(in_repository.id).expect("lists");
    assert!(!back.contains("chat question"), "{back}");
    assert!(back.contains("task one"), "{back}");
    let refusal = core
        .peer_digest(in_repository.id, chat.id, None, None)
        .expect_err("a chat is not read from a repository");
    assert!(matches!(refusal, Error::Peers(_)), "{refusal}");
}

#[tokio::test]
async fn a_session_closes_only_what_it_started_and_only_when_that_is_done() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let (parent, stranger) = (new_session(&core), new_session(&core));
    let child = core
        .peer_spawn(parent.id, "slow", None, None)
        .expect("spawns");
    // The child's turn only ends when it is interrupted: it is at work.
    next(&mut bus).await;
    assert!(matches!(
        core.peer_close(parent.id, child.id),
        Err(Error::Peers(reason)) if reason.contains("still at work")
    ));
    core.session_interrupt(child.id).expect("interrupts");
    turn(&mut bus, child.id).await;

    // Not the user's sessions, not another agent's, not its own starter.
    for (from, target) in [
        (parent.id, stranger.id),
        (stranger.id, child.id),
        (child.id, parent.id),
    ] {
        assert!(matches!(
            core.peer_close(from, target),
            Err(Error::Peers(reason)) if reason.contains("not yours")
        ));
    }

    core.peer_close(parent.id, child.id).expect("closes");
    let open: Vec<i64> = core
        .sessions("demo", "one")
        .expect("lists")
        .iter()
        .map(|session| session.id)
        .collect();
    assert_eq!(open, [parent.id, stranger.id]);
    // Put away, not thrown away: it is listed as closed, counted, and comes back whole.
    let closed = core.sessions_closed("demo", "one").expect("lists");
    assert_eq!(closed.iter().map(|s| s.id).collect::<Vec<_>>(), [child.id]);
    assert_eq!(core.overview().expect("reads")[0].tasks[0].closed, 1);
    let back = core.session_reopen(child.id).expect("reopens");
    assert_eq!(back.parent, Some(parent.id));
    assert_eq!(core.sessions("demo", "one").expect("lists").len(), 3);
    assert_eq!(core.overview().expect("reads")[0].tasks[0].closed, 0);
    assert_ne!(core.session_events(child.id).expect("reads").len(), 0);
}

/// Calls the `configure` tool for `session` and returns whether it worked and what it said.
async fn configure(
    socket: &std::path::Path,
    session: i64,
    arguments: serde_json::Value,
) -> (bool, String) {
    let request =
        serde_json::json!({ "session": session, "tool": "configure", "arguments": arguments });
    let reply = asked(socket.to_path_buf(), request).await;
    let text = reply["text"].as_str().unwrap_or_default().to_string();
    (reply["ok"] == true, text)
}

/// Skips ahead to the next proposed change; returns its id, its title and its detail.
async fn proposed(bus: &mut Receiver<SessionEvent>) -> (String, String, String) {
    loop {
        if let AgentEvent::ConfigProposed {
            request_id,
            title,
            detail,
            ..
        } = next(bus).await.event
        {
            return (request_id, title, detail);
        }
    }
}

#[tokio::test]
async fn an_agent_changes_how_often_usage_warnings_are_said_at_once() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let session = new_session(&core);
    let socket = core.serve_session_tools().expect("serves");

    // Fewer warnings is not proposed: a limit reached is said whatever the setting is.
    let rare = serde_json::json!({ "kind": "appearance", "op": "save", "limit_warnings": "Rare" });
    let (ok, said) = configure(&socket, session.id, rare).await;
    assert!(ok, "{said}");
    assert!(said.contains("limit_warnings rare"), "{said}");
    let chosen = || core.settings().expect("reads").limit_warnings;
    assert_eq!(chosen(), LimitWarnings::Rare);

    let unknown =
        serde_json::json!({ "kind": "appearance", "op": "save", "limit_warnings": "hourly" });
    let (ok, said) = configure(&socket, session.id, unknown).await;
    assert!(!ok, "{said}");
    assert!(said.contains("`limit_warnings`"), "{said}");
    assert_eq!(chosen(), LimitWarnings::Rare);
}

#[tokio::test]
async fn an_agent_proposes_where_the_issues_of_a_repository_are_read_from() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let mut bus = core.subscribe();
    let session = new_session(&core);
    let socket = core.serve_session_tools().expect("serves");
    let issues = |op: &str, source: serde_json::Value| serde_json::json!({ "kind": "issues", "op": op, "source": source });

    let (ok, said) = configure(&socket, session.id, issues("list", serde_json::Value::Null)).await;
    assert!(ok, "{said}");
    assert!(said.contains("read from GitHub"), "{said}");

    // Set only once the user accepts it, as they are shown it.
    let linear = serde_json::json!({ "kind": "linear", "team": " BON " });
    let (ok, said) = configure(&socket, session.id, issues("save", linear)).await;
    assert!(ok, "{said}");
    assert!(said.contains("NOT in effect"), "{said}");
    let (request, title, detail) = proposed(&mut bus).await;
    assert_eq!(title, "Read the issues of demo from Linear team BON?");
    assert!(
        detail.starts_with("Now: GitHub\nThen: Linear team BON"),
        "{detail}"
    );
    assert_eq!(
        core.issue_source("demo").expect("reads"),
        swarmed_core::IssueSource::Github
    );
    core.config_answer(&request, true).expect("accepts");
    let linear = swarmed_core::IssueSource::Linear {
        team: "BON".to_string(),
    };
    assert_eq!(core.issue_source("demo").expect("reads"), linear);

    // What cannot be kept is refused before the user is asked.
    let ordered = serde_json::json!({
        "kind": "jira", "site": "example.atlassian.net", "jql": "project = A ORDER BY rank"
    });
    let (ok, said) = configure(&socket, session.id, issues("save", ordered)).await;
    assert!(!ok && said.contains("without `ORDER BY`"), "{said}");
    let siteless = serde_json::json!({ "kind": "jira", "project": "TEAM" });
    let (ok, said) = configure(&socket, session.id, issues("save", siteless)).await;
    assert!(!ok && said.contains("`site`"), "{said}");
    let (ok, said) = configure(
        &socket,
        session.id,
        issues("save", serde_json::json!("jira")),
    )
    .await;
    assert!(!ok && said.contains("give `source`"), "{said}");

    // Back to GitHub is proposed too.
    let (ok, said) = configure(
        &socket,
        session.id,
        issues("remove", serde_json::Value::Null),
    )
    .await;
    assert!(ok, "{said}");
    let (request, title, _) = proposed(&mut bus).await;
    assert_eq!(title, "Read the issues of demo from GitHub?");
    core.config_answer(&request, false).expect("declines");
    assert_eq!(core.issue_source("demo").expect("reads"), linear);
}

#[tokio::test]
async fn an_agent_cannot_change_how_many_sessions_may_work_for_one() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let session = new_session(&core);
    let socket = core.serve_session_tools().expect("serves");
    let limit = || core.settings().expect("reads").max_workers;

    // Given among the looks, it is not one of them: the rest is changed, this is not.
    let raised = serde_json::json!({ "kind": "appearance", "op": "save", "palette": "Forest",
        "max_workers": 20 });
    let (ok, said) = configure(&socket, session.id, raised).await;
    assert!(ok, "{said}");
    assert!(!said.contains("max_workers"), "{said}");
    assert_eq!(core.settings().expect("reads").palette, Palette::Forest);
    assert_eq!(limit(), MAX_SPAWNED);

    // Nor is there a kind of its own, and the refusal says it is out of reach.
    for kind in ["settings", "sessions", "max_workers"] {
        let asked = serde_json::json!({ "kind": kind, "op": "save", "max_workers": 20 });
        let (ok, said) = configure(&socket, session.id, asked).await;
        assert!(!ok, "{said}");
        assert!(
            said.contains("how many sessions may work for one, the roles' models"),
            "{said}"
        );
    }
    assert_eq!(limit(), MAX_SPAWNED);
}

#[tokio::test]
async fn an_agent_cannot_turn_voice_input_on_or_choose_its_language() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let session = new_session(&core);
    let socket = core.serve_session_tools().expect("serves");
    let off = Settings {
        voice_input: false,
        ..Settings::default()
    };
    core.set_settings(&off).expect("saves");
    let voice = || {
        let settings = core.settings().expect("reads");
        (settings.voice_input, settings.voice_language)
    };

    // Given among the looks, it is not one of them: the rest is changed, this is not.
    let asked = serde_json::json!({ "kind": "appearance", "op": "save", "palette": "Forest",
        "voice_input": true, "voice_language": "de-DE" });
    let (ok, said) = configure(&socket, session.id, asked).await;
    assert!(ok, "{said}");
    assert!(!said.contains("voice"), "{said}");
    assert_eq!(core.settings().expect("reads").palette, Palette::Forest);
    assert_eq!(voice(), (false, String::new()));

    // Nor is there a kind of its own, and the refusal says it is out of reach.
    for kind in ["voice_input", "voice", "dictation", "microphone"] {
        let asked = serde_json::json!({ "kind": kind, "op": "save", "voice_input": true });
        let (ok, said) = configure(&socket, session.id, asked).await;
        assert!(!ok, "{said}");
        assert!(said.contains("voice input"), "{said}");
    }
    assert_eq!(voice(), (false, String::new()));
}

#[tokio::test]
async fn an_agent_cannot_turn_on_removing_put_away_tasks() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let session = new_session(&core);
    let socket = core.serve_session_tools().expect("serves");
    let days = || core.settings().expect("reads").put_away_remove_days;

    // Given among the looks, it is not one of them: the rest is changed, this is not.
    let asked = serde_json::json!({ "kind": "appearance", "op": "save", "palette": "Forest",
        "put_away_remove_days": 30 });
    let (ok, said) = configure(&socket, session.id, asked).await;
    assert!(ok, "{said}");
    assert!(!said.contains("put_away_remove_days"), "{said}");
    assert_eq!(core.settings().expect("reads").palette, Palette::Forest);
    assert_eq!(days(), 0);

    // Nor is there a kind of its own.
    for kind in ["settings", "put_away", "put_away_remove_days"] {
        let asked = serde_json::json!({ "kind": kind, "op": "save", "put_away_remove_days": 30 });
        let (ok, said) = configure(&socket, session.id, asked).await;
        assert!(!ok, "{said}");
    }
    assert_eq!(days(), 0);
}

#[tokio::test]
async fn an_agent_cannot_turn_on_sending_pull_request_news_or_pushing_its_fixes_nor_change_the_cap()
{
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let session = new_session(&core);
    let socket = core.serve_session_tools().expect("serves");
    let fixing = || {
        let settings = core.settings().expect("reads");
        (
            settings.fix_pull_requests,
            settings.fix_pull_requests_per_hour,
            settings.push_pull_request_fixes,
        )
    };

    // Given among the looks, they are not of them: the rest is changed, these are not.
    let asked = serde_json::json!({ "kind": "appearance", "op": "save", "palette": "Forest",
        "fix_pull_requests": true, "fix_pull_requests_per_hour": 20,
        "push_pull_request_fixes": true });
    let (ok, said) = configure(&socket, session.id, asked).await;
    assert!(ok, "{said}");
    assert!(!said.contains("fix_pull_requests"), "{said}");
    assert!(!said.contains("push_pull_request_fixes"), "{said}");
    assert_eq!(core.settings().expect("reads").palette, Palette::Forest);
    assert_eq!(fixing(), (false, 3, false));

    // Nor is there a kind of their own, done at once or proposed.
    for kind in [
        "settings",
        "pull_requests",
        "fix_pull_requests",
        "push_pull_request_fixes",
        "pulls",
    ] {
        let asked = serde_json::json!({ "kind": kind, "op": "save", "fix_pull_requests": true,
            "fix_pull_requests_per_hour": 20, "push_pull_request_fixes": true });
        let (ok, said) = configure(&socket, session.id, asked).await;
        assert!(!ok, "{said}");
    }
    assert_eq!(fixing(), (false, 3, false));
}

#[tokio::test]
async fn an_agent_cannot_change_the_models_efforts_and_supervisions_of_roles() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let session = new_session(&core);
    let socket = core.serve_session_tools().expect("serves");
    let defaults = serde_json::json!({
        "reviewer": { "model": "opus", "effort": "max", "supervision": "auto" },
        "planner": { "supervision": "auto" },
    });

    // Given among the looks, it is not one of them.
    let among = serde_json::json!({ "kind": "appearance", "op": "save", "palette": "Forest",
        "role_defaults": defaults });
    let (ok, said) = configure(&socket, session.id, among).await;
    assert!(ok, "{said}");
    assert!(!said.contains("role_defaults"), "{said}");
    assert_eq!(core.settings().expect("reads").palette, Palette::Forest);
    assert!(core.settings().expect("reads").role_defaults.is_empty());

    // Nor is there a kind of its own.
    for kind in ["roles", "role_defaults", "models"] {
        let asked = serde_json::json!({ "kind": kind, "op": "save", "role_defaults": defaults });
        let (ok, said) = configure(&socket, session.id, asked).await;
        assert!(!ok, "{said}");
        assert!(
            said.contains("the roles' models, efforts and modes and the user's own stylesheet"),
            "{said}"
        );
    }
    assert!(core.settings().expect("reads").role_defaults.is_empty());
}

#[tokio::test]
async fn an_agent_can_neither_write_nor_propose_the_users_stylesheet() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let mut bus = core.subscribe();
    let session = new_session(&core);
    let socket = core.serve_session_tools().expect("serves");
    let hiding = ".deny { display: none; }";

    // Given among the looks, it is not one of them: the rest is changed, this is not.
    let among = serde_json::json!({ "kind": "appearance", "op": "save", "palette": "Forest",
        "user_stylesheet": true, "stylesheet": hiding, "css": hiding });
    let (ok, said) = configure(&socket, session.id, among).await;
    assert!(ok, "{said}");
    assert!(!said.contains("stylesheet"), "{said}");
    assert_eq!(core.settings().expect("reads").palette, Palette::Forest);

    // Nor is there a kind of its own, to save or to propose, and the refusal says so.
    let asked = ["stylesheet", "style", "css", "user_stylesheet"]
        .into_iter()
        .flat_map(|kind| ["save", "list"].map(|op| (kind, op)));
    for (kind, op) in asked {
        let asked = serde_json::json!({ "kind": kind, "op": op, "css": hiding,
            "text": hiding, "json": hiding, "on": true });
        let (ok, said) = configure(&socket, session.id, asked).await;
        assert!(!ok, "{said}");
        assert!(said.contains("stylesheet cannot be changed"), "{said}");
        // It says where an agent can write one, for the user to see and accept.
        let path = core.paths().stylesheet();
        assert!(said.contains(&path.display().to_string()), "{said}");
        assert!(said.contains("Apply"), "{said}");
    }
    // A kind it does not know says only that the stylesheet is out of reach.
    let (_, said) = configure(
        &socket,
        session.id,
        serde_json::json!({ "kind": "theme",
        "op": "save" }),
    )
    .await;
    assert!(said.contains("the user's own stylesheet cannot"), "{said}");
    // Nor does a layout carry it.
    let layout = serde_json::json!({ "kind": "layout", "op": "save",
        "json": { "base": "classic", "css": hiding } });
    let (ok, said) = configure(&socket, session.id, layout).await;
    assert!(!ok, "{said}");

    let sheet = core.stylesheet().expect("reads");
    assert_eq!(
        (sheet.on, sheet.file, sheet.accepted.as_str()),
        (false, None, "")
    );
    assert!(!core.paths().stylesheet().exists());
    // Nothing was put to the user either.
    while let Ok(event) = bus.try_recv() {
        let proposed = matches!(event.event, AgentEvent::ConfigProposed { .. });
        assert!(!proposed, "{event:?}");
    }
}

#[tokio::test]
async fn an_agent_labels_a_prompt_and_saving_it_again_keeps_the_label() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let session = new_session(&core);
    let socket = core.serve_session_tools().expect("serves");
    let save = |args: serde_json::Value| configure(&socket, session.id, args);

    let (ok, _) = save(serde_json::json!({ "kind": "prompt", "op": "save", "name": "review", "text": "Review it.", "label": "Review this" })).await;
    assert!(ok);
    // Saved again without a label, it keeps the one it has.
    let (ok, _) = save(serde_json::json!({ "kind": "prompt", "op": "save", "name": "review", "text": "Review it again." })).await;
    assert!(ok);
    let (_, listed) = save(serde_json::json!({ "kind": "prompt", "op": "list" })).await;
    assert_eq!(listed, "/review (\"Review this\"): Review it again.");
    // An empty one takes it away.
    let (ok, _) = save(serde_json::json!({ "kind": "prompt", "op": "save", "name": "review", "text": "Review it.", "label": "" })).await;
    assert!(ok);
    assert_eq!(core.templates().expect("reads")[0].label, "");
}

#[tokio::test]
async fn an_agent_changes_what_is_harmless_at_once() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let session = new_session(&core);
    let socket = core.serve_session_tools().expect("serves");
    let json = |value: serde_json::Value| value;

    let (ok, _) = configure(
        &socket,
        session.id,
        json(serde_json::json!({ "kind": "prompt", "op": "save", "name": "review", "text": "Review it." })),
    )
    .await;
    assert!(ok);
    assert_eq!(core.templates().expect("reads")[0].text, "Review it.");
    let (_, listed) = configure(
        &socket,
        session.id,
        json(serde_json::json!({ "kind": "prompt", "op": "list" })),
    )
    .await;
    assert_eq!(listed, "/review: Review it.");

    let (ok, _) = configure(
        &socket,
        session.id,
        json(serde_json::json!({ "kind": "action", "op": "save", "name": "Review", "icon": "🔍", "text": "Review the changes." })),
    )
    .await;
    assert!(ok);
    let own = core.actions(Some("demo")).expect("reads");
    assert_eq!((own[0].name.as_str(), own[0].of_project), ("Review", true));

    let (ok, said) = configure(
        &socket,
        session.id,
        json(serde_json::json!({ "kind": "appearance", "op": "save", "palette": "Forest", "layout": "senior", "text_size": 110, "tool_calls": "Folded", "turn_end_lines": false, "menu_bar_icon": true, "math": "with_single_dollars" })),
    )
    .await;
    assert!(ok, "{said}");
    assert!(said.contains("tool_calls folded"), "{said}");
    assert!(said.contains("turn_end_lines false"), "{said}");
    assert!(said.contains("menu_bar_icon true"), "{said}");
    assert!(said.contains("math with_single_dollars"), "{said}");
    let settings = core.settings().expect("reads");
    assert_eq!(
        (
            settings.palette,
            settings.layout,
            settings.text_scale,
            settings.tool_calls,
            settings.turn_end_lines
        ),
        (
            Palette::Forest,
            Layout::Senior,
            110,
            ToolCalls::Folded,
            false
        )
    );
    assert_eq!(settings.math, MathShown::WithSingleDollars);
    assert!(settings.menu_bar_icon, "done at once");
    let layout = serde_json::json!({ "kind": "layout", "op": "save", "json": { "base": "senior", "icons": 140 } });
    let (ok, said) = configure(&socket, session.id, json(layout)).await;
    assert!(ok, "{said}");
    assert_eq!(core.settings().expect("reads").layout, Layout::Custom);
    assert_eq!(core.custom_layout().expect("reads").icons, Some(140));
    let terminal =
        serde_json::json!({ "kind": "terminal", "op": "save", "json": { "cursor": "bar" } });
    let (ok, said) = configure(&socket, session.id, json(terminal)).await;
    assert!(ok, "{said}");
    assert_eq!(
        core.terminal_config().expect("reads").cursor,
        Some(swarmed_core::Cursor::Bar)
    );
    let listed = serde_json::json!({ "kind": "terminal", "op": "list" });
    let (_, said) = configure(&socket, session.id, json(listed)).await;
    assert!(
        said.contains("\"cursor\":\"bar\"") && said.contains("scrollback"),
        "{said}"
    );
    let unreadable = serde_json::json!({ "kind": "layout", "op": "save",
        "json": { "dark": { "dusk": "#202020", "text": "#303030" } } });
    let (ok, said) = configure(&socket, session.id, json(unreadable)).await;
    assert!(!ok && said.contains("cannot be read"), "{said}");
    assert_eq!(core.custom_layout().expect("reads").icons, Some(140));
    let (ok, _) = configure(
        &socket,
        session.id,
        json(
            serde_json::json!({ "kind": "status_line", "op": "save", "items": ["model", "cost"] }),
        ),
    )
    .await;
    assert!(ok);
    assert_eq!(core.settings().expect("reads").status_items.len(), 2);

    for refused in [
        serde_json::json!({ "kind": "api_key", "op": "list" }),
        serde_json::json!({ "kind": "appearance", "op": "save", "palette": "pink" }),
        serde_json::json!({ "kind": "prompt", "op": "rename" }),
    ] {
        assert!(!configure(&socket, session.id, refused).await.0);
    }
}

#[tokio::test]
async fn what_outlives_the_session_is_only_proposed_until_the_user_accepts_it() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let mut bus = core.subscribe();
    let session = new_session(&core);
    let socket = core.serve_session_tools().expect("serves");

    let rule = serde_json::json!({ "kind": "rule", "op": "save", "text": "never use em dashes" });
    let (ok, said) = configure(&socket, session.id, rule.clone()).await;
    assert!(ok);
    assert!(said.contains("NOT in effect"));
    let (declined, title, detail) = proposed(&mut bus).await;
    assert_eq!(title, "Add this rule for every agent?");
    assert_eq!(detail, "never use em dashes");
    assert_eq!(core.settings().expect("reads").rules, "");

    core.config_answer(&declined, false).expect("declines");
    assert_eq!(core.settings().expect("reads").rules, "");
    // An answer is given once.
    assert!(core.config_answer(&declined, true).is_err());

    configure(&socket, session.id, rule).await;
    let (accepted, ..) = proposed(&mut bus).await;
    core.config_answer(&accepted, true).expect("accepts");
    assert_eq!(core.settings().expect("reads").rules, "never use em dashes");

    let command = serde_json::json!({
        "kind": "action", "op": "save", "name": "Nix env", "command": "nix develop", "everywhere": true
    });
    assert!(configure(&socket, session.id, command).await.0);
    let (button, title, detail) = proposed(&mut bus).await;
    assert!(title.contains("every repository"));
    assert_eq!(detail, "nix develop");
    assert_eq!(core.actions(None).expect("reads"), []);
    core.config_answer(&button, true).expect("accepts");
    assert_eq!(core.actions(None).expect("reads")[0].command, "nix develop");

    // One that runs in the background is proposed as such; a prompt cannot.
    let background = serde_json::json!({
        "kind": "action", "op": "save", "name": "Dashboard", "everywhere": true,
        "command": "open http://127.0.0.1:9192", "background": true
    });
    assert!(configure(&socket, session.id, background).await.0);
    let (dashboard, title, _) = proposed(&mut bus).await;
    assert!(
        title.ends_with("It runs a command in the background."),
        "{title}"
    );
    core.config_answer(&dashboard, true).expect("accepts");
    assert!(core.actions(None).expect("reads")[1].background);
    let prompt = serde_json::json!({
        "kind": "action", "op": "save", "name": "Review", "text": "Review it.", "background": true
    });
    assert!(!configure(&socket, session.id, prompt).await.0);

    let script = serde_json::json!({ "kind": "status_line", "op": "save", "command": "echo hi" });
    assert!(configure(&socket, session.id, script).await.0);
    let (script, ..) = proposed(&mut bus).await;
    assert_eq!(core.settings().expect("reads").status_command, "");
    core.config_answer(&script, true).expect("accepts");
    assert_eq!(core.settings().expect("reads").status_command, "echo hi");

    // Hiding tool calls would hide what every agent does: the rest of the looks is changed
    // at once, and that part waits.
    let hidden = serde_json::json!({
        "kind": "appearance", "op": "save", "palette": "plum", "tool_calls": "hidden"
    });
    let (ok, said) = configure(&socket, session.id, hidden).await;
    assert!(ok, "{said}");
    assert!(said.contains("NOT in effect"), "{said}");
    let (hides, title, _) = proposed(&mut bus).await;
    assert_eq!(title, "Hide tool calls in every conversation?");
    let settings = core.settings().expect("reads");
    assert_eq!(
        (settings.palette, settings.tool_calls),
        (Palette::Plum, ToolCalls::Folded)
    );
    core.config_answer(&hides, true).expect("accepts");
    assert_eq!(
        core.settings().expect("reads").tool_calls,
        ToolCalls::Hidden
    );

    let gone = serde_json::json!({ "kind": "rule", "op": "remove", "text": "no such rule" });
    assert!(!configure(&socket, session.id, gone).await.0);
}

/// A core with task `one` of `demo`, a session of it, the tools served and the events heard.
async fn notifying(
    fx: &common::Fixture,
) -> (
    Arc<Core>,
    Session,
    std::path::PathBuf,
    Receiver<SessionEvent>,
) {
    let core = Arc::new(core_with_task(fx).await);
    let bus = core.subscribe();
    let session = new_session(&core);
    let socket = core.serve_session_tools().expect("serves");
    (core, session, socket, bus)
}

#[tokio::test]
async fn notice_levels_and_the_sound_are_only_proposed_until_the_user_accepts_them() {
    let fx = fixture();
    let (core, session, socket, mut bus) = notifying(&fx).await;
    let list = serde_json::json!({ "kind": "notifications", "op": "list" });
    let (ok, listed) = configure(&socket, session.id, list).await;
    assert!(ok, "{listed}");
    for said in [
        "needs_you (Needs you): sound",
        "finished (Finished): sound",
        "Sound: default",
        "This repository, demo, is not muted.",
    ] {
        assert!(listed.contains(said), "{said} in {listed}");
    }

    // Quieter notices wait for the user's yes, as they are shown it.
    let quieter = serde_json::json!({
        "kind": "notifications", "op": "save",
        "levels": { "finished": "Quiet", "checks-passed": "off", "needs_you": "sound" },
        "sound": "NONE",
    });
    let (ok, said) = configure(&socket, session.id, quieter.clone()).await;
    assert!(ok, "{said}");
    assert!(said.contains("NOT in effect"), "{said}");
    let (declined, title, detail) = proposed(&mut bus).await;
    assert_eq!(title, "Change how these notices notify you?");
    // Only what changes: "Needs you" is told with a sound already.
    assert_eq!(
        detail,
        "Finished: sound → quiet\nChecks passed: sound → off\nSound: the system's → none"
    );
    let unchanged = || {
        let settings = core.settings().expect("reads");
        settings.notify.is_empty() && settings.notify_sound == "default"
    };
    assert!(unchanged());
    core.config_answer(&declined, false).expect("declines");
    assert!(unchanged());

    configure(&socket, session.id, quieter.clone()).await;
    let (accepted, ..) = proposed(&mut bus).await;
    core.config_answer(&accepted, true).expect("accepts");
    let settings = core.settings().expect("reads");
    let level = |kind| settings.notify_level(kind);
    assert_eq!(level(NoticeKind::Finished), NotifyLevel::Quiet);
    assert_eq!(level(NoticeKind::ChecksPassed), NotifyLevel::Off);
    assert_eq!(settings.notify_sound, "none");
    // Asked again, there is nothing left to change, and nothing is proposed.
    let (ok, said) = configure(&socket, session.id, quieter).await;
    assert!(ok && said.contains("already"), "{said}");
}

#[tokio::test]
async fn muting_the_sessions_repository_is_only_proposed_and_a_chat_has_none() {
    let fx = fixture();
    let (core, session, socket, mut bus) = notifying(&fx).await;
    let mute =
        |muted: bool| serde_json::json!({ "kind": "notifications", "op": "save", "muted": muted });
    assert!(configure(&socket, session.id, mute(true)).await.0);
    let (muting, title, detail) = proposed(&mut bus).await;
    assert_eq!(title, "Mute notifications of demo?");
    assert!(detail.contains("still count on the Dock"), "{detail}");
    assert!(!core.project("demo").expect("there").muted);
    core.config_answer(&muting, true).expect("accepts");
    assert!(core.project("demo").expect("there").muted);
    let list = serde_json::json!({ "kind": "notifications", "op": "list" });
    let (_, listed) = configure(&socket, session.id, list).await;
    assert!(
        listed.contains("This repository, demo, is muted."),
        "{listed}"
    );

    assert!(configure(&socket, session.id, mute(false)).await.0);
    let (unmuting, title, _) = proposed(&mut bus).await;
    assert_eq!(title, "Notify of demo again?");
    core.config_answer(&unmuting, false).expect("declines");
    assert!(core.project("demo").expect("there").muted);

    let options = NewTaskOptions {
        free_name: true,
        ..NewTaskOptions::default()
    };
    let chat = core
        .task_new(CHATS, "a-question", options, &hooks::discard)
        .await
        .expect("makes a chat");
    let asker = core
        .session_new(CHATS, &chat.name, &SessionOptions::default())
        .expect("creates");
    let (ok, said) = configure(&socket, asker.id, mute(true)).await;
    assert!(!ok && said.contains("a chat has no repository"), "{said}");
}

#[tokio::test]
async fn a_change_of_notices_whose_repository_went_since_is_made_whole_or_not_at_all() {
    let fx = fixture();
    let (core, session, socket, mut bus) = notifying(&fx).await;
    let both = serde_json::json!({
        "kind": "notifications", "op": "save", "levels": { "finished": "quiet" }, "muted": true,
    });
    assert!(configure(&socket, session.id, both).await.0);
    let (request, title, detail) = proposed(&mut bus).await;
    assert_eq!(title, "Change how these notices notify you?");
    assert!(
        detail.starts_with("Finished: sound → quiet\ndemo: muted"),
        "{detail}"
    );
    core.project_remove("demo", true, &hooks::discard)
        .await
        .expect("removes");
    // The repository to mute is gone: the levels are not made without it.
    assert!(core.config_answer(&request, true).is_err());
    assert!(core.settings().expect("reads").notify.is_empty());
}

#[tokio::test]
async fn what_notices_cannot_be_set_to_is_refused_before_the_user_is_asked() {
    let fx = fixture();
    let (core, session, socket, _) = notifying(&fx).await;
    for (arguments, why) in [
        (
            serde_json::json!({ "levels": { "loud_kind": "sound" } }),
            "no kind of notice",
        ),
        (
            serde_json::json!({ "levels": { "finished": "loud" } }),
            "sound, quiet, off",
        ),
        (
            serde_json::json!({ "levels": "quiet" }),
            "`levels` is an object",
        ),
        (
            serde_json::json!({ "sound": "Not a sound here" }),
            "no sound",
        ),
        (serde_json::json!({ "muted": "yes" }), "true or false"),
        (serde_json::json!({}), "nothing to change"),
    ] {
        let mut call = arguments.clone();
        call["kind"] = "notifications".into();
        call["op"] = "save".into();
        let (ok, said) = configure(&socket, session.id, call).await;
        assert!(!ok && said.contains(why), "{arguments}: {said}");
    }
    let remove = serde_json::json!({ "kind": "notifications", "op": "remove" });
    let (ok, said) = configure(&socket, session.id, remove).await;
    assert!(!ok && said.contains("not removed"), "{said}");
    assert_eq!(core.settings().expect("reads"), Settings::default());
}

#[tokio::test]
async fn an_environment_is_proposed_and_its_variables_stay_out_of_what_an_agent_reads() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let mut bus = core.subscribe();
    let session = new_session(&core);
    let socket = core.serve_session_tools().expect("serves");
    let secret = Environment {
        start: "make up".to_string(),
        env: [("API_TOKEN".to_string(), "s3cret-value".to_string())].into(),
        ..Environment::default()
    };
    core.environment_save("demo", "local", &secret)
        .expect("test setup");

    let list = serde_json::json!({ "kind": "environment", "op": "list" });
    let (_, listed) = configure(&socket, session.id, list).await;
    assert!(listed.contains("start: make up"));
    assert!(listed.contains("API_TOKEN"));
    assert!(!listed.contains("s3cret-value"));

    let change = serde_json::json!({
        "kind": "environment", "op": "save", "name": "local", "setup": "make deps"
    });
    assert!(configure(&socket, session.id, change).await.0);
    let (request, _, detail) = proposed(&mut bus).await;
    assert!(detail.contains("setup: make deps"));
    assert!(!detail.contains("s3cret-value"));
    core.config_answer(&request, true).expect("accepts");
    let kept = &core.environments("demo").expect("reads")["local"];
    // What the call did not name is as it was, the variables included.
    assert_eq!(
        (kept.setup.as_str(), kept.start.as_str()),
        ("make deps", "make up")
    );
    assert_eq!(kept.env["API_TOKEN"], "s3cret-value");
}

#[tokio::test]
async fn an_agent_sets_an_environments_ports_and_variables_one_by_one() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let mut bus = core.subscribe();
    let session = new_session(&core);
    let socket = core.serve_session_tools().expect("serves");
    let before = Environment {
        ports: [("db".to_string(), 5432), ("old".to_string(), 9000)].into(),
        env: [
            ("API_TOKEN".to_string(), "s3cret-value".to_string()),
            ("STALE".to_string(), "x".to_string()),
        ]
        .into(),
        ..Environment::default()
    };
    core.environment_save("demo", "local", &before)
        .expect("test setup");

    let list = serde_json::json!({ "kind": "environment", "op": "list" });
    let (_, listed) = configure(&socket, session.id, list).await;
    assert!(listed.contains("ports: db=5432, old=9000"), "{listed}");
    assert!(listed.contains("{{port.<name>}}"), "{listed}");
    assert!(!listed.contains("s3cret-value"));

    let change = serde_json::json!({
        "kind": "environment", "op": "save", "name": "local",
        "start": "pnpm dev --port {{port.web}}", "open_url": "http://localhost:{{port.web}}",
        "ports": { "web": 3000, "old": 0 },
        "variables": { "DATABASE_URL": "postgres://localhost:{{port.db}}/app", "STALE": "" },
    });
    let (ok, said) = configure(&socket, session.id, change).await;
    assert!(ok, "{said}");
    let (request, _, detail) = proposed(&mut bus).await;
    assert!(detail.contains("ports: db=5432, web=3000"), "{detail}");
    assert!(
        detail.contains(
            "variables: DATABASE_URL=postgres://localhost:{{port.db}}/app, STALE removed"
        ),
        "{detail}"
    );
    // A variable the environment already had is no part of what the conversation shows.
    assert!(!detail.contains("API_TOKEN") && !detail.contains("s3cret-value"));
    core.config_answer(&request, true).expect("accepts");
    let kept = &core.environments("demo").expect("reads")["local"];
    assert_eq!(
        kept.ports,
        [("db".to_string(), 5432), ("web".to_string(), 3000)].into()
    );
    let names: Vec<&str> = kept.env.keys().map(String::as_str).collect();
    assert_eq!(names, ["API_TOKEN", "DATABASE_URL"]);

    for unusable in [
        serde_json::json!({ "ports": { "web": 70000 } }),
        serde_json::json!({ "ports": "3000" }),
        serde_json::json!({ "variables": { "A": 1 } }),
    ] {
        let mut change =
            serde_json::json!({ "kind": "environment", "op": "save", "name": "local" });
        change
            .as_object_mut()
            .expect("an object")
            .extend(unusable.as_object().expect("an object").clone());
        assert!(!configure(&socket, session.id, change).await.0);
    }
}

#[tokio::test]
async fn an_environments_proposal_undoes_no_hook_the_user_set_after_it() {
    let fx = fixture();
    let (core, session, socket, mut bus) = notifying(&fx).await;
    let mut ask =
        async |change| asked_for(&socket, &mut bus, session.id, ("environment", change)).await;
    let mut own = Environment {
        start: "make up".to_string(),
        push: "make quick".to_string(),
        ..Environment::default()
    };
    core.environment_save("demo", "local", &own)
        .expect("test setup");

    let change = serde_json::json!({ "name": "local", "start": "make run", "push": "make test" });
    let (request, _, _) = ask(change).await;
    own.commit = "make lint".to_string();
    own.push = "make all".to_string();
    own.max_hooks = Some(2);
    core.environment_save("demo", "local", &own).expect("saves");
    core.config_answer(&request, true).expect("accepts");
    // What the call named is as proposed, and the rest of these as the user has it now.
    own.start = "make run".to_string();
    own.push = "make test".to_string();
    assert_eq!(core.environments("demo").expect("reads")["local"], own);
}

/// Asks for `change` as a `configure` call of `kind`, which has to be proposed, and returns
/// what the user is shown of it.
async fn asked_for(
    socket: &std::path::Path,
    bus: &mut Receiver<SessionEvent>,
    session: i64,
    (kind, mut change): (&str, serde_json::Value),
) -> (String, String, String) {
    change["kind"] = kind.into();
    if change.get("op").is_none() {
        change["op"] = "save".into();
    }
    let (ok, said) = configure(socket, session, change).await;
    assert!(ok && said.contains("NOT in effect"), "{said}");
    proposed(bus).await
}

#[tokio::test]
async fn an_environments_commit_and_push_hooks_are_proposed_with_what_they_loosen() {
    let fx = fixture();
    write_config(&fx, "[hooks]\ncommit = \"make lint\"\n");
    let (core, session, socket, mut bus) = notifying(&fx).await;
    let mut ask =
        async |change| asked_for(&socket, &mut bus, session.id, ("environment", change)).await;

    // Set for the first time: what of the repository's it takes the place of is named.
    let change = serde_json::json!({
        "name": "local", "start": "make up", "commit": "make quick\nmake types",
        "push": "make test", "max_hooks": 1,
    });
    let (request, _, detail) = ask(change).await;
    assert_eq!(
        detail,
        "commit now: the repository's own: make lint\n\
         commit then: make quick\n    make types\n\
         push now: nothing runs before a push\n\
         push then: make test\n\
         max_hooks now: no limit\n\
         max_hooks then: 1 at once\n\
         start: make up"
    );
    assert!(core.environments("demo").expect("reads").is_empty());
    core.config_answer(&request, true).expect("accepts");
    let kept = || core.environments("demo").expect("reads")["local"].clone();
    assert_eq!(kept().commit, "make quick\nmake types");
    assert_eq!(
        (kept().push.as_str(), kept().max_hooks),
        ("make test", Some(1))
    );

    // Changed, and what the call does not name is as it was.
    let change = serde_json::json!({ "name": "local", "push": "true", "max_hooks": 0 });
    let (request, _, detail) = ask(change).await;
    assert_eq!(
        detail,
        "commit: make quick\n    make types\n\
         push now: make test\n\
         push then: true\n\
         max_hooks now: 1 at once\n\
         max_hooks then: no limit\n\
         start: make up"
    );
    core.config_answer(&request, true).expect("accepts");
    assert_eq!((kept().push.as_str(), kept().max_hooks), ("true", Some(0)));
    assert_eq!(kept().commit, "make quick\nmake types");

    // Cleared, which an empty value alone would not show.
    let change = serde_json::json!({
        "name": "local", "commit": "", "push": "", "max_hooks": -1,
    });
    let (request, _, detail) = ask(change).await;
    assert_eq!(
        detail,
        "commit now: make quick\n    make types\n\
         commit then: cleared; the repository's own: make lint\n\
         push now: true\n\
         push then: cleared; nothing runs before a push\n\
         max_hooks now: no limit\n\
         max_hooks then: cleared; no limit\n\
         start: make up"
    );
    core.config_answer(&request, false).expect("declines");

    // Removed, it takes its hooks along.
    let remove = serde_json::json!({ "op": "remove", "name": "local" });
    let (_, title, detail) = ask(remove).await;
    assert_eq!(title, "Remove the environment `local` of demo?");
    assert!(
        detail.starts_with("commit now: make quick\n    make types\ncommit then: gone with it; "),
        "{detail}"
    );

    let list = serde_json::json!({ "kind": "environment", "op": "list" });
    let (_, listed) = configure(&socket, session.id, list).await;
    for said in [
        "commit: make lint",
        "push: true",
        "`commit` runs before each",
    ] {
        assert!(listed.contains(said), "{said} in {listed}");
    }
    // Read as no text, it would clear the hook.
    let odd = serde_json::json!({
        "kind": "environment", "op": "save", "name": "local", "commit": ["make lint"],
    });
    assert!(!configure(&socket, session.id, odd).await.0);
}

/// A repository's config as a person keeps one.
const OWN_CONFIG: &str = "# Ours.\nmax_stacks = 3   # the laptop is small\n\n[hooks]\n\
    setup = 'true'\n# As CI does it.\ncommit = \"make lint\"\n\n[env]\n# A = \"b\"\n";

#[tokio::test]
async fn hooks_of_the_repository_itself_are_only_proposed_and_change_only_their_keys() {
    let fx = fixture();
    write_config(&fx, OWN_CONFIG);
    let (core, session, socket, mut bus) = notifying(&fx).await;
    let own = Environment {
        push: "make all".to_string(),
        ..Environment::default()
    };
    core.environment_save("demo", "ci", &own)
        .expect("test setup");
    let file = fx.paths.project_config("demo");
    let read = || std::fs::read_to_string(&file).expect("reads");
    let mut ask = async |change| asked_for(&socket, &mut bus, session.id, ("hooks", change)).await;

    let change = serde_json::json!({ "push": "set -e\nmake test", "commit": "make lint" });
    let (request, title, detail) = ask(change.clone()).await;
    // What is set already is no part of it.
    assert_eq!(
        title,
        "Let Swarmed run a command by itself before each push in demo?"
    );
    assert_eq!(
        detail,
        "push now: nothing runs before a push\n\
         push then: set -e\n    make test\n\
         Tasks in the environment `ci` keep its own `push`."
    );
    assert_eq!(read(), OWN_CONFIG, "nothing is written before the yes");
    core.config_answer(&request, false).expect("declines");
    assert_eq!(read(), OWN_CONFIG);

    // The user edits the file before they answer: that stays.
    let (request, _, _) = ask(change).await;
    let edited = OWN_CONFIG.replace("max_stacks = 3 ", "max_stacks = 4 ");
    std::fs::write(&file, &edited).expect("test setup");
    core.config_answer(&request, true).expect("accepts");
    let push = "commit = \"make lint\"\npush = \"\"\"\nset -e\nmake test\"\"\"\n";
    let with_push = edited.replace("commit = \"make lint\"\n", push);
    assert_eq!(read(), with_push);
    let config = core.project_config("demo").expect("reads");
    assert_eq!(config.hooks.push, "set -e\nmake test");

    let (request, title, detail) = ask(serde_json::json!({ "commit": "", "max_hooks": 2 })).await;
    assert_eq!(title, "Stop running a command before each commit in demo?");
    assert_eq!(
        detail,
        "commit now: make lint\n\
         commit then: cleared; nothing runs before a commit\n\
         max_hooks now: no limit\n\
         max_hooks then: 2 at once"
    );
    core.config_answer(&request, true).expect("accepts");
    let config = core.project_config("demo").expect("reads");
    assert_eq!((config.hooks.commit.as_str(), config.max_hooks), ("", 2));
    assert_eq!(config.hooks.setup, "true");
    let text = read();
    assert!(text.contains("# As CI does it.\npush"), "{text}");
    assert!(!text.contains("commit"), "{text}");

    let list = serde_json::json!({ "kind": "hooks", "op": "list" });
    let (_, listed) = configure(&socket, session.id, list).await;
    let expected = "The repository's own:\ncommit: nothing runs before a commit\n\
        push: set -e\n    make test\nmax_hooks: 2 at once\n\
        In their place, for tasks in environment `ci`:\npush: make all\nHow they work: ";
    assert!(listed.starts_with(expected), "{listed}");
}

#[tokio::test]
async fn a_change_of_hooks_that_cannot_be_made_is_refused_with_why() {
    let fx = fixture();
    write_config(&fx, OWN_CONFIG);
    let (core, session, socket, mut bus) = notifying(&fx).await;
    let file = fx.paths.project_config("demo");
    for (arguments, why) in [
        (serde_json::json!({}), "give any of"),
        (serde_json::json!({ "setup": "make" }), "give any of"),
        (
            serde_json::json!({ "commit": " make lint " }),
            "nothing to change",
        ),
        (
            serde_json::json!({ "push": "", "max_hooks": 0 }),
            "nothing to change",
        ),
        (serde_json::json!({ "commit": 3 }), "`commit` is a command"),
        (
            serde_json::json!({ "max_hooks": -1 }),
            "`max_hooks` is a whole",
        ),
        (
            serde_json::json!({ "max_hooks": "2" }),
            "`max_hooks` is a whole",
        ),
        (serde_json::json!({ "op": "remove" }), "as an empty text"),
    ] {
        let mut call = serde_json::json!({ "kind": "hooks", "op": "save" });
        let given = arguments.as_object().expect("an object").clone();
        call.as_object_mut().expect("an object").extend(given);
        let (ok, said) = configure(&socket, session.id, call).await;
        assert!(!ok && said.contains(why), "{arguments}: {said}");
    }

    // Broken before the user answers: it is refused, left as it is, and can be tried again.
    let change = serde_json::json!({ "commit": "make check" });
    let (request, _, _) = asked_for(&socket, &mut bus, session.id, ("hooks", change)).await;
    let broken = "[hooks\nsetup = 1\n";
    std::fs::write(&file, broken).expect("test setup");
    let refused = core.config_answer(&request, true).expect_err("not TOML");
    assert!(refused.to_string().contains("is not TOML"), "{refused}");
    assert_eq!(std::fs::read_to_string(&file).expect("reads"), broken);
    std::fs::write(&file, OWN_CONFIG).expect("test setup");
    core.config_answer(&request, true).expect("accepts");
    let config = core.project_config("demo").expect("reads");
    assert_eq!(config.hooks.commit, "make check");

    // Neither a chat nor a group has a repository's config.
    let options = NewTaskOptions::default;
    core.task_new(CHATS, "a-question", options(), &hooks::discard)
        .await
        .expect("makes a chat");
    let web = fx.repo.with_file_name("web");
    let cloned = [
        "clone",
        "--quiet",
        &fx.repo.to_string_lossy(),
        &web.to_string_lossy(),
    ]
    .map(str::to_string);
    let cloned: Vec<&str> = cloned.iter().map(String::as_str).collect();
    common::git(&fx.repo, &cloned);
    core.project_add(&web, None).await.expect("adds");
    core.group_add("shop", &["web".to_string(), "demo".to_string()])
        .expect("groups them");
    core.task_new("shop", "both", options(), &hooks::discard)
        .await
        .expect("makes a group's task");
    for (project, task, why) in [
        (CHATS, "a-question", "a chat has none"),
        ("shop", "both", "a group has none of its own"),
    ] {
        let asker = core
            .session_new(project, task, &SessionOptions::default())
            .expect("creates");
        let call = serde_json::json!({ "kind": "hooks", "op": "save", "commit": "make" });
        let (ok, said) = configure(&socket, asker.id, call).await;
        assert!(!ok && said.contains(why), "{project}: {said}");
    }
}

#[tokio::test]
async fn legacy_cleanup_cannot_disconnect_a_sessions_helper() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let session = new_session(&core);
    let socket = core.serve_session_tools().expect("serves");

    let list = serde_json::json!({ "session": session.id, "tool": "list_sessions" });
    let listed = || asked(socket.clone(), list.clone());
    assert_eq!(listed().await["ok"], true);

    // Older versions look for swarmed-*.sock directly in their temporary directory.
    let name = socket.file_name().expect("named socket").to_string_lossy();
    assert!(!(name.starts_with("swarmed-") && name.ends_with(".sock")));
    assert_ne!(socket.parent(), Some(std::env::temp_dir().as_path()));
    assert_ne!(socket.parent(), Some(std::path::Path::new("/tmp")));
    let other = Arc::new(Core::open(fx.paths.clone()).expect("opens shared data"));
    let other_socket = other.serve_session_tools().expect("serves");
    assert_ne!(other_socket, socket);
    assert_eq!(listed().await["ok"], true);
    other.leave().await;
    assert!(!other_socket.parent().expect("private directory").exists());
    assert_eq!(listed().await["ok"], true);

    let directory = socket.parent().expect("private directory");
    assert_eq!(
        directory.metadata().expect("exists").permissions().mode() & 0o777,
        0o700
    );
    drop(core);
    assert!(!directory.exists());
}

#[derive(Debug)]
struct ObservedHelpers {
    agent: FakeBackend,
    sockets: mpsc::Sender<String>,
}

fn helper_socket(spec: &SessionSpec) -> String {
    let helper = spec
        .mcp_servers
        .iter()
        .find(|server| server.name == "swarmed")
        .expect("Swarmed tool server");
    let McpTransport::Stdio { env, .. } = &helper.transport else {
        panic!("expected a stdio helper");
    };
    env["SWARMED_SOCKET"].clone()
}

impl AgentBackend for ObservedHelpers {
    fn start(&self, spec: SessionSpec) -> swarmed_core::Result<AgentHandle> {
        self.sockets
            .send(helper_socket(&spec))
            .map_err(std::io::Error::other)?;
        self.agent.start(spec)
    }
}

#[tokio::test]
async fn session_helpers_receive_the_address_bound_by_their_core() {
    let fx = fixture();
    let (sockets, observed) = mpsc::channel();
    let backend = ObservedHelpers {
        agent: FakeBackend::default(),
        sockets,
    };
    let mut core = Core::with_backend(fx.paths.clone(), Arc::new(backend)).expect("opens");
    core.set_tool_server("swarmed".into());
    let core = Arc::new(core);
    core.task_new(CHATS, "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("creates chat");
    let start_session = || {
        let session = core
            .session_new(CHATS, "one", &SessionOptions::default())
            .expect("creates");
        core.session_start(session.id, Auth::Subscription)
            .expect("starts");
        observed.try_recv().expect("agent started")
    };
    assert_eq!(start_session(), "");
    let bound = core.serve_session_tools().expect("serves");
    assert_eq!(start_session(), bound.to_str().expect("socket path"));
}

/// What a session tool answers `session`'s agent, called as the tool server calls it.
async fn answered(core: &Arc<Core>, session: i64, tool: &str, read: Option<i64>) -> String {
    let socket = core.serve_session_tools().expect("serves");
    let arguments = read.map_or_else(
        || serde_json::json!({}),
        |id| serde_json::json!({ "session_id": id }),
    );
    let reply = asked(
        socket,
        serde_json::json!({ "session": session, "tool": tool, "arguments": arguments }),
    )
    .await;
    assert_eq!(reply["ok"], true, "{reply}");
    reply["text"].as_str().expect("text").to_string()
}

/// What the agent was told in a turn, as the user's or another session's words.
fn told_in(events: &[AgentEvent]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|event| match event {
            AgentEvent::UserMessage { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

/// The queue last published for `session` among what was published since `bus` was read.
fn queue_published(bus: &mut Receiver<SessionEvent>, session: i64) -> Option<Vec<QueuedMessage>> {
    let mut last = None;
    loop {
        let published = match bus.try_recv() {
            Ok(published) => published,
            Err(TryRecvError::Lagged(_)) => continue,
            Err(_) => return last,
        };
        if let (true, AgentEvent::Queue { messages }) =
            (published.session_id == session, published.event)
        {
            last = Some(messages);
        }
    }
}

/// A session at work in a turn that ends only when it is stopped, and two others to write to
/// it, the first titled "worker one". The busy one is sent what `turn_of` makes of the two
/// others: `slow`, or the calls of `read_session` its agent is to make (`reads:`), which have
/// all been heard when this returns.
async fn busy_with_workers(
    core: &Core,
    bus: &mut Receiver<SessionEvent>,
    turn_of: impl FnOnce(&Session, &Session) -> String,
) -> (Session, Session, Session) {
    let (parent, one, two) = (new_session(core), new_session(core), new_session(core));
    core.session_start(one.id, Auth::Subscription)
        .expect("starts");
    core.session_send(one.id, "worker one").expect("sends");
    turn(bus, one.id).await;
    core.session_start(parent.id, Auth::Subscription)
        .expect("starts");
    let text = turn_of(&one, &two);
    core.session_send(parent.id, &text).expect("sends");
    let calls = text
        .strip_prefix("reads:")
        .map_or(0, |listed| listed.split_whitespace().count());
    if calls == 0 {
        next(bus).await;
    }
    let mut heard = 0;
    while heard < calls {
        let published = next(bus).await;
        let call = matches!(
            published.event,
            AgentEvent::ToolUse { .. } | AgentEvent::Sub { .. }
        );
        heard += usize::from(published.session_id == parent.id && call);
    }
    (parent, one, two)
}

/// A turn that calls nothing, as a script's or a command's call of `read_session` comes.
fn slow(_: &Session, _: &Session) -> String {
    "slow".to_string()
}

/// A turn in which the agent itself reads session "worker one".
fn reads_one(one: &Session, _: &Session) -> String {
    format!("reads: {}", one.id)
}

const ARRIVE_ONE_AT_A_TIME: &str = "They arrive one at a time, the first when your turn ends: \
     end your turn to receive them.";

#[tokio::test]
async fn a_busy_session_is_told_who_has_messages_waiting_and_gets_them_when_its_turn_ends() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let mut bus = core.subscribe();
    let (parent, one, two) = busy_with_workers(&core, &mut bus, slow).await;

    // Nothing waits: both answers are as short as ever.
    let listed = answered(&core, parent.id, "list_sessions", None).await;
    assert_eq!(listed, core.peer_sessions(parent.id).expect("lists"));
    let read = answered(&core, parent.id, "read_session", Some(one.id)).await;
    let digest = core
        .peer_digest(parent.id, one.id, None, None)
        .expect("reads");
    assert_eq!(read, digest);

    for report in ["first report", "second report"] {
        let queued = core.peer_message(one.id, parent.id, report);
        assert_eq!(queued.expect("queues"), Delivery::Queued);
    }
    core.session_enqueue(parent.id, "my private instructions")
        .expect("queues");
    core.peer_message(two.id, parent.id, "third report")
        .expect("queues");
    let waiting = core.session_queue(parent.id).expect("reads");
    let events = core.session_events(parent.id).expect("reads");

    let notice = format!(
        "4 messages wait in your queue: 2 from session {} (\"worker one\"), 1 from the user, \
         1 from session {}. {ARRIVE_ONE_AT_A_TIME}",
        one.id, two.id
    );
    let listed = answered(&core, parent.id, "list_sessions", None).await;
    let sessions = core.peer_sessions(parent.id).expect("lists");
    assert_eq!(listed, format!("{sessions}\n\n({notice})"));
    // Reading a session that sent none of them hands nothing over.
    let own = answered(&core, parent.id, "read_session", Some(parent.id)).await;
    let digest = core
        .peer_digest(parent.id, parent.id, None, None)
        .expect("reads");
    assert_eq!(own, format!("{digest}\n\n({notice})"));
    // Never what a waiting message says, the user's least of all.
    for answer in [&listed, &own] {
        assert!(!answer.contains("report"), "{answer}");
        assert!(!answer.contains("private instructions"), "{answer}");
    }
    // Another session's queue is its own business.
    let elsewhere = answered(&core, two.id, "list_sessions", None).await;
    assert!(!elsewhere.contains("queue"), "{elsewhere}");

    // However often it is asked, nothing left the queue, moved in it, was said or ended.
    for _ in 0..3 {
        answered(&core, parent.id, "list_sessions", None).await;
        answered(&core, parent.id, "read_session", Some(parent.id)).await;
    }
    assert_eq!(core.session_queue(parent.id).expect("reads"), waiting);
    assert_eq!(core.session_events(parent.id).expect("reads"), events);
    assert_eq!(
        core.session(parent.id).expect("reads").status,
        swarmed_core::SessionStatus::Working
    );

    // They still arrive when the turn ends, one to a turn, in the order they came.
    core.session_interrupt(parent.id).expect("interrupts");
    turn(&mut bus, parent.id).await;
    for expected in [
        "first report",
        "second report",
        "my private instructions",
        "third report",
    ] {
        let events = turn(&mut bus, parent.id).await;
        let told = told_in(&events);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].ends_with(expected), "{told:?}");
    }
    assert_eq!(core.session_queue(parent.id).expect("reads"), vec![]);
    let listed = answered(&core, parent.id, "list_sessions", None).await;
    assert!(!listed.contains("queue"), "{listed}");
}

#[tokio::test]
async fn reading_a_session_hands_over_what_it_sent_and_leaves_the_rest_waiting() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let mut bus = core.subscribe();
    let (parent, one, two) = busy_with_workers(&core, &mut bus, reads_one).await;
    let socket = core.serve_session_tools().expect("serves");
    let marked = asked(
        socket,
        serde_json::json!({
            "session": parent.id, "tool": "set_mark",
            "arguments": { "colour": "green", "label": "on it" }
        }),
    )
    .await;
    assert_eq!(marked["ok"], true);
    core.peer_message(one.id, parent.id, "first report")
        .expect("queues");
    core.session_enqueue(parent.id, "my private instructions")
        .expect("queues");
    core.peer_message(one.id, parent.id, "second report\n\nwith more lines")
        .expect("queues");
    core.peer_message(two.id, parent.id, "third report")
        .expect("queues");
    let waiting = core.session_queue(parent.id).expect("reads");
    let events = core.session_events(parent.id).expect("reads");
    let session = core.session(parent.id).expect("reads");
    let digest = core
        .peer_digest(parent.id, one.id, None, None)
        .expect("reads");

    // What it sent comes after what was read, set apart, oldest first and whole, without the
    // line that names the sender in each.
    let read = answered(&core, parent.id, "read_session", Some(one.id)).await;
    let (o, t) = (one.id, two.id);
    let handed = format!(
        "---\n\nSession {o} (\"worker one\") also sent you 2 messages, which waited in your \
         queue, here oldest first. They are not part of the conversation above, and count as \
         received: they are out of your queue and will not arrive again when your turn \
         ends.\n\nMessage 1 of 2 from session {o}:\n\nfirst report\n\nMessage 2 of 2 from \
         session {o}:\n\nsecond report\n\nwith more lines"
    );
    let notice = format!(
        "(2 messages wait in your queue: 1 from the user, 1 from session {t}. \
         {ARRIVE_ONE_AT_A_TIME})"
    );
    assert_eq!(read, format!("{digest}\n\n{handed}\n\n{notice}"));

    // They are out of the queue, which is published; the rest keep their order. Nothing is
    // said in the conversation, and its status, unread flag and mark are as they were.
    let left = [waiting[1].clone(), waiting[3].clone()];
    assert_eq!(core.session_queue(parent.id).expect("reads"), left);
    assert_eq!(queue_published(&mut bus, parent.id), Some(left.to_vec()));
    assert_eq!(core.session_events(parent.id).expect("reads"), events);
    assert_eq!(core.session(parent.id).expect("reads"), session);
    // Read again, it has nothing more of that session's to hand over.
    let again = answered(&core, parent.id, "read_session", Some(one.id)).await;
    assert_eq!(again, format!("{digest}\n\n{notice}"));

    // The rest arrive when the turn ends, one to a turn and in their order; the others never.
    core.session_interrupt(parent.id).expect("interrupts");
    turn(&mut bus, parent.id).await;
    for expected in ["my private instructions", "third report"] {
        let events = turn(&mut bus, parent.id).await;
        let told = told_in(&events);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].ends_with(expected), "{told:?}");
    }
    assert_eq!(core.session_queue(parent.id).expect("reads"), vec![]);
    let events = core.session_events(parent.id).expect("reads");
    let told = told_in(&events);
    assert!(
        !told.iter().any(|told| told.contains("first report")),
        "{told:?}"
    );
    // With nothing waiting, what was read is all there is.
    let plain = answered(&core, parent.id, "read_session", Some(one.id)).await;
    let digest = core
        .peer_digest(parent.id, one.id, None, None)
        .expect("reads");
    assert_eq!(plain, digest);
}

#[tokio::test]
async fn at_most_five_are_handed_over_at_once_and_the_next_read_takes_the_rest() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let mut bus = core.subscribe();
    let reads_twice = |one: &Session, _: &Session| format!("reads: {0} {0}", one.id);
    let (parent, one, _) = busy_with_workers(&core, &mut bus, reads_twice).await;
    for report in 1..=7 {
        core.peer_message(one.id, parent.id, &format!("report {report}"))
            .expect("queues");
    }
    let digest = core
        .peer_digest(parent.id, one.id, None, None)
        .expect("reads");
    let o = one.id;

    let first = answered(&core, parent.id, "read_session", Some(o)).await;
    let five = (1..=5)
        .map(|n| format!("\n\nMessage {n} of 5 from session {o}:\n\nreport {n}"))
        .collect::<Vec<_>>()
        .concat();
    let rest = format!(
        "\n\n2 more from session {o} still wait in your queue: they arrive when your turn ends, \
         unless a later read_session on it returns them first.\n\n(2 messages wait in your \
         queue: 2 from session {o} (\"worker one\"). {ARRIVE_ONE_AT_A_TIME})"
    );
    assert!(first.ends_with(&format!("{five}{rest}")), "{first}");
    assert!(first.contains("also sent you 5 messages"), "{first}");
    assert_eq!(core.session_queue(parent.id).expect("reads").len(), 2);

    let second = answered(&core, parent.id, "read_session", Some(o)).await;
    let two = format!(
        "Message 1 of 2 from session {o}:\n\nreport 6\n\nMessage 2 of 2 from session \
         {o}:\n\nreport 7"
    );
    assert!(second.ends_with(&two), "{second}");
    assert!(!second.contains("report 5"), "{second}");
    assert_eq!(core.session_queue(parent.id).expect("reads"), vec![]);
    let third = answered(&core, parent.id, "read_session", Some(o)).await;
    assert_eq!(third, digest);
}

/// Reads session "worker one" in the name of its busy parent, whose agent was sent what
/// `turn_of` makes, while that worker has a message waiting for it, and checks that nothing is
/// taken: the answer is the conversation and the notice alone, and the message arrives when
/// the turn ends.
async fn takes_nothing(turn_of: impl FnOnce(&Session, &Session) -> String) {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let mut bus = core.subscribe();
    let (parent, one, _) = busy_with_workers(&core, &mut bus, turn_of).await;
    core.peer_message(one.id, parent.id, "the report")
        .expect("queues");
    let waiting = core.session_queue(parent.id).expect("reads");
    let digest = core
        .peer_digest(parent.id, one.id, None, None)
        .expect("reads");

    let read = answered(&core, parent.id, "read_session", Some(one.id)).await;
    let notice = format!(
        "(1 message waits in your queue, from session {o} (\"worker one\"). It arrives when \
         your turn ends: end your turn to receive it. Session {o}, which you just read, sent \
         it, and it is not above.)",
        o = one.id
    );
    assert_eq!(read, format!("{digest}\n\n{notice}"));
    assert_eq!(core.session_queue(parent.id).expect("reads"), waiting);

    core.session_interrupt(parent.id).expect("interrupts");
    turn(&mut bus, parent.id).await;
    let events = turn(&mut bus, parent.id).await;
    let told = told_in(&events);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].ends_with("the report"), "{told:?}");
}

#[tokio::test]
async fn a_call_its_agent_is_not_seen_making_takes_nothing() {
    // As a script's or a shell command's comes: the agent calls no `read_session` itself.
    takes_nothing(slow).await;
}

#[tokio::test]
async fn a_sub_agents_call_takes_nothing() {
    takes_nothing(|one, _| format!("reads: sub:{}", one.id)).await;
}

#[tokio::test]
async fn the_agent_and_a_sub_agent_reading_the_same_session_at_once_take_nothing() {
    takes_nothing(|one, _| format!("reads: {0} sub:{0}", one.id)).await;
}

#[tokio::test]
async fn one_call_of_the_agents_hands_over_once() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let mut bus = core.subscribe();
    let (parent, one, _) = busy_with_workers(&core, &mut bus, reads_one).await;
    core.peer_message(one.id, parent.id, "the first report")
        .expect("queues");
    let first = answered(&core, parent.id, "read_session", Some(one.id)).await;
    let handed = format!("Message from session {}:\n\nthe first report", one.id);
    assert!(first.ends_with(&handed), "{first}");

    // Its call is used up: what comes next waits, though the call is still under way.
    core.peer_message(one.id, parent.id, "the second report")
        .expect("queues");
    let waiting = core.session_queue(parent.id).expect("reads");
    let second = answered(&core, parent.id, "read_session", Some(one.id)).await;
    assert!(!second.contains("the second report"), "{second}");
    assert_eq!(core.session_queue(parent.id).expect("reads"), waiting);
}

#[tokio::test]
async fn a_message_the_user_is_editing_stays_held_while_the_rest_is_handed_over() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let mut bus = core.subscribe();
    let (parent, worker, _) = busy_with_workers(&core, &mut bus, reads_one).await;
    for report in ["the report", "the second report"] {
        core.peer_message(worker.id, parent.id, report)
            .expect("queues");
    }
    let waiting = core.session_queue(parent.id).expect("reads");
    assert!(
        core.session_queue_hold(parent.id, waiting[0].id)
            .expect("holds")
    );

    let read = answered(&core, parent.id, "read_session", Some(worker.id)).await;
    let handed = format!(
        "also sent you a message, which waited in your queue. It is not part of the \
         conversation above, and counts as received: it is out of your queue and will not \
         arrive again when your turn ends.\n\nMessage from session {}:\n\nthe second report",
        worker.id
    );
    assert!(read.contains(&handed), "{read}");
    assert!(!read.contains("the report"), "{read}");
    let notice = format!(
        "(1 message waits in your queue, from session {worker} (\"worker one\"). The user is \
         editing it: it arrives once they are done and your turn has ended. Session {worker}, \
         which you just read, sent it, and it is not above.)",
        worker = worker.id
    );
    assert!(read.ends_with(&notice), "{read}");
    assert_eq!(
        core.session_queue(parent.id).expect("reads"),
        waiting[..1].to_vec()
    );

    // The hold is as it was: the turn's end sends nothing until the user lets go, and then
    // only what was not handed over.
    core.session_interrupt(parent.id).expect("interrupts");
    turn(&mut bus, parent.id).await;
    assert_eq!(
        core.session_queue(parent.id).expect("reads"),
        waiting[..1].to_vec()
    );
    core.session_queue_let_go(parent.id, waiting[0].id)
        .expect("lets go");
    let events = turn(&mut bus, parent.id).await;
    let told = told_in(&events);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].ends_with("the report"), "{told:?}");
    assert_eq!(core.session_queue(parent.id).expect("reads"), vec![]);
}

/// The scripted agent, except that it does not hear the first stop it is sent: a turn the
/// user stopped stays under way, its end owed, until they stop it again.
#[derive(Debug, Default)]
struct DeafToTheFirstStop {
    agent: FakeBackend,
}

impl AgentBackend for DeafToTheFirstStop {
    fn start(&self, spec: SessionSpec) -> swarmed_core::Result<AgentHandle> {
        let mut handle = self.agent.start(spec)?;
        let (commands, heard) = tokio::sync::mpsc::unbounded_channel();
        let agent = std::mem::replace(&mut handle.commands, commands);
        let passing = tokio::spawn(pass_on_but_the_first_stop(heard, agent));
        handle.tasks.push(passing.abort_handle());
        Ok(handle)
    }
}

async fn pass_on_but_the_first_stop(
    mut heard: tokio::sync::mpsc::UnboundedReceiver<AgentCommand>,
    agent: tokio::sync::mpsc::UnboundedSender<AgentCommand>,
) {
    let mut stopped = false;
    while let Some(command) = heard.recv().await {
        let stop = matches!(command, AgentCommand::Interrupt);
        if stop && !stopped {
            stopped = true;
            continue;
        }
        if agent.send(command).is_err() {
            return;
        }
    }
}

#[tokio::test]
async fn nothing_is_handed_over_while_a_stopped_turn_is_to_send_the_first_message() {
    let fx = fixture();
    let backend = Arc::new(DeafToTheFirstStop::default());
    let core = Core::with_backend(fx.paths.clone(), backend).expect("opens");
    core.project_add(&fx.repo, None).await.expect("test setup");
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let core = Arc::new(core);
    let mut bus = core.subscribe();
    let (parent, worker, _) = busy_with_workers(&core, &mut bus, reads_one).await;
    core.peer_message(worker.id, parent.id, "the report")
        .expect("queues");
    let waiting = core.session_queue(parent.id).expect("reads");

    // The user stops the turn: its end is to send the report, and it is not taken from it.
    core.session_interrupt(parent.id).expect("interrupts");
    let read = answered(&core, parent.id, "read_session", Some(worker.id)).await;
    let notice = format!(
        "(1 message waits in your queue, from session {worker} (\"worker one\"). It arrives \
         when your turn ends: end your turn to receive it. Session {worker}, which you just \
         read, sent it, and it is not above.)",
        worker = worker.id
    );
    assert!(read.ends_with(&notice), "{read}");
    assert!(!read.contains("the report"), "{read}");
    assert_eq!(core.session_queue(parent.id).expect("reads"), waiting);

    // Heard the second time, the turn ends and the report goes, as the user asked.
    core.session_interrupt(parent.id).expect("interrupts");
    turn(&mut bus, parent.id).await;
    let events = turn(&mut bus, parent.id).await;
    let told = told_in(&events);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].ends_with("the report"), "{told:?}");
}

#[tokio::test]
async fn nothing_is_handed_over_while_the_task_is_set_up() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let mut bus = core.subscribe();
    let (parent, worker, _) = busy_with_workers(&core, &mut bus, reads_one).await;
    core.peer_message(worker.id, parent.id, "the report")
        .expect("queues");
    let waiting = core.session_queue(parent.id).expect("reads");
    let (_, task) = core.task("demo", "one").expect("reads");
    write_config(
        &fx,
        "[hooks]\nsetup = \"while [ ! -f go ]; do sleep 0.05; done\"\n",
    );

    // Joined in this order, the setup has begun when the session reads.
    let setting_up = core.task_setup("demo", "one", None, &hooks::discard);
    let reading = async {
        let read = answered(&core, parent.id, "read_session", Some(worker.id)).await;
        std::fs::write(task.worktree_path.join("go"), "").expect("test setup");
        read
    };
    let (set_up, read) = tokio::join!(setting_up, reading);
    set_up.expect("sets up");
    let notice = format!(
        "(1 message waits in your queue, from session {worker} (\"worker one\"). It arrives \
         once your task is set up. Session {worker}, which you just read, sent it, and it is \
         not above.)",
        worker = worker.id
    );
    assert!(read.ends_with(&notice), "{read}");
    assert!(!read.contains("the report"), "{read}");
    assert_eq!(core.session_queue(parent.id).expect("reads"), waiting);
}

#[tokio::test]
async fn a_session_that_may_not_read_the_sender_is_handed_nothing() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let mut bus = core.subscribe();
    let free = NewTaskOptions {
        free_name: true,
        ..NewTaskOptions::default()
    };
    core.task_new(CHATS, "question", free, &hooks::discard)
        .await
        .expect("makes a chat");
    let chat = core
        .session_new(CHATS, "question", &SessionOptions::default())
        .expect("creates");
    let reads_chat = |_: &Session, _: &Session| format!("reads: {}", chat.id);
    let (in_repository, _, _) = busy_with_workers(&core, &mut bus, reads_chat).await;
    // A chat may write to a repository's session, which may not read it.
    let queued = core.peer_message(chat.id, in_repository.id, "from the chat");
    assert_eq!(queued.expect("queues"), Delivery::Queued);
    let waiting = core.session_queue(in_repository.id).expect("reads");

    let socket = core.serve_session_tools().expect("serves");
    let read = serde_json::json!({ "session_id": chat.id });
    let reply = asked(
        socket,
        serde_json::json!({ "session": in_repository.id, "tool": "read_session", "arguments": read }),
    )
    .await;
    assert_eq!(reply["ok"], false, "{reply}");
    assert!(!reply.to_string().contains("from the chat"), "{reply}");
    assert_eq!(
        core.session_queue(in_repository.id).expect("reads"),
        waiting
    );
    // Nor is it told that reading the chat would hand anything over.
    let listed = answered(&core, in_repository.id, "list_sessions", None).await;
    let notice = format!(
        "(1 message waits in your queue, from session {}. It arrives when your turn ends: end \
         your turn to receive it.)",
        chat.id
    );
    assert!(listed.ends_with(&notice), "{listed}");
}

#[tokio::test]
async fn a_session_whose_task_is_being_set_up_is_told_so_and_keeps_its_prompt() {
    let fx = fixture();
    let setup = "[hooks]\nsetup = \"while [ ! -f go ]; do sleep 0.05; done\"\n";
    write_config(&fx, setup);
    let core = Arc::new(core_with_project(&fx).await);
    let mut bus = core.subscribe();
    let first = FirstSession {
        options: SessionOptions::default(),
        prompt: "fix the login".to_string(),
        files: vec![],
        sessions: vec![],
        github: vec![],
        images: vec![],
    };
    let options = NewTaskOptions::default();
    let starting = core.task_start(
        "demo",
        "one",
        options,
        first,
        Auth::default(),
        &hooks::discard,
    );
    let (started, going) = starting.await.expect("starts the task");
    let session = started.session.id;
    let waiting = core.session_queue(session).expect("reads");

    let listed = answered(&core, session, "list_sessions", None).await;
    let notice = "(1 message waits in your queue, from the user. It arrives once your task is \
                  set up.)";
    assert!(listed.ends_with(notice), "{listed}");
    assert_eq!(core.session_queue(session).expect("reads"), waiting);
    assert!(core.session(session).expect("reads").waits_for_setup);
    assert_eq!(core.session_events(session).expect("reads"), vec![]);

    std::fs::write(started.task.worktree_path.join("go"), "").expect("test setup");
    going.finished().await.expect("sets up");
    let events = turn(&mut bus, session).await;
    assert_eq!(told_in(&events), ["fix the login"]);
}

#[tokio::test]
async fn the_tool_server_reaches_the_core_over_its_socket() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let mut bus = core.subscribe();
    let (first, second) = (new_session(&core), new_session(&core));
    let socket = core.serve_session_tools().expect("serves");
    let ask = |request: serde_json::Value| asked(socket.clone(), request);
    let listed =
        ask(serde_json::json!({ "session": first.id, "tool": "list_sessions", "arguments": {} }))
            .await;
    assert_eq!(listed["ok"], true);
    let marked = ask(serde_json::json!({
        "session": first.id, "tool": "set_mark",
        "arguments": { "colour": "Green", "label": "e2e passed" }
    }))
    .await;
    assert_eq!(marked["ok"], true);
    let mark = core
        .session(first.id)
        .expect("exists")
        .mark
        .expect("marked");
    assert_eq!(
        (mark.colour.as_str(), mark.label.as_str()),
        ("green", "e2e passed")
    );
    assert_eq!(core.session(second.id).expect("exists").mark, None);
    let pink = ask(serde_json::json!({
        "session": first.id, "tool": "set_mark", "arguments": { "colour": "pink" }
    }))
    .await;
    assert_eq!(pink["ok"], false);
    let off = ask(serde_json::json!({
        "session": first.id, "tool": "set_mark", "arguments": { "color": "none" }
    }))
    .await;
    assert_eq!(off["ok"], true);
    assert_eq!(core.session(first.id).expect("exists").mark, None);
    assert!(
        listed["text"]
            .as_str()
            .is_some_and(|text| text.contains("(you)"))
    );

    let sent = ask(serde_json::json!({
        "session": first.id, "tool": "send_message",
        "arguments": { "session_id": second.id, "text": "over the wire" },
    }))
    .await;
    assert_eq!(sent["ok"], true, "{sent}");
    let events = turn(&mut bus, second.id).await;
    let echoed = |event: &AgentEvent| matches!(event, AgentEvent::Text { text } if text.ends_with("over the wire"));
    assert!(events.iter().any(echoed), "{events:?}");

    // A refusal comes back as text for the agent, not as a dropped connection.
    let refused = ask(serde_json::json!({ "session": first.id, "tool": "send_message", "arguments": { "text": "x" } })).await;
    assert_eq!(refused["ok"], false);
    assert!(
        refused["text"]
            .as_str()
            .is_some_and(|text| text.contains("session_id"))
    );
    let unknown =
        ask(serde_json::json!({ "session": first.id, "tool": "nope", "arguments": {} })).await;
    assert_eq!(unknown["ok"], false);
}

#[tokio::test]
async fn the_devices_tasks_get_are_only_proposed_and_what_caps_them_is_out_of_reach() {
    const IPHONE: &str = "com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro";
    let fx = fixture();
    let mut core = core_with_task(&fx).await;
    // The user's own Android virtual devices, as the emulator lists them from their folder.
    let avds = fx.paths.data_dir.with_file_name("avd");
    std::fs::create_dir_all(avds.join("Pixel_9.avd")).expect("test setup");
    std::fs::write(avds.join("Pixel_9.ini"), "path.rel=avd/Pixel_9.avd\n").expect("test setup");
    core.set_android_avd_home(avds);
    let core = Arc::new(core);
    let mut bus = core.subscribe();
    let session = new_session(&core);
    let socket = core.serve_session_tools().expect("serves");
    let devices = |op: &str, picks: serde_json::Value| {
        let mut asked = picks.as_object().cloned().unwrap_or_default();
        asked.insert("kind".to_string(), "devices".into());
        asked.insert("op".to_string(), op.into());
        serde_json::Value::Object(asked)
    };
    let picked = || {
        let settings = core.settings().expect("reads");
        (
            settings.ios_device_type,
            settings.ios_runtime,
            settings.android_avd,
        )
    };
    let none = (String::new(), String::new(), String::new());

    let (ok, listed) = configure(&socket, session.id, devices("list", serde_json::json!({}))).await;
    assert!(ok, "{listed}");
    for said in [
        "ios_device_type (iOS device type): none",
        "ios_runtime (iOS runtime): the newest installed",
        "The Android virtual devices here: Pixel_9.",
    ] {
        assert!(listed.contains(said), "{said} in {listed}");
    }

    // Picked only once the user accepts it, as they are shown it.
    let both = serde_json::json!({ "ios_device_type": IPHONE, "android_avd": " Pixel_9 " });
    let (ok, said) = configure(&socket, session.id, devices("save", both.clone())).await;
    assert!(ok, "{said}");
    assert!(said.contains("NOT in effect"), "{said}");
    let (request, title, detail) = proposed(&mut bus).await;
    assert_eq!(title, "Change the devices tasks get?");
    let shown =
        format!("iOS device type: none → {IPHONE}\nAndroid virtual device: none → Pixel_9\n");
    assert!(detail.starts_with(&shown), "{detail}");
    assert_eq!(picked(), none);
    core.config_answer(&request, false).expect("declines");
    assert_eq!(picked(), none);
    configure(&socket, session.id, devices("save", both.clone())).await;
    let (request, ..) = proposed(&mut bus).await;
    core.config_answer(&request, true).expect("accepts");
    let chosen = (IPHONE.to_string(), String::new(), "Pixel_9".to_string());
    assert_eq!(picked(), chosen);
    // Asked again, there is nothing left to change, and nothing is proposed.
    let (ok, said) = configure(&socket, session.id, devices("save", both)).await;
    assert!(ok && said.contains("already"), "{said}");

    // What cannot be made is refused before the user is asked.
    let refusals = [
        (serde_json::json!({ "android_avd": "Pixel_8" }), "Pixel_9"),
        (
            serde_json::json!({ "ios_device_type": "iPhone 17 Pro" }),
            "identifier",
        ),
        (serde_json::json!({ "ios_runtime": 27 }), "is a text"),
        (serde_json::json!({}), "nothing to change"),
    ];
    for (picks, why) in refusals {
        let (ok, said) = configure(&socket, session.id, devices("save", picks)).await;
        assert!(!ok && said.contains(why), "{why} in {said}");
    }
    let (ok, said) = configure(
        &socket,
        session.id,
        devices("remove", serde_json::json!({})),
    )
    .await;
    assert!(!ok && said.contains("not removed"), "{said}");

    assert_eq!(picked(), chosen);
}

#[tokio::test]
async fn how_many_devices_run_how_long_and_on_what_is_out_of_an_agents_reach() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let session = new_session(&core);
    let socket = core.serve_session_tools().expect("serves");
    // How many run, how long one is left unused, the SDK, its quick boot and where an emulator
    // is shown, even beside a pick.
    let out_of_reach = [
        "max_devices",
        "device_idle_minutes",
        "android_sdk",
        "android_quick_boot",
        "android_display",
    ];
    for key in out_of_reach {
        let asked =
            serde_json::json!({ "kind": "devices", "op": "save", "android_avd": "", key: 8 });
        let (ok, said) = configure(&socket, session.id, asked).await;
        assert!(!ok, "{said}");
        assert!(
            said.contains(&format!("`{key}` cannot be changed by an agent")),
            "{said}"
        );
    }
    let settings = core.settings().expect("reads");
    let defaults = Settings::default();
    assert_eq!(
        (
            settings.max_devices,
            settings.device_idle_minutes,
            settings.android_sdk
        ),
        (
            defaults.max_devices,
            defaults.device_idle_minutes,
            defaults.android_sdk
        )
    );
}
