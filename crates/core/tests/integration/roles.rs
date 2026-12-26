//! What a session is for: its role, as the user chooses and changes it, what its agent hears of
//! it, the supervision it starts in, and what a session with a role may start.

use std::path::PathBuf;
use std::sync::Arc;

use swarmed_core::agent::{AgentEvent, Auth, FakeBackend, PLAN_TOOL, Supervision};
use swarmed_core::{
    AgentInfo, Attached, Core, Error, MAX_DEPTH, NewTaskOptions, PeerTask, RoleDefault, Session,
    SessionOptions, SessionSettings, hooks,
};

use crate::common::{self, core_with_project, fixture, next, turn};

/// A core with a repository `demo` and a task `one` in it, whose agents reach each other.
async fn core_with_task(fx: &common::Fixture) -> Core {
    let mut core = core_with_project(fx).await;
    core.set_tool_server(PathBuf::from("/usr/local/bin/swarmed"));
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    core
}

/// A new session of task `one` with the role called `role`, or none.
fn new_session(core: &Core, role: Option<&str>) -> Session {
    let options = SessionOptions {
        role: role.map(String::from),
        ..SessionOptions::default()
    };
    core.session_new("demo", "one", &options).expect("creates")
}

/// The changes of role recorded in session `id`.
fn role_changes(core: &Core, id: i64) -> Vec<AgentEvent> {
    let events = core.session_events(id).expect("reads");
    let changed = |event: &AgentEvent| matches!(event, AgentEvent::RoleChanged { .. });
    events.into_iter().filter(changed).collect()
}

/// What the agent of session `id` answers `message` with.
async fn answer(
    core: &Core,
    bus: &mut tokio::sync::broadcast::Receiver<swarmed_core::SessionEvent>,
    id: i64,
    message: &str,
) -> String {
    core.session_send(id, message).expect("sends");
    let events = turn(bus, id).await;
    let reply = events.iter().find_map(|event| match event {
        AgentEvent::Text { text } => Some(text.clone()),
        _ => None,
    });
    reply.expect("the agent replied")
}

#[tokio::test]
async fn a_role_is_chosen_at_the_start_and_one_there_is_not_is_refused() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let planner = new_session(&core, Some("planner"));
    assert_eq!(planner.role.as_deref(), Some("planner"));
    assert_eq!(
        core.session(planner.id).expect("reads").role.as_deref(),
        Some("planner")
    );
    assert_eq!(new_session(&core, None).role, None);
    let options = SessionOptions {
        role: Some("boss".into()),
        ..SessionOptions::default()
    };
    let refused = core.session_new("demo", "one", &options);
    assert!(
        matches!(&refused, Err(Error::UnknownRole { name, .. }) if name == "boss"),
        "{refused:?}"
    );
    // A fork is for the same.
    let fork = core.session_fork(planner.id, None, None).expect("forks");
    assert_eq!(fork.role.as_deref(), Some("planner"));
}

