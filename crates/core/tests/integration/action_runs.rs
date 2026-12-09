//! Actions run in the background: started out of sight in the user's shell, listed with the
//! task's background work and counted on its session, stopped by the user or with their session
//! or task, settled by the house when left un-ended, and what they print kept from the agent.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use swarmed_core::agent::{AgentEvent, Auth, BackgroundState, FakeBackend};
use swarmed_core::{
    Action, ActionRun, Core, Error, NewTaskOptions, RemoveOptions, Session, SessionOptions, hooks,
};

use crate::common::{self, core_with_project, fixture, turn};

/// How long a run is waited for: the user's shell reads its files first, and the whole suite
/// runs at once.
const RUN_WAIT: Duration = Duration::from_secs(30);

async fn core_with_task(fx: &common::Fixture) -> Core {
    let core = core_with_project(fx).await;
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    core
}

fn session(core: &Core) -> Session {
    core.session_new("demo", "one", &SessionOptions::default())
        .expect("test setup")
}

/// Keeps an action for every repository that runs `command` in the background.
fn background_action(core: &Core, name: &str, command: &str) {
    let action = Action {
        name: name.to_string(),
        command: command.to_string(),
        background: true,
        ..Action::default()
    };
    core.action_save(None, &action).expect("test setup");
}

