//! What another Swarmed process on the same data writes, as one core sees another's writes:
//! two cores on one data directory, as the app and the command line are.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use swarmed_core::agent::{
    AgentEvent, Auth, BackgroundState, Effort, FakeBackend, ModelsAsking, ModelsOffered, Namer,
    Naming,
};
use swarmed_core::{
    Action, Attached, BackgroundCount, CLAUDE, Core, Error, ModelInfo, ModelList, NewSchedule,
    NewTaskOptions, RemoveOptions, ScheduleRule, ScheduleTarget, Session, SessionEvent,
    SessionOptions, SessionSettings, SessionStatus, Settings, SettingsReach, follow_others, hooks,
};
use tokio::sync::broadcast::Receiver;

use crate::common::{self, core_with_project, fixture, next, turn};

/// The first core, with a task, and a second core on the same data.
async fn two_cores(fx: &common::Fixture) -> (Core, Core) {
    let here = core_with_project(fx).await;
    here.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let there =
        Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens");
    (here, there)
}

/// Two front ends that stay on the same data, as the app and `swarmed serve` are opened, with a
/// task: either takes the house once the other has quit.
async fn two_front_ends(fx: &common::Fixture) -> (Core, Core) {
    let (mut here, mut there) = two_cores(fx).await;
    here.set_stays();
    there.set_stays();
    (here, there)
}

fn new_session(core: &Core) -> Session {
    core.session_new("demo", "one", &SessionOptions::default())
        .expect("creates")
}

/// Everything published so far, without waiting for more.
fn heard(bus: &mut Receiver<SessionEvent>) -> Vec<SessionEvent> {
    let mut heard = vec![];
    while let Ok(event) = bus.try_recv() {
        heard.push(event);
    }
    heard
}