#[tokio::test]
async fn a_role_changed_while_a_session_runs_is_recorded_and_told_with_the_next_message() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let mut told = core.subscribe();
    let session = new_session(&core, None);

    // Before anything was said, nothing is recorded: the agent starts with it.
    let set = core
        .session_set_role(session.id, Some("reviewer"))
        .expect("sets");
    assert_eq!(set.role.as_deref(), Some("reviewer"));
    assert_eq!(role_changes(&core, session.id), []);
    let heard = std::iter::from_fn(|| told.try_recv().ok()).collect::<Vec<_>>();
    assert!(
        heard
            .iter()
            .any(|heard| heard.session_id == 0 && heard.event == AgentEvent::TreeChanged),
        "{heard:?}"
    );
    // A reviewer starts in Auto; the user would rather it asked, and their choice wins.
    assert_eq!(set.supervision, Supervision::Auto);
    core.session_configure(session.id, &by_hand(&set, Supervision::Ask))
        .expect("chooses");
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    let first = answer(&core, &mut bus, session.id, "hello").await;
    assert_eq!(first, "echo: hello");
    let guidance = answer(&core, &mut bus, session.id, "instructions").await;
    assert!(guidance.contains("# Your role: reviewer"), "{guidance}");

    // Once something was said, a change is recorded where it applies and told once.
    core.session_set_role(session.id, Some("implementer"))
        .expect("changes");
    assert_eq!(
        role_changes(&core, session.id),
        [AgentEvent::RoleChanged {
            role: Some("implementer".into()),
            previous: Some("reviewer".into()),
        }]
    );
    let after = answer(&core, &mut bus, session.id, "go on").await;
    assert!(after.starts_with("echo: go on\n\n<role>\n"), "{after}");
    assert!(after.contains("the reviewer's, no longer apply"), "{after}");
    assert!(
        after.contains("Your role in this session is implementer."),
        "{after}"
    );
    let again = answer(&core, &mut bus, session.id, "and now?").await;
    assert_eq!(again, "echo: and now?");

    // The same again changes nothing; taken off, the agent works as the user asks.
    core.session_set_role(session.id, Some("implementer"))
        .expect("the same");
    assert_eq!(role_changes(&core, session.id).len(), 1);
    core.session_set_role(session.id, None)
        .expect("takes it off");
    let free = answer(&core, &mut bus, session.id, "carry on").await;
    assert!(free.contains("You have no role now"), "{free}");
    assert!(
        free.contains("the implementer's, no longer apply"),
        "{free}"
    );

    // A restarted agent has the role it has now in its guidance.
    core.session_set_role(session.id, Some("implementer"))
        .expect("changes");
    core.session_stop(session.id);
    while !matches!(next(&mut bus).await.event, AgentEvent::Exited { .. }) {}
    core.session_start(session.id, Auth::Subscription)
        .expect("starts again");
    let told = answer(&core, &mut bus, session.id, "back").await;
    assert!(
        told.contains("Your role in this session is implementer."),
        "{told}"
    );
    let guidance = answer(&core, &mut bus, session.id, "instructions").await;
    assert!(guidance.contains("# Your role: implementer"), "{guidance}");

    assert!(matches!(
        core.session_set_role(session.id, Some("boss")),
        Err(Error::UnknownRole { .. })
    ));
    core.session_close(session.id, false).expect("closes");
    assert!(matches!(
        core.session_set_role(session.id, Some("reviewer")),
        Err(Error::SessionClosed(_))
    ));
}

#[tokio::test]
async fn the_guidance_holds_the_role_and_who_works_with_it() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let architect = new_session(&core, Some("architect"));
    let planner = new_session(&core, Some("planner"));
    let implementer = new_session(&core, Some("implementer"));
    core.session_parent_from_start(planner.id, architect.id)
        .expect("works for it");
    core.session_parent_from_start(implementer.id, planner.id)
        .expect("works for it");

    core.session_start(planner.id, Auth::Subscription)
        .expect("starts");
    let guidance = answer(&core, &mut bus, planner.id, "instructions").await;
    assert!(guidance.contains("# Your role: planner"), "{guidance}");
    assert!(guidance.contains("## The roles"), "{guidance}");
    assert!(guidance.contains("| | Architect | Planner |"), "{guidance}");
    assert!(guidance.contains("## Who you work with"), "{guidance}");
    let parent = format!(
        "You work for session {} (\"untitled\", architect)",
        architect.id
    );
    assert!(guidance.contains(&parent), "{guidance}");
    let child = format!(
        "Working for you: session {} (\"untitled\", implementer)",
        implementer.id
    );
    assert!(guidance.contains(&child), "{guidance}");
    // One section, not a role's and another apart that says the same.
    assert!(!guidance.contains("\n# Who you work with"), "{guidance}");

    // The others read the role too.
    let listed = core.peer_sessions(architect.id).expect("lists");
    assert!(
        listed.starts_with("id\tstate\ttask\tworks for\trole\tmodel\teffort\ttitle"),
        "{listed}"
    );
    let line = format!(
        "{}\tidle\ttask one\t{}\timplementer\t",
        implementer.id, planner.id
    );
    assert!(listed.contains(&line), "{listed}");
    let read = core
        .peer_digest(architect.id, planner.id, None, None)
        .expect("reads");
    let about = format!("(Session {}'s role is planner. ", planner.id);
    assert!(read.starts_with(&about), "{read}");
}

