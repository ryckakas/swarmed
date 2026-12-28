//! What a paired device may not choose (`Core::from_device`): it puts no session in Bypass, or in
//! Auto on an agent that asks nothing in it, by a start, a change, a plan it approves or a schedule
//! or watch it accepts, while the Mac's own calls do as ever.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};
use swarmed_core::agent::{AgentEvent, Auth, FakeBackend, PLAN_TOOL, Supervision};
use swarmed_core::{
    AgentInfo, CHATS, Core, Error, FirstSession, NewTaskOptions, Session, SessionEvent,
    SessionOptions, SessionSettings, hooks,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::broadcast::Receiver;

use crate::common::{self, core_with_project, fixture, next, turn};

/// An agent that asks in Auto, one that does not, and one set up by hand, of which nothing is known.
const AGENTS: [&str; 3] = ["codex", "grok", "goose"];

/// Those of [`AGENTS`] that no device puts in Auto.
const UNASKED: [&str; 2] = ["grok", "goose"];

/// A core that keeps house, with task `one` in `demo`, and with each of [`AGENTS`].
async fn house(fx: &common::Fixture) -> Arc<Core> {
    let mut core = core_with_project(fx).await;
    for id in AGENTS {
        let info = AgentInfo {
            id: id.into(),
            name: id.into(),
            models: vec![],
            model_default: None,
            account_models: BTreeMap::new(),
            default_model: None,
            hears_mid_turn: false,
            sends_to_background: false,
            usage: None,
        };
        core.add_agent(info, Arc::new(FakeBackend::default()));
    }
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    core.arrive().expect("arrives");
    Arc::new(core)
}

/// Has new sessions start in `supervision`.
fn default_is(core: &Core, supervision: Supervision) {
    let mut settings = core.settings().expect("reads");
    settings.default_supervision = supervision;
    core.set_settings(&settings).expect("saves");
}

fn starting(role: Option<&str>, supervision: Supervision) -> SessionOptions {
    SessionOptions {
        role: role.map(String::from),
        supervision,
        ..SessionOptions::default()
    }
}

/// The same on `agent`.
fn starting_on(agent: &str, role: Option<&str>, supervision: Supervision) -> SessionOptions {
    SessionOptions {
        agent: Some(agent.to_string()),
        ..starting(role, supervision)
    }
}

/// A session of task `one` on `agent`, made on the Mac.
fn made_on(core: &Core, agent: &str, role: Option<&str>, supervision: Supervision) -> Session {
    core.session_new("demo", "one", &starting_on(agent, role, supervision))
        .expect("creates")
}

/// A session of task `one`, made on the Mac.
fn made(core: &Core, role: Option<&str>, supervision: Supervision) -> Session {
    core.session_new("demo", "one", &starting(role, supervision))
        .expect("creates")
}

/// The settings of `session` with `supervision` and `model` in place of its own.
fn changed(session: &Session, supervision: Supervision, model: &str) -> SessionSettings {
    SessionSettings {
        model: Some(model.to_string()),
        supervision,
        effort: session.effort,
        fast: session.fast,
        compact_window: session.compact_window,
    }
}

fn supervision_of(core: &Core, id: i64) -> Supervision {
    core.session(id).expect("reads").supervision
}

fn refused<T: std::fmt::Debug>(result: Result<T, Error>) {
    let why = result.expect_err("a device may not");
    assert!(
        matches!(why, Error::AsksNothingFromDevice { .. }),
        "{why:?}"
    );
}

/// Has a device start task `two` in `project`, whose first session is asked for with `options`,
/// which is refused.
async fn task_refused(core: &Arc<Core>, project: &str, options: SessionOptions) {
    let first = FirstSession {
        options,
        prompt: "hello".to_string(),
        ..FirstSession::default()
    };
    let options = NewTaskOptions::default();
    let (auth, sink) = (Auth::Subscription, &hooks::discard);
    let device = core.from_device();
    let started = device.task_start(project, "two", options, first, auth, sink);
    refused(started.await.map(|(started, _)| started));
}

/// What `wanted` makes of the next event it makes something of.
async fn heard<T>(bus: &mut Receiver<SessionEvent>, wanted: impl Fn(AgentEvent) -> Option<T>) -> T {
    let mut found = None;
    while found.is_none() {
        found = wanted(next(bus).await.event);
    }
    found.expect("just found")
}

/// Asserts that no session was made in task `one`, and no task `two`.
#[track_caller]
fn assert_nothing_made(core: &Core) {
    assert_eq!(core.sessions("demo", "one").expect("lists"), []);
    for project in ["demo", CHATS] {
        let tasks = core.tasks(project, true).expect("lists");
        assert!(tasks.iter().all(|task| task.name != "two"), "{tasks:?}");
    }
}

#[tokio::test]
async fn a_start_in_bypass_is_refused_with_nothing_made_and_with_a_role_too() {
    let fx = fixture();
    let core = house(&fx).await;
    let bypass = Supervision::Bypass;
    // One role holds a supervision of its own, and would only keep Bypass for later.
    for role in [None, Some("implementer"), Some("planner")] {
        let device = core.from_device();
        refused(device.session_new("demo", "one", &starting(role, bypass)));
        task_refused(&core, "demo", starting(role, bypass)).await;
        task_refused(&core, CHATS, starting(role, bypass)).await;
    }
    assert_nothing_made(&core);

    // Any other is started as ever, and so is this one on the Mac.
    for supervision in [Supervision::Ask, Supervision::Auto, Supervision::Plan] {
        let options = starting(None, supervision);
        let session = core.from_device().session_new("demo", "one", &options);
        assert_eq!(session.expect("creates").supervision, supervision);
    }
    assert_eq!(made(&core, None, bypass).supervision, bypass);
    let planner = made(&core, Some("planner"), bypass);
    core.session_set_role(planner.id, None)
        .expect("takes it off");
    assert_eq!(supervision_of(&core, planner.id), bypass);
}

#[tokio::test]
async fn a_start_in_auto_is_refused_only_on_an_agent_that_asks_nothing_in_it() {
    let fx = fixture();
    let core = house(&fx).await;
    let device = core.from_device();
    let auto = Supervision::Auto;
    let every = UNASKED.map(|agent| [None, Some("planner")].map(|role| (agent, role)));
    for (agent, role) in every.into_iter().flatten() {
        let options = starting_on(agent, role, auto);
        refused(device.session_new("demo", "one", &options));
        task_refused(&core, "demo", options.clone()).await;
        task_refused(&core, CHATS, options).await;
    }
    assert_nothing_made(&core);

    // Ask is open there, Auto on the others, and both on the Mac.
    for (agent, supervision) in [
        ("grok", Supervision::Ask),
        ("goose", Supervision::Ask),
        ("codex", auto),
        ("claude", auto),
    ] {
        let options = starting_on(agent, None, supervision);
        let session = device.session_new("demo", "one", &options);
        assert_eq!(session.expect("creates").supervision, supervision);
    }
    for agent in UNASKED {
        assert_eq!(made_on(&core, agent, None, auto).supervision, auto);
    }
}

#[tokio::test]
async fn a_session_is_put_in_auto_by_a_device_only_on_an_agent_that_asks_in_it() {
    let fx = fixture();
    let core = house(&fx).await;
    let device = core.from_device();
    let (ask, auto) = (Supervision::Ask, Supervision::Auto);
    for agent in UNASKED {
        let session = made_on(&core, agent, None, ask);
        refused(device.session_configure(session.id, &changed(&session, auto, "x")));
        assert_eq!(core.session(session.id).expect("reads"), session);
        assert_eq!(core.session_events(session.id).expect("reads"), []);

        // Set on the Mac, it is kept, left for Ask alone, and not entered again.
        core.session_configure(session.id, &changed(&session, auto, "x"))
            .expect("the Mac may");
        let kept = device.session_configure(session.id, &changed(&session, auto, "y"));
        let kept = kept.expect("changes the model");
        assert_eq!((kept.model.as_deref(), kept.supervision), (Some("y"), auto));
        let bypass = changed(&session, Supervision::Bypass, "z");
        refused(device.session_configure(session.id, &bypass));
        assert_eq!(core.session(session.id).expect("reads"), kept);
        let out = device.session_configure(session.id, &changed(&session, ask, "y"));
        assert_eq!(out.expect("takes it out").supervision, ask);
        refused(device.session_configure(session.id, &changed(&session, auto, "y")));

        // Nor from the one that asks nothing to the other the other way round.
        core.session_configure(session.id, &bypass)
            .expect("the Mac may");
        refused(device.session_configure(session.id, &changed(&session, auto, "z")));
        assert_eq!(supervision_of(&core, session.id), Supervision::Bypass);
    }
    for agent in ["claude", "codex"] {
        let session = made_on(&core, agent, None, ask);
        let now = device.session_configure(session.id, &changed(&session, auto, "x"));
        assert_eq!(now.expect("asks in it").supervision, auto);
    }
}

#[tokio::test]
async fn a_session_is_put_in_bypass_by_no_device_and_nothing_else_of_it_changes_either() {
    let fx = fixture();
    let core = house(&fx).await;
    for (role, supervision) in [
        (None, Supervision::Ask),
        (None, Supervision::Auto),
        (Some("planner"), Supervision::Auto),
    ] {
        let session = made(&core, role, supervision);
        let asked = changed(&session, Supervision::Bypass, "opus");
        refused(core.from_device().session_configure(session.id, &asked));
        assert_eq!(core.session(session.id).expect("reads"), session);
        assert_eq!(core.session_events(session.id).expect("reads"), []);
        // What its role took the place of is still there to put back.
        core.session_set_role(session.id, None)
            .expect("takes it off");
        assert_eq!(supervision_of(&core, session.id), supervision);

        let now = core.session_configure(session.id, &asked);
        assert_eq!(now.expect("the Mac may").supervision, Supervision::Bypass);
    }
    let missing = made(&core, None, Supervision::Ask);
    core.session_delete(missing.id).expect("deletes");
    let asked = changed(&missing, Supervision::Bypass, "opus");
    let gone = core.from_device().session_configure(missing.id, &asked);
    assert!(matches!(gone, Err(Error::SessionNotFound(_))), "{gone:?}");
}

#[tokio::test]
async fn a_session_in_bypass_keeps_it_through_a_device_s_changes_and_is_not_put_back() {
    let fx = fixture();
    let core = house(&fx).await;
    let mut bus = core.subscribe();
    let session = made(&core, None, Supervision::Bypass);
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");

    let device = core.from_device();
    let now = device
        .session_configure(session.id, &changed(&session, Supervision::Bypass, "opus"))
        .expect("changes the model");
    assert_eq!(
        (now.model.as_deref(), now.supervision),
        (Some("opus"), Supervision::Bypass)
    );
    // Its agent is told.
    let said = told(&core, &mut bus, session.id).await;
    assert!(said.contains("opus") && said.contains("bypass"), "{said}");

    let out = device.session_configure(session.id, &changed(&now, Supervision::Ask, "opus"));
    assert_eq!(out.expect("takes it out").supervision, Supervision::Ask);
    let back = changed(&now, Supervision::Bypass, "sonnet");
    refused(device.session_configure(session.id, &back));
    let kept = core.session(session.id).expect("reads");
    assert_eq!(
        (kept.model.as_deref(), kept.supervision),
        (Some("opus"), Supervision::Ask)
    );
}

/// Has the user take session `id` out of Bypass by way of `mac`, while a device changes its
/// model, still thinking it is in it.
fn taken_out_meanwhile(mac: &Core, core: &Arc<Core>, session: &Session) {
    let id = session.id;
    let in_it = changed(session, Supervision::Bypass, "sonnet");
    let model = changed(session, Supervision::Bypass, "opus");
    let out = changed(session, Supervision::Ask, "sonnet");
    mac.session_configure(id, &in_it).expect("puts in");
    std::thread::scope(|scope| {
        scope.spawn(|| mac.session_configure(id, &out).expect("takes out"));
        let from_device = scope.spawn(|| core.from_device().session_configure(id, &model));
        let from_device = from_device.join().expect("ends");
        assert!(
            matches!(
                from_device,
                Ok(_) | Err(Error::AsksNothingFromDevice { .. })
            ),
            "{from_device:?}"
        );
    });
}

/// Whichever comes first, the session ends out of Bypass: here with the two in one process, and
/// with the user's in another.
#[tokio::test]
async fn what_the_user_takes_away_at_that_moment_is_not_put_back() {
    let fx = fixture();
    let core = house(&fx).await;
    let another = Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default()));
    let another = another.expect("opens");
    let session = made(&core, None, Supervision::Bypass);
    for round in 0..80 {
        let mac = [&*core, &another][round % 2];
        taken_out_meanwhile(mac, &core, &session);
        assert_eq!(supervision_of(&core, session.id), Supervision::Ask);
    }
}

