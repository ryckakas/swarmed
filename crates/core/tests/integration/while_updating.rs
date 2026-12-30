//! What becomes of a message while the program of its session's agent is being replaced: one that
//! Swarmed or an agent sends waits in the session's queue and goes once that is over, and a person
//! who starts or sends by hand is refused. The tests hold the lock on Claude Code's program, as
//! another Swarmed on the same data does meanwhile.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use swarmed_core::agent::{AgentEvent, Auth, FakeBackend, Supervision};
use swarmed_core::{
    Attached, CONTINUE_MESSAGE, Core, Delivery, Error, FirstSession, NewSchedule, NewTaskOptions,
    RunKind, Schedule, ScheduleRule, ScheduleTarget, Session, SessionOptions, SessionSetup,
    SetupGoing, SetupStatus, hooks,
};

use crate::common::{self, core_with_project, fixture, turn, write_config};

/// A core that keeps house, with a task.
async fn house(fx: &common::Fixture) -> Arc<Core> {
    let core = core_with_project(fx).await;
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    core.arrive().expect("arrives");
    Arc::new(core)
}

fn new_session(core: &Core) -> Session {
    core.session_new("demo", "one", &SessionOptions::default())
        .expect("creates")
}

/// The lock on Claude Code's program, held until [`over`].
fn replacing(fx: &common::Fixture) -> File {
    let locks = fx.paths.data_dir.join("run/agents");
    std::fs::create_dir_all(&locks).expect("test setup");
    let lock = File::create(locks.join("claude.lock")).expect("test setup");
    lock.try_lock().expect("nobody else has it");
    lock
}

/// The program is in place.
fn over(lock: File) {
    // Not by closing it: a process another test starts at that moment has it open too.
    lock.unlock().expect("unlocks");
    drop(lock);
}

fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    i64::try_from(since.expect("after 1970").as_secs()).expect("fits")
}

/// What waits in session `id`'s queue.
fn waiting(core: &Core, id: i64) -> Vec<String> {
    let queue = core.session_queue(id).expect("reads the queue");
    queue.into_iter().map(|message| message.text).collect()
}

/// The one message of `events` that somebody sent.
fn message(events: &[AgentEvent]) -> &AgentEvent {
    let sent = |event: &&AgentEvent| matches!(event, AgentEvent::UserMessage { .. });
    let sent: Vec<&AgentEvent> = events.iter().filter(sent).collect();
    let [message] = sent.as_slice() else {
        panic!("one message: {sent:?}");
    };
    message
}

/// The turn that what waits in session `id`'s queue starts once `lock` is let go of, before which
/// nothing goes.
async fn once_over(core: &Core, id: i64, lock: File) -> Vec<AgentEvent> {
    let mut bus = core.subscribe();
    core.notice_others().expect("looks");
    core.notice_others().expect("looks");
    assert_eq!(waiting(core, id).len(), 1);
    assert!(!core.running_sessions().contains(&id));
    over(lock);
    core.notice_others().expect("looks");
    let events = turn(&mut bus, id).await;
    assert_eq!(waiting(core, id), Vec::<String>::new());
    events
}

/// Stops the agent of session `id`, and waits until it has gone.
async fn stopped(fx: &common::Fixture, core: &Core, id: i64) {
    core.session_stop(id);
    let lock = fx.paths.data_dir.join(format!("run/sessions/{id}.lock"));
    let has_gone = || {
        let lock = File::open(&lock).expect("it ran");
        lock.try_lock().is_ok()
    };
    until(has_gone).await;
}

/// Waits until `done`, for at most ten seconds.
async fn until(done: impl Fn() -> bool) {
    for _ in 0..1_000 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("it did not come to that");
}