#[tokio::test]
async fn a_session_starts_only_the_roles_its_own_may() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let planner = new_session(&core, Some("planner"));

    // Without a role asked for, its default; one it may start; not one it may not.
    let implementer = core
        .peer_spawn(planner.id, "build the form", None, None)
        .expect("spawns");
    assert_eq!(implementer.role.as_deref(), Some("implementer"));
    assert_eq!(implementer.parent, Some(planner.id));
    turn(&mut bus, implementer.id).await;
    // A reviewer starts in Auto, and its turn ends as an implementer's does.
    let reviewer = core
        .peer_spawn(planner.id, "review it", None, Some("reviewer"))
        .expect("spawns");
    assert_eq!(reviewer.role.as_deref(), Some("reviewer"));
    turn(&mut bus, reviewer.id).await;
    let refused = core.peer_spawn(planner.id, "shape it all", None, Some("architect"));
    assert!(
        matches!(&refused, Err(Error::Peers(why)) if why.contains("may start only implementer, reviewer or planner")),
        "{refused:?}"
    );
    // A planner it starts only in a task of its own: beside it, the two would plan over each
    // other, and the refusal says how.
    let refused = core.peer_spawn(planner.id, "plan the fix", None, Some("planner"));
    assert!(
        matches!(&refused, Err(Error::Peers(why)) if why.contains("a planner only in a task of its own, with start_task")),
        "{refused:?}"
    );
    let refused = core.peer_spawn(planner.id, "anything", None, Some("boss"));
    assert!(
        matches!(&refused, Err(Error::UnknownRole { .. })),
        "{refused:?}"
    );

    // A role that starts nobody starts nobody, even one the user started.
    let alone = new_session(&core, Some("implementer"));
    let refused = core.peer_spawn(alone.id, "help me", None, None);
    assert!(
        matches!(&refused, Err(Error::Peers(why)) if why.contains("starts no sessions")),
        "{refused:?}"
    );

    // A reviewer reports its findings and starts nothing: the session it works for hands the
    // fixes on.
    let reviewing = new_session(&core, Some("reviewer"));
    for asked in [None, Some("implementer")] {
        let refused = core.peer_spawn(reviewing.id, "fix the finding", None, asked);
        assert!(
            matches!(&refused, Err(Error::Peers(why)) if why.contains("whose role is reviewer starts no sessions")),
            "{refused:?}"
        );
    }

    // With no role, as before: none by default, any role asked for.
    let free = new_session(&core, None);
    let plain = core
        .peer_spawn(free.id, "a part", None, None)
        .expect("spawns");
    assert_eq!(plain.role, None);
    turn(&mut bus, plain.id).await;
    let architect = core
        .peer_spawn(free.id, "shape it", None, Some("architect"))
        .expect("spawns");
    assert_eq!(architect.role.as_deref(), Some("architect"));
}

/// The changes of supervision recorded in session `id`, in order.
fn supervision_changes(core: &Core, id: i64) -> Vec<Supervision> {
    let events = core.session_events(id).expect("reads");
    let changed = |event: AgentEvent| match event {
        AgentEvent::SupervisionChanged { supervision } => Some(supervision),
        _ => None,
    };
    events.into_iter().filter_map(changed).collect()
}

/// A new session of task `one` with the role called `role`, asked to start under `supervision`.
fn supervised(core: &Core, role: Option<&str>, supervision: Supervision) -> Session {
    let options = SessionOptions {
        role: role.map(String::from),
        supervision,
        ..SessionOptions::default()
    };
    core.session_new("demo", "one", &options).expect("creates")
}

/// The settings of `session` with `supervision` in place of its own, as the user changes them.
fn by_hand(session: &Session, supervision: Supervision) -> SessionSettings {
    SessionSettings {
        model: session.model.clone(),
        supervision,
        effort: session.effort,
        fast: session.fast,
        compact_window: session.compact_window,
    }
}

fn supervision_of(core: &Core, id: i64) -> Supervision {
    core.session(id).expect("reads").supervision
}

/// Keeps the reviewer's sessions in plan mode by the user's role defaults.
fn reviewer_held_in_plan_mode(core: &Core) {
    let mut settings = core.settings().expect("reads");
    let chosen = RoleDefault {
        supervision: Some(Supervision::Plan),
        ..RoleDefault::default()
    };
    settings
        .role_defaults
        .insert("reviewer".to_string(), chosen);
    core.set_settings(&settings).expect("saves");
}

