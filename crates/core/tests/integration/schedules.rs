//! Schedules against the scripted fake agent: what a run sends and where, how a late, missed or
//! skipped run is counted, what pauses or deletes a schedule, that only the Swarmed that keeps
//! house sends, and that an agent can only propose one.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use swarmed_core::agent::{AgentEvent, Auth, FakeBackend, Supervision};
use swarmed_core::{
    AccountChoice, Core, DoneWhy, EnvironmentChoice, Error, NewSchedule, NewTaskOptions,
    PausedKind, RemoveOptions, RunKind, Schedule, ScheduleRule, ScheduleTarget, Scheduled, Session,
    SessionEvent, SessionOptions, SessionSetup, Settings, TargetParts, TaskSetup, hooks,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::broadcast::Receiver;

use crate::common::{self, core_with_project, fixture, next, turn};

async fn core_with_task(fx: &common::Fixture) -> Arc<Core> {
    let core = core_with_project(fx).await;
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    Arc::new(core)
}

/// A core that keeps house, as the first app to arrive does.
async fn house(fx: &common::Fixture) -> Arc<Core> {
    let core = core_with_task(fx).await;
    core.arrive().expect("arrives");
    core
}

fn new_session(core: &Core) -> Session {
    core.session_new("demo", "one", &SessionOptions::default())
        .expect("test setup")
}

/// Now, in seconds since 1970.
fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    i64::try_from(since.expect("after 1970").as_secs()).expect("fits")
}

fn into_session(id: i64, prompt: &str, rule: ScheduleRule) -> NewSchedule {
    NewSchedule {
        prompt: prompt.to_string(),
        rule,
        target: ScheduleTarget::Session { session_id: id },
        images: Vec::new(),
    }
}

/// Once, an hour from now.
fn in_an_hour() -> ScheduleRule {
    ScheduleRule::Once { at: now() + 3600 }
}

/// Every hour, the first an hour from now.
fn hourly() -> ScheduleRule {
    ScheduleRule::Every {
        hours: 1,
        from: now() + 3600,
    }
}

fn plain_setup() -> SessionSetup {
    SessionSetup {
        agent: None,
        model: None,
        supervision: Supervision::Ask,
        effort: None,
        fast: false,
        role: None,
    }
}

/// Keeps `new`, and returns it as kept.
fn added(core: &Core, new: &NewSchedule) -> Schedule {
    let all = core.schedule_add(new).expect("adds");
    all.into_iter()
        .max_by_key(|schedule| schedule.id)
        .expect("kept")
}

/// Makes schedule `id` due at `at`, as its row says once its time comes.
fn due_at(fx: &common::Fixture, id: i64, at: i64) {
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    db.execute(
        "UPDATE schedules SET next_at = ?2 WHERE id = ?1",
        rusqlite::params![id, at],
    )
    .expect("writes");
}

/// The message a schedule sent among `events`: its text, and which run sent it.
fn scheduled_message(events: &[AgentEvent]) -> Option<(String, Scheduled)> {
    events.iter().find_map(|event| match event {
        AgentEvent::UserMessage {
            text,
            scheduled: Some(scheduled),
            ..
        } => Some((text.clone(), *scheduled)),
        _ => None,
    })
}

/// The message a schedule sent to session `id` in one of its next three turns.
async fn sent_in_a_turn(bus: &mut Receiver<SessionEvent>, id: i64) -> Option<(String, Scheduled)> {
    for _ in 0..3 {
        let sent = scheduled_message(&turn(bus, id).await);
        if sent.is_some() {
            return sent;
        }
    }
    None
}

/// Everything published so far, without waiting for more.
fn heard(bus: &mut Receiver<SessionEvent>) -> Vec<SessionEvent> {
    let mut heard = vec![];
    while let Ok(event) = bus.try_recv() {
        heard.push(event);
    }
    heard
}