/// A session in plan mode whose agent has presented its plan, and the request's id.
async fn presented(core: &Core, bus: &mut Receiver<SessionEvent>) -> (i64, String) {
    presented_by(core, bus, made(core, None, Supervision::Plan).id).await
}

/// Has session `id`, which is in plan mode, present a plan, and gives it and the request's id.
async fn presented_by(core: &Core, bus: &mut Receiver<SessionEvent>, id: i64) -> (i64, String) {
    core.session_start(id, Auth::Subscription).expect("starts");
    core.session_send(id, "add a login page").expect("sends");
    let asked = |event| match event {
        AgentEvent::PermissionRequest {
            request_id,
            tool_name,
            ..
        } => Some((request_id, tool_name)),
        _ => None,
    };
    let (request, tool) = heard(bus, asked).await;
    assert_eq!(tool, PLAN_TOOL);
    (id, request)
}

/// Approves request `request` of session `id`, from a device or on the Mac.
fn approve(core: &Arc<Core>, device: bool, id: i64, request: &str) {
    let allowed = if device {
        core.from_device().session_allow(id, request)
    } else {
        core.session_allow(id, request)
    };
    allowed.expect("approves");
}

/// Answers request `request` of session `id`, from a device or on the Mac.
fn answer(core: &Arc<Core>, device: bool, id: i64, request: &str) {
    let answers = BTreeMap::new();
    let answered = if device {
        core.from_device().session_answer(id, request, answers)
    } else {
        core.session_answer(id, request, answers)
    };
    answered.expect("answers");
}