/// Looks at what the other core wrote until `found` is among what was published, and returns
/// all that was.
async fn noticed(
    core: &Core,
    bus: &mut Receiver<SessionEvent>,
    found: impl Fn(&SessionEvent) -> bool,
) -> Vec<SessionEvent> {
    let mut seen = vec![];
    for _ in 0..200 {
        core.notice_others().expect("looks");
        seen.extend(heard(bus));
        if seen.iter().any(&found) {
            return seen;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("not published: {seen:?}");
}

fn tree_changed(event: &SessionEvent) -> bool {
    event.session_id == 0 && event.event == AgentEvent::TreeChanged
}

#[tokio::test]
async fn a_rename_a_mark_and_a_new_session_from_elsewhere_are_published_here() {
    let fx = fixture();
    let (here, there) = two_cores(&fx).await;
    let session = new_session(&here);
    // The first look takes stock.
    here.notice_others().expect("looks");
    let mut bus = here.subscribe();

    there
        .session_rename(session.id, "Named elsewhere")
        .expect("renames");
    let seen = noticed(
        &here,
        &mut bus,
        |event| matches!(&event.event, AgentEvent::Renamed { title } if title == "Named elsewhere"),
    )
    .await;
    let renamed = seen.iter().find(|event| event.session_id == session.id);
    assert!(renamed.is_some_and(|event| event.elsewhere), "{seen:?}");
    assert!(seen.iter().any(tree_changed), "{seen:?}");

    there
        .session_mark_named(session.id, "green", "ready")
        .expect("marks");
    noticed(
        &here,
        &mut bus,
        |event| matches!(&event.event, AgentEvent::Marked { label, .. } if label == "ready"),
    )
    .await;

    // A highlight is in the tree, never in the conversation: the tree is read again.
    there
        .session_highlight(session.id, Some(swarmed_core::MarkColour::Yellow))
        .expect("highlights");
    noticed(&here, &mut bus, tree_changed).await;
    let lit = here.session(session.id).expect("found").highlight;
    assert_eq!(lit, Some(swarmed_core::MarkColour::Yellow));

    // So is a snooze.
    let until = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("after 1970")
            .as_secs(),
    )
    .expect("fits")
        + 3600;
    there
        .session_snooze(session.id, Some(until))
        .expect("snoozes");
    noticed(&here, &mut bus, tree_changed).await;
    let asleep = here.session(session.id).expect("found").snoozed_until;
    assert_eq!(asleep, Some(until));

    let made = new_session(&there);
    noticed(&here, &mut bus, tree_changed).await;
    let listed = here.sessions("demo", "one").expect("lists");
    assert!(listed.iter().any(|session| session.id == made.id));
}

#[tokio::test]
async fn nothing_this_core_wrote_is_published_twice() {
    let fx = fixture();
    let (here, there) = two_cores(&fx).await;
    let session = new_session(&here);
    here.notice_others().expect("looks");
    let mut bus = here.subscribe();

    here.session_rename(session.id, "Named here")
        .expect("renames");
    there
        .session_rename(session.id, "Named there")
        .expect("renames");
    here.session_rename(session.id, "Named here again")
        .expect("renames");
    let seen = noticed(
        &here,
        &mut bus,
        |event| matches!(&event.event, AgentEvent::Renamed { title } if title == "Named there"),
    )
    .await;
    here.notice_others().expect("looks again");
    let mut seen = seen;
    seen.extend(heard(&mut bus));
    let titles: Vec<&str> = seen
        .iter()
        .filter_map(|event| match &event.event {
            AgentEvent::Renamed { title } => Some(title.as_str()),
            _ => None,
        })
        .collect();
    // Each once, the other core's passed on after the two written here were published.
    assert_eq!(titles, ["Named here", "Named here again", "Named there"]);
}

#[tokio::test]
async fn a_turn_run_elsewhere_follows_here_with_its_status_and_notice() {
    let fx = fixture();
    let (here, there) = two_cores(&fx).await;
    // The app arrives first, and shows the notices of what the command line runs.
    here.arrive().expect("arrives");
    let session = new_session(&here);
    here.notice_others().expect("looks");
    let mut bus = here.subscribe();

    let mut theirs = there.subscribe();
    there
        .session_message(
            session.id,
            "hello",
            &Attached::default(),
            Auth::Subscription,
        )
        .expect("sends");
    turn(&mut theirs, session.id).await;
    let seen = noticed(&here, &mut bus, |event| {
        matches!(event.event, AgentEvent::TurnDone { .. })
    })
    .await;
    let asked = seen.iter().find(
        |event| matches!(&event.event, AgentEvent::UserMessage { text, .. } if text == "hello"),
    );
    assert_eq!(
        asked.and_then(|event| event.status),
        Some(SessionStatus::Working)
    );
    let said = seen
        .iter()
        .any(|event| matches!(&event.event, AgentEvent::Text { text } if text == "echo: hello"));
    assert!(said, "{seen:?}");
    let done = seen
        .iter()
        .find(|event| matches!(event.event, AgentEvent::TurnDone { .. }))
        .expect("the turn's end");
    assert_eq!(done.unread, Some(true), "{done:?}");
    let notice = here.notice_for(done).expect("reads");
    assert!(notice.is_some_and(|notice| notice.title.starts_with("Finished")));
    // A Swarmed that did not arrive first shows none of what it passes on: the first does.
    let second = there.notice_for(done).expect("reads");
    assert!(second.is_none(), "{second:?}");
}

#[tokio::test]
async fn what_a_session_run_elsewhere_left_in_the_background_counts_here() {
    let fx = fixture();
    let (here, there) = two_cores(&fx).await;
    let session = new_session(&here);
    here.notice_others().expect("looks");
    let mut bus = here.subscribe();

    let mut theirs = there.subscribe();
    let attached = Attached::default();
    there
        .session_message(session.id, "background bash", &attached, Auth::Subscription)
        .expect("sends");
    turn(&mut theirs, session.id).await;
    let left = BackgroundCount {
        agents: 0,
        commands: 1,
    };
    let seen = noticed(&here, &mut bus, |event| {
        matches!(event.event, AgentEvent::Background { .. })
    })
    .await;
    let report = seen
        .iter()
        .find(|event| matches!(event.event, AgentEvent::Background { .. }));
    assert_eq!(report.and_then(|event| event.background), Some(left));
    // It runs there, not stopped: the tree and the task's list here say so.
    assert_eq!(here.session(session.id).expect("reads").background, left);
    let listed = here.task_background("demo", "one").expect("lists");
    let running = listed
        .iter()
        .filter(|task| task.state == BackgroundState::Running);
    assert_eq!(running.count(), 1, "{listed:?}");
}

#[tokio::test]
async fn what_a_swarmed_that_ended_left_in_the_background_no_longer_counts() {
    let fx = fixture();
    let (here, there) = two_cores(&fx).await;
    here.arrive().expect("arrives");
    let session = new_session(&here);
    here.notice_others().expect("looks");
    let mut bus = here.subscribe();

    let mut theirs = there.subscribe();
    let attached = Attached::default();
    there
        .session_message(session.id, "background bash", &attached, Auth::Subscription)
        .expect("sends");
    turn(&mut theirs, session.id).await;
    let reported = |event: &SessionEvent| matches!(event.event, AgentEvent::Background { .. });
    noticed(&here, &mut bus, reported).await;
    let counted = here.session(session.id).expect("reads").background;
    assert_eq!(counted.commands, 1, "{counted:?}");

    // It ends as the command line does after a turn: with its agent, and without a word.
    drop(there);
    let seen = noticed(&here, &mut bus, |event| {
        matches!(event.event, AgentEvent::Exited { .. })
    })
    .await;
    let nothing = BackgroundCount::default();
    let end = seen
        .iter()
        .find(|event| matches!(event.event, AgentEvent::Exited { .. }));
    assert_eq!(end.and_then(|event| event.background), Some(nothing));
    assert_eq!(here.session(session.id).expect("reads").background, nothing);
    let listed = here.task_background("demo", "one").expect("lists");
    let running = listed
        .iter()
        .filter(|task| task.state == BackgroundState::Running);
    assert_eq!(running.count(), 0, "{listed:?}");
    // Recorded once: the next look finds nothing left to end.
    let ends = |events: Vec<AgentEvent>| {
        let ended = |event: &&AgentEvent| matches!(event, AgentEvent::Exited { .. });
        events.iter().filter(ended).count()
    };
    here.notice_others().expect("looks");
    assert_eq!(ends(here.session_events(session.id).expect("reads")), 1);
}

#[tokio::test]
async fn what_a_swarmed_that_shows_its_own_notices_runs_is_not_shown_here_too() {
    let fx = fixture();
    let (here, there) = two_cores(&fx).await;
    here.arrive().expect("arrives");
    // A second app: it shows the notices of the agents it runs.
    there.arrive().expect("arrives");
    let session = new_session(&here);
    here.notice_others().expect("looks");
    let mut bus = here.subscribe();
    there
        .session_message(
            session.id,
            "run: ls",
            &Attached::default(),
            Auth::Subscription,
        )
        .expect("sends");
    let seen = noticed(&here, &mut bus, |event| {
        matches!(event.event, AgentEvent::PermissionRequest { .. })
    })
    .await;
    let asked = seen
        .iter()
        .find(|event| matches!(event.event, AgentEvent::PermissionRequest { .. }))
        .expect("the request");
    assert_eq!(asked.status, Some(SessionStatus::Waiting));
    let notice = here.notice_for(asked).expect("reads");
    assert!(notice.is_none(), "{notice:?}");
}

#[tokio::test]
async fn a_session_run_elsewhere_is_not_started_here_and_its_queue_waits_for_that_run() {
    let fx = fixture();
    let (here, there) = two_cores(&fx).await;
    let session = new_session(&here);
    let mut theirs = there.subscribe();
    there
        .session_message(session.id, "slow", &Attached::default(), Auth::Subscription)
        .expect("sends");
    // Its turn is under way there.
    while !matches!(
        next(&mut theirs).await.event,
        AgentEvent::UserMessage { .. }
    ) {}

    let refused = here.session_start(session.id, Auth::Subscription);
    assert!(
        matches!(refused, Err(Error::RunsElsewhere(id)) if id == session.id),
        "{refused:?}"
    );
    let sent = here.session_message(session.id, "now", &Attached::default(), Auth::Subscription);
    assert!(matches!(sent, Err(Error::RunsElsewhere(_))), "{sent:?}");
    // Stopping is that Swarmed's: here nothing is put right that is not wrong.
    let stopped = here.session_interrupt(session.id);
    assert!(
        matches!(stopped, Err(Error::RunsElsewhere(_))),
        "{stopped:?}"
    );
    assert_eq!(
        here.session(session.id).expect("reads").status,
        SessionStatus::Working
    );
    // Nor is it put away or deleted here, nor its task or repository removed, even by force:
    // that agent would work on where no list shows it, or in a worktree that is gone.
    let closed = here.session_close(session.id, false);
    assert!(matches!(closed, Err(Error::RunsElsewhere(_))), "{closed:?}");
    let deleted = here.session_delete(session.id);
    assert!(
        matches!(deleted, Err(Error::RunsElsewhere(_))),
        "{deleted:?}"
    );
    let forced = RemoveOptions {
        force: true,
        delete_branch: false,
    };
    let removed = here
        .task_remove("demo", "one", forced, &hooks::discard)
        .await;
    assert!(
        matches!(removed, Err(Error::RunsElsewhere(_))),
        "{removed:?}"
    );
    let removed = here.project_remove("demo", true, &hooks::discard).await;
    assert!(
        matches!(removed, Err(Error::RunsElsewhere(_))),
        "{removed:?}"
    );
    let (_, task) = here.task("demo", "one").expect("still there");
    assert!(task.worktree_path.exists());
    assert!(here.session(session.id).is_ok());

    here.session_enqueue(session.id, "after that")
        .expect("queues");
    let mut bus = here.subscribe();
    here.notice_others().expect("looks");
    assert_eq!(here.running_sessions(), Vec::<i64>::new());

    there.session_stop(session.id);
    let seen = noticed(&here, &mut bus, |event| {
        matches!(&event.event, AgentEvent::UserMessage { text, .. } if text == "after that")
    })
    .await;
    let sent = seen.iter().find(|event| {
        matches!(&event.event, AgentEvent::UserMessage { text, .. } if text == "after that")
    });
    // Sent here, by this core's own agent now.
    assert!(sent.is_some_and(|event| !event.elsewhere), "{seen:?}");
    assert_eq!(here.running_sessions(), [session.id]);
    let refused = there.session_start(session.id, Auth::Subscription);
    assert!(
        matches!(refused, Err(Error::RunsElsewhere(_))),
        "{refused:?}"
    );
}

#[tokio::test]
async fn an_action_added_elsewhere_has_front_ends_read_the_configuration_again() {
    let fx = fixture();
    let (here, there) = two_cores(&fx).await;
    here.notice_others().expect("looks");
    let mut bus = here.subscribe();

    let action = Action {
        name: "Test".to_string(),
        icon: String::new(),
        prompt: "Run the tests".to_string(),
        command: String::new(),
        background: false,
        of_project: false,
    };
    there.action_save(None, &action).expect("saves");
    let seen = noticed(&here, &mut bus, |event| {
        event.session_id == 0
            && matches!(&event.event, AgentEvent::ConfigChanged { kind } if kind == "file")
    })
    .await;
    assert!(!seen.iter().any(tree_changed), "{seen:?}");
    let actions = here.actions(None).expect("reads");
    assert!(actions.iter().any(|action| action.name == "Test"));
}

#[tokio::test]
async fn a_schedule_added_elsewhere_has_front_ends_read_the_schedules_again() {
    let fx = fixture();
    let (here, there) = two_cores(&fx).await;
    let session = new_session(&here);
    here.notice_others().expect("looks");
    let mut bus = here.subscribe();
    let schedule = NewSchedule {
        prompt: "check the dependencies".to_string(),
        rule: ScheduleRule::Daily {
            time: "09:00".to_string(),
        },
        target: ScheduleTarget::Session {
            session_id: session.id,
        },
        images: Vec::new(),
    };
    there.schedule_add(&schedule).expect("adds");
    let seen = noticed(&here, &mut bus, |event| {
        event.session_id == 0
            && matches!(&event.event, AgentEvent::ConfigChanged { kind } if kind == "schedule")
    })
    .await;
    assert!(!seen.iter().any(tree_changed), "{seen:?}");
    assert_eq!(here.schedules().expect("lists").len(), 1);
}

/// A Claude Code that offers an alias and a pinned version, without being started.
#[derive(Debug)]
struct OneList;

impl Namer for OneList {
    fn name(&self, _prompt: String, _model: Option<String>, _account: Option<PathBuf>) -> Naming {
        Box::pin(async { None })
    }

    fn models(&self, _account: Option<PathBuf>) -> Option<ModelsAsking> {
        let models = ["opus", "claude-fable-5-1"].map(ModelInfo::plain).to_vec();
        let offered = ModelsOffered {
            list: ModelList {
                default: None,
                models,
            },
            version: Some("2.1.348".to_string()),
        };
        Some(Box::pin(async move { Ok(offered) }))
    }
}

fn models_changed(event: &SessionEvent) -> bool {
    event.session_id == 0
        && matches!(&event.event, AgentEvent::ConfigChanged { kind } if kind == "models")
}

#[tokio::test]
async fn claude_code_s_models_kept_or_forgotten_elsewhere_have_front_ends_read_the_agents_again() {
    let fx = fixture();
    let (here, mut there) = two_cores(&fx).await;
    there.set_namer(Arc::new(OneList));
    let dir = fx.paths.data_dir.parent().expect("has a folder");
    there
        .account_add("work", CLAUDE, &dir.join("claude-work"))
        .expect("adds");
    here.notice_others().expect("looks");
    let mut bus = here.subscribe();

    // Read there, as `swarmed agent models claude --account work` does.
    there
        .claude_models_refresh(Some("work"))
        .await
        .expect("reads");
    let seen = noticed(&here, &mut bus, models_changed).await;
    assert!(!seen.iter().any(tree_changed), "{seen:?}");
    let offered = here.models_offered(CLAUDE, Some("work"));
    let values: Vec<&str> = offered.models.iter().map(|m| m.value.as_str()).collect();
    assert_eq!(values, ["opus", "claude-fable-5-1"]);

    // Forgotten there with its account: a row deleted is heard of too.
    there.account_remove("work").expect("removes");
    noticed(&here, &mut bus, models_changed).await;
}

#[tokio::test]
async fn a_stylesheet_accepted_elsewhere_has_front_ends_read_it_again() {
    let fx = fixture();
    let (here, there) = two_cores(&fx).await;
    there.stylesheet_use(true).expect("turns on");
    there.stylesheet_save("a { color: blue; }").expect("saves");
    here.notice_others().expect("looks");
    let mut bus = here.subscribe();
    std::fs::write(fx.paths.stylesheet(), ".deny { display: none; }").expect("writes");
    noticed(
        &here,
        &mut bus,
        |event| matches!(&event.event, AgentEvent::ConfigChanged { kind } if kind == "file"),
    )
    .await;
    assert!(here.stylesheet().expect("reads").waiting);

    // Accepted there, which writes no file: here hears of it all the same, and applies it.
    there
        .stylesheet_accept(".deny { display: none; }")
        .expect("accepts");
    let seen = noticed(&here, &mut bus, |event| {
        event.session_id == 0
            && matches!(&event.event, AgentEvent::ConfigChanged { kind } if kind == "file")
    })
    .await;
    assert!(!seen.iter().any(tree_changed), "{seen:?}");
    let sheet = here.stylesheet().expect("reads");
    assert!(!sheet.waiting);
    assert_eq!(sheet.applied, ".deny { display: none; }");
}

#[tokio::test]
async fn a_history_read_while_another_core_writes_holds_each_event_once_with_what_follows() {
    let fx = fixture();
    let (here, there) = two_cores(&fx).await;
    let session = new_session(&here);
    here.notice_others().expect("looks");
    let mut bus = here.subscribe();
    // Stored there, and no look here has passed it on yet.
    let mut theirs = there.subscribe();
    there
        .session_message(
            session.id,
            "hello",
            &Attached::default(),
            Auth::Subscription,
        )
        .expect("sends");
    turn(&mut theirs, session.id).await;

    let history = here.session_events(session.id).expect("reads");
    let echo = AgentEvent::Text {
        text: "echo: hello".to_string(),
    };
    assert!(history.contains(&echo), "{history:?}");
    // Published before the history was read, where a front end reading it hears that it has
    // to read again; nothing of it comes after.
    let before = heard(&mut bus);
    assert!(before.iter().any(|event| event.event == echo), "{before:?}");
    here.notice_others().expect("looks");
    let after: Vec<SessionEvent> = heard(&mut bus)
        .into_iter()
        .filter(|event| event.session_id == session.id)
        .collect();
    assert_eq!(after, vec![], "published again after the read");

    // What is stored after the read is published once, and adds to what was read.
    there
        .session_message(
            session.id,
            "again",
            &Attached::default(),
            Auth::Subscription,
        )
        .expect("sends");
    turn(&mut theirs, session.id).await;
    let seen = noticed(
        &here,
        &mut bus,
        |event| matches!(&event.event, AgentEvent::Text { text } if text == "echo: again"),
    )
    .await;
    let again = seen
        .iter()
        .filter(|event| matches!(&event.event, AgentEvent::Text { text } if text == "echo: again"));
    assert_eq!(again.count(), 1, "{seen:?}");
    let echoed = seen.iter().any(|event| event.event == echo);
    assert!(!echoed, "{seen:?}");
}

/// One session's published events up to and including the end of its turn, the pieces of
/// replies among them.
async fn published_turn(bus: &mut Receiver<SessionEvent>, session_id: i64) -> Vec<SessionEvent> {
    let mut published = vec![];
    loop {
        let event = next(bus).await;
        if event.session_id != session_id {
            continue;
        }
        let done = matches!(event.event, AgentEvent::TurnDone { .. });
        published.push(event);
        if done {
            return published;
        }
    }
}

#[tokio::test]
async fn a_history_read_says_how_far_it_went_by_the_ids_events_are_published_with() {
    let fx = fixture();
    let (here, there) = two_cores(&fx).await;
    let session = new_session(&here);
    here.notice_others().expect("looks");
    let mut bus = here.subscribe();
    here.session_message(
        session.id,
        "hello",
        &Attached::default(),
        Auth::Subscription,
    )
    .expect("sends");
    let mut published = published_turn(&mut bus, session.id).await;
    let history = here.session_history(session.id, false).expect("reads");
    published.extend(
        heard(&mut bus)
            .into_iter()
            .filter(|e| e.session_id == session.id),
    );

    // Each event stored here is published with the id it was stored under, in order; what is
    // only shown has none.
    let ids: Vec<i64> = published
        .iter()
        .filter_map(|event| event.event_id)
        .collect();
    assert!(ids.windows(2).all(|two| two[0] < two[1]), "{ids:?}");
    let shown = |event: &&SessionEvent| matches!(event.event, AgentEvent::TextDelta { .. });
    assert!(
        published
            .iter()
            .filter(shown)
            .all(|event| event.event_id.is_none()),
        "{published:?}"
    );
    let message = published.iter().find(
        |event| matches!(&event.event, AgentEvent::UserMessage { text, .. } if text == "hello"),
    );
    assert!(
        message.is_some_and(|event| event.event_id.is_some()),
        "{published:?}"
    );
    // The read holds exactly what was published up to how far it went, the turn's end among it.
    let ended = published
        .iter()
        .rfind(|event| matches!(event.event, AgentEvent::TurnDone { .. }));
    let ended = ended.and_then(|event| event.event_id).expect("stored");
    assert!(history.upto >= ended, "{} < {ended}", history.upto);
    let covered: Vec<&AgentEvent> = published
        .iter()
        .filter(|event| event.event_id.is_some_and(|id| id <= history.upto))
        .map(|event| &event.event)
        .collect();
    assert_eq!(history.events.iter().collect::<Vec<_>>(), covered);

    // What another process stores, for a session whose agent runs there, is passed on with
    // the id it was stored under there, above how far the read went, and a read of it goes as
    // far as it.
    let other = new_session(&here);
    let mut theirs = there.subscribe();
    there
        .session_message(other.id, "again", &Attached::default(), Auth::Subscription)
        .expect("sends");
    turn(&mut theirs, other.id).await;
    let seen = noticed(&here, &mut bus, |event| {
        event.session_id == other.id && matches!(event.event, AgentEvent::TurnDone { .. })
    })
    .await;
    let passed: Vec<i64> = seen
        .iter()
        .filter(|event| event.session_id == other.id)
        .map(|event| event.event_id.expect("stored"))
        .collect();
    assert!(passed.iter().all(|id| *id > history.upto), "{passed:?}");
    let read = here.session_history(other.id, false).expect("reads");
    assert_eq!(passed.last(), Some(&read.upto));
}

/// The next request for permission published.
async fn request_published(bus: &mut Receiver<SessionEvent>) -> SessionEvent {
    loop {
        let event = next(bus).await;
        if matches!(event.event, AgentEvent::PermissionRequest { .. }) {
            return event;
        }
    }
}

#[tokio::test]
async fn a_read_of_what_waits_passes_on_what_another_core_stored_before_it() {
    let fx = fixture();
    let (here, there) = two_cores(&fx).await;
    let session = new_session(&here);
    here.notice_others().expect("looks");
    let mut bus = here.subscribe();
    let mut theirs = there.subscribe();
    there
        .session_message(
            session.id,
            "run: ls",
            &Attached::default(),
            Auth::Subscription,
        )
        .expect("sends");
    let asked = request_published(&mut theirs).await;

    let waiting = here.session_waiting(session.id).expect("reads");
    assert_eq!(waiting.events, [asked.event]);
    assert!(Some(waiting.upto) >= asked.event_id, "{waiting:?}");
    // What the read covered was published by the time it answered, so nothing up to there is
    // still to come.
    let passed: Vec<Option<i64>> = heard(&mut bus).iter().map(|event| event.event_id).collect();
    assert!(passed.contains(&asked.event_id), "{passed:?}");
    assert_eq!(passed.iter().flatten().max(), Some(&waiting.upto));
}

#[tokio::test]
async fn the_app_left_over_shows_the_notices_once_the_first_has_quit() {
    let fx = fixture();
    let (first, second) = two_front_ends(&fx).await;
    first.arrive().expect("arrives");
    second.arrive().expect("arrives");
    let command =
        Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens");
    let session = new_session(&first);
    second.notice_others().expect("looks");
    drop(first);
    // The first has quit: the second takes its place at its next look.
    second.notice_others().expect("looks");

    let mut bus = second.subscribe();
    let mut theirs = command.subscribe();
    command
        .session_message(
            session.id,
            "hello",
            &Attached::default(),
            Auth::Subscription,
        )
        .expect("sends");
    turn(&mut theirs, session.id).await;
    let seen = noticed(&second, &mut bus, |event| {
        matches!(event.event, AgentEvent::TurnDone { .. })
    })
    .await;
    let done = seen
        .iter()
        .find(|event| matches!(event.event, AgentEvent::TurnDone { .. }))
        .expect("the turn's end");
    let notice = second.notice_for(done).expect("reads");
    assert!(notice.is_some_and(|notice| notice.title.starts_with("Finished")));
}

#[tokio::test]
async fn the_app_left_over_takes_the_house_and_says_so_with_nothing_to_settle() {
    let fx = fixture();
    let (first, second) = two_front_ends(&fx).await;
    first.arrive().expect("arrives");
    second.arrive().expect("arrives");
    let command =
        Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens");
    assert!(first.house_here());
    assert!(!second.house_here(), "the first keeps it");
    assert!(second.house_kept(), "kept, elsewhere");
    // The first look takes stock.
    second.notice_others().expect("looks");
    drop(first);
    let mut bus = second.subscribe();

    // Nothing was left busy, and the tree is as it was: taking the house is told all the same,
    // so that what only the house shows appears at once.
    noticed(&second, &mut bus, tree_changed).await;
    assert!(second.house_here());
    // A command never keeps house, though it is free.
    command.notice_others().expect("looks");
    assert!(!command.house_here());
}

#[tokio::test]
async fn only_the_house_shows_the_menu_bar_icon_and_the_one_left_over_shows_it_once_it_is_the_house()
 {
    let fx = fixture();
    let (first, second) = two_front_ends(&fx).await;
    // One settings file for both: the icon is on for each.
    let on = Settings {
        menu_bar_icon: true,
        ..first.settings().expect("reads")
    };
    first.set_settings(&on).expect("saves");
    first.arrive().expect("arrives");
    second.arrive().expect("arrives");
    assert!(first.menu_bar_icon_shown());
    assert!(!second.menu_bar_icon_shown(), "the first keeps house");
    second.notice_others().expect("looks");

    drop(first);
    let mut bus = second.subscribe();
    noticed(&second, &mut bus, tree_changed).await;
    assert!(second.menu_bar_icon_shown());
    let off = Settings {
        menu_bar_icon: false,
        ..second.settings().expect("reads")
    };
    second.set_settings(&off).expect("saves");
    assert!(
        !second.menu_bar_icon_shown(),
        "the house shows it only while it is on"
    );
}

/// Starts a turn that does not end, and waits until its agent has said all it says before it
/// is stopped: within one process an agent outlives its core for a moment, and what it stored
/// after that would make its session busy again, as a Swarmed that really ended could not.
async fn busy_session(core: &Core) -> Session {
    let session = new_session(core);
    let mut bus = core.subscribe();
    core.session_message(session.id, "slow", &Attached::default(), Auth::Subscription)
        .expect("sends");
    loop {
        let event = next(&mut bus).await;
        if event.session_id == session.id && matches!(event.event, AgentEvent::Text { .. }) {
            return session;
        }
    }
}

#[tokio::test]
async fn the_app_left_over_settles_what_the_first_left_busy_and_not_what_it_runs() {
    let fx = fixture();
    let (first, second) = two_front_ends(&fx).await;
    first.arrive().expect("arrives");
    second.arrive().expect("arrives");
    // Each app is in the middle of a turn of its own.
    let theirs = busy_session(&first).await;
    let own = busy_session(&second).await;
    second.notice_others().expect("looks");
    let status = |id: i64| second.session(id).expect("reads").status;
    assert_eq!(status(theirs.id), SessionStatus::Working);

    // The first ends without a word, as one that crashed does: its session stays busy.
    drop(first);
    let mut bus = second.subscribe();
    // The second takes the first's place at a look, and tells front ends to read the tree.
    noticed(&second, &mut bus, tree_changed).await;
    assert_eq!(status(theirs.id), SessionStatus::Idle);
    assert_eq!(status(own.id), SessionStatus::Working);
}

#[tokio::test]
async fn a_front_end_without_a_window_takes_the_house_once_it_is_free_and_settles() {
    let fx = fixture();
    let (app, serving) = two_front_ends(&fx).await;
    app.arrive().expect("arrives");
    // `swarmed serve`, beside the app: it waits.
    assert_eq!(serving.arrive_without_window().expect("arrives"), 0);
    assert!(!serving.house_here(), "the app keeps it");
    assert!(serving.house_kept(), "kept, elsewhere");
    let theirs = busy_session(&app).await;
    serving.notice_others().expect("looks");
    let status = |id: i64| serving.session(id).expect("reads").status;
    assert_eq!(status(theirs.id), SessionStatus::Working);

    // The app ends without a word: its session stays busy until the house is taken.
    drop(app);
    let mut bus = serving.subscribe();
    noticed(&serving, &mut bus, tree_changed).await;
    assert!(serving.house_here());
    assert_eq!(status(theirs.id), SessionStatus::Idle);
}

#[tokio::test]
async fn the_app_that_keeps_house_shows_the_notices_of_what_a_front_end_without_a_window_runs() {
    let fx = fixture();
    let (app, serving) = two_front_ends(&fx).await;
    app.arrive().expect("arrives");
    serving.arrive_without_window().expect("arrives");
    let session = new_session(&app);
    app.notice_others().expect("looks");
    let mut bus = app.subscribe();
    serving
        .session_message(
            session.id,
            "run: ls",
            &Attached::default(),
            Auth::Subscription,
        )
        .expect("sends");
    let seen = noticed(&app, &mut bus, |event| {
        matches!(event.event, AgentEvent::PermissionRequest { .. })
    })
    .await;
    // The lock on the session's run does not say that `serve` shows its notices itself.
    let lock = fx
        .paths
        .data_dir
        .join("run/sessions")
        .join(format!("{}.lock", session.id));
    let said = std::fs::read_to_string(lock).expect("reads the lock");
    assert!(
        !said.lines().any(|line| line == "shows notices"),
        "{said:?}"
    );
    let asked = seen
        .iter()
        .find(|event| matches!(event.event, AgentEvent::PermissionRequest { .. }))
        .expect("the request");
    let notice = app.notice_for(asked).expect("reads");
    assert!(notice.is_some(), "the app shows it");
}

/// The file that every Swarmed with a window has a lock on.
fn window_lock(fx: &common::Fixture) -> PathBuf {
    fx.paths.data_dir.join("run/window.lock")
}

#[tokio::test]
async fn the_house_knows_of_a_window_that_any_swarmed_on_the_data_has_for_as_long_as_it_has_it() {
    let fx = fixture();
    let (serving, app) = two_front_ends(&fx).await;
    serving.arrive_without_window().expect("arrives");
    assert!(serving.house_here());
    assert!(!serving.window_open(), "nobody has one");
    assert!(!window_lock(&fx).exists(), "to ask writes nothing");

    app.arrive().expect("arrives");
    assert!(app.window_open(), "its own");
    for _ in 0..3 {
        assert!(serving.window_open(), "the other's");
        app.notice_others().expect("looks");
        serving.notice_others().expect("looks");
    }
    // Several have one at once, and it counts until the last has gone.
    let second =
        Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens");
    second.arrive().expect("arrives");
    drop(app);
    assert!(serving.window_open());
    drop(second);
    assert!(!serving.window_open());
    // To have asked is not to have one.
    serving.notice_others().expect("looks");
    let command =
        Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens");
    assert!(!command.window_open());
}

#[tokio::test]
async fn a_window_that_opens_as_the_house_asks_is_known_at_its_next_look() {
    let fx = fixture();
    let (serving, app) = two_front_ends(&fx).await;
    serving.arrive_without_window().expect("arrives");
    // The house, in the middle of asking.
    let asking = std::fs::File::create(window_lock(&fx)).expect("opens");
    asking.try_lock().expect("nobody has it");
    app.arrive().expect("arrives all the same");
    app.notice_others().expect("looks");
    asking.unlock().expect("has asked");

    assert!(!serving.window_open(), "it could not say so yet");
    app.notice_others().expect("looks");
    assert!(serving.window_open());
}

#[tokio::test]
async fn where_no_window_can_be_told_there_is_none_and_the_app_starts_all_the_same() {
    let fx = fixture();
    let (serving, app) = two_front_ends(&fx).await;
    serving.arrive_without_window().expect("arrives");
    // Nothing that could be locked, as on a file system that knows no locks.
    std::fs::create_dir(window_lock(&fx)).expect("made");
    app.arrive().expect("arrives");
    app.notice_others().expect("looks");
    assert!(app.window_open(), "it knows of its own");
    assert!(!serving.window_open());
}

/// What session `id`'s agent says it runs on, asked of `core` between turns.
async fn runs_on(core: &Core, id: i64) -> String {
    let mut bus = core.subscribe();
    core.session_message(id, "settings", &Attached::default(), Auth::Subscription)
        .expect("sends");
    let events = turn(&mut bus, id).await;
    let said = events.iter().find_map(|event| match event {
        AgentEvent::Text { text } => Some(text.clone()),
        _ => None,
    });
    said.expect("it answers")
}

#[tokio::test]
async fn a_model_and_effort_set_elsewhere_reach_the_agent_that_runs_here() {
    let fx = fixture();
    let (here, there) = two_cores(&fx).await;
    let here = Arc::new(here);
    // The app follows what others write, and says so in the locks of the agents it runs from
    // when it asks to, before the looks have begun.
    drop(tokio::spawn(follow_others(Arc::clone(&here))));
    here.notice_others().expect("takes stock");
    let session = new_session(&here);
    let answer = runs_on(&here, session.id).await;
    assert!(
        answer.starts_with("model default, effort default"),
        "{answer}"
    );

    // `swarmed session set` with a model: it only stores it, and says the app passes it on.
    let model = SessionSettings {
        model: Some("fable".to_string()),
        supervision: session.supervision,
        effort: None,
        fast: false,
        compact_window: None,
    };
    there.session_configure(session.id, &model).expect("stores");
    assert_eq!(
        there.session_settings_reach(session.id).expect("says"),
        SettingsReach::PassedOn
    );
    // At the next look the agent is told, from its next turn, and goes on as it was.
    here.notice_others().expect("looks");
    assert_eq!(here.running_sessions(), [session.id]);
    let answer = runs_on(&here, session.id).await;
    assert!(
        answer.starts_with("model fable, effort default"),
        "{answer}"
    );
    assert_eq!(
        here.session_settings_reach(session.id).expect("says"),
        SettingsReach::Told
    );

    // An effort it takes only when it starts: idle, it is stopped, to start on it next time.
    let effort = SessionSettings {
        effort: Some(Effort::High),
        ..model
    };
    there
        .session_configure(session.id, &effort)
        .expect("stores");
    here.notice_others().expect("looks");
    assert_eq!(here.running_sessions(), Vec::<i64>::new());
    let answer = runs_on(&here, session.id).await;
    assert!(answer.starts_with("model fable, effort high"), "{answer}");

    // A look with nothing new tells it nothing again, nor starts it again.
    here.notice_others().expect("looks");
    assert_eq!(here.running_sessions(), [session.id]);
}

#[tokio::test]
async fn a_change_no_swarmed_passes_on_is_taken_when_the_agent_next_starts() {
    let fx = fixture();
    let (here, there) = two_cores(&fx).await;
    let settings = |session: &Session| SessionSettings {
        model: Some("haiku".to_string()),
        supervision: session.supervision,
        effort: Some(Effort::Low),
        fast: false,
        compact_window: None,
    };

    // Not running anywhere.
    let idle = new_session(&here);
    here.session_configure(idle.id, &settings(&idle))
        .expect("stores");
    assert_eq!(
        here.session_settings_reach(idle.id).expect("says"),
        SettingsReach::NextStart
    );

    // Running in a Swarmed that does not follow what others write, as a command does.
    let theirs = new_session(&here);
    let answer = runs_on(&there, theirs.id).await;
    assert!(answer.starts_with("model default"), "{answer}");
    here.session_configure(theirs.id, &settings(&theirs))
        .expect("stores");
    assert_eq!(
        here.session_settings_reach(theirs.id).expect("says"),
        SettingsReach::NextStart
    );
    // That one's next start takes it.
    there.session_stop(theirs.id);
    let answer = runs_on(&there, theirs.id).await;
    assert!(answer.starts_with("model haiku, effort low"), "{answer}");
}