/// Run `run` once it has ended.
fn ended(core: &Core, run: i64) -> ActionRun {
    let until = Instant::now() + RUN_WAIT;
    loop {
        let now = core.action_run_state(run).expect("there");
        if now.state != BackgroundState::Running {
            return now;
        }
        assert!(Instant::now() < until, "run {run} did not end");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The process whose number the command wrote into `file`, once it has.
fn written_pid(file: &Path) -> u32 {
    let until = Instant::now() + RUN_WAIT;
    loop {
        let written = std::fs::read_to_string(file).unwrap_or_default();
        if let Ok(pid) = written.trim().parse() {
            return pid;
        }
        let file = file.display();
        assert!(Instant::now() < until, "nothing was written to {file}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Whether process `pid` goes within the time a run is waited for.
fn goes(pid: u32) -> bool {
    let until = Instant::now() + RUN_WAIT;
    while Instant::now() < until {
        let asked = std::process::Command::new("ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .output()
            .expect("ps runs");
        let state = String::from_utf8_lossy(&asked.stdout).trim().to_string();
        if state.is_empty() || state.starts_with('Z') {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

/// A command that writes the number of the process it becomes into `file`, then sleeps.
fn sleeper(file: &Path) -> String {
    format!("echo $$ > '{}'; exec sleep 60", file.display())
}

#[tokio::test]
async fn a_quick_command_completes_and_is_listed_with_what_it_printed() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let session = session(&core);
    background_action(&core, "Hello", "echo printed-out-of-sight; pwd");

    let run = core.action_run(session.id, "Hello").expect("runs");
    let end = ended(&core, run.id);
    assert_eq!((end.state, end.code), (BackgroundState::Completed, Some(0)));

    let listed = core.task_background("demo", "one").expect("lists");
    let listed = &listed[0];
    assert_eq!((listed.kind.as_str(), listed.run), ("action", Some(run.id)));
    assert_eq!(listed.task_id, format!("action-{}", run.id));
    assert_eq!(listed.description, "Hello");
    assert!(listed.output && !listed.stoppable);
    // Rc files may print too: what the command printed is among it, run in the worktree.
    let output = core.action_run_output(run.id, None).expect("reads");
    let text = output.expect("held here").text;
    assert!(text.contains("printed-out-of-sight"), "{text}");
    let (_, task) = core.task("demo", "one").expect("there");
    let worktree = task.worktree_path.to_string_lossy().into_owned();
    assert!(text.contains(&worktree), "{text}");
    assert_eq!(
        core.session(session.id).expect("there").background.commands,
        0
    );
}

#[tokio::test]
async fn a_failing_command_comes_back_failed_with_its_code() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let session = session(&core);
    // Its last command's status, not that of waiting for what it left running.
    background_action(&core, "Broken", "(exit 3)");

    let run = core.action_run(session.id, "Broken").expect("starts");
    let end = ended(&core, run.id);
    assert_eq!((end.state, end.code), (BackgroundState::Failed, Some(3)));
    let listed = core.task_background("demo", "one").expect("lists");
    assert_eq!(listed[0].summary.as_deref(), Some("ended with code 3"));
}

#[tokio::test]
async fn a_running_command_counts_in_the_background_until_it_is_stopped() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let session = session(&core);
    let pid_file = fx.repo.with_file_name("sleeper.pid");
    background_action(&core, "Sleeper", &sleeper(&pid_file));
    let mut bus = core.subscribe();

    let run = core.action_run(session.id, "Sleeper").expect("runs");
    assert_eq!(run.state, BackgroundState::Running);
    let pid = written_pid(&pid_file);
    let started = common::next(&mut bus).await;
    assert_eq!(
        started.event,
        AgentEvent::ActionRun {
            run: run.id,
            state: BackgroundState::Running
        }
    );
    assert_eq!(started.background.map(|count| count.commands), Some(1));
    assert_eq!(
        core.session(session.id).expect("there").background.commands,
        1
    );
    let listed = core.task_background("demo", "one").expect("lists");
    assert!(listed[0].stoppable);
    // Pressed again while it runs: refused.
    let again = core.action_run(session.id, "Sleeper");
    assert!(matches!(again, Err(Error::ActionRunning(_))), "{again:?}");

    core.action_run_stop(run.id).expect("stops");
    assert_eq!(ended(&core, run.id).state, BackgroundState::Stopped);
    assert!(goes(pid));
    assert_eq!(
        core.session(session.id).expect("there").background.commands,
        0
    );
    // Ended, it is not offered to stop any more.
    assert!(!core.task_background("demo", "one").expect("lists")[0].stoppable);
}

#[tokio::test]
async fn only_a_command_set_to_run_in_the_background_runs_so() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let session = session(&core);
    let prompt = Action {
        name: "Review".to_string(),
        prompt: "Review the changes.".to_string(),
        background: true,
        ..Action::default()
    };
    assert!(matches!(
        core.action_save(None, &prompt),
        Err(Error::Action(_))
    ));
    let typed = Action {
        name: "Tests".to_string(),
        command: "make test".to_string(),
        ..Action::default()
    };
    core.action_save(None, &typed).expect("keeps");
    for name in ["Tests", "Missing"] {
        let refused = core.action_run(session.id, name);
        assert!(matches!(refused, Err(Error::Action(_))), "{refused:?}");
    }
    assert_eq!(core.task_background("demo", "one").expect("lists"), []);
}

#[tokio::test]
async fn closing_the_session_or_removing_the_task_ends_its_runs() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let pid_file = fx.repo.with_file_name("closed.pid");
    background_action(&core, "Sleeper", &sleeper(&pid_file));

    let closed = session(&core);
    let run = core.action_run(closed.id, "Sleeper").expect("runs");
    let pid = written_pid(&pid_file);
    core.session_close(closed.id, false).expect("closes");
    assert!(goes(pid));
    assert_eq!(ended(&core, run.id).state, BackgroundState::Stopped);

    std::fs::remove_file(&pid_file).expect("test setup");
    let open = session(&core);
    core.action_run(open.id, "Sleeper").expect("runs");
    let pid = written_pid(&pid_file);
    let force = RemoveOptions {
        force: true,
        delete_branch: false,
    };
    core.task_remove("demo", "one", force, &hooks::discard)
        .await
        .expect("removes");
    assert!(goes(pid));
}

#[tokio::test]
async fn a_new_run_takes_the_place_of_the_last_one_that_ended() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let session = session(&core);
    background_action(&core, "Hello", "echo again");

    let first = core.action_run(session.id, "Hello").expect("runs");
    ended(&core, first.id);
    let second = core.action_run(session.id, "Hello").expect("runs again");
    assert_ne!(first.id, second.id);
    ended(&core, second.id);
    let listed = core.task_background("demo", "one").expect("lists");
    let runs: Vec<Option<i64>> = listed.iter().map(|task| task.run).collect();
    assert_eq!(runs, [Some(second.id)]);
    assert_eq!(core.action_run_output(first.id, None).expect("reads"), None);
    assert!(core.action_run_state(first.id).is_err());
}

/// Another Swarmed on the same data as `fx`, as a second app or the command line would be.
fn another(fx: &common::Fixture) -> Core {
    Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("test setup")
}

/// Whether process `pid` still runs.
fn alive(pid: u32) -> bool {
    let asked = std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .expect("ps runs");
    let state = String::from_utf8_lossy(&asked.stdout).trim().to_string();
    !state.is_empty() && !state.starts_with('Z')
}

#[tokio::test]
async fn a_run_a_live_swarmed_holds_is_never_settled_by_another() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let session = session(&core);
    let pid_file = fx.repo.with_file_name("held.pid");
    background_action(&core, "Sleeper", &sleeper(&pid_file));
    let run = core.action_run(session.id, "Sleeper").expect("runs");
    let pid = written_pid(&pid_file);

    // Another Swarmed holds none of it: it cannot stop it, nor read it.
    let house = another(&fx);
    let elsewhere = house.action_run_stop(run.id);
    assert!(matches!(elsewhere, Err(Error::RunsElsewhere(id)) if id == session.id));
    assert_eq!(house.action_run_output(run.id, None).expect("reads"), None);
    let listed = house.task_background("demo", "one").expect("lists");
    assert!(!listed[0].output && !listed[0].stoppable);

    // Keeping house, it settles nothing that the first still holds.
    house.arrive().expect("arrives");
    house.sessions_settle().expect("settles");
    house.notice_others().expect("looks");
    std::thread::sleep(Duration::from_millis(500));
    assert!(alive(pid));
    let still = house.action_run_state(run.id).expect("there");
    assert_eq!(still.state, BackgroundState::Running);
    core.action_run_stop(run.id).expect("stops");
    assert!(goes(pid));
}

#[tokio::test]
async fn the_house_settles_a_run_whose_swarmed_went_at_its_next_look() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let session = session(&core);
    let house = another(&fx);
    house.arrive().expect("arrives first");
    house.notice_others().expect("takes stock");
    let pid_file = fx.repo.with_file_name("left.pid");
    background_action(&core, "Sleeper", &sleeper(&pid_file));
    let run = core.action_run(session.id, "Sleeper").expect("runs");
    let pid = written_pid(&pid_file);
    let lock = fx
        .paths
        .data_dir
        .join(format!("run/action_runs/{}.lock", run.id));
    assert!(lock.exists());

    // The Swarmed that started it goes without ending it, as one that crashed would.
    drop(core);
    house.notice_others().expect("looks");
    assert_eq!(
        house.action_run_state(run.id).expect("there").state,
        BackgroundState::Stopped
    );
    assert!(goes(pid));
    assert!(!lock.exists());
    let counted = house.session(session.id).expect("there").background;
    assert_eq!(counted.commands, 0);
}

#[tokio::test]
async fn a_run_ends_when_another_swarmed_closes_its_session() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let session = session(&core);
    let pid_file = fx.repo.with_file_name("closed-elsewhere.pid");
    background_action(&core, "Sleeper", &sleeper(&pid_file));
    let run = core.action_run(session.id, "Sleeper").expect("runs");
    let pid = written_pid(&pid_file);
    core.notice_others().expect("takes stock");

    another(&fx)
        .session_close(session.id, false)
        .expect("closes elsewhere");
    core.notice_others().expect("looks");
    assert!(goes(pid));
    assert_eq!(ended(&core, run.id).state, BackgroundState::Stopped);
}