/// The supervision session `id`'s agent says it works under.
async fn told(core: &Core, bus: &mut Receiver<SessionEvent>, id: i64) -> String {
    core.session_send(id, "settings").expect("sends");
    let events = turn(bus, id).await;
    let said = events.iter().find_map(|event| match event {
        AgentEvent::Text { text } => Some(text.clone()),
        _ => None,
    });
    said.expect("answers")
}

#[tokio::test]
async fn a_plan_approved_from_a_device_goes_on_asking_where_new_sessions_start_in_bypass() {
    let fx = fixture();
    let core = house(&fx).await;
    let mut bus = core.subscribe();
    let (ask, auto) = (Supervision::Ask, Supervision::Auto);
    let (bypass, plan) = (Supervision::Bypass, Supervision::Plan);
    for (default, device, supervision) in [
        (bypass, false, bypass),
        (bypass, true, ask),
        (plan, false, ask),
        (plan, true, ask),
        (auto, false, auto),
        (auto, true, auto),
        (ask, false, ask),
        (ask, true, ask),
    ] {
        default_is(&core, default);
        let (id, request) = presented(&core, &mut bus).await;
        approve(&core, device, id, &request);
        let events = turn(&mut bus, id).await;
        let changed = AgentEvent::SupervisionChanged { supervision };
        assert!(events.contains(&changed), "{default:?}: {events:?}");
        assert_eq!(supervision_of(&core, id), supervision, "{default:?}");
        let said = told(&core, &mut bus, id).await;
        assert!(said.contains(supervision.as_str()), "{default:?}: {said}");
    }
}