#[tokio::test]
async fn a_role_that_changes_no_files_holds_its_session_in_the_supervision_it_starts_in() {
    let fx = fixture();
    let core = core_with_task(&fx).await;

    // Started with one: in plan mode, and back as asked once the role is taken off.
    let planner = supervised(&core, Some("planner"), Supervision::Auto);
    assert_eq!(planner.supervision, Supervision::Plan);
    core.session_set_role(planner.id, None)
        .expect("takes it off");
    assert_eq!(supervision_of(&core, planner.id), Supervision::Auto);
    assert_eq!(supervision_changes(&core, planner.id), [Supervision::Auto]);

    // A reviewer in Auto, whatever was asked, plan mode too, and back as asked once the role
    // is taken off.
    let reviewer = supervised(&core, Some("reviewer"), Supervision::Ask);
    assert_eq!(reviewer.supervision, Supervision::Auto);
    core.session_set_role(reviewer.id, None)
        .expect("takes it off");
    assert_eq!(supervision_of(&core, reviewer.id), Supervision::Ask);
    let asked_to_plan = supervised(&core, Some("reviewer"), Supervision::Plan);
    assert_eq!(asked_to_plan.supervision, Supervision::Auto);
    core.session_set_role(asked_to_plan.id, None)
        .expect("takes it off");
    assert_eq!(supervision_of(&core, asked_to_plan.id), Supervision::Plan);

    // A role that changes files holds nothing.
    let implementer = supervised(&core, Some("implementer"), Supervision::Auto);
    assert_eq!(implementer.supervision, Supervision::Auto);

    // Set while it runs: held, through changes to roles that hold another and the same, and
    // put back when one that holds none takes its place.
    let session = supervised(&core, None, Supervision::Ask);
    core.session_set_role(session.id, Some("reviewer"))
        .expect("sets");
    assert_eq!(supervision_of(&core, session.id), Supervision::Auto);
    core.session_set_role(session.id, Some("architect"))
        .expect("changes");
    assert_eq!(supervision_of(&core, session.id), Supervision::Plan);
    core.session_set_role(session.id, Some("planner"))
        .expect("changes");
    assert_eq!(supervision_of(&core, session.id), Supervision::Plan);
    core.session_set_role(session.id, Some("implementer"))
        .expect("changes");
    assert_eq!(supervision_of(&core, session.id), Supervision::Ask);
    assert_eq!(
        supervision_changes(&core, session.id),
        [Supervision::Auto, Supervision::Plan, Supervision::Ask]
    );

    // The user's own choice wins: taking the role off later leaves it.
    core.session_set_role(session.id, Some("planner"))
        .expect("sets");
    let now = core.session(session.id).expect("reads");
    core.session_configure(session.id, &by_hand(&now, Supervision::Auto))
        .expect("chooses");
    core.session_set_role(session.id, None)
        .expect("takes it off");
    assert_eq!(supervision_of(&core, session.id), Supervision::Auto);

    // Already in plan mode by the user's choice, it stays there without the role.
    let planning = supervised(&core, None, Supervision::Plan);
    core.session_set_role(planning.id, Some("planner"))
        .expect("sets");
    core.session_set_role(planning.id, None)
        .expect("takes it off");
    assert_eq!(supervision_of(&core, planning.id), Supervision::Plan);
    assert_eq!(supervision_changes(&core, planning.id), []);

    // A fork keeps the role, and what to put back.
    let planner = supervised(&core, Some("planner"), Supervision::Auto);
    let fork = core.session_fork(planner.id, None, None).expect("forks");
    assert_eq!(fork.supervision, Supervision::Plan);
    core.session_set_role(fork.id, None).expect("takes it off");
    assert_eq!(supervision_of(&core, fork.id), Supervision::Auto);
}

#[tokio::test]
async fn a_running_agent_is_put_in_its_role_s_plan_mode_and_out_of_it() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let session = new_session(&core, None);
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    assert_eq!(
        answer(&core, &mut bus, session.id, "hello").await,
        "echo: hello"
    );

    core.session_set_role(session.id, Some("planner"))
        .expect("sets");
    core.session_send(session.id, "add a login page")
        .expect("sends");
    let asked = requested(&mut bus).await;
    assert_eq!(asked.1, PLAN_TOOL, "the agent plans now");
    core.session_deny(session.id, &asked.0, "Not yet.")
        .expect("sends");
    turn(&mut bus, session.id).await;

    core.session_set_role(session.id, None)
        .expect("takes it off");
    assert_eq!(
        answer(&core, &mut bus, session.id, "and now?").await,
        "echo: and now?\n\n<role>\nThe user changed your role in this session. The rules of \
         your role until now, the planner's, no longer apply. You have no role now: work as \
         the user asks.\n</role>"
    );
}