#[tokio::test]
async fn what_is_written_to_its_terminal_is_taken_in_too() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let session = session(&core);
    background_action(&core, "Asks", "echo written-to-its-terminal > /dev/tty");

    let run = core.action_run(session.id, "Asks").expect("runs");
    assert_eq!(ended(&core, run.id).state, BackgroundState::Completed);
    let output = core.action_run_output(run.id, None).expect("reads");
    let text = output.expect("held here").text;
    assert!(text.contains("written-to-its-terminal"), "{text}");
}

#[tokio::test]
async fn stopping_ends_what_the_command_left_running_in_the_background() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let session = session(&core);
    let pid_file = fx.repo.with_file_name("job.pid");
    let job = format!("sleep 60 & echo $! > '{}'", pid_file.display());
    background_action(&core, "Server", &job);

    // The shell waits for what it left running: the run goes on while that does.
    let run = core.action_run(session.id, "Server").expect("runs");
    let pid = written_pid(&pid_file);
    std::thread::sleep(Duration::from_millis(300));
    let now = core.action_run_state(run.id).expect("there");
    assert_eq!(now.state, BackgroundState::Running);
    core.action_run_stop(run.id).expect("stops");
    assert!(goes(pid));
    assert_eq!(ended(&core, run.id).state, BackgroundState::Stopped);
}

#[tokio::test]
async fn what_a_run_printed_is_never_handed_to_the_agent() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let session = session(&core);
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    background_action(&core, "Secret", "echo the-secret-word");
    let run = core.action_run(session.id, "Secret").expect("runs");
    ended(&core, run.id);

    let mut bus = core.subscribe();
    core.session_send(session.id, "hello there").expect("sends");
    let events = turn(&mut bus, session.id).await;
    let said = serde_json::to_string(&events).expect("serialises");
    assert!(said.contains("echo: "), "{said}");
    assert!(!said.contains("the-secret-word"), "{said}");
    let stored = core.session_events(session.id).expect("reads");
    let stored = serde_json::to_string(&stored).expect("serialises");
    assert!(!stored.contains("the-secret-word"));
}