#[tokio::test]
async fn a_person_who_starts_or_sends_is_refused_and_nothing_is_left_waiting() {
    let fx = fixture();
    let core = house(&fx).await;
    let id = new_session(&core).id;
    let lock = replacing(&fx);
    let started = core.session_start(id, Auth::default());
    let sent = core.session_message(id, "hello", &Attached::default(), Auth::default());
    for refused in [started, sent] {
        assert!(
            matches!(&refused, Err(Error::AgentUpdating(name)) if name == "Claude Code"),
            "{refused:?}"
        );
    }
    assert_eq!(waiting(&core, id), Vec::<String>::new());

    // What they queue goes by itself, and asking for it at once is refused and changes nothing.
    core.session_enqueue(id, "hello later").expect("queues");
    let refused = core.session_resume_queue(id, Auth::default());
    assert!(
        matches!(refused, Err(Error::AgentUpdating(_))),
        "{refused:?}"
    );
    let events = once_over(&core, id, lock).await;
    assert!(
        matches!(message(&events), AgentEvent::UserMessage { text, .. } if text == "hello later")
    );
}

/// Presses "Send the next one now".
fn send_next(core: &Core, id: i64) -> Result<(), Error> {
    core.session_resume_queue(id, Auth::default())
}

/// Presses "Send this now" on the first message that waits.
fn send_this(core: &Core, id: i64) -> Result<(), Error> {
    let queue = core.session_queue(id)?;
    core.session_send_now(id, queue[0].id, Auth::default())
}

/// A message that stood in the queue before, as after a turn that failed, is not sent by itself
/// after a swap: only once a person `asks` for it meanwhile, though that is refused.
async fn stood_and_was_asked_for(asks: fn(&Core, i64) -> Result<(), Error>) {
    let fx = fixture();
    let core = house(&fx).await;
    let id = new_session(&core).id;
    core.session_enqueue(id, "hello").expect("queues");
    core.notice_others().expect("looks");
    let lock = replacing(&fx);
    core.notice_others().expect("looks");
    over(lock);
    core.notice_others().expect("looks");
    assert_eq!(waiting(&core, id), ["hello"]);
    assert!(!core.running_sessions().contains(&id));

    let lock = replacing(&fx);
    let refused = asks(&core, id);
    assert!(
        matches!(refused, Err(Error::AgentUpdating(_))),
        "{refused:?}"
    );
    let events = once_over(&core, id, lock).await;
    assert!(
        matches!(message(&events), AgentEvent::UserMessage { text, .. } if text == "hello"),
        "{events:?}"
    );
}

#[tokio::test]
async fn a_waiting_message_a_person_asks_to_send_is_refused_and_goes_all_the_same() {
    stood_and_was_asked_for(send_next).await;
    stood_and_was_asked_for(send_this).await;
}

#[tokio::test]
async fn a_session_a_limit_stopped_goes_on_once_its_agent_can_start_again() {
    let fx = fixture();
    let core = house(&fx).await;
    let id = new_session(&core).id;
    core.session_start(id, Auth::default()).expect("starts");
    let mut bus = core.subscribe();
    core.session_send(id, "refuse 2").expect("sends");
    turn(&mut bus, id).await;
    core.session_continue_at_reset(id)
        .expect("a limit stopped it");
    stopped(&fx, &core, id).await;

    let lock = replacing(&fx);
    until(|| core.continue_due().expect("looks") == Some(id)).await;
    assert_eq!(waiting(&core, id), [CONTINUE_MESSAGE]);
    let events = once_over(&core, id, lock).await;
    assert!(
        matches!(message(&events), AgentEvent::UserMessage { text, at_reset: true, .. }
            if text == CONTINUE_MESSAGE),
        "{events:?}"
    );
}

/// A schedule that sends `prompt` to `target` every hour, due now.
fn due(fx: &common::Fixture, core: &Core, prompt: &str, target: ScheduleTarget) -> Schedule {
    let new = NewSchedule {
        prompt: prompt.to_string(),
        rule: ScheduleRule::Every {
            hours: 1,
            from: now() + 3600,
        },
        target,
        images: vec![],
    };
    let all = core.schedule_add(&new).expect("adds");
    let schedule = all.into_iter().max_by_key(|schedule| schedule.id);
    let schedule = schedule.expect("kept");
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    let due = "UPDATE schedules SET next_at = ?2 WHERE id = ?1";
    db.execute(due, [schedule.id, now()]).expect("writes");
    schedule
}

