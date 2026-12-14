//! What waits for the user and what runs (`Core::inbox`), with the fake agent bringing each
//! session to stand as it would: its order across tasks and nested sessions, a snoozed session
//! left out until it wakes, a session another Swarmed runs, and work left in the background.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use swarmed_core::agent::{AgentEvent, Auth, FakeBackend};
use swarmed_core::{
    Attached, BackgroundCount, CHATS, Core, Inbox, InboxKind, InboxLine, InboxSection, Motion,
    NewTaskOptions, RemoveOptions, Session, SessionEvent, SessionOptions, SessionStatus, Settings,
    Style, changes_inbox, hooks,
};
use tokio::sync::broadcast::Receiver;

use crate::common::{self, core_with_project, fixture, next};

/// A core with the repository `demo` and its tasks `one` and `two`.
async fn core_with_tasks(fx: &common::Fixture) -> Core {
    let core = core_with_project(fx).await;
    for task in ["one", "two"] {
        core.task_new("demo", task, NewTaskOptions::default(), &hooks::discard)
            .await
            .expect("test setup");
    }
    core
}

fn new_session(core: &Core, project: &str, task: &str) -> Session {
    core.session_new(project, task, &SessionOptions::default())
        .expect("test setup")
}

/// Now, in seconds since 1970.
fn now() -> i64 {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("after 1970");
    i64::try_from(since.as_secs()).expect("fits")
}