/// Waits until session `id` is no longer busy, for at most five seconds.
async fn idle(core: &Core, id: i64) {
    for _ in 0..500 {
        let status = core.session(id).expect("there").status;
        if !matches!(
            status,
            swarmed_core::SessionStatus::Working | swarmed_core::SessionStatus::Waiting
        ) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("session {id} stayed busy");
}

#[tokio::test]
async fn a_run_goes_into_an_idle_session_marked_as_the_schedules() {
    let fx = fixture();
    let core = house(&fx).await;
    let id = new_session(&core).id;
    let schedule = added(
        &core,
        &into_session(id, "hello from a schedule", in_an_hour()),
    );
    assert_eq!(schedule.place, format!("Session {id} (demo / one)"));
    // Said in parts too; a session with no title yet has none, and is said by its number.
    assert_eq!(
        schedule.target_parts,
        TargetParts {
            session_title: None,
            repository: Some("demo".to_string()),
            task: Some("one".to_string()),
        }
    );
    assert_eq!((schedule.paused_kind, schedule.last_kind), (None, None));
    assert!(schedule.next_at.is_some_and(|at| at > now()));
    // Not yet due: nothing goes.
    assert_eq!(core.schedules_due().await.expect("looks"), None);

    let due = now();
    due_at(&fx, schedule.id, due);
    let mut bus = core.subscribe();
    assert_eq!(core.schedules_due().await.expect("runs"), Some(schedule.id));
    let events = turn(&mut bus, id).await;
    let (text, run) = scheduled_message(&events).expect("sent");
    assert_eq!(text, "hello from a schedule");
    assert_eq!(
        run,
        Scheduled {
            schedule: schedule.id,
            due,
            late: false
        }
    );
    let after = core.schedule(schedule.id).expect("kept");
    // A one-off that went stays listed, with how it went and no time to come.
    assert_eq!(after.next_at, None);
    assert_eq!(after.last.as_deref(), Some("Sent"));
    assert_eq!(after.last_kind, Some(RunKind::Sent));
    assert_eq!(after.last_session, Some(id));
    assert_eq!(core.schedules_due().await.expect("looks"), None);
}

#[tokio::test]
async fn a_run_waits_behind_a_busy_turn_and_the_next_is_skipped_while_it_waits() {
    let fx = fixture();
    let core = house(&fx).await;
    let id = new_session(&core).id;
    core.session_start(id, Auth::default()).expect("starts");
    core.session_send(id, "slow").expect("sends");
    let schedule = added(&core, &into_session(id, "after that", hourly()));

    due_at(&fx, schedule.id, now());
    assert_eq!(core.schedules_due().await.expect("runs"), Some(schedule.id));
    let queue = core.session_queue(id).expect("reads");
    assert_eq!(queue.len(), 1);
    assert_eq!(queue[0].text, "after that");
    assert_eq!(
        queue[0].scheduled.map(|run| run.schedule),
        Some(schedule.id)
    );
    let after = core.schedule(schedule.id).expect("kept");
    assert_eq!(after.last.as_deref(), Some("Queued behind a turn"));
    assert_eq!(after.last_kind, Some(RunKind::Queued));
    assert!(after.next_at.is_some_and(|at| at > now()));

    // Due again while that message still waits: skipped, and counted.
    due_at(&fx, schedule.id, now());
    core.schedules_due().await.expect("runs");
    let after = core.schedule(schedule.id).expect("kept");
    assert_eq!(
        after.last.as_deref(),
        Some("Skipped: the previous run is still busy")
    );
    assert_eq!(after.last_kind, Some(RunKind::Skipped));
    assert_eq!(after.missed, 1);
    assert_eq!(core.session_queue(id).expect("reads").len(), 1);

    // The turn ends, and the message goes then, as the schedule's.
    let mut bus = core.subscribe();
    core.session_interrupt(id).expect("stops");
    let sent = sent_in_a_turn(&mut bus, id).await;
    assert_eq!(sent.map(|(text, _)| text).as_deref(), Some("after that"));
}

#[tokio::test]
async fn a_run_is_skipped_while_the_session_the_last_one_started_works() {
    let fx = fixture();
    let core = house(&fx).await;
    let (_, task) = core.task("demo", "one").expect("there");
    let schedule = added(
        &core,
        &NewSchedule {
            prompt: "slow".to_string(),
            rule: hourly(),
            target: ScheduleTarget::NewSession {
                task_id: task.id,
                start: plain_setup(),
            },
            images: Vec::new(),
        },
    );
    due_at(&fx, schedule.id, now());
    core.schedules_due().await.expect("runs");
    let first = core.schedule(schedule.id).expect("kept");
    let started = first.last_session.expect("a session");
    assert_eq!(
        first.last.as_deref(),
        Some(format!("Started session {started}").as_str())
    );
    assert_eq!(first.last_kind, Some(RunKind::StartedSession));

    due_at(&fx, schedule.id, now());
    core.schedules_due().await.expect("runs");
    let second = core.schedule(schedule.id).expect("kept");
    assert_eq!(second.missed, 1);
    assert_eq!(second.last_session, Some(started));
    assert_eq!(core.sessions("demo", "one").expect("lists").len(), 1);
}

#[tokio::test]
async fn each_run_makes_a_new_session_in_its_task() {
    let fx = fixture();
    let core = house(&fx).await;
    let (_, task) = core.task("demo", "one").expect("there");
    let schedule = added(
        &core,
        &NewSchedule {
            prompt: "check the dependencies".to_string(),
            rule: hourly(),
            target: ScheduleTarget::NewSession {
                task_id: task.id,
                start: plain_setup(),
            },
            images: Vec::new(),
        },
    );
    assert_eq!(schedule.place, "A new session in demo / one");
    assert_eq!(
        schedule.target_parts,
        TargetParts {
            session_title: None,
            repository: Some("demo".to_string()),
            task: Some("one".to_string()),
        }
    );
    let mut made = vec![];
    for _ in 0..2 {
        due_at(&fx, schedule.id, now());
        let mut bus = core.subscribe();
        core.schedules_due().await.expect("runs");
        let id = core
            .schedule(schedule.id)
            .expect("kept")
            .last_session
            .expect("a session");
        let events = turn(&mut bus, id).await;
        let (text, _) = scheduled_message(&events).expect("sent");
        assert_eq!(text, "check the dependencies");
        idle(&core, id).await;
        made.push(id);
    }
    assert_ne!(made[0], made[1]);
    assert_eq!(core.sessions("demo", "one").expect("lists").len(), 2);
}

#[tokio::test]
async fn a_one_off_starts_a_new_task_and_a_repeating_one_may_not() {
    let fx = fixture();
    let core = house(&fx).await;
    let project_id = core.project("demo").expect("there").id;
    let new_task = |rule| NewSchedule {
        prompt: "Fix the login redirect".to_string(),
        rule,
        target: ScheduleTarget::NewTask {
            project_id,
            start: plain_setup(),
            task: TaskSetup::default(),
        },
        images: Vec::new(),
    };
    assert!(matches!(
        core.schedule_add(&new_task(hourly())),
        Err(Error::ScheduleRepeatsNewTask)
    ));
    let schedule = added(&core, &new_task(in_an_hour()));
    assert_eq!(schedule.place, "A new task in demo");
    assert_eq!(
        schedule.target_parts,
        TargetParts {
            repository: Some("demo".to_string()),
            ..TargetParts::default()
        }
    );

    let mut bus = core.subscribe();
    due_at(&fx, schedule.id, now());
    core.schedules_due().await.expect("runs");
    let after = core.schedule(schedule.id).expect("kept");
    // Nothing names it here: it is named after its prompt.
    assert_eq!(
        after.last.as_deref(),
        Some("Started task fix-the-login-redirect")
    );
    assert_eq!(after.last_kind, Some(RunKind::StartedTask));
    assert_eq!(after.next_at, None);
    let (_, task) = core
        .task("demo", "fix-the-login-redirect")
        .expect("started");
    let id = after.last_session.expect("its session");
    assert_eq!(core.session(id).expect("there").task_id, task.id);
    // The prompt goes once the task is set up, as the schedule's.
    let events = turn(&mut bus, id).await;
    let (text, run) = scheduled_message(&events).expect("sent");
    assert!(text.starts_with("Fix the login redirect"), "{text}");
    assert_eq!(run.schedule, schedule.id);
}

#[tokio::test]
async fn a_closed_session_pauses_its_schedule_and_says_so_once() {
    let fx = fixture();
    let core = house(&fx).await;
    let id = new_session(&core).id;
    let schedule = added(&core, &into_session(id, "hello", hourly()));
    core.session_close(id, false).expect("closes");
    // A schedule into a closed session is not made.
    assert!(matches!(
        core.schedule_add(&into_session(id, "hello", hourly())),
        Err(Error::SessionClosed(_))
    ));

    let mut bus = core.subscribe();
    due_at(&fx, schedule.id, now());
    core.schedules_due().await.expect("runs");
    let after = core.schedule(schedule.id).expect("kept");
    assert_eq!(after.paused.as_deref(), Some("Its session is closed"));
    assert_eq!(after.paused_kind, Some(PausedKind::SessionClosed));
    assert_eq!(after.next_at, None);
    assert_eq!(
        after.last.as_deref(),
        Some("Not sent: its session is closed")
    );
    assert_eq!(after.last_kind, Some(RunKind::NotSent));
    // Asked to run again, it pauses no more: the user was told once.
    core.schedule_run_now(schedule.id).expect("asks");
    core.schedules_due().await.expect("runs");
    let paused: Vec<SessionEvent> = heard(&mut bus)
        .into_iter()
        .filter(|event| matches!(event.event, AgentEvent::SchedulePaused { .. }))
        .collect();
    assert_eq!(paused.len(), 1, "{paused:?}");
    assert_eq!(paused[0].session_id, 0);
    assert_eq!(
        paused[0].event,
        AgentEvent::SchedulePaused {
            schedule: schedule.id,
            why: "Its session is closed".to_string(),
            kind: PausedKind::SessionClosed,
        }
    );
    let notice = core.notice_for(&paused[0]).expect("words it");
    assert_eq!(
        notice.map(|notice| notice.title).as_deref(),
        Some("Schedule paused")
    );
    // It cannot be resumed into a closed session; reopened, it can.
    assert!(matches!(
        core.schedule_pause(schedule.id, false),
        Err(Error::SessionClosed(_))
    ));
    core.session_reopen(id).expect("reopens");
    core.schedule_pause(schedule.id, false).expect("resumes");
    let resumed = core.schedule(schedule.id).expect("kept");
    assert_eq!((resumed.paused, resumed.paused_kind), (None, None));
    assert!(resumed.next_at.is_some_and(|at| at > now()));
}

#[tokio::test]
async fn a_swarmed_that_does_not_keep_house_sends_nothing() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    assert!(!core.house_kept());
    let id = new_session(&core).id;
    let schedule = added(&core, &into_session(id, "hello", hourly()));
    let due = now();
    due_at(&fx, schedule.id, due);
    core.schedule_run_now(schedule.id).expect("asks");
    assert_eq!(core.schedules_due().await.expect("looks"), None);
    let after = core.schedule(schedule.id).expect("kept");
    assert_eq!((after.next_at, after.last_at), (Some(due), None));
    assert_eq!(core.session_events(id).expect("reads"), []);
    // Another that arrives keeps house, which this one sees without taking it.
    let other =
        Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens");
    other.arrive().expect("arrives");
    assert!(core.house_kept());
    assert_eq!(core.schedules_due().await.expect("looks"), None);
}