#[tokio::test]
async fn a_session_with_a_role_uses_swarmed_s_session_tools_unasked_in_plan_mode_too() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let planner = new_session(&core, Some("planner"));
    assert_eq!(planner.supervision, Supervision::Plan);
    core.session_start(planner.id, Auth::Subscription)
        .expect("starts");
    for tool in [
        "send_message",
        "list_sessions",
        "read_session",
        "close_session",
    ] {
        let call = format!("call: mcp__swarmed__{tool}");
        assert_eq!(
            answer(&core, &mut bus, planner.id, &call).await,
            "called it"
        );
    }
    let events = core.session_events(planner.id).expect("reads");
    let asked = |event: &AgentEvent| matches!(event, AgentEvent::PermissionRequest { .. });
    assert!(!events.iter().any(asked), "never put to the user");

    // Anything else is put to the user as before, and in plan mode so is starting a session
    // or a task: until a plan is approved, each session it starts is the user's to allow.
    for asked in [
        "Bash",
        "mcp__swarmed__spawn_session",
        "mcp__swarmed__start_task",
    ] {
        let call = format!("call: {asked}");
        core.session_send(planner.id, &call).expect("sends");
        let (request, tool) = requested(&mut bus).await;
        assert_eq!(tool, asked);
        core.session_deny(planner.id, &request, "Not now.")
            .expect("denies");
        turn(&mut bus, planner.id).await;
    }

    // And so are the session tools, in a session with no role.
    let plain = new_session(&core, None);
    core.session_start(plain.id, Auth::Subscription)
        .expect("starts");
    core.session_send(plain.id, "call: mcp__swarmed__send_message")
        .expect("sends");
    let (request, tool) = requested(&mut bus).await;
    assert_eq!(tool, "mcp__swarmed__send_message");
    core.session_allow(plain.id, &request).expect("allows");
    turn(&mut bus, plain.id).await;
}

#[tokio::test]
async fn a_reviewer_in_auto_uses_its_session_tools_unasked_and_starts_none() {
    let fx = fixture();
    let core = Arc::new(core_with_task(&fx).await);
    let mut bus = core.subscribe();
    let reviewer = new_session(&core, Some("reviewer"));
    assert_eq!(reviewer.supervision, Supervision::Auto);
    core.session_start(reviewer.id, Auth::Subscription)
        .expect("starts");
    for tool in ["send_message", "read_session", "list_sessions"] {
        let call = format!("call: mcp__swarmed__{tool}");
        assert_eq!(
            answer(&core, &mut bus, reviewer.id, &call).await,
            "called it"
        );
    }
    let events = core.session_events(reviewer.id).expect("reads");
    let asked = |event: &AgentEvent| matches!(event, AgentEvent::PermissionRequest { .. });
    assert!(!events.iter().any(asked), "never put to the user");

    // A session or a task it asks for is refused, as an implementer's is.
    let refused = core.peer_spawn(reviewer.id, "fix the finding", None, None);
    assert!(
        matches!(&refused, Err(Error::Peers(why)) if why.contains("starts no sessions")),
        "{refused:?}"
    );
    let task = PeerTask {
        name: "fixes",
        prompt: "Fix the findings.",
        ..PeerTask::default()
    };
    let refused = core.peer_start_task(reviewer.id, task).await;
    assert!(
        matches!(&refused, Err(Error::Peers(why)) if why.contains("starts no sessions")),
        "{refused:?}"
    );
    assert!(core.task("demo", "fixes").is_err());

    // It is told that nothing but its rules keeps it from changing files, and what it may run.
    let guidance = answer(&core, &mut bus, reviewer.id, "instructions").await;
    assert!(
        guidance.contains("Your role starts you in Auto mode"),
        "{guidance}"
    );
    assert!(
        !guidance.contains("your role starts you in plan mode"),
        "{guidance}"
    );
    assert!(
        guidance.contains("using the task's browser to see the change work"),
        "{guidance}"
    );
    assert!(
        guidance.contains("The session you work for hands the fixes on"),
        "{guidance}"
    );
}