/// Where its session goes on in Auto on the Mac, by the default or as its role hands the plan on.
#[tokio::test]
async fn a_plan_approved_from_a_device_goes_on_asking_where_its_agent_asks_nothing_in_auto() {
    let fx = fixture();
    let core = house(&fx).await;
    let mut bus = core.subscribe();
    default_is(&core, Supervision::Auto);
    let (ask, auto) = (Supervision::Ask, Supervision::Auto);
    let planner = Some("planner");
    for (agent, role, device, supervision) in [
        ("goose", None, true, ask),
        ("goose", planner, true, ask),
        ("goose", None, false, auto),
        ("goose", planner, false, auto),
        ("grok", None, true, ask),
        ("grok", planner, true, ask),
        ("codex", None, true, auto),
        ("codex", planner, true, auto),
    ] {
        let id = made_on(&core, agent, role, Supervision::Plan).id;
        let (id, request) = presented_by(&core, &mut bus, id).await;
        approve(&core, device, id, &request);
        turn(&mut bus, id).await;
        let what = format!("{agent}, {role:?}, from a device: {device}");
        assert_eq!(supervision_of(&core, id), supervision, "{what}");
        let said = told(&core, &mut bus, id).await;
        assert!(said.contains(supervision.as_str()), "{what}: {said}");
    }
}