/// Sends `message` to session `id` through `core`, starting its agent, and waits until its row
/// stands as `stands` says, as read by `reader`, which may be another core on the same data.
async fn brought(
    core: &Core,
    reader: &Core,
    id: i64,
    message: &str,
    stands: impl Fn(&Session) -> bool,
) {
    core.session_message(id, message, &Attached::default(), Auth::Subscription)
        .expect("sends");
    for _ in 0..500 {
        if stands(&reader.session(id).expect("reads")) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("session {id} never stood as asked after {message:?}");
}

fn status_is(status: SessionStatus) -> impl Fn(&Session) -> bool {
    move |session| session.status == status
}

/// Has session `id` wait for a decision.
async fn waits(core: &Core, id: i64) {
    brought(core, core, id, "run: ls", status_is(SessionStatus::Waiting)).await;
}

/// Has session `id`'s agent work until it is stopped.
async fn works(core: &Core, id: i64) {
    brought(core, core, id, "slow", status_is(SessionStatus::Working)).await;
}

fn ids(items: &[swarmed_core::InboxItem]) -> Vec<(i64, InboxKind)> {
    items
        .iter()
        .map(|item| (item.session_id, item.kind))
        .collect()
}

fn inbox(core: &Core) -> Inbox {
    core.inbox().expect("reads")
}

#[tokio::test]
async fn what_waits_and_what_runs_is_listed_in_the_sidebars_order() {
    let fx = fixture();
    let core = core_with_tasks(&fx).await;
    let first = new_session(&core, "demo", "one");
    let second = new_session(&core, "demo", "one");
    let worker = new_session(&core, "demo", "one");
    core.session_set_parent(worker.id, Some(first.id))
        .expect("works for the first");
    let answered = new_session(&core, "demo", "one");
    let left = new_session(&core, "demo", "one");
    let elsewhere = new_session(&core, "demo", "two");
    let failed = new_session(&core, "demo", "two");
    let working = new_session(&core, "demo", "two");

    for id in [first.id, second.id, worker.id, elsewhere.id] {
        waits(&core, id).await;
    }
    brought(&core, &core, failed.id, "crash", |session| {
        session.status == SessionStatus::Errored && session.unread
    })
    .await;
    brought(&core, &core, answered.id, "hello", |session| {
        session.status == SessionStatus::Idle && session.unread
    })
    .await;
    brought(&core, &core, left.id, "background agent left", |session| {
        session.status == SessionStatus::Idle && session.background.agents == 1
    })
    .await;
    works(&core, working.id).await;

    let listed = inbox(&core);
    assert_eq!(
        ids(&listed.waits),
        [
            // The worker right under the session it works for, before the second.
            (first.id, InboxKind::NeedsYou),
            (worker.id, InboxKind::NeedsYou),
            (second.id, InboxKind::NeedsYou),
            (elsewhere.id, InboxKind::NeedsYou),
            (failed.id, InboxKind::Failed),
            (answered.id, InboxKind::Unread),
        ]
    );
    assert_eq!(
        ids(&listed.runs),
        [
            (working.id, InboxKind::Works),
            (left.id, InboxKind::InBackground),
        ]
    );
    let background = listed.runs[1].background;
    assert_eq!(
        background,
        BackgroundCount {
            agents: 1,
            commands: 0
        }
    );
    // Four wait for a decision, and two hold what nobody has read: the failed one and the
    // answered one.
    assert_eq!(listed.count, 6);
    assert_eq!(listed.wakes_at, None);
    assert_eq!(listed.motion(), Motion::Busy);
    let place = &listed.waits[3];
    assert_eq!(
        (place.project.as_str(), place.task.as_str()),
        ("demo", "two")
    );

    let lines = listed.lines(now(), Some(3));
    assert_eq!(lines[0], InboxLine::Heading(InboxSection::NeedsYou));
    assert_eq!(
        lines[4],
        InboxLine::More {
            section: InboxSection::NeedsYou,
            count: 1
        }
    );
    let said = lines.iter().map(InboxLine::said).collect::<Vec<_>>();
    let ran = said.iter().find(|line| line.contains("in the background"));
    assert_eq!(
        ran.map(String::as_str),
        Some("background agent left, demo / one · 1 sub-agent in the background"),
        "titled by its first message"
    );
}

#[tokio::test]
async fn a_snoozed_session_is_left_out_until_it_wakes_and_one_that_works_stays_in_sight() {
    let fx = fixture();
    let core = core_with_tasks(&fx).await;
    let waiting = new_session(&core, "demo", "one");
    let working = new_session(&core, "demo", "one");
    waits(&core, waiting.id).await;
    works(&core, working.id).await;
    let until = now() + 3600;
    for id in [waiting.id, working.id] {
        core.session_snooze(id, Some(until)).expect("snoozes");
    }

    let asleep = inbox(&core);
    assert_eq!(asleep.waits, []);
    assert_eq!(asleep.count, 0);
    assert_eq!(asleep.wakes_at, Some(until));
    assert_eq!(ids(&asleep.runs), [(working.id, InboxKind::Works)]);

    core.session_snooze(waiting.id, None).expect("wakes");
    let awake = inbox(&core);
    assert_eq!(ids(&awake.waits), [(waiting.id, InboxKind::NeedsYou)]);
    assert_eq!(awake.count, 1);
    assert_eq!(awake.wakes_at, None, "the working one would not be listed");
}

#[tokio::test]
async fn what_another_swarmed_runs_is_listed_here() {
    let fx = fixture();
    let here = core_with_tasks(&fx).await;
    let there =
        Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens");
    let asking = new_session(&here, "demo", "one");
    let working = new_session(&here, "demo", "two");
    brought(
        &there,
        &here,
        asking.id,
        "run: ls",
        status_is(SessionStatus::Waiting),
    )
    .await;
    brought(
        &there,
        &here,
        working.id,
        "slow",
        status_is(SessionStatus::Working),
    )
    .await;

    let listed = inbox(&here);
    assert_eq!(ids(&listed.waits), [(asking.id, InboxKind::NeedsYou)]);
    assert_eq!(ids(&listed.runs), [(working.id, InboxKind::Works)]);
    assert_eq!(listed.count, 1);
}

#[tokio::test]
async fn a_command_left_in_the_background_runs_quietly() {
    let fx = fixture();
    let core = core_with_tasks(&fx).await;
    let session = new_session(&core, "demo", "one");
    brought(&core, &core, session.id, "background bash", |session| {
        session.status == SessionStatus::Idle && session.background.commands == 1
    })
    .await;
    let listed = inbox(&core);
    assert_eq!(ids(&listed.runs), [(session.id, InboxKind::InBackground)]);
    assert_eq!(listed.motion(), Motion::Quiet);
    assert!(
        listed.look_again_at(now()).is_some(),
        "while anything is listed"
    );
}

#[tokio::test]
async fn a_chat_comes_first_named_as_the_sidebar_names_the_chats() {
    let fx = fixture();
    let core = core_with_tasks(&fx).await;
    let in_repository = new_session(&core, "demo", "one");
    let options = NewTaskOptions {
        free_name: true,
        ..NewTaskOptions::default()
    };
    let chat = core
        .task_new(CHATS, "ask", options, &hooks::discard)
        .await
        .expect("makes a chat");
    let in_chat = new_session(&core, CHATS, &chat.name);
    for id in [in_repository.id, in_chat.id] {
        waits(&core, id).await;
    }

    let listed = inbox(&core);
    assert_eq!(listed.waits[0].session_id, in_chat.id);
    assert_eq!(
        listed.waits[0].project, "Commons",
        "the colony's word, the default"
    );
    let plain = Settings {
        style: Style::Plain,
        ..core.settings().expect("reads")
    };
    core.set_settings(&plain).expect("saves");
    assert_eq!(inbox(&core).waits[0].project, "General");
}

/// Session `id` holding an answer nobody has looked at, its agent stopped and its end heard,
/// so that nothing it says later is taken for what a change publishes.
async fn unread_and_stopped(core: &Core, id: i64) {
    brought(core, core, id, "hello", |session| session.unread).await;
    let mut bus = core.subscribe();
    core.session_stop(id);
    loop {
        let published = next(&mut bus).await;
        if published.session_id == id && matches!(published.event, AgentEvent::Exited { .. }) {
            break;
        }
    }
    for _ in 0..500 {
        if !core.running_sessions().contains(&id) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the agent of session {id} is still running");
}

/// Everything published so far, without waiting for more.
fn heard(bus: &mut Receiver<SessionEvent>) -> Vec<SessionEvent> {
    let mut heard = vec![];
    while let Ok(event) = bus.try_recv() {
        heard.push(event);
    }
    heard
}

#[tokio::test]
async fn removing_a_task_with_an_unread_session_is_told_to_what_follows_the_inbox() {
    let fx = fixture();
    let core = core_with_tasks(&fx).await;
    let session = new_session(&core, "demo", "one");
    unread_and_stopped(&core, session.id).await;
    assert_eq!(ids(&inbox(&core).waits), [(session.id, InboxKind::Unread)]);

    let mut bus = core.subscribe();
    let options = RemoveOptions {
        force: true,
        delete_branch: false,
    };
    core.task_remove("demo", "one", options, &hooks::discard)
        .await
        .expect("removes");
    let told = heard(&mut bus);
    assert!(told.iter().any(changes_inbox), "{told:?}");
    assert_eq!(inbox(&core).waits, []);
    assert_eq!(inbox(&core).count, 0);
}

#[tokio::test]
async fn reopening_a_closed_unread_session_is_told_to_what_follows_the_inbox() {
    let fx = fixture();
    let core = core_with_tasks(&fx).await;
    let session = new_session(&core, "demo", "one");
    unread_and_stopped(&core, session.id).await;
    core.session_close(session.id, false).expect("closes");
    assert_eq!(inbox(&core).waits, []);

    let mut bus = core.subscribe();
    core.session_reopen(session.id).expect("reopens");
    let told = heard(&mut bus);
    assert!(told.iter().any(changes_inbox), "{told:?}");
    assert_eq!(ids(&inbox(&core).waits), [(session.id, InboxKind::Unread)]);
    assert_eq!(inbox(&core).count, 1);
}