#[tokio::test]
async fn a_reviewer_on_an_agent_other_than_claude_code_starts_in_plan_mode() {
    let fx = fixture();
    let mut core = core_with_task(&fx).await;
    let codex = AgentInfo {
        id: "codex".into(),
        name: "Codex".into(),
        models: vec![],
        model_default: None,
        account_models: std::collections::BTreeMap::new(),
        default_model: None,
        hears_mid_turn: false,
        sends_to_background: false,
        usage: None,
    };
    core.add_agent(codex, Arc::new(FakeBackend::default()));
    let mut bus = core.subscribe();
    let on_codex = |role: Option<&str>| {
        let options = SessionOptions {
            agent: Some("codex".into()),
            role: role.map(String::from),
            supervision: Supervision::Ask,
            ..SessionOptions::default()
        };
        core.session_new("demo", "one", &options).expect("creates")
    };

    // Its Auto would edit without asking there, or allow everything: it plans instead.
    let reviewer = on_codex(Some("reviewer"));
    assert_eq!(reviewer.supervision, Supervision::Plan);
    let later = on_codex(None);
    let later = core
        .session_set_role(later.id, Some("reviewer"))
        .expect("sets");
    assert_eq!(later.supervision, Supervision::Plan);
    core.session_start(reviewer.id, Auth::Subscription)
        .expect("starts");
    let guidance = answer(&core, &mut bus, reviewer.id, "instructions").await;
    assert!(
        guidance.contains("your role starts you in plan mode"),
        "{guidance}"
    );
    assert!(
        !guidance.contains("Your role starts you in Auto mode"),
        "{guidance}"
    );

    // So does a planner the user's role defaults set to Auto.
    let mut settings = core.settings().expect("reads");
    let chosen = RoleDefault {
        supervision: Some(Supervision::Auto),
        ..RoleDefault::default()
    };
    settings.role_defaults.insert("planner".to_string(), chosen);
    core.set_settings(&settings).expect("saves");
    assert_eq!(on_codex(Some("planner")).supervision, Supervision::Plan);
    assert_eq!(
        new_session(&core, Some("planner")).supervision,
        Supervision::Auto,
        "on Claude Code"
    );
}

#[tokio::test]
async fn a_reviewer_moved_to_another_agent_before_it_begins_is_held_as_on_that_one() {
    let fx = fixture();
    let mut core = core_with_task(&fx).await;
    let codex = AgentInfo {
        id: "codex".into(),
        name: "Codex".into(),
        models: vec![],
        model_default: None,
        account_models: std::collections::BTreeMap::new(),
        default_model: None,
        hears_mid_turn: false,
        sends_to_background: false,
        usage: None,
    };
    core.add_agent(codex, Arc::new(FakeBackend::default()));
    let reviewer = supervised(&core, Some("reviewer"), Supervision::Ask);
    assert_eq!(reviewer.supervision, Supervision::Auto);

    // Auto would edit unasked there: plan mode instead, and Auto again back on Claude Code.
    let moved = core.session_set_agent(reviewer.id, "codex").expect("moves");
    assert_eq!(moved.supervision, Supervision::Plan);
    let back = core
        .session_set_agent(reviewer.id, "claude")
        .expect("moves");
    assert_eq!(back.supervision, Supervision::Auto);
    // What it took the place of is still put back when the role goes.
    core.session_set_role(reviewer.id, None)
        .expect("takes it off");
    assert_eq!(supervision_of(&core, reviewer.id), Supervision::Ask);

    // A role that holds the same on both leaves the user's own choice as it is.
    let planner = new_session(&core, Some("planner"));
    core.session_configure(planner.id, &by_hand(&planner, Supervision::Auto))
        .expect("chooses");
    let moved = core.session_set_agent(planner.id, "codex").expect("moves");
    assert_eq!(moved.supervision, Supervision::Auto);
}

#[tokio::test]
async fn a_role_starts_sessions_unasked_only_once_its_plan_is_approved() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let planner = new_session(&core, Some("planner"));
    core.session_start(planner.id, Auth::Subscription)
        .expect("starts");

    // Still planning: nothing was approved, so the user is asked about each start.
    let spawn = "call: mcp__swarmed__spawn_session";
    core.session_send(planner.id, spawn).expect("sends");
    let (request, tool) = requested(&mut bus).await;
    assert_eq!(tool, "mcp__swarmed__spawn_session");
    core.session_allow(planner.id, &request).expect("allows");
    turn(&mut bus, planner.id).await;

    // Its plan approved, it is out of plan mode, and starting is its work like the rest.
    approved(&core, &mut bus, planner.id, "build the export").await;
    assert_eq!(supervision_of(&core, planner.id), Supervision::Auto);
    for tool in ["spawn_session", "start_task"] {
        let call = format!("call: mcp__swarmed__{tool}");
        assert_eq!(
            answer(&core, &mut bus, planner.id, &call).await,
            "called it"
        );
    }
    let events = core.session_events(planner.id).expect("reads");
    let asked = |event: &&AgentEvent| matches!(event, AgentEvent::PermissionRequest { tool_name, .. } if tool_name != PLAN_TOOL);
    assert_eq!(
        events.iter().filter(asked).count(),
        1,
        "only while planning"
    );
}