fn was_scheduled(event: &AgentEvent, by: &Schedule, prompt: &str) -> bool {
    matches!(event, AgentEvent::UserMessage { text, scheduled: Some(scheduled), .. }
        if scheduled.schedule == by.id && text == prompt)
}

#[tokio::test]
async fn a_schedule_keeps_its_new_session_whose_prompt_waits_and_is_not_paused() {
    let fx = fixture();
    let core = house(&fx).await;
    let (_, task) = core.task("demo", "one").expect("there");
    let target = ScheduleTarget::NewSession {
        task_id: task.id,
        start: SessionSetup {
            agent: None,
            model: None,
            supervision: Supervision::Ask,
            effort: None,
            fast: false,
            role: None,
        },
    };
    let schedule = due(&fx, &core, "check the links", target);
    let lock = replacing(&fx);
    core.schedules_due().await.expect("runs");
    let ran = core.schedule(schedule.id).expect("kept");
    assert_eq!(ran.last_kind, Some(RunKind::StartedSession));
    assert_eq!(ran.paused_kind, None);
    let id = ran.last_session.expect("a session");
    assert_eq!(waiting(&core, id), ["check the links"]);
    let events = once_over(&core, id, lock).await;
    let sent = message(&events);
    assert!(
        was_scheduled(sent, &schedule, "check the links"),
        "{sent:?}"
    );
}

#[tokio::test]
async fn a_schedule_into_a_session_waits_in_its_queue() {
    let fx = fixture();
    let core = house(&fx).await;
    let id = new_session(&core).id;
    let target = ScheduleTarget::Session { session_id: id };
    let schedule = due(&fx, &core, "check the links", target);
    let lock = replacing(&fx);
    core.schedules_due().await.expect("runs");
    let ran = core.schedule(schedule.id).expect("kept");
    assert_eq!(ran.last_kind, Some(RunKind::Queued));
    let events = once_over(&core, id, lock).await;
    let sent = message(&events);
    assert!(
        was_scheduled(sent, &schedule, "check the links"),
        "{sent:?}"
    );
}

#[tokio::test]
async fn what_agents_start_and_write_to_waits_without_an_error() {
    let fx = fixture();
    let core = house(&fx).await;
    let parent = new_session(&core).id;
    let lock = replacing(&fx);
    let child = core.peer_spawn(parent, "write the tests", None, None);
    let child = child.expect("starts it").id;
    let events = once_over(&core, child, lock).await;
    assert!(
        matches!(message(&events), AgentEvent::UserMessage { text, .. }
            if text.starts_with("write the tests")),
        "{events:?}"
    );

    // A message to a session that is open and idle, and one that opens a closed one again.
    let lock = replacing(&fx);
    let told = core.peer_message(child, parent, "done");
    assert_eq!(told.expect("leaves it"), Delivery::Updating);
    let events = once_over(&core, parent, lock).await;
    assert!(
        matches!(message(&events), AgentEvent::UserMessage { from_session, .. }
            if *from_session == Some(child)),
        "{events:?}"
    );
    core.session_stop(child);
    core.session_close(child, false).expect("closes");
    stopped(&fx, &core, child).await;
    let lock = replacing(&fx);
    let told = core.peer_reopen(parent, child, "one more thing");
    assert_eq!(told.expect("leaves it"), Delivery::Updating);
    let events = once_over(&core, child, lock).await;
    assert!(
        matches!(message(&events), AgentEvent::UserMessage { from_session, .. }
            if *from_session == Some(parent)),
        "{events:?}"
    );
}

