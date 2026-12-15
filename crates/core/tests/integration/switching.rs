//! A session a usage limit stopped, going on on another account (`switching.rs`), against the
//! scripted fake agent: with the setting on, a fork on the first account in name order not
//! known to be at a limit, sent the continuation's message, the first left as it is and its
//! continuation dropped once the fork's first turn ended well, kept where it failed; a worker's
//! fork in its place under its parent, which is told; none free, said so and waiting for the
//! reset; with it off, or turned off since, nothing.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use swarmed_core::agent::{AgentEvent, Auth, FakeBackend, Supervision};
use swarmed_core::{
    AccountChoice, Attached, CLAUDE, CONTINUE_MESSAGE, Core, NewTaskOptions, SessionEvent,
    SessionOptions, SessionSettings, hooks,
};
use tokio::sync::broadcast::Receiver;

use crate::common::{self, core_with_project, fixture, turn};

/// Where account `name` keeps Claude Code's files in the fixture: nothing is ever written there.
fn dir_of(fx: &common::Fixture, name: &str) -> PathBuf {
    let root = fx.paths.data_dir.parent().expect("has a folder");
    root.join(format!("claude-{name}"))
}

/// A core with task `one` of the repository, on the main account, and the accounts `names`.
async fn core_with_accounts(fx: &common::Fixture, names: &[&str]) -> Core {
    let core = core_with_project(fx).await;
    for name in names {
        core.account_add(name, CLAUDE, &dir_of(fx, name))
            .expect("adds");
    }
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    core
}

/// Turns switching, and going on at the reset, on or off.
fn choose(core: &Core, switch: bool, continue_too: bool) {
    let mut settings = core.settings().expect("reads");
    settings.switch_account_after_limit = switch;
    settings.continue_after_limit = continue_too;
    core.set_settings(&settings).expect("saves");
}

/// A session of task `one` on the account `account` comes to, titled `title`.
fn session(core: &Core, title: &str, account: AccountChoice) -> i64 {
    let options = SessionOptions {
        title: Some(title.to_string()),
        account,
        ..SessionOptions::default()
    };
    let made = core.session_new("demo", "one", &options);
    made.expect("makes the session").id
}

/// What the agent of session `id`, started if it is not running, says to `text`.
async fn said(core: &Core, id: i64, text: &str) -> Vec<AgentEvent> {
    let mut bus = core.subscribe();
    core.session_message(id, text, &Attached::default(), Auth::Subscription)
        .expect("sends");
    turn(&mut bus, id).await
}