/// The permission request the agent of a session makes next: its id and the tool it is for.
async fn requested(
    bus: &mut tokio::sync::broadcast::Receiver<swarmed_core::SessionEvent>,
) -> (String, String) {
    loop {
        let event = next(bus).await.event;
        if let AgentEvent::PermissionRequest {
            request_id,
            tool_name,
            ..
        } = event
        {
            return (request_id, tool_name);
        }
    }
}

/// What the agent of session `id`, presenting its plan for `message`, is told once the user
/// approves it, with the events of that turn.
async fn approved(
    core: &Core,
    bus: &mut tokio::sync::broadcast::Receiver<swarmed_core::SessionEvent>,
    id: i64,
    message: &str,
) -> (String, Vec<AgentEvent>) {
    core.session_start(id, Auth::Subscription).expect("starts");
    core.session_send(id, message).expect("sends");
    let (request, tool) = requested(bus).await;
    assert_eq!(tool, PLAN_TOOL);
    core.session_allow(id, &request).expect("approves");
    let events = turn(bus, id).await;
    // Approved, as every front end shows it.
    assert!(events.contains(&AgentEvent::PermissionAnswered {
        request_id: request,
        allowed: true,
        by_session: None,
    }));
    let told = events.iter().find_map(|event| match event {
        AgentEvent::ToolResult { content, .. } => Some(content.clone()),
        _ => None,
    });
    (told.expect("the plan's call ended"), events)
}

#[tokio::test]
async fn plan_feedback_keeps_role_restrictions_until_and_after_approval() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    // A reviewer plans only where the user's role defaults hold it in plan mode.
    reviewer_held_in_plan_mode(&core);
    for (role, after) in [
        ("planner", Supervision::Auto),
        ("reviewer", Supervision::Plan),
    ] {
        let session = new_session(&core, Some(role));
        core.session_start(session.id, Auth::Subscription)
            .expect("starts");
        core.session_send(session.id, "build the export")
            .expect("plans");
        let (_, tool) = requested(&mut bus).await;
        assert_eq!(tool, PLAN_TOOL);
        core.session_message_now(
            session.id,
            "test errors too",
            &Attached::default(),
            Auth::default(),
        )
        .expect("sends feedback");
        turn(&mut bus, session.id).await;
        let (request, tool) = requested(&mut bus).await;
        assert_eq!(tool, PLAN_TOOL);
        let still = core.session(session.id).expect("reads");
        assert_eq!(still.role.as_deref(), Some(role));
        assert_eq!(still.supervision, Supervision::Plan);
        core.session_allow(session.id, &request).expect("approves");
        let events = turn(&mut bus, session.id).await;
        assert!(events.iter().any(|event| matches!(event,
            AgentEvent::ToolResult { content, is_error: true, .. }
                if content.contains("changes no files")
        )));
        assert!(!events.iter().any(|event| matches!(event,
            AgentEvent::Text { text } if text == "carrying out the plan"
        )));
        assert_eq!(supervision_of(&core, session.id), after);
    }
}

#[tokio::test]
async fn approving_the_plan_of_a_role_that_changes_no_files_hands_it_on() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();

    // A planner is told to hand it on, not to build it, and leaves plan mode for auto mode,
    // so that starting and following its implementers asks the user nothing.
    let planner = new_session(&core, Some("planner"));
    let (told, events) = approved(&core, &mut bus, planner.id, "build the export").await;
    assert!(
        told.starts_with("The user approved your plan. Your role, the planner's, changes no files"),
        "{told}"
    );
    assert!(told.contains("You are out of plan mode now"));
    assert!(told.contains("Hand each change to an implementer now with `spawn_session`"));
    assert!(events.contains(&AgentEvent::Text {
        text: "still planning".into()
    }));
    assert_eq!(supervision_of(&core, planner.id), Supervision::Auto);
    assert_eq!(supervision_changes(&core, planner.id), [Supervision::Auto]);
    // What its role took the place of is still put back when the role goes.
    core.session_set_role(planner.id, None)
        .expect("takes it off");
    assert_eq!(supervision_of(&core, planner.id), Supervision::Ask);

    // A reviewer held in plan mode by the user's role defaults has nothing to follow: it stays
    // there and reports.
    reviewer_held_in_plan_mode(&core);
    let reviewer = new_session(&core, Some("reviewer"));
    assert_eq!(reviewer.supervision, Supervision::Plan);
    let (told, _) = approved(&core, &mut bus, reviewer.id, "review the export").await;
    assert!(
        told.contains("You stay in the mode that keeps you from it."),
        "{told}"
    );
    assert!(told.contains("Report your findings now"));
    assert_eq!(supervision_of(&core, reviewer.id), Supervision::Plan);
    assert_eq!(supervision_changes(&core, reviewer.id), []);

    // An implementer the user put in plan mode carries its plan out once approved, as before.
    let implementer = supervised(&core, Some("implementer"), Supervision::Plan);
    let (told, events) = approved(&core, &mut bus, implementer.id, "build the form").await;
    assert_eq!(told, "ok");
    assert!(events.contains(&AgentEvent::Text {
        text: "carrying out the plan".into()
    }));
    assert_ne!(supervision_of(&core, implementer.id), Supervision::Plan);
}