/// Starts task `two` from the prompt `fix the login`, in a repository whose setup waits for the
/// file `go` in the worktree, and returns its session and worktree with how its setup ends.
async fn being_set_up(core: &Arc<Core>) -> (i64, PathBuf, SetupGoing) {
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
        "two",
        options,
        first,
        Auth::default(),
        &hooks::discard,
    );
    let (started, going) = starting.await.expect("starts the task");
    (started.session.id, started.task.worktree_path, going)
}

fn go(worktree: &Path) {
    std::fs::write(worktree.join("go"), "").expect("test setup");
}

const WAITS_FOR_GO: &str = "[hooks]\nsetup = \"while [ ! -e go ]; do sleep 0.02; done\"\n";

#[tokio::test]
async fn a_new_tasks_first_prompt_waits_for_its_setup_and_then_for_its_agent() {
    let fx = fixture();
    let core = house(&fx).await;
    write_config(&fx, WAITS_FOR_GO);
    let (id, worktree, going) = being_set_up(&core).await;
    let lock = replacing(&fx);
    go(&worktree);
    let task = going.finished().await.expect("sets up");
    assert_eq!(task.setup, SetupStatus::Ok);
    let events = once_over(&core, id, lock).await;
    assert!(
        matches!(message(&events), AgentEvent::UserMessage { text, .. } if text == "fix the login"),
        "{events:?}"
    );
}

#[tokio::test]
async fn a_task_that_is_not_set_up_yet_is_sent_nothing_as_its_agent_can_start_again() {
    let fx = fixture();
    let core = house(&fx).await;
    write_config(&fx, WAITS_FOR_GO);
    let (id, worktree, going) = being_set_up(&core).await;
    let lock = replacing(&fx);
    core.session_enqueue(id, "and the logout").expect("queues");
    // Neither what the user queued nor what a schedule did starts it now.
    let target = ScheduleTarget::Session { session_id: id };
    due(&fx, &core, "check the links", target);
    core.schedules_due().await.expect("runs");
    over(lock);
    core.notice_others().expect("looks");
    let all = ["fix the login", "and the logout", "check the links"];
    assert_eq!(waiting(&core, id), all);
    assert!(!core.running_sessions().contains(&id));
    let mut bus = core.subscribe();
    go(&worktree);
    going.finished().await.expect("sets up");
    let events = turn(&mut bus, id).await;
    assert!(
        matches!(message(&events), AgentEvent::UserMessage { text, .. } if text == "fix the login"),
        "{events:?}"
    );
}

/// Its first prompt waits for the user to say what is to become of the task.
#[tokio::test]
async fn a_task_whose_setup_failed_is_sent_nothing_as_its_agent_can_start_again() {
    let fx = fixture();
    let core = house(&fx).await;
    write_config(&fx, "[hooks]\nsetup = \"exit 1\"\n");
    let (id, _, going) = being_set_up(&core).await;
    going.finished().await.expect_err("its setup fails");
    let lock = replacing(&fx);
    core.session_enqueue(id, "and the logout").expect("queues");
    over(lock);
    core.notice_others().expect("looks");
    assert_eq!(waiting(&core, id), ["fix the login", "and the logout"]);
    assert!(!core.running_sessions().contains(&id));
}

/// What was queued for a session another Swarmed ran, whose program is replaced once that run ends.
#[tokio::test]
async fn what_waited_for_another_swarmeds_run_waits_on_for_the_agent() {
    let fx = fixture();
    let core = house(&fx).await;
    let id = new_session(&core).id;
    let there = Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default()));
    let there = there.expect("opens");
    there.session_start(id, Auth::default()).expect("starts");
    core.session_enqueue(id, "after that").expect("queues");
    core.notice_others().expect("looks");
    assert_eq!(waiting(&core, id), ["after that"]);
    stopped(&fx, &there, id).await;
    let lock = replacing(&fx);
    let events = once_over(&core, id, lock).await;
    assert!(
        matches!(message(&events), AgentEvent::UserMessage { text, .. } if text == "after that"),
        "{events:?}"
    );
}