/// Answered as questions are, a plan is carried out and its session stays in plan mode, wherever
/// the answer comes from.
#[tokio::test]
async fn a_plan_answered_from_a_device_puts_its_session_in_no_bypass_either() {
    let fx = fixture();
    let core = house(&fx).await;
    let mut bus = core.subscribe();
    default_is(&core, Supervision::Bypass);
    for device in [false, true] {
        let (id, request) = presented(&core, &mut bus).await;
        answer(&core, device, id, &request);
        turn(&mut bus, id).await;
        assert_eq!(supervision_of(&core, id), Supervision::Plan);
    }
}

/// Has session `session` propose the change `arguments` with the `configure` tool, and gives the
/// proposal's id.
async fn proposed(core: &Arc<Core>, session: i64, arguments: Value) -> String {
    let mut bus: Receiver<SessionEvent> = core.subscribe();
    let socket = core.serve_session_tools().expect("serves");
    let request = json!({ "session": session, "tool": "configure", "arguments": arguments });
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
    let reply: Value = serde_json::from_str(&line).expect("json");
    assert_eq!(reply["ok"], true, "{reply}");
    let request = |event| match event {
        AgentEvent::ConfigProposed { request_id, .. } => Some(request_id),
        _ => None,
    };
    heard(&mut bus, request).await
}

/// A schedule and a watch as a session proposes them, each started in a new task, a new session
/// of task `one`, or with neither in the session itself.
fn proposals(place: &Value) -> [Value; 2] {
    let schedule = json!({
        "kind": "schedule", "op": "save", "text": "Run the flaky tests",
        "rule": { "kind": "once", "at": "2099-01-01 09:00" }
    });
    let watch = json!({
        "kind": "watch", "op": "save", "text": "Triage {{issue.title}}",
        "watch": { "kind": "issues", "label": "bug" }
    });
    [schedule, watch].map(|mut asked| {
        let given = place.as_object().expect("an object").clone();
        asked.as_object_mut().expect("an object").extend(given);
        asked
    })
}

/// How many schedules and watches there are.
fn kept(core: &Core) -> usize {
    core.schedules().expect("lists").len() + core.watches().expect("lists").len()
}

/// How proposal `request` of session `session` was answered, if it was.
fn answered(core: &Core, session: i64, request: &str) -> Option<bool> {
    let events = core.session_events(session).expect("reads");
    events.iter().find_map(|event| match event {
        AgentEvent::ConfigAnswered {
            request_id,
            accepted,
        } if request_id == request => Some(*accepted),
        _ => None,
    })
}