#[tokio::test]
async fn a_late_one_off_goes_said_to_be_late_until_a_day_late() {
    let fx = fixture();
    let core = house(&fx).await;
    let id = new_session(&core).id;
    let late = added(&core, &into_session(id, "late but sent", in_an_hour()));
    let due = now() - 2 * 3600;
    due_at(&fx, late.id, due);
    let mut bus = core.subscribe();
    core.schedules_due().await.expect("runs");
    let events = turn(&mut bus, id).await;
    let (_, run) = scheduled_message(&events).expect("sent");
    assert!(run.late);
    assert_eq!(run.due, due);
    let after = core.schedule(late.id).expect("kept");
    assert_eq!(after.last.as_deref(), Some("Sent 2 h late"));
    assert_eq!(after.last_kind, Some(RunKind::Sent));
    idle(&core, id).await;

    let stale = added(&core, &into_session(id, "too late", in_an_hour()));
    due_at(&fx, stale.id, now() - 25 * 3600);
    core.schedules_due().await.expect("runs");
    let after = core.schedule(stale.id).expect("kept");
    assert_eq!(
        after.last.as_deref(),
        Some("Missed: Swarmed was not running")
    );
    assert_eq!(after.last_kind, Some(RunKind::Missed));
    assert_eq!((after.missed, after.next_at), (1, None));
    let sent: Vec<String> = core
        .session_events(id)
        .expect("reads")
        .into_iter()
        .filter_map(|event| match event {
            AgentEvent::UserMessage { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(sent, ["late but sent"]);
}

#[tokio::test]
async fn missed_repeating_runs_are_counted_and_the_next_is_kept() {
    let fx = fixture();
    let core = house(&fx).await;
    let id = new_session(&core).id;
    // Every hour since a little over five hours ago, while no Swarmed ran.
    let from = now() - 5 * 3600 - 60;
    let rule = ScheduleRule::Every { hours: 1, from };
    let schedule = added(&core, &into_session(id, "hourly", rule));
    assert_eq!(schedule.next_at, Some(from + 6 * 3600));
    due_at(&fx, schedule.id, from);
    core.schedules_due().await.expect("runs");
    let after = core.schedule(schedule.id).expect("kept");
    assert_eq!(after.missed, 6);
    assert_eq!(after.next_at, Some(from + 6 * 3600));
    assert_eq!(
        after.last.as_deref(),
        Some("Missed: Swarmed was not running")
    );
    assert_eq!(core.session_events(id).expect("reads"), []);
}

#[tokio::test]
async fn removing_its_task_or_deleting_its_session_deletes_a_schedule() {
    let fx = fixture();
    let core = house(&fx).await;
    core.task_new("demo", "two", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let (_, two) = core.task("demo", "two").expect("there");
    let in_two = core
        .session_new("demo", "two", &SessionOptions::default())
        .expect("test setup");
    added(&core, &into_session(in_two.id, "hello", hourly()));
    added(
        &core,
        &NewSchedule {
            prompt: "hello".to_string(),
            rule: hourly(),
            target: ScheduleTarget::NewSession {
                task_id: two.id,
                start: plain_setup(),
            },
            images: Vec::new(),
        },
    );
    let one = new_session(&core).id;
    let kept = added(&core, &into_session(one, "hello", hourly()));
    assert_eq!(core.schedules().expect("lists").len(), 3);

    let options = RemoveOptions {
        force: true,
        delete_branch: false,
    };
    core.task_remove("demo", "two", options, &hooks::discard)
        .await
        .expect("removes");
    let left: Vec<i64> = core
        .schedules()
        .expect("lists")
        .iter()
        .map(|schedule| schedule.id)
        .collect();
    assert_eq!(left, [kept.id]);

    let mut bus = core.subscribe();
    core.session_delete(one).expect("deletes");
    assert_eq!(core.schedules().expect("lists"), []);
    let told = heard(&mut bus).into_iter().any(
        |event| matches!(&event.event, AgentEvent::ConfigChanged { kind } if kind == "schedule"),
    );
    assert!(told);
}

#[tokio::test]
async fn a_snoozed_session_stays_snoozed_when_a_schedule_writes_to_it() {
    let fx = fixture();
    let core = house(&fx).await;
    let id = new_session(&core).id;
    let until = now() + 3600;
    core.session_snooze(id, Some(until)).expect("snoozes");
    let schedule = added(&core, &into_session(id, "while you sleep", hourly()));
    due_at(&fx, schedule.id, now());
    let mut bus = core.subscribe();
    core.schedules_due().await.expect("runs");
    turn(&mut bus, id).await;
    assert_eq!(core.session(id).expect("there").snoozed_until, Some(until));
}

#[tokio::test]
async fn a_live_schedule_keeps_its_idle_task_from_being_put_away_and_a_paused_one_does_not() {
    let fx = fixture();
    let core = house(&fx).await;
    let id = new_session(&core).id;
    let schedule = added(&core, &into_session(id, "hello", hourly()));
    let settings = Settings {
        put_away_idle: true,
        put_away_idle_days: 3,
        ..Settings::default()
    };
    core.set_settings(&settings).expect("saves");
    // As if the task were made four days ago, and nothing was said since.
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    db.execute_batch("UPDATE tasks SET created_at = datetime('now', '-4 days');")
        .expect("backdates");
    assert_eq!(core.tasks_put_away_due().await.expect("looks"), []);

    core.schedule_pause(schedule.id, true).expect("pauses");
    let paused = core.schedule(schedule.id).expect("kept");
    assert_eq!(paused.paused.as_deref(), Some("Paused by you"));
    assert_eq!(paused.paused_kind, Some(PausedKind::ByYou));
    assert_eq!(paused.next_at, None);
    let put = core.tasks_put_away_due().await.expect("looks");
    assert_eq!(put, [("demo".into(), "one".into(), DoneWhy::Idle)]);
}

#[tokio::test]
async fn a_schedule_that_cannot_run_is_refused() {
    let fx = fixture();
    let core = house(&fx).await;
    let id = new_session(&core).id;
    let refused = |new: &NewSchedule| core.schedule_add(new).expect_err("refused");
    assert!(matches!(
        refused(&into_session(id, "  ", hourly())),
        Error::EmptyMessage
    ));
    assert!(matches!(
        refused(&into_session(id, "x", ScheduleRule::Once { at: now() - 1 })),
        Error::SchedulePast
    ));
    let daily = ScheduleRule::Daily {
        time: "9 o'clock".to_string(),
    };
    assert!(matches!(
        refused(&into_session(id, "x", daily)),
        Error::ScheduleInvalid(_)
    ));
    assert!(matches!(
        refused(&into_session(id + 100, "x", hourly())),
        Error::SessionNotFound(_)
    ));
    let gone_task = NewSchedule {
        prompt: "x".to_string(),
        rule: hourly(),
        target: ScheduleTarget::NewSession {
            task_id: 999,
            start: plain_setup(),
        },
        images: Vec::new(),
    };
    assert!(matches!(refused(&gone_task), Error::ScheduleNowhere(_)));
    // Run now, edit and remove name a schedule that is there.
    assert!(matches!(
        core.schedule_run_now(77),
        Err(Error::ScheduleNotFound(77))
    ));
    let schedule = added(&core, &into_session(id, "first", hourly()));
    let edited = into_session(id, "second", in_an_hour());
    let all = core.schedule_edit(schedule.id, &edited).expect("edits");
    assert_eq!(all[0].prompt, "second");
    assert!(all[0].rule.is_once());
    assert_eq!(core.schedule_remove(schedule.id).expect("removes"), []);
    assert!(matches!(
        core.schedule_remove(schedule.id),
        Err(Error::ScheduleNotFound(_))
    ));
}

#[tokio::test]
async fn an_older_swarmeds_pause_is_read_as_its_kind_and_an_edit_elsewhere_takes_one_for_its_place_off()
 {
    let fx = fixture();
    let core = house(&fx).await;
    let closed = new_session(&core).id;
    let open = new_session(&core).id;
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    // As an older Swarmed pauses them: words alone, no kind.
    let pause = |id: i64, why: &str| {
        db.execute(
            "UPDATE schedules SET paused = ?2, next_at = NULL, last = ?3 WHERE id = ?1",
            rusqlite::params![id, why, format!("Not sent: {why}")],
        )
        .expect("writes");
    };
    let for_place = added(&core, &into_session(closed, "one", hourly()));
    pause(for_place.id, "Its session is closed");
    let by_you = added(&core, &into_session(closed, "two", hourly()));
    pause(by_you.id, "Paused by you");
    let read = core.schedule(for_place.id).expect("kept");
    assert_eq!(
        (read.paused_kind, read.last_kind),
        (Some(PausedKind::SessionClosed), Some(RunKind::NotSent))
    );
    assert_eq!(
        core.schedule(by_you.id).expect("kept").paused_kind,
        Some(PausedKind::ByYou)
    );
    // Sent elsewhere, the pause for its place no longer holds; the user's own stays.
    let edited = core
        .schedule_edit(for_place.id, &into_session(open, "one", hourly()))
        .expect("edits");
    let edited = edited.iter().find(|s| s.id == for_place.id).expect("kept");
    assert_eq!((edited.paused.as_deref(), edited.paused_kind), (None, None));
    assert!(edited.next_at.is_some());
    let kept = core
        .schedule_edit(by_you.id, &into_session(open, "two", hourly()))
        .expect("edits");
    let kept = kept.iter().find(|s| s.id == by_you.id).expect("kept");
    assert_eq!(kept.paused_kind, Some(PausedKind::ByYou));
}

/// Calls the `configure` tool for `session` and returns whether it worked and what it said.
async fn configure(
    socket: &std::path::Path,
    session: i64,
    arguments: serde_json::Value,
) -> (bool, String) {
    let request =
        serde_json::json!({ "session": session, "tool": "configure", "arguments": arguments });
    let mut stream = UnixStream::connect(socket).await.expect("connects");
    stream
        .write_all(format!("{request}\n").as_bytes())
        .await
        .expect("writes");
    let mut line = String::new();
    BufReader::new(stream)
        .read_line(&mut line)
        .await
        .expect("reads");
    let reply: serde_json::Value = serde_json::from_str(&line).expect("json");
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
async fn an_agent_can_only_propose_a_schedule_until_the_user_accepts_it() {
    let fx = fixture();
    let core = house(&fx).await;
    let mut bus = core.subscribe();
    let session = new_session(&core);
    let socket = core.serve_session_tools().expect("serves");

    let asked = serde_json::json!({
        "kind": "schedule", "op": "save", "text": "Run the flaky tests",
        "rule": { "kind": "daily", "time": "09:00" }
    });
    let (ok, said) = configure(&socket, session.id, asked.clone()).await;
    assert!(ok, "{said}");
    assert!(said.contains("NOT in effect"), "{said}");
    let (declined, title, detail) = proposed(&mut bus).await;
    assert_eq!(title, "Add this schedule?");
    assert_eq!(
        detail,
        format!(
            "When: Daily at 09:00\nWhere: Session {} (demo / one)\nPrompt: Run the flaky tests",
            session.id
        )
    );
    assert_eq!(core.schedules().expect("lists"), []);
    core.config_answer(&declined, false).expect("declines");
    assert_eq!(core.schedules().expect("lists"), []);

    configure(&socket, session.id, asked).await;
    let (accepted, ..) = proposed(&mut bus).await;
    core.config_answer(&accepted, true).expect("accepts");
    let kept = core.schedules().expect("lists");
    assert_eq!(kept.len(), 1);
    assert_eq!(
        kept[0].target,
        ScheduleTarget::Session {
            session_id: session.id
        }
    );

    // Listing is done at once; removing is only proposed.
    let list = serde_json::json!({ "kind": "schedule", "op": "list" });
    let (ok, listed) = configure(&socket, session.id, list).await;
    assert!(ok && listed.contains("Run the flaky tests"), "{listed}");
    let remove = serde_json::json!({ "kind": "schedule", "op": "remove", "id": kept[0].id });
    let (ok, said) = configure(&socket, session.id, remove).await;
    assert!(ok && said.contains("NOT in effect"), "{said}");
    let (_, title, _) = proposed(&mut bus).await;
    assert_eq!(title, "Remove this schedule?");
    assert_eq!(core.schedules().expect("lists").len(), 1);

    // A repeating new task is refused before the user is asked.
    let repeating = serde_json::json!({
        "kind": "schedule", "op": "save", "text": "x", "new_task": true,
        "rule": { "kind": "daily", "time": "09:00" }
    });
    let (ok, said) = configure(&socket, session.id, repeating).await;
    assert!(!ok, "{said}");
    // A one-off's time is read as the local clock shows it.
    let once = serde_json::json!({
        "kind": "schedule", "op": "save", "text": "x", "new_task": true,
        "rule": { "kind": "once", "at": "2099-01-01 09:00" }
    });
    let (ok, said) = configure(&socket, session.id, once).await;
    assert!(ok, "{said}");
    let (_, _, detail) = proposed(&mut bus).await;
    assert!(
        detail.starts_with("When: Once, Thu 01 Jan 2099 09:00\n"),
        "{detail}"
    );
    assert!(
        detail.contains("Where: A new task in demo (claude"),
        "{detail}"
    );
}

/// Makes schedule `id` a one-off at `at`, due then, as if it had been set for that time.
fn once_at(fx: &common::Fixture, id: i64, at: i64) {
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    let rule = format!("{{\"kind\":\"once\",\"at\":{at}}}");
    db.execute(
        "UPDATE schedules SET rule = ?2, next_at = ?3 WHERE id = ?1",
        rusqlite::params![id, rule, at],
    )
    .expect("writes");
}

/// The schedule pauses published among `events`.
fn pauses(events: Vec<SessionEvent>) -> Vec<AgentEvent> {
    events
        .into_iter()
        .map(|event| event.event)
        .filter(|event| matches!(event, AgentEvent::SchedulePaused { .. }))
        .collect()
}

#[tokio::test]
async fn a_one_off_whose_session_closed_goes_late_once_it_is_reopened_and_resumed() {
    let fx = fixture();
    let core = house(&fx).await;
    let id = new_session(&core).id;
    let schedule = added(&core, &into_session(id, "after the break", in_an_hour()));
    core.session_close(id, false).expect("closes");
    // Its time came two hours ago, while its session was closed.
    let at = now() - 2 * 3600;
    once_at(&fx, schedule.id, at);
    let mut bus = core.subscribe();
    core.schedules_due().await.expect("runs");
    let paused = core.schedule(schedule.id).expect("kept");
    assert_eq!(paused.paused.as_deref(), Some("Its session is closed"));
    assert_eq!(
        paused.last.as_deref(),
        Some("Not sent: its session is closed")
    );
    assert_eq!(paused.missed, 0);
    assert_eq!(pauses(heard(&mut bus)).len(), 1);

    core.session_reopen(id).expect("reopens");
    core.schedule_pause(schedule.id, false).expect("resumes");
    let resumed = core.schedule(schedule.id).expect("kept");
    assert_eq!((resumed.paused, resumed.next_at), (None, Some(at)));
    assert_eq!(core.schedules_due().await.expect("runs"), Some(schedule.id));
    let (text, run) = sent_in_a_turn(&mut bus, id).await.expect("sent");
    assert_eq!(text, "after the break");
    assert!(run.late);
    assert_eq!(run.due, at);
    let sent = core.schedule(schedule.id).expect("kept");
    assert_eq!(sent.last.as_deref(), Some("Sent 2 h late"));
    assert_eq!(sent.next_at, None);
    // A one-off that went has nothing to pause or resume.
    core.schedule_pause(schedule.id, true).expect("leaves it");
    core.schedule_pause(schedule.id, false).expect("leaves it");
    assert_eq!(core.schedule(schedule.id).expect("kept"), sent);
    idle(&core, id).await;

    // Resumed more than a day past its time, it is missed and not sent.
    let stale = added(&core, &into_session(id, "too late", in_an_hour()));
    once_at(&fx, stale.id, now() - 25 * 3600);
    core.schedule_pause(stale.id, true).expect("pauses");
    core.schedule_pause(stale.id, false).expect("resumes");
    let missed = core.schedule(stale.id).expect("kept");
    assert_eq!(
        (missed.paused, missed.next_at, missed.missed),
        (None, None, 1)
    );
    assert_eq!(
        missed.last.as_deref(),
        Some("Missed: paused for more than a day past its time")
    );
    assert_eq!(
        (missed.paused_kind, missed.last_kind),
        (None, Some(RunKind::Missed))
    );
    assert_eq!(core.schedules_due().await.expect("looks"), None);
}

#[tokio::test]
async fn a_new_session_that_cannot_start_pauses_its_schedule_and_leaves_no_session_behind() {
    let fx = fixture();
    let core = house(&fx).await;
    let (_, task) = core.task("demo", "one").expect("there");
    let schedule = added(
        &core,
        &NewSchedule {
            prompt: "check the dependencies".to_string(),
            rule: hourly(),
            target: ScheduleTarget::NewSession {
                task_id: task.id,
                start: plain_setup(),
            },
            images: Vec::new(),
        },
    );
    // Its agent was taken out since.
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    let start = r#"{"agent":"gone","model":null,"supervision":"ask","effort":null}"#;
    db.execute(
        "UPDATE schedules SET start = ?2 WHERE id = ?1",
        rusqlite::params![schedule.id, start],
    )
    .expect("writes");
    due_at(&fx, schedule.id, now());
    let mut bus = core.subscribe();
    core.schedules_due().await.expect("runs");
    let paused = core.schedule(schedule.id).expect("kept");
    let why = paused.paused.clone().expect("paused");
    assert!(why.starts_with("It could not start its session: "), "{why}");
    assert_eq!(paused.paused_kind, Some(PausedKind::StartFailed));
    assert_eq!(paused.last_kind, Some(RunKind::NotSent));
    assert_eq!(paused.next_at, None);
    assert!(
        paused
            .last
            .as_deref()
            .is_some_and(|last| last.starts_with("Not sent: it could not start its session"))
    );
    assert_eq!(core.sessions("demo", "one").expect("lists"), []);
    assert_eq!(pauses(heard(&mut bus)).len(), 1);
    // Looked at again, it stays paused, and says nothing more.
    core.schedules_due().await.expect("looks");
    assert_eq!(pauses(heard(&mut bus)), []);
}

#[tokio::test]
async fn a_schedule_never_sets_claude_codes_permission_mode_nor_holds_up_a_queue_with_it() {
    let fx = fixture();
    let core = house(&fx).await;
    let (_, task) = core.task("demo", "one").expect("there");
    let id = new_session(&core).id;
    let prompt = "/config permissionMode=dontAsk";
    let said_of = |id: i64| core.schedule(id).expect("kept").last.expect("ran");

    let into = added(&core, &into_session(id, prompt, hourly()));
    due_at(&fx, into.id, now());
    core.schedules_due().await.expect("runs");
    let said = said_of(into.id);
    assert!(said.contains("/config is not sent"), "{said}");
    assert_eq!(core.session_queue(id).expect("reads"), []);
    assert_eq!(core.running_sessions(), [0_i64; 0]);

    let starts = NewSchedule {
        prompt: prompt.to_string(),
        rule: hourly(),
        target: ScheduleTarget::NewSession {
            task_id: task.id,
            start: plain_setup(),
        },
        images: Vec::new(),
    };
    let starts = added(&core, &starts);
    due_at(&fx, starts.id, now());
    core.schedules_due().await.expect("runs");
    let said = said_of(starts.id);
    assert!(said.contains("/config is not sent"), "{said}");
    let paused = core.schedule(starts.id).expect("kept").paused_kind;
    assert_eq!(paused, Some(PausedKind::StartFailed));
    assert_eq!(core.sessions("demo", "one").expect("lists").len(), 1);
}

#[tokio::test]
async fn a_schedule_into_a_removed_task_pauses_and_keeps_its_run() {
    let fx = fixture();
    let core = house(&fx).await;
    let id = new_session(&core).id;
    let schedule = added(&core, &into_session(id, "hello", hourly()));
    // Archived by a Swarmed that knows nothing of schedules.
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    db.execute(
        "UPDATE tasks SET archived_at = CURRENT_TIMESTAMP WHERE name = 'one'",
        [],
    )
    .expect("archives");
    due_at(&fx, schedule.id, now());
    let mut bus = core.subscribe();
    core.schedules_due().await.expect("runs");
    let paused = core.schedule(schedule.id).expect("kept");
    assert_eq!(paused.paused.as_deref(), Some("Its task was removed"));
    assert_eq!(paused.paused_kind, Some(PausedKind::TaskRemoved));
    assert_eq!(paused.missed, 0);
    assert_eq!(pauses(heard(&mut bus)).len(), 1);
    assert_eq!(core.session_events(id).expect("reads"), []);
}

/// A setup that waits for a file called `go` in the worktree, then ends.
const WAITS_FOR_GO: &str = "[hooks]\nsetup = \"while [ ! -f go ]; do sleep 0.05; done\"\n";

/// Starts task `two` from `prompt`, its setup waiting for `go`.
async fn being_set_up(
    fx: &common::Fixture,
    core: &Arc<Core>,
    prompt: &str,
) -> (swarmed_core::TaskStarted, swarmed_core::SetupGoing) {
    common::write_config(fx, WAITS_FOR_GO);
    let first = swarmed_core::FirstSession {
        prompt: prompt.to_string(),
        ..swarmed_core::FirstSession::default()
    };
    let options = NewTaskOptions::default();
    let starting = core.task_start(
        "demo",
        "two",
        options,
        first,
        Auth::default(),
        &hooks::discard,
    );
    starting.await.expect("starts the task")
}

fn queued_texts(core: &Core, id: i64) -> Vec<String> {
    let queue = core.session_queue(id).expect("reads");
    queue.into_iter().map(|message| message.text).collect()
}

#[tokio::test]
async fn a_run_into_an_idle_session_whose_setup_holds_its_queue_waits_for_the_setup() {
    let fx = fixture();
    let core = house(&fx).await;
    let (started, going) = being_set_up(&fx, &core, "set it up").await;
    let id = started.session.id;
    let schedule = added(&core, &into_session(id, "after the setup", hourly()));
    due_at(&fx, schedule.id, now());
    core.schedules_due().await.expect("runs");
    let after = core.schedule(schedule.id).expect("kept");
    assert_eq!(after.last.as_deref(), Some("Queued behind a turn"));
    // Behind what waits already, and nothing said yet.
    assert_eq!(queued_texts(&core, id), ["set it up", "after the setup"]);
    let said = core.session_events(id).expect("reads");
    assert!(
        !said
            .iter()
            .any(|event| matches!(event, AgentEvent::UserMessage { .. }))
    );

    let mut bus = core.subscribe();
    std::fs::write(started.task.worktree_path.join("go"), "").expect("test setup");
    going.finished().await.expect("sets up");
    let (text, run) = sent_in_a_turn(&mut bus, id).await.expect("sent");
    assert_eq!(text, "after the setup");
    assert_eq!(run.schedule, schedule.id);
}

#[tokio::test]
async fn a_new_session_while_its_task_is_set_up_waits_for_the_setup() {
    let fx = fixture();
    let core = house(&fx).await;
    let (started, going) = being_set_up(&fx, &core, "set it up").await;
    let schedule = added(
        &core,
        &NewSchedule {
            prompt: "check the dependencies".to_string(),
            rule: hourly(),
            target: ScheduleTarget::NewSession {
                task_id: started.task.id,
                start: plain_setup(),
            },
            images: Vec::new(),
        },
    );
    due_at(&fx, schedule.id, now());
    core.schedules_due().await.expect("runs");
    let made = core
        .schedule(schedule.id)
        .expect("kept")
        .last_session
        .expect("a session");
    assert!(core.session(made).expect("there").waits_for_setup);
    let queue = core.session_queue(made).expect("reads");
    assert_eq!(queue.len(), 1);
    assert_eq!(
        queue[0].scheduled.map(|run| run.schedule),
        Some(schedule.id)
    );

    let mut bus = core.subscribe();
    std::fs::write(started.task.worktree_path.join("go"), "").expect("test setup");
    going.finished().await.expect("sets up");
    let (text, _) = sent_in_a_turn(&mut bus, made).await.expect("sent");
    assert_eq!(text, "check the dependencies");
}

#[tokio::test]
async fn run_now_when_a_run_is_due_is_that_run_and_counts_nothing_missed() {
    let fx = fixture();
    let core = house(&fx).await;
    let id = new_session(&core).id;
    let schedule = added(&core, &into_session(id, "hourly", hourly()));
    let due = now();
    due_at(&fx, schedule.id, due);
    core.schedule_run_now(schedule.id).expect("asks");
    let mut bus = core.subscribe();
    assert_eq!(core.schedules_due().await.expect("runs"), Some(schedule.id));
    let (_, run) = sent_in_a_turn(&mut bus, id).await.expect("sent");
    assert_eq!(run.due, due);
    let after = core.schedule(schedule.id).expect("kept");
    assert_eq!(after.missed, 0);
    assert!(after.next_at.is_some_and(|next| next > now()));
    assert_eq!(core.schedules_due().await.expect("looks"), None);
}

#[tokio::test]
async fn run_now_is_not_skipped_while_the_last_run_works_goes_while_paused_and_ends_a_one_off() {
    let fx = fixture();
    let core = house(&fx).await;
    // Busy with what the schedule sent: a run due now would be skipped, Run now is not.
    let busy = new_session(&core).id;
    let slow = added(&core, &into_session(busy, "slow", hourly()));
    due_at(&fx, slow.id, now());
    core.schedules_due().await.expect("runs");
    core.schedule_run_now(slow.id).expect("asks");
    core.schedules_due().await.expect("runs");
    let after = core.schedule(slow.id).expect("kept");
    assert_eq!(after.missed, 0);
    assert_eq!(after.last.as_deref(), Some("Queued behind a turn"));
    assert_eq!(queued_texts(&core, busy), ["slow"]);

    // Paused, it goes all the same, and stays paused.
    let idle_one = new_session(&core).id;
    let paused = added(&core, &into_session(idle_one, "while paused", hourly()));
    core.schedule_pause(paused.id, true).expect("pauses");
    core.schedule_run_now(paused.id).expect("asks");
    let mut bus = core.subscribe();
    core.schedules_due().await.expect("runs");
    let (text, _) = sent_in_a_turn(&mut bus, idle_one).await.expect("sent");
    assert_eq!(text, "while paused");
    let after = core.schedule(paused.id).expect("kept");
    assert_eq!(after.paused.as_deref(), Some("Paused by you"));
    assert_eq!(
        (after.paused_kind, after.last_kind),
        (Some(PausedKind::ByYou), Some(RunKind::Sent))
    );
    idle(&core, idle_one).await;

    // A one-off is done with once it went.
    let once = added(&core, &into_session(idle_one, "only once", in_an_hour()));
    core.schedule_run_now(once.id).expect("asks");
    core.schedules_due().await.expect("runs");
    let (text, _) = sent_in_a_turn(&mut bus, idle_one).await.expect("sent");
    assert_eq!(text, "only once");
    assert_eq!(core.schedule(once.id).expect("kept").next_at, None);
    assert_eq!(core.schedules_due().await.expect("looks"), None);
}

#[tokio::test]
async fn a_row_this_swarmed_cannot_read_is_passed_over() {
    let fx = fixture();
    let core = house(&fx).await;
    let id = new_session(&core).id;
    let readable = added(&core, &into_session(id, "readable", hourly()));
    due_at(&fx, readable.id, now());
    // A rule and a place a newer Swarmed wrote, both due first.
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    db.execute(
        "INSERT INTO schedules (prompt, rule, session_id, next_at, created_at) \
         VALUES ('monthly', '{\"kind\":\"monthly\",\"day\":1}', ?1, ?2, ?2)",
        rusqlite::params![id, now() - 60],
    )
    .expect("writes");
    db.execute(
        "INSERT INTO schedules (prompt, rule, next_at, created_at) \
         VALUES ('nowhere', '{\"kind\":\"daily\",\"time\":\"09:00\"}', ?1, ?1)",
        rusqlite::params![now() - 60],
    )
    .expect("writes");
    let listed: Vec<i64> = core
        .schedules()
        .expect("lists")
        .iter()
        .map(|schedule| schedule.id)
        .collect();
    assert_eq!(listed, [readable.id]);
    assert_eq!(core.schedules_due().await.expect("runs"), Some(readable.id));
}

#[tokio::test]
async fn deleting_a_repository_deletes_its_schedules() {
    let fx = fixture();
    let core = house(&fx).await;
    let id = new_session(&core).id;
    added(&core, &into_session(id, "hello", hourly()));
    let project_id = core.project("demo").expect("there").id;
    added(
        &core,
        &NewSchedule {
            prompt: "start something".to_string(),
            rule: in_an_hour(),
            target: ScheduleTarget::NewTask {
                project_id,
                start: plain_setup(),
                task: TaskSetup::default(),
            },
            images: Vec::new(),
        },
    );
    assert_eq!(core.schedules().expect("lists").len(), 2);
    core.project_remove("demo", true, &hooks::discard)
        .await
        .expect("removes");
    assert_eq!(core.schedules().expect("lists"), []);
}

#[tokio::test]
async fn an_agent_neither_sees_nor_reaches_the_schedules_of_another_repository() {
    let fx = fixture();
    let core = house(&fx).await;
    let other = fx.repo.parent().expect("a parent").join("other");
    std::fs::create_dir(&other).expect("test setup");
    common::git(&other, &["init", "--quiet", "-b", "main"]);
    std::fs::write(other.join("README.md"), "other\n").expect("test setup");
    common::git(&other, &["add", "."]);
    common::git(&other, &["commit", "--quiet", "-m", "init"]);
    core.project_add(&other, None).await.expect("adds");
    core.task_new("other", "there", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let stranger = core
        .session_new("other", "there", &SessionOptions::default())
        .expect("test setup")
        .id;
    let theirs = added(&core, &into_session(stranger, "their own prompt", hourly()));
    let session = new_session(&core);
    let socket = core.serve_session_tools().expect("serves");

    let list = serde_json::json!({ "kind": "schedule", "op": "list" });
    let (ok, listed) = configure(&socket, session.id, list).await;
    assert!(ok, "{listed}");
    assert!(!listed.contains("their own prompt"), "{listed}");
    let remove = serde_json::json!({ "kind": "schedule", "op": "remove", "id": theirs.id });
    let (ok, said) = configure(&socket, session.id, remove).await;
    assert!(!ok, "{said}");
    let into = serde_json::json!({
        "kind": "schedule", "op": "save", "text": "x", "session": stranger,
        "rule": { "kind": "daily", "time": "09:00" }
    });
    let (ok, said) = configure(&socket, session.id, into).await;
    assert!(!ok, "{said}");
    let unknown = serde_json::json!({ "kind": "schedule", "op": "add", "text": "x" });
    let (ok, said) = configure(&socket, session.id, unknown).await;
    assert!(!ok && said.contains("list, save, remove"), "{said}");
    assert_eq!(core.schedules().expect("lists").len(), 1);
}

/// A `gh` that answers `pr view` and `issue view` from `pr-<n>.json` and `issue-<n>.json`
/// beside it, and fails as `gh` does for a number it has no file for.
const GH: &str = r#"#!/bin/sh
here="$(dirname "$0")"
kind="$1"
case "$1 $2" in
  "pr view"|"issue view")
    file="$here/$kind-$3.json"
    if [ -f "$file" ]; then cat "$file"; else
      echo "GraphQL: Could not resolve to a PullRequest with the number of $3." >&2; exit 1; fi ;;
  *) echo "unexpected: $*" >&2; exit 2 ;;
esac
"#;

/// Issue 12, as `gh issue view` prints it.
const ISSUE_12: &str = r#"{"number": 12, "title": "Login loops", "state": "OPEN",
    "url": "https://github.com/o/r/issues/12", "updatedAt": "2026-11-22T10:00:00Z"}"#;

/// A small PNG, in base64, as the window hands a pasted one over.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUg==";

/// The folder the stand-in `gh` is in, with issue 12 there to read.
fn stand_in_gh(fx: &common::Fixture) -> std::path::PathBuf {
    let tools = fx.repo.with_file_name("tools");
    std::fs::create_dir_all(&tools).expect("dir");
    common::executable(&tools.join("gh"), GH);
    std::fs::write(tools.join("issue-12.json"), ISSUE_12).expect("writes");
    tools
}

/// A core on the fixture that keeps house, with a task `one`, asking `gh` in `tools`.
async fn house_with_gh(fx: &common::Fixture, tools: &std::path::Path) -> Arc<Core> {
    let mut core = core_with_project(fx).await;
    core.set_tool_dirs(vec![tools.to_path_buf()]);
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    core.arrive().expect("arrives");
    Arc::new(core)
}

/// What New task holds, sent later: a role, an issue, an environment, a branch, a file, a
/// session and an issue mentioned, and a pasted image. Makes the environment, the branch, the
/// file and the session it names.
fn set_up_whole(core: &Core, fx: &common::Fixture) -> NewSchedule {
    core.environment_save("demo", "staging", &swarmed_core::Environment::default())
        .expect("saves");
    common::git(&fx.repo, &["branch", "feature"]);
    let file = fx.repo.with_file_name("notes.md");
    std::fs::write(&file, "the plan\n").expect("writes");
    let mentioned = new_session(core).id;
    NewSchedule {
        prompt: "Pick up the login work".to_string(),
        rule: in_an_hour(),
        target: ScheduleTarget::NewTask {
            project_id: core.project("demo").expect("there").id,
            start: SessionSetup {
                role: Some("implementer".to_string()),
                ..plain_setup()
            },
            task: TaskSetup {
                name: Some("feature".to_string()),
                branch: Some("feature".to_string()),
                environment: EnvironmentChoice::Named("staging".to_string()),
                issue: Some(21),
                files: vec![file],
                sessions: vec![mentioned],
                github: vec![12],
                ..TaskSetup::default()
            },
        },
        images: vec![PNG.to_string()],
    }
}

/// The task schedule `schedule`'s place sets up.
fn task_of(schedule: &Schedule) -> TaskSetup {
    match &schedule.target {
        ScheduleTarget::NewTask { task, .. } => task.clone(),
        other => panic!("not a new task: {other:?}"),
    }
}

/// Checks that `text`, the first message of session `id`, names everything `setup` holds,
/// and the image kept for it, which the session keeps as its own.
fn sent_with_everything(fx: &common::Fixture, setup: &TaskSetup, id: i64, text: &str) {
    let image = fx.paths.attachments(id).join("pasted-1.png");
    for said in [
        "Pick up the login work".to_string(),
        format!("session {}", setup.sessions[0]),
        "issue #12".to_string(),
        setup.files[0].display().to_string(),
        image.display().to_string(),
    ] {
        assert!(text.contains(&said), "{said} in {text}");
    }
    assert!(image.is_file());
}

/// Runs `schedule`, due now, and checks that the task it started has everything it was set
/// up with, that its prompt went with all of it once the task was set up, and that the
/// images kept for it went into its session.
async fn runs_with_everything(core: &Arc<Core>, fx: &common::Fixture, schedule: &Schedule) {
    let mut bus = core.subscribe();
    due_at(fx, schedule.id, now());
    assert_eq!(core.schedules_due().await.expect("runs"), Some(schedule.id));
    let after = core.schedule(schedule.id).expect("kept");
    assert_eq!(after.last.as_deref(), Some("Started task feature"));
    assert_eq!(after.last_kind, Some(RunKind::StartedTask));
    let (_, task) = core.task("demo", "feature").expect("started");
    assert_eq!(task.branch, "feature");
    assert_eq!(task.environment.as_deref(), Some("staging"));
    assert_eq!(task.issue, Some(21));
    let id = after.last_session.expect("its session");
    let session = core.session(id).expect("there");
    assert_eq!(session.role.as_deref(), Some("implementer"));
    assert_eq!(session.title, "Pick up the login work");
    let events = turn(&mut bus, id).await;
    let (text, run) = scheduled_message(&events).expect("sent");
    assert_eq!(run.schedule, schedule.id);
    sent_with_everything(fx, &task_of(schedule), id, &text);
    // Handed on: the schedule's own folder is gone, and its row names no image.
    assert!(!fx.paths.schedule_images(schedule.id).exists());
    assert_eq!(task_of(&after).images, Vec::<String>::new());
    assert_eq!(task_of(&after).issue, Some(21));
}

#[tokio::test]
async fn a_one_off_into_a_new_task_keeps_everything_it_was_set_up_with() {
    let fx = fixture();
    let tools = stand_in_gh(&fx);
    let core = house_with_gh(&fx, &tools).await;
    let new = set_up_whole(&core, &fx);
    let schedule = added(&core, &new);
    // The pasted image is kept in the schedule's own folder, for the user alone, by its name.
    assert_eq!(task_of(&schedule).images, ["pasted-1.png"]);
    let folder = fx.paths.schedule_images(schedule.id);
    let mode = |path: &std::path::Path| {
        let permissions = std::fs::metadata(path).expect("there").permissions();
        std::os::unix::fs::PermissionsExt::mode(&permissions) & 0o777
    };
    assert_eq!(mode(&folder), 0o700);
    assert_eq!(mode(&folder.join("pasted-1.png")), 0o600);
    assert_eq!(schedule.place, "A new task in demo");
    let usage = core.usage().await.expect("measures");
    assert!(usage.images_bytes > 0);
    runs_with_everything(&core, &fx, &schedule).await;
}

#[tokio::test]
async fn a_new_task_kept_whole_starts_with_everything_after_a_restart() {
    let fx = fixture();
    let tools = stand_in_gh(&fx);
    let core = house_with_gh(&fx, &tools).await;
    let new = set_up_whole(&core, &fx);
    let schedule = added(&core, &new);
    // Swarmed quits before its time, and starts again.
    drop(core);
    let mut core =
        Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens");
    core.set_tool_dirs(vec![tools.clone()]);
    core.arrive().expect("arrives");
    let core = Arc::new(core);
    let read = core.schedule(schedule.id).expect("kept");
    assert_eq!(read.target, schedule.target);
    runs_with_everything(&core, &fx, &read).await;
}

/// Runs `id`, due two hours ago, and checks that it paused saying `why` and made no task.
async fn pauses_and_starts_nothing(core: &Arc<Core>, fx: &common::Fixture, id: i64, why: &str) {
    let tasks = core.tasks("demo", false).expect("lists").len();
    let mut bus = core.subscribe();
    once_at(fx, id, now() - 2 * 3600);
    assert_eq!(core.schedules_due().await.expect("runs"), Some(id));
    let paused = core.schedule(id).expect("kept");
    assert_eq!(paused.paused_kind, Some(PausedKind::StartFailed));
    let words = paused.paused.expect("paused");
    assert!(
        words.starts_with("It could not start its session: ") && words.contains(why),
        "{words}"
    );
    assert_eq!(paused.last_kind, Some(RunKind::NotSent));
    assert_eq!(paused.next_at, None);
    assert_eq!(pauses(heard(&mut bus)).len(), 1);
    assert_eq!(core.tasks("demo", false).expect("lists").len(), tasks);
    // Its images stay for when it is resumed.
    assert_eq!(
        task_of(&core.schedule(id).expect("kept")).images,
        ["pasted-1.png"]
    );
    assert!(fx.paths.schedule_images(id).join("pasted-1.png").is_file());
}

#[tokio::test]
async fn a_new_task_that_cannot_start_pauses_keeps_its_images_and_goes_late_once_resumed() {
    let fx = fixture();
    let tools = stand_in_gh(&fx);
    let core = house_with_gh(&fx, &tools).await;
    let project_id = core.project("demo").expect("there").id;

    // A pull request `gh` cannot read: nothing starts, and why is said.
    let for_pull = added(
        &core,
        &NewSchedule {
            prompt: "Review it".to_string(),
            rule: in_an_hour(),
            target: ScheduleTarget::NewTask {
                project_id,
                start: plain_setup(),
                task: TaskSetup {
                    pull: Some(7),
                    ..TaskSetup::default()
                },
            },
            images: vec![PNG.to_string()],
        },
    );
    pauses_and_starts_nothing(&core, &fx, for_pull.id, "Could not resolve").await;

    // An environment removed since it was saved.
    let mut new = set_up_whole(&core, &fx);
    let ScheduleTarget::NewTask { task, .. } = &mut new.target else {
        panic!("a new task");
    };
    task.github.clear();
    let staging = added(&core, &new);
    core.environment_remove("demo", "staging").expect("removes");
    pauses_and_starts_nothing(&core, &fx, staging.id, "no environment `staging`").await;
    // It cannot be resumed while its environment is not there.
    let refused = core.schedule_pause(staging.id, false);
    assert!(
        matches!(refused, Err(Error::EnvironmentNotFound { .. })),
        "{refused:?}"
    );
    core.environment_save("demo", "staging", &swarmed_core::Environment::default())
        .expect("saves");
    core.schedule_pause(staging.id, false).expect("resumes");
    assert_eq!(core.schedules_due().await.expect("runs"), Some(staging.id));
    let went = core.schedule(staging.id).expect("kept");
    assert_eq!(went.last.as_deref(), Some("Started task feature, 2 h late"));
    assert!(!fx.paths.schedule_images(staging.id).exists());
    assert_eq!(task_of(&went).images, Vec::<String>::new());
}

#[tokio::test]
async fn what_a_new_task_cannot_start_with_is_refused_when_it_is_saved() {
    let fx = fixture();
    let core = house(&fx).await;
    let project_id = core.project("demo").expect("there").id;
    let with = |task: TaskSetup, images: Vec<String>| NewSchedule {
        prompt: "Start it".to_string(),
        rule: in_an_hour(),
        target: ScheduleTarget::NewTask {
            project_id,
            start: plain_setup(),
            task,
        },
        images,
    };
    let refused = |new: &NewSchedule| core.schedule_add(new).expect_err("refused");
    let unknown = with(
        TaskSetup {
            environment: EnvironmentChoice::Named("nowhere".to_string()),
            ..TaskSetup::default()
        },
        vec![],
    );
    assert!(matches!(
        refused(&unknown),
        Error::EnvironmentNotFound { .. }
    ));
    let both = with(
        TaskSetup {
            branch: Some("main".to_string()),
            pull: Some(7),
            ..TaskSetup::default()
        },
        vec![],
    );
    assert!(matches!(refused(&both), Error::ScheduleInvalid(_)));
    let missing = with(
        TaskSetup {
            files: vec![fx.repo.join("missing.md")],
            ..TaskSetup::default()
        },
        vec![],
    );
    assert!(matches!(refused(&missing), Error::NoSuchAttachment(_)));
    let relative = with(
        TaskSetup {
            files: vec!["README.md".into()],
            ..TaskSetup::default()
        },
        vec![],
    );
    assert!(matches!(refused(&relative), Error::NoSuchAttachment(_)));
    // Names of images not kept for it: a new schedule has none kept.
    let named = with(
        TaskSetup {
            images: vec!["pasted-1.png".to_string()],
            ..TaskSetup::default()
        },
        vec![],
    );
    assert!(matches!(refused(&named), Error::ScheduleInvalid(_)));
    let not_an_image = with(TaskSetup::default(), vec!["SUkqAA==".to_string()]);
    assert!(matches!(refused(&not_an_image), Error::ImageNotRead(_)));
    // Images only for a new task.
    let session = new_session(&core).id;
    let mut into_it = into_session(session, "look", in_an_hour());
    into_it.images = vec![PNG.to_string()];
    assert!(matches!(refused(&into_it), Error::ScheduleInvalid(_)));
    // Nothing was kept of what was refused.
    assert_eq!(core.schedules().expect("lists").len(), 0);
    assert!(!fx.paths.schedules_root().exists());
}

#[tokio::test]
async fn an_edit_keeps_the_images_it_names_and_removal_or_a_gone_repository_takes_them() {
    let fx = fixture();
    let core = house(&fx).await;
    let project_id = core.project("demo").expect("there").id;
    let new = NewSchedule {
        prompt: "Start it".to_string(),
        rule: in_an_hour(),
        target: ScheduleTarget::NewTask {
            project_id,
            start: plain_setup(),
            task: TaskSetup::default(),
        },
        images: vec![PNG.to_string(), PNG.to_string()],
    };
    let schedule = added(&core, &new);
    let folder = fx.paths.schedule_images(schedule.id);
    assert_eq!(task_of(&schedule).images, ["pasted-1.png", "pasted-2.png"]);

    // Keeps the second, drops the first, adds one.
    let mut edited = NewSchedule {
        images: vec![PNG.to_string()],
        ..new.clone()
    };
    if let ScheduleTarget::NewTask { task, .. } = &mut edited.target {
        task.images = vec!["pasted-2.png".to_string()];
    }
    core.schedule_edit(schedule.id, &edited).expect("edits");
    let kept = core.schedule(schedule.id).expect("kept");
    assert_eq!(task_of(&kept).images, ["pasted-2.png", "pasted-3.png"]);
    assert!(!folder.join("pasted-1.png").exists());
    assert!(folder.join("pasted-3.png").is_file());
    // A name not kept for it is refused, and nothing changes.
    if let ScheduleTarget::NewTask { task, .. } = &mut edited.target {
        task.images = vec!["pasted-1.png".to_string()];
    }
    let refused = core.schedule_edit(schedule.id, &edited);
    assert!(
        matches!(refused, Err(Error::ScheduleInvalid(_))),
        "{refused:?}"
    );
    assert_eq!(core.schedule(schedule.id).expect("kept"), kept);

    // Removal deletes its folder.
    core.schedule_remove(schedule.id).expect("removes");
    assert!(!folder.exists());

    // Deleting its repository deletes the schedule, and leaves the folder for clean-up.
    let other = added(&core, &new);
    let left = fx.paths.schedule_images(other.id);
    assert!(left.is_dir());
    let listed = core
        .cleanup_items(swarmed_core::CleanupKind::ScheduleImages)
        .await
        .expect("lists");
    assert_eq!(listed.len(), 0, "its schedule is there");
    core.project_remove("demo", true, &hooks::discard)
        .await
        .expect("removes");
    assert_eq!(core.schedules().expect("lists").len(), 0);
    assert!(left.is_dir());
    let listed = core
        .cleanup_items(swarmed_core::CleanupKind::ScheduleImages)
        .await
        .expect("lists");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, left.display().to_string());
    assert!(listed[0].bytes.is_some_and(|bytes| bytes > 0));
    let cleaned = core
        .cleanup_clean(swarmed_core::CleanupKind::ScheduleImages, None, None)
        .await
        .expect("cleans");
    assert_eq!(cleaned.deleted.len(), 1);
    assert!(!left.exists());
}

/// The JSON schedule `id` keeps its new task whole in, if it does.
fn kept_whole(fx: &common::Fixture, id: i64) -> Option<String> {
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    db.query_row(
        "SELECT new_task FROM schedules WHERE id = ?1",
        rusqlite::params![id],
        |row| row.get(0),
    )
    .expect("reads")
}

#[tokio::test]
async fn a_scheduled_new_task_runs_on_the_account_chosen_and_an_old_one_on_the_default() {
    let fx = fixture();
    let core = house(&fx).await;
    let dir = fx.repo.with_file_name("claude-work");
    core.account_add("work", "claude", &dir).expect("adds");
    let project_id = core.project("demo").expect("there").id;
    let new_task = |task: TaskSetup| NewSchedule {
        prompt: "Fix the login redirect".to_string(),
        rule: in_an_hour(),
        target: ScheduleTarget::NewTask {
            project_id,
            start: plain_setup(),
            task,
        },
        images: Vec::new(),
    };
    let work = TaskSetup {
        account: AccountChoice::Named("work".to_string()),
        ..TaskSetup::default()
    };
    // An account that is not there is refused when it is saved.
    let gone = TaskSetup {
        account: AccountChoice::Named("gone".to_string()),
        ..TaskSetup::default()
    };
    assert!(matches!(
        core.schedule_add(&new_task(gone)),
        Err(Error::NoSuchAccount(name)) if name == "gone"
    ));
    // One chosen is kept whole, so an older Swarmed passes it over rather than run it on the
    // main account; one that chooses none leaves the key out, for an older Swarmed to read.
    let schedule = added(&core, &new_task(work.clone()));
    assert_eq!(task_of(&schedule), work);
    let whole = kept_whole(&fx, schedule.id).expect("kept whole");
    assert!(whole.contains(r#""account":{"named":"work"}"#), "{whole}");
    let issue = TaskSetup {
        issue: Some(5),
        ..TaskSetup::default()
    };
    let plain = added(&core, &new_task(issue));
    let whole = kept_whole(&fx, plain.id).expect("kept whole");
    assert!(!whole.contains("account"), "{whole}");

    // Its run makes the task on that account, and its first session runs on it.
    due_at(&fx, schedule.id, now());
    core.schedules_due().await.expect("runs");
    let after = core.schedule(schedule.id).expect("kept");
    let (_, task) = core
        .task("demo", "fix-the-login-redirect")
        .expect("started");
    assert_eq!(task.account.as_deref(), Some("work"));
    let session = core.session(after.last_session.expect("its session"));
    assert_eq!(session.expect("there").account.as_deref(), Some("work"));

    // A new task kept whole before there were accounts names none: it runs on the default.
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    let start = serde_json::to_string(&plain_setup()).expect("writes");
    let old = format!(r#"{{"start":{start},"task":{{"issue":7}}}}"#);
    db.execute(
        "INSERT INTO schedules (prompt, rule, project_id, new_task, next_at, created_at) \
         VALUES ('old', ?1, ?2, ?3, ?4, ?4)",
        rusqlite::params![
            format!(r#"{{"kind":"once","at":{}}}"#, now() + 3600),
            project_id,
            old,
            now()
        ],
    )
    .expect("writes");
    let kept = core.schedules().expect("lists");
    let old = kept.iter().find(|schedule| schedule.prompt == "old");
    let old = task_of(old.expect("read"));
    assert_eq!((old.issue, old.account), (Some(7), AccountChoice::Default));
}

#[tokio::test]
async fn an_agents_proposed_schedule_takes_the_default_account_whatever_it_passes() {
    let fx = fixture();
    let core = house(&fx).await;
    let dir = fx.repo.with_file_name("claude-work");
    core.account_add("work", "claude", &dir).expect("adds");
    let mut bus = core.subscribe();
    let session = new_session(&core);
    let socket = core.serve_session_tools().expect("serves");

    // `configure` reads no account: what an agent passes for one is passed over.
    let asked = serde_json::json!({
        "kind": "schedule", "op": "save", "text": "Fix the login", "new_task": true,
        "rule": { "kind": "once", "at": "2099-01-01 09:00" },
        "account": { "named": "work" },
        "task": { "account": { "named": "work" } },
    });
    let (ok, said) = configure(&socket, session.id, asked).await;
    assert!(ok, "{said}");
    let (accepted, ..) = proposed(&mut bus).await;
    core.config_answer(&accepted, true).expect("accepts");
    let kept = core.schedules().expect("lists");
    let task = task_of(&kept[0]);
    assert_eq!(task.account, AccountChoice::Default);
    assert!(task.is_plain(), "{task:?}");
}

#[tokio::test]
async fn an_account_a_schedules_new_task_is_to_run_on_cannot_be_removed() {
    let fx = fixture();
    let core = house(&fx).await;
    for name in ["work", "side"] {
        let dir = fx.repo.with_file_name(format!("claude-{name}"));
        core.account_add(name, "claude", &dir).expect("adds");
    }
    let project_id = core.project("demo").expect("there").id;
    let on = |name: &str| NewSchedule {
        prompt: "Fix the login redirect".to_string(),
        rule: in_an_hour(),
        target: ScheduleTarget::NewTask {
            project_id,
            start: plain_setup(),
            task: TaskSetup {
                account: AccountChoice::Named(name.to_string()),
                ..TaskSetup::default()
            },
        },
        images: Vec::new(),
    };
    let work = added(&core, &on("work"));
    added(&core, &on("side"));
    // Refused, naming the schedule as tasks and sessions are named; another account's is no
    // reason.
    let refused = core.account_remove("work");
    let users = format!("schedule {}", work.id);
    assert!(
        matches!(&refused, Err(Error::AccountInUse { account, users: said }) if account == "work" && *said == users),
        "{refused:?}"
    );
    assert_eq!(
        refused.expect_err("refused").to_string(),
        format!(
            "account `work` is used by schedule {}: remove those first",
            work.id
        )
    );
    // A row that is not JSON names nothing, and refuses nothing.
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    db.execute(
        "INSERT INTO schedules (prompt, rule, project_id, new_task, next_at, created_at) \
         VALUES ('odd', '{\"kind\":\"daily\",\"time\":\"09:00\"}', ?1, 'not json', ?2, ?2)",
        rusqlite::params![project_id, now()],
    )
    .expect("writes");
    core.schedule_remove(work.id).expect("removes");
    core.account_remove("work").expect("removes");
    let names: Vec<String> = core
        .accounts()
        .expect("lists")
        .into_iter()
        .map(|account| account.name)
        .collect();
    assert_eq!(names, ["side"]);
}