fn words(events: &[AgentEvent]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|event| match event {
            AgentEvent::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn ids(core: &Core) -> Vec<i64> {
    let sessions = core.sessions("demo", "one").expect("lists");
    sessions.iter().map(|session| session.id).collect()
}

fn switches(core: &Core, id: i64) -> Vec<AgentEvent> {
    let events = core.session_events(id).expect("reads");
    let switch = |event: &AgentEvent| {
        matches!(
            event,
            AgentEvent::AccountSwitched { .. }
                | AgentEvent::SwitchedFrom { .. }
                | AgentEvent::SwitchFailed { .. }
        )
    };
    events.into_iter().filter(switch).collect()
}

fn continues_at(core: &Core, id: i64) -> Option<i64> {
    core.session(id).expect("exists").continue_at
}

fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    i64::try_from(since.expect("after 1970").as_secs()).expect("fits")
}

/// Waits until `holds` does, for at most five seconds, and says whether it did: what follows
/// the end of a turn is done after the end is told.
async fn until(holds: impl Fn() -> bool) -> bool {
    for _ in 0..50 {
        if holds() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    holds()
}

/// The id of the next permission request of session `id`'s agent.
async fn asked(bus: &mut Receiver<SessionEvent>, id: i64) -> String {
    loop {
        let published = common::next(bus).await;
        let ours = published.session_id == id;
        if let (AgentEvent::PermissionRequest { request_id, .. }, true) = (published.event, ours) {
            return request_id;
        }
    }
}

/// Switches the first session marked, and waits for the first turn of the one it made.
async fn switched(core: &Core) -> i64 {
    let mut bus = core.subscribe();
    let fork = core.switch_due().expect("looks").expect("switched");
    turn(&mut bus, fork).await;
    fork
}

#[tokio::test]
async fn a_stopped_session_goes_on_on_another_account_and_the_first_is_left_as_it_is() {
    let fx = fixture();
    let core = core_with_accounts(&fx, &["work"]).await;
    choose(&core, true, true);
    let first = session(&core, "Fix the login", AccountChoice::Main);
    said(&core, first, "remember the plan").await;
    said(&core, first, "refuse 60").await;
    // With both on, the continuation is set as before, until the work goes on elsewhere.
    assert!(continues_at(&core, first).is_some());

    // Only the Swarmed that keeps house switches; the mark waits for it.
    assert_eq!(core.switch_due().expect("looks"), None);
    assert_eq!(ids(&core), [first]);
    core.arrive().expect("arrives");
    let mut bus = core.subscribe();
    let fork = core.switch_due().expect("looks").expect("switched");
    let went = turn(&mut bus, fork).await;

    assert_eq!(ids(&core), [first, fork]);
    let forked = core.session(fork).expect("exists");
    assert_eq!(forked.account.as_deref(), Some("work"));
    assert_eq!(forked.title, "Fix the login (on work)");
    // Sent the continuation's message, by itself, with the conversation carried as text.
    let sent = went.iter().any(|event| {
        matches!(event, AgentEvent::UserMessage { text, at_reset: true, .. }
            if text == CONTINUE_MESSAGE)
    });
    assert!(sent, "{went:?}");
    let answer = words(&went).concat();
    assert!(
        answer.starts_with(&format!("echo: {CONTINUE_MESSAGE}")),
        "{answer}"
    );
    assert!(answer.contains("remember the plan"), "{answer}");
    let work = dir_of(&fx, "work").display().to_string();
    assert_eq!(words(&said(&core, fork, "account").await), [work.as_str()]);

    // Both conversations say so; the first is otherwise as it was, and goes on nowhere else.
    let work = Some("work".to_string());
    let to = AgentEvent::AccountSwitched {
        to: Some(fork),
        account: work.clone(),
    };
    assert_eq!(switches(&core, first), [to]);
    let from = AgentEvent::SwitchedFrom {
        from: first,
        account: work,
    };
    assert_eq!(switches(&core, fork), [from]);
    assert_eq!(continues_at(&core, first), None);
    assert_eq!(core.session(first).expect("exists").account, None);
    // Taken once.
    assert_eq!(core.switch_due().expect("looks"), None);
}

#[tokio::test]
async fn with_the_setting_off_nothing_changes() {
    let fx = fixture();
    let core = core_with_accounts(&fx, &["work"]).await;
    core.arrive().expect("arrives");
    let first = session(&core, "Off", AccountChoice::Main);
    said(&core, first, "refuse 60").await;

    for _ in 0..3 {
        assert_eq!(core.switch_due().expect("looks"), None);
    }
    assert_eq!(ids(&core), [first]);
    assert_eq!(switches(&core, first), Vec::<AgentEvent>::new());
    assert_eq!(continues_at(&core, first), None);
}

#[tokio::test]
async fn accounts_go_in_name_order_past_the_own_and_those_known_at_a_limit() {
    let fx = fixture();
    let core = core_with_accounts(&fx, &["alpha", "zeta"]).await;
    core.arrive().expect("arrives");
    // Heard at its limit while switching was off.
    let alpha = session(&core, "Alpha", AccountChoice::Named("alpha".to_string()));
    said(&core, alpha, "refuse 60").await;
    assert_eq!(core.switch_due().expect("looks"), None);

    choose(&core, true, false);
    let zeta = session(&core, "Zeta", AccountChoice::Named("zeta".to_string()));
    said(&core, zeta, "refuse 60").await;
    let mut bus = core.subscribe();
    let fork = core.switch_due().expect("looks").expect("switched");
    turn(&mut bus, fork).await;
    // alpha is at its limit and zeta its own: the main account, which has no figures.
    assert_eq!(core.session(fork).expect("exists").account, None);
    assert_eq!(core.session(fork).expect("exists").title, "Zeta (on main)");
}

#[tokio::test]
async fn with_no_account_free_it_says_so_and_waits_for_its_reset() {
    let fx = fixture();
    let core = core_with_accounts(&fx, &["work"]).await;
    core.arrive().expect("arrives");
    let work = session(&core, "Work", AccountChoice::Named("work".to_string()));
    said(&core, work, "refuse 60").await;

    choose(&core, true, true);
    let first = session(&core, "Main", AccountChoice::Main);
    said(&core, first, "refuse 60").await;
    let waits = continues_at(&core, first).expect("set at the refusal");
    assert_eq!(core.switch_due().expect("looks"), None);

    assert_eq!(ids(&core), [work, first]);
    let none = AgentEvent::AccountSwitched {
        to: None,
        account: None,
    };
    assert_eq!(switches(&core, first), [none]);
    assert_eq!(continues_at(&core, first), Some(waits));
}

#[tokio::test]
async fn writing_to_the_session_first_takes_the_switch_off() {
    let fx = fixture();
    let core = core_with_accounts(&fx, &["work"]).await;
    choose(&core, true, false);
    let first = session(&core, "Back", AccountChoice::Main);
    said(&core, first, "refuse 60").await;
    // The user is back before the house looked.
    said(&core, first, "hello").await;

    core.arrive().expect("arrives");
    assert_eq!(core.switch_due().expect("looks"), None);
    assert_eq!(ids(&core), [first]);
    assert_eq!(switches(&core, first), Vec::<AgentEvent>::new());
}

#[tokio::test]
async fn a_reset_that_has_passed_marks_nothing() {
    let fx = fixture();
    let core = core_with_accounts(&fx, &["work"]).await;
    choose(&core, true, false);
    core.arrive().expect("arrives");
    let first = session(&core, "Passed", AccountChoice::Main);
    said(&core, first, "refuse -5").await;

    assert_eq!(core.switch_due().expect("looks"), None);
    assert_eq!(ids(&core), [first]);
}

#[tokio::test]
async fn a_fork_whose_first_turn_fails_leaves_the_continuation_and_says_so() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    // Never signed in: the scripted agent fails every turn on it, as Claude Code does.
    let root = fx.paths.data_dir.parent().expect("has a folder");
    core.account_add("alpha", CLAUDE, &root.join("signed-out"))
        .expect("adds");
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    choose(&core, true, true);
    core.arrive().expect("arrives");
    let first = session(&core, "Signed out", AccountChoice::Main);
    said(&core, first, "refuse 60").await;
    let waits = continues_at(&core, first).expect("set at the refusal");

    let fork = switched(&core).await;
    let failed = AgentEvent::SwitchFailed {
        to: Some(fork),
        account: "alpha".to_string(),
    };
    assert!(until(|| switches(&core, first).contains(&failed)).await);
    // The work is not lost: it goes on here at the reset.
    assert_eq!(continues_at(&core, first), Some(waits));
}

#[tokio::test]
async fn the_continuation_waits_for_the_forks_first_turn_and_goes_once_it_ended_well() {
    let fx = fixture();
    let core = core_with_accounts(&fx, &["work"]).await;
    choose(&core, true, true);
    core.arrive().expect("arrives");
    let first = session(&core, "Held", AccountChoice::Main);
    said(&core, first, "refuse 3").await;
    let waits = continues_at(&core, first).expect("set at the refusal");
    // In plan mode the fork's first turn waits for its plan to be approved.
    let planning = SessionSettings {
        supervision: Supervision::Plan,
        ..SessionSettings::default()
    };
    core.session_configure(first, &planning).expect("changes");

    let mut bus = core.subscribe();
    let fork = core.switch_due().expect("looks").expect("switched");
    let request_id = asked(&mut bus, fork).await;
    while now() <= waits {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // Due, but the turn that carries the work on is under way.
    assert_eq!(core.continue_due().expect("looks"), None);
    assert_eq!(continues_at(&core, first), Some(waits));

    core.session_allow(fork, &request_id).expect("approves");
    turn(&mut bus, fork).await;
    assert!(until(|| continues_at(&core, first).is_none()).await);
    assert_eq!(core.continue_due().expect("looks"), None);
}

#[tokio::test]
async fn a_workers_switch_puts_its_fork_under_its_parent_which_is_told() {
    let fx = fixture();
    let core = core_with_accounts(&fx, &["work"]).await;
    choose(&core, true, false);
    core.arrive().expect("arrives");
    let parent = session(&core, "Plan it", AccountChoice::Main);
    said(&core, parent, "hello").await;
    let mut bus = core.subscribe();
    let worker = core
        .peer_spawn(parent, "build it", Some("Build it"), None)
        .expect("spawns")
        .id;
    turn(&mut bus, worker).await;
    said(&core, worker, "refuse 60").await;

    let (mut bus, mut forks) = (core.subscribe(), core.subscribe());
    let fork = core.switch_due().expect("looks").expect("switched");
    let told = turn(&mut bus, parent).await;

    assert_eq!(core.session(fork).expect("exists").parent, Some(parent));
    assert_eq!(core.session(worker).expect("exists").parent, None);
    let under = core.session_descendants(parent, false).expect("lists");
    let under: Vec<i64> = under.iter().map(|one| one.session.id).collect();
    assert_eq!(under, [fork], "as many work for it as before");
    let message = told.iter().find_map(|event| match event {
        AgentEvent::UserMessage {
            text,
            from_session: Some(from),
            ..
        } if *from == fork => Some(text.clone()),
        _ => None,
    });
    let message = message.expect("the parent is told");
    let stopped = format!("A usage limit stopped session {worker}");
    assert!(message.contains(&stopped), "{message}");
    assert!(message.contains("on account work"), "{message}");
    let moved = AgentEvent::ParentChanged {
        child: worker,
        parent: None,
        previous: Some(parent),
    };
    assert!(core.session_events(worker).expect("reads").contains(&moved));
    // Its agent may close it, as the one it started.
    turn(&mut forks, fork).await;
    core.peer_close(parent, fork).expect("closes");
}

#[tokio::test]
async fn a_mark_made_while_on_goes_nowhere_once_the_setting_is_off() {
    let fx = fixture();
    let core = core_with_accounts(&fx, &["work"]).await;
    choose(&core, true, false);
    let first = session(&core, "Turned off", AccountChoice::Main);
    said(&core, first, "refuse 60").await;

    choose(&core, false, false);
    core.arrive().expect("arrives");
    assert_eq!(core.switch_due().expect("looks"), None);
    // Dropped, not only passed over: turned on again, it goes nowhere either.
    choose(&core, true, false);
    assert_eq!(core.switch_due().expect("looks"), None);
    assert_eq!(ids(&core), [first]);
}

#[tokio::test]
async fn with_no_account_but_its_own_nothing_is_marked_or_said() {
    let fx = fixture();
    let core = core_with_accounts(&fx, &[]).await;
    choose(&core, true, false);
    core.arrive().expect("arrives");
    let first = session(&core, "Alone", AccountChoice::Main);
    said(&core, first, "refuse 60").await;

    assert_eq!(core.switch_due().expect("looks"), None);
    assert_eq!(switches(&core, first), Vec::<AgentEvent>::new());
}

#[tokio::test]
async fn stop_closing_and_putting_away_take_the_switch_off() {
    let fx = fixture();
    let core = core_with_accounts(&fx, &["work"]).await;
    choose(&core, true, false);
    let stopped = session(&core, "Stopped", AccountChoice::Main);
    said(&core, stopped, "refuse 60").await;
    core.session_interrupt(stopped).expect("stops");
    let closed = session(&core, "Closed", AccountChoice::Main);
    said(&core, closed, "refuse 60").await;
    core.session_close(closed, false).expect("closes");
    core.session_reopen(closed).expect("reopens");
    let away = session(&core, "Put away", AccountChoice::Main);
    said(&core, away, "refuse 60").await;
    core.task_done("demo", "one", false, &hooks::discard)
        .await
        .expect("puts away");
    core.task_undone("demo", "one").expect("brings back");

    core.arrive().expect("arrives");
    assert_eq!(core.switch_due().expect("looks"), None);
    assert_eq!(ids(&core), [stopped, closed, away]);
}

#[tokio::test]
async fn a_fork_refused_with_every_other_account_at_a_limit_goes_no_further() {
    let fx = fixture();
    let core = core_with_accounts(&fx, &["work"]).await;
    choose(&core, true, false);
    core.arrive().expect("arrives");
    let first = session(&core, "Chain", AccountChoice::Main);
    said(&core, first, "refuse 60").await;
    let fork = switched(&core).await;

    said(&core, fork, "refuse 60").await;
    assert_eq!(core.switch_due().expect("looks"), None);
    let none = AgentEvent::AccountSwitched {
        to: None,
        account: None,
    };
    let said_in_fork = switches(&core, fork);
    assert_eq!(said_in_fork.last(), Some(&none), "{said_in_fork:?}");
    assert_eq!(ids(&core), [first, fork]);
}

#[tokio::test]
async fn a_swarmed_that_does_not_keep_house_leaves_the_mark_for_the_one_that_does() {
    let fx = fixture();
    let house = core_with_accounts(&fx, &["work"]).await;
    house.arrive().expect("arrives");
    let other =
        Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens");
    choose(&other, true, false);
    let first = session(&other, "Elsewhere", AccountChoice::Main);
    said(&other, first, "refuse 60").await;

    assert_eq!(other.switch_due().expect("looks"), None);
    let fork = switched(&house).await;
    assert_eq!(
        house.session(fork).expect("exists").account.as_deref(),
        Some("work")
    );
}