#[tokio::test]
async fn a_role_that_starts_sessions_may_though_it_was_started_by_one_up_to_a_depth() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let user_s = supervised(&core, None, Supervision::Auto);

    // A planner another session started starts implementers, which are not held in its plan
    // mode: they start as it would without its role. It plans first, and waits for approval.
    let planner = core
        .peer_spawn(user_s.id, "plan the export", None, Some("planner"))
        .expect("spawns");
    assert!(planner.spawned);
    assert_eq!(planner.supervision, Supervision::Plan);
    let implementer = core
        .peer_spawn(planner.id, "build the form", None, None)
        .expect("a role that starts sessions may");
    assert_eq!(implementer.role.as_deref(), Some("implementer"));
    assert_eq!(implementer.supervision, Supervision::Auto);
    turn(&mut bus, implementer.id).await;
    // A reviewer it starts is in Auto, and goes to work at once.
    let reviewer = core
        .peer_spawn(planner.id, "review the form", None, Some("reviewer"))
        .expect("spawns");
    assert_eq!(reviewer.supervision, Supervision::Auto);
    turn(&mut bus, reviewer.id).await;

    // Without a role, a session another one started still starts none.
    let helper = core
        .peer_spawn(user_s.id, "a part", None, None)
        .expect("spawns");
    turn(&mut bus, helper.id).await;
    let refused = core.peer_spawn(helper.id, "more", None, None);
    assert!(
        matches!(&refused, Err(Error::Peers(why)) if why.contains("cannot start sessions itself")),
        "{refused:?}"
    );

    // Sessions with a role work one for another at most MAX_DEPTH in a row: an architect, its
    // planner, a planner that one started for work outside its part, and its implementers.
    let top = new_session(&core, Some("architect"));
    let middle = new_session(&core, Some("planner"));
    let lower = new_session(&core, Some("planner"));
    let low = new_session(&core, Some("architect"));
    core.session_set_parent(middle.id, Some(top.id))
        .expect("works for it");
    core.session_set_parent(lower.id, Some(middle.id))
        .expect("works for it");
    let implementer = core
        .peer_spawn(lower.id, "build the fix", None, None)
        .expect("fourth in a row");
    assert_eq!(implementer.role.as_deref(), Some("implementer"));
    turn(&mut bus, implementer.id).await;
    core.session_set_parent(low.id, Some(lower.id))
        .expect("works for it");
    assert_eq!(MAX_DEPTH, 4);
    let refused = core.peer_spawn(low.id, "plan a part", None, None);
    assert!(
        matches!(&refused, Err(Error::Peers(why)) if why.contains("at most 4 in a row")),
        "{refused:?}"
    );
    // One with no role above does not count: third in a row, it starts a reviewer as the
    // fourth, but no planner, which as the last could start no implementers.
    core.session_set_parent(top.id, Some(user_s.id))
        .expect("works for it");
    core.session_set_role(top.id, None).expect("takes it off");
    let refused = core.peer_spawn(low.id, "plan a part", None, None);
    assert!(
        matches!(&refused, Err(Error::Peers(why)) if why.contains("whose role is planner started here would be the last of 4")),
        "{refused:?}"
    );
    let reviewer = core
        .peer_spawn(low.id, "review a part", None, Some("reviewer"))
        .expect("fourth in a row");
    assert_eq!(reviewer.role.as_deref(), Some("reviewer"));
    turn(&mut bus, reviewer.id).await;
}