#[tokio::test]
async fn a_schedule_or_watch_that_starts_sessions_in_bypass_waits_for_the_mac() {
    let fx = fixture();
    let core = house(&fx).await;
    let device = core.from_device();
    let bypassing = made(&core, None, Supervision::Bypass).id;
    // One held in plan mode by its role starts others in what it was asked for.
    let planner = made(&core, Some("planner"), Supervision::Bypass).id;
    let mut there = 0;
    let (new_task, in_one) = (json!({ "new_task": true }), json!({ "task": "one" }));
    let places = [
        (bypassing, &new_task),
        (bypassing, &in_one),
        (planner, &new_task),
        (planner, &in_one),
    ];
    let every = places.map(|(session, place)| proposals(place).map(|asked| (session, asked)));
    for (session, asked) in every.into_iter().flatten() {
        let request = proposed(&core, session, asked.clone()).await;
        refused(device.config_answer(&request, true));
        assert_eq!(kept(&core), there, "nothing is made");
        assert_eq!(answered(&core, session, &request), None, "still open");
        // The Mac may, and makes it as it was proposed.
        core.config_answer(&request, true).expect("accepts");
        there += 1;
        assert_eq!(kept(&core), there);
        assert_eq!(answered(&core, session, &request), Some(true));

        // A no is a no from anywhere.
        let request = proposed(&core, session, asked).await;
        refused(device.config_answer(&request, true));
        device.config_answer(&request, false).expect("declines");
        assert_eq!(answered(&core, session, &request), Some(false));
        assert_eq!(kept(&core), there);
    }
}

#[tokio::test]
async fn a_schedule_or_watch_in_auto_waits_for_the_mac_where_its_agent_asks_nothing_in_it() {
    let fx = fixture();
    let core = house(&fx).await;
    let device = core.from_device();
    let place = json!({ "new_task": true });
    let mut there = 0;
    let every = UNASKED.map(|agent| {
        let session = made_on(&core, agent, None, Supervision::Auto).id;
        proposals(&place).map(|asked| (session, asked))
    });
    for (session, asked) in every.into_iter().flatten() {
        let request = proposed(&core, session, asked).await;
        refused(device.config_answer(&request, true));
        assert_eq!(kept(&core), there, "nothing is made");
        assert_eq!(answered(&core, session, &request), None, "still open");
        core.config_answer(&request, true).expect("accepts");
        there += 1;
        assert_eq!(kept(&core), there);
    }
    let session = made_on(&core, "codex", None, Supervision::Auto).id;
    for asked in proposals(&place) {
        let request = proposed(&core, session, asked).await;
        device.config_answer(&request, true).expect("accepts");
        there += 1;
        assert_eq!(kept(&core), there);
    }
}

#[tokio::test]
async fn a_device_accepts_every_other_change_an_agent_proposes() {
    let fx = fixture();
    let core = house(&fx).await;
    let device = core.from_device();
    let asking = made(&core, None, Supervision::Ask).id;
    let bypassing = made(&core, None, Supervision::Bypass).id;
    let mut there = 0;
    // Into a session that is there no session is started, whatever that one runs in.
    let places = [
        (asking, json!({ "new_task": true })),
        (asking, json!({ "task": "one" })),
        (bypassing, json!({})),
    ];
    let every = places.map(|(session, place)| proposals(&place).map(|asked| (session, asked)));
    for (session, asked) in every.into_iter().flatten() {
        let request = proposed(&core, session, asked).await;
        device.config_answer(&request, true).expect("accepts");
        there += 1;
        assert_eq!(kept(&core), there);
    }
    let rule = json!({ "kind": "rule", "op": "save", "text": "Write tests first" });
    let request = proposed(&core, bypassing, rule).await;
    device.config_answer(&request, true).expect("accepts");
    assert!(
        core.settings()
            .expect("reads")
            .rules
            .contains("tests first")
    );
    let gone = device.config_answer(&request, true).expect_err("answered");
    assert!(
        !matches!(gone, Error::AsksNothingFromDevice { .. }),
        "{gone}"
    );
}
