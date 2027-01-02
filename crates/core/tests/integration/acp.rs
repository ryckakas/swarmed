//! The ACP backend against a scripted ACP agent (`fixtures/fake_acp_agent.py`).

use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};
use swarmed_core::agent::{
    ACTED_ON, AcpBackend, AgentEvent, Auth, BackgroundState, Effort, FakeBackend, InAuto,
    PLAN_TOOL, Supervision, Tokens,
};
use swarmed_core::{
    AgentInfo, CLAUDE, Capabilities, Core, Error, LineRange, McpServerInput, NewTaskOptions,
    RemoveOptions, SESSION_ENV, SessionEvent, SessionOptions, SessionSettings, SessionStatus,
    Settings, hooks,
};
use tokio::sync::broadcast::Receiver;

use crate::common::{self, fixture, next, turn};

const AGENT: &str = "scripted";

fn scripted_agent(env: &[(&str, &str)]) -> AcpBackend {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_acp_agent.py");
    AcpBackend {
        program: "python3".into(),
        args: vec![script.to_string_lossy().into_owned()],
        env: env
            .iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
            .collect(),
        default_model: None,
        in_auto: InAuto::AsksNothing,
    }
}

/// A core with one task and the scripted ACP agent registered next to (fake) Claude Code.
async fn core_with(fx: &common::Fixture, backend: AcpBackend) -> Core {
    let mut core =
        Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens");
    let info = AgentInfo {
        id: AGENT.into(),
        name: "Scripted".into(),
        models: vec![],
        model_default: None,
        account_models: std::collections::BTreeMap::new(),
        default_model: None,
        // By which its script names Swarmed's server.
        capabilities: Capabilities {
            plain_server_name: true,
            ..Capabilities::default()
        },
        usage: None,
    };
    core.add_agent(info, Arc::new(backend));
    core.project_add(&fx.repo, None).await.expect("test setup");
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    core
}

/// A started session on the scripted agent.
fn started(core: &Core, supervision: Supervision) -> i64 {
    started_as(core, supervision, None)
}

/// A started session on the scripted agent, with this role if any.
fn started_as(core: &Core, supervision: Supervision, role: Option<&str>) -> i64 {
    let options = SessionOptions {
        agent: Some(AGENT.into()),
        supervision,
        role: role.map(String::from),
        ..Default::default()
    };
    let session = core.session_new("demo", "one", &options).expect("creates");
    assert_eq!(
        (
            session.agent.as_str(),
            session.supervision,
            session.role.as_deref()
        ),
        (AGENT, supervision, role)
    );
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    session.id
}

/// The events with how long their turns took left out: that differs from run to run.
fn untimed(events: &[AgentEvent]) -> Vec<AgentEvent> {
    let untime = |event: &AgentEvent| match event.clone() {
        AgentEvent::TurnDone {
            is_error,
            result,
            cost_usd,
            ..
        } => AgentEvent::TurnDone {
            is_error,
            result,
            cost_usd,
            duration_ms: None,
            tokens: None,
        },
        other => other,
    };
    events.iter().map(untime).collect()
}

fn text(text: &str) -> AgentEvent {
    AgentEvent::Text {
        text: text.to_string(),
    }
}

async fn permission_request(bus: &mut Receiver<SessionEvent>) -> String {
    loop {
        if let AgentEvent::PermissionRequest {
            request_id,
            tool_name,
            input,
            ..
        } = next(bus).await.event
        {
            assert_eq!(
                (tool_name.as_str(), &input),
                ("Terminal", &json!({ "command": "ls" }))
            );
            return request_id;
        }
    }
}

#[tokio::test]
async fn a_turn_joins_the_streamed_pieces_into_one_reply() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    core.session_send(id, "hello").expect("sends");
    let events = turn(&mut bus, id).await;
    let init = AgentEvent::Init {
        agent_session_id: "acp-1".into(),
        model: "fake/default".into(),
        permission_mode: "ask".into(),
        api_key_source: "agent".into(),
        mcp_servers: vec![],
        skills: 0,
        slash_commands: vec![],
        capabilities: vec![],
        agent_version: None,
    };
    let done = AgentEvent::TurnDone {
        is_error: false,
        result: None,
        cost_usd: Some(0.5),
        duration_ms: None,
        tokens: None,
    };
    let said = AgentEvent::UserMessage {
        text: "hello".into(),
        remote: false,
        outside: false,
        at_reset: false,
        after_error: false,
        from_session: None,
        scheduled: None,
        watched: None,
        pull_fix: None,
    };
    let context = AgentEvent::ContextUsage {
        used: 1,
        max: 2,
        categories: vec![],
        compact_at: None,
        auto_compact: None,
    };
    assert_eq!(
        untimed(&events),
        [said, init, text("echo: hello"), context, done]
    );
    // The end of a turn says how long it took, whatever the agent.
    assert!(matches!(
        events.last(),
        Some(AgentEvent::TurnDone {
            duration_ms: Some(_),
            ..
        })
    ));
    assert_eq!(
        core.session(id)
            .expect("exists")
            .agent_session_id
            .as_deref(),
        Some("acp-1")
    );
}

/// How each turn of a session ended, as stored: whether stopped or failed, and the tokens it
/// says it used.
fn stored_ends(core: &Core, id: i64) -> Vec<(bool, Option<Tokens>)> {
    let events = core.session_events(id).expect("reads");
    let end = |event: &AgentEvent| match event {
        AgentEvent::TurnDone {
            is_error, tokens, ..
        } => Some((*is_error, *tokens)),
        _ => None,
    };
    events.iter().filter_map(end).collect()
}

#[tokio::test]
async fn a_turn_records_the_tokens_the_agent_says_it_used_at_its_end() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    core.session_send(id, "hello").expect("sends");
    turn(&mut bus, id).await;
    core.session_send(id, "usage").expect("sends");
    turn(&mut bus, id).await;
    core.session_send(id, "slow usage").expect("sends");
    while !matches!(next(&mut bus).await.event, AgentEvent::TextDelta { .. }) {}
    core.session_interrupt(id).expect("sends");
    turn(&mut bus, id).await;

    // An agent that says no usage has none. One that does has what the model read anew, the
    // cache reads left out, and what it wrote, its reasoning in it once; a stopped turn keeps
    // what its answer says it used.
    let used = Tokens {
        input: 199,
        output: 12,
    };
    assert_eq!(
        stored_ends(&core, id),
        [(false, None), (false, Some(used)), (true, Some(used))]
    );
}

/// What each turn of a session said it cost by its end, as stored: the running total.
fn stored_costs(core: &Core, id: i64) -> Vec<Option<f64>> {
    let events = core.session_events(id).expect("reads");
    let end = |event: &AgentEvent| match event {
        AgentEvent::TurnDone { cost_usd, .. } => Some(*cost_usd),
        _ => None,
    };
    events.iter().filter_map(end).collect()
}

/// The sessions' turns, those priced and what they cost, as analytics and the cost figures
/// add them up.
fn counted_costs(core: &Core) -> ((u32, u32, f64), (u32, u32, f64)) {
    let stats = core.analytics().expect("counts");
    let analytics = stats.iter().fold((0, 0, 0.0), |(turns, priced, usd), one| {
        (turns + one.turns, priced + one.priced, usd + one.usd)
    });
    let costs = core.costs().expect("counts");
    let total = costs.coverage.total;
    (analytics, (total.turns, total.priced, costs.total))
}

#[tokio::test]
async fn a_turn_that_says_no_cost_has_none_rather_than_the_total_before_it() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    // The protocol's total as the turn ends, then a turn that says only its tokens, as
    // Codex's do, then the same total again: a turn that cost nothing.
    for text in ["hello", "usage", "hello"] {
        core.session_send(id, text).expect("sends");
        turn(&mut bus, id).await;
    }
    assert_eq!(stored_costs(&core, id), [Some(0.5), None, Some(0.5)]);
    let counted = (3, 2, 0.5);
    assert_eq!(counted_costs(&core), (counted, counted));

    // A status line script is told the total as the last turn that said one left it.
    core.session_send(id, "usage").expect("sends");
    turn(&mut bus, id).await;
    let settings = Settings {
        status_command: r#"sed -E 's/.*"cost_usd":([^,}]*).*/\1/'"#.to_string(),
        ..Settings::default()
    };
    core.set_settings(&settings).expect("saves");
    let shown = core.status_line(id).await.expect("runs");
    assert_eq!(shown.as_deref(), Some("0.5"));
}

#[tokio::test]
async fn grok_s_cost_is_added_up_turn_by_turn_and_a_turn_it_could_not_price_has_none() {
    let fx = fixture();
    // $0.125 for a turn Grok takes up by itself.
    let env = [("FAKE_ACP_GROK_TICKS", "1250000000")];
    let core = core_with(&fx, scripted_agent(&env)).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    // $0.50, a turn on a route that priced nothing, one priced only in part, then $0.25.
    let asked = [
        "grok cost 5000000000",
        "grok cost",
        "grok cost partial",
        "grok cost 2500000000",
    ];
    for text in asked {
        core.session_send(id, text).expect("sends");
        turn(&mut bus, id).await;
    }
    // A turn Grok takes up by itself is priced by what it says as it ends it; the user's
    // before it says nothing of its cost in its answer, and Grok's word that it is over,
    // priced as it is, adds nothing to it.
    core.session_send(id, "background").expect("sends");
    turn(&mut bus, id).await;
    turn(&mut bus, id).await;
    assert_eq!(
        stored_costs(&core, id),
        [Some(0.5), None, None, Some(0.75), None, Some(0.875)]
    );
    let counted = (6, 3, 0.875);
    assert_eq!(counted_costs(&core), (counted, counted));
}

#[tokio::test]
async fn grok_s_cost_goes_on_from_the_total_stored_when_its_session_starts_again() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    // $0.125, then, from a new run of the agent, $0.25: neither is lost to the restart.
    core.session_send(id, "grok cost 1250000000")
        .expect("sends");
    turn(&mut bus, id).await;
    core.session_stop(id);
    while !matches!(next(&mut bus).await.event, AgentEvent::Exited { .. }) {}
    core.session_start(id, Auth::Subscription)
        .expect("restarts");
    core.session_send(id, "grok cost 2500000000")
        .expect("sends");
    turn(&mut bus, id).await;
    assert_eq!(stored_costs(&core, id), [Some(0.125), Some(0.375)]);
    let counted = (2, 2, 0.375);
    assert_eq!(counted_costs(&core), (counted, counted));
}

#[tokio::test]
async fn an_answer_to_a_request_of_an_earlier_run_leaves_the_next_run_s_open() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    core.session_send(id, "run: ls").expect("sends");
    let earlier = permission_request(&mut bus).await;
    core.session_stop(id);
    while !matches!(next(&mut bus).await.event, AgentEvent::Exited { .. }) {}
    core.session_start(id, Auth::Subscription)
        .expect("restarts");
    // The agent gives this one the number it gave the first.
    core.session_send(id, "run: ls").expect("sends");
    let later = permission_request(&mut bus).await;
    assert_ne!(earlier, later);

    core.session_allow(id, &earlier).expect("does nothing");
    let waiting = core.session_waiting(id).expect("reads").events;
    assert!(
        matches!(
            waiting.as_slice(),
            [AgentEvent::PermissionRequest { request_id, .. }] if *request_id == later
        ),
        "{waiting:?}"
    );
    // The first answer the agent hears is the one meant for it.
    core.session_deny(id, &later, "Not now").expect("sends");
    let events = turn(&mut bus, id).await;
    assert!(events.contains(&text("not allowed")), "{events:?}");
}

/// The pieces of the reply published until the turn ends, joined.
async fn streamed_pieces(bus: &mut Receiver<SessionEvent>) -> String {
    let mut pieces = String::new();
    loop {
        match next(bus).await.event {
            AgentEvent::TextDelta { text } => pieces.push_str(&text),
            AgentEvent::TurnDone { .. } => return pieces,
            _ => {}
        }
    }
}

#[tokio::test]
async fn a_stored_api_key_reaches_other_agents_and_never_claude_code() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    core.set_api_key("OPENROUTER_API_KEY", "sk-or-test")
        .expect("stores");

    let id = started(&core, Supervision::Ask);
    core.session_send(id, "key").expect("sends");
    assert!(turn(&mut bus, id).await.contains(&text("key: sk-or-test")));

    // Claude Code signs in by itself alone.
    let claude = SessionOptions {
        agent: Some(CLAUDE.into()),
        ..Default::default()
    };
    let claude = core.session_new("demo", "one", &claude).expect("creates");
    core.session_start(claude.id, Auth::Subscription)
        .expect("starts");
    for (name, given) in [
        ("OPENROUTER_API_KEY", "unset".to_string()),
        // It tells what it is given, so `unset` above means it was not given that.
        (SESSION_ENV, claude.id.to_string()),
    ] {
        let asked = core.session_send(claude.id, &format!("env: {name}"));
        asked.expect("sends");
        assert!(turn(&mut bus, claude.id).await.contains(&text(&given)));
    }

    // What agents.toml sets for an agent wins over the stored key.
    let own = scripted_agent(&[("OPENROUTER_API_KEY", "from-agents-toml")]);
    let other = fixture();
    let core = core_with(&other, own).await;
    let mut bus = core.subscribe();
    core.set_api_key("OPENROUTER_API_KEY", "sk-or-test")
        .expect("stores");
    let id = started(&core, Supervision::Ask);
    core.session_send(id, "key").expect("sends");
    assert!(
        turn(&mut bus, id)
            .await
            .contains(&text("key: from-agents-toml"))
    );
}

/// What the agent thought, said and did, in order: each thought and reply by its text, each
/// tool call by its kind, and the end of the turn.
fn thought_and_said(events: &[AgentEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| match event {
            AgentEvent::Thinking { text } => Some(format!("thought: {text}")),
            AgentEvent::Text { text } => Some(format!("said: {text}")),
            AgentEvent::ToolUse { .. } => Some("tool use".to_string()),
            AgentEvent::ToolResult { .. } => Some("tool result".to_string()),
            AgentEvent::TurnDone { .. } => Some("turn done".to_string()),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn what_the_agent_thinks_is_kept_whole_and_in_turn_with_what_it_says() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    core.session_send(id, "think").expect("sends");
    turn(&mut bus, id).await;
    let stored = core.session_events(id).expect("exists");
    // A blank thought leaves the reply around it whole; a thought before a call goes before
    // it, and one left at the turn's end before that end.
    assert_eq!(
        thought_and_said(&stored),
        [
            "thought: Which file?",
            "said: Reading.",
            "thought: Found it.",
            "said: In auth.rs.",
            "thought: Checking it.",
            "tool use",
            "tool result",
            "thought: It holds.",
            "turn done",
        ]
    );
}

#[tokio::test]
async fn what_the_agent_thinks_after_its_turn_is_kept_with_what_it_does_by_itself() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);
    core.session_send(id, "think later").expect("sends");
    turn(&mut bus, id).await;

    let own = turn(&mut bus, id).await;
    assert_eq!(
        thought_and_said(&own),
        [
            "thought: The timer went off.",
            "said: It went off.",
            "turn done"
        ]
    );
    assert_eq!(
        core.session(id).expect("exists").status,
        SessionStatus::Idle
    );
}

#[tokio::test]
async fn pieces_of_a_reply_are_published_as_they_arrive_but_not_stored() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    core.session_send(id, "hello").expect("sends");
    let pieces = streamed_pieces(&mut bus).await;
    assert_eq!(pieces, "echo: hello");
    let stored = core.session_events(id).expect("exists");
    assert!(stored.contains(&text("echo: hello")));
    assert!(
        !stored
            .iter()
            .any(|event| matches!(event, AgentEvent::TextDelta { .. }))
    );
}

#[tokio::test]
async fn a_permission_request_is_answered_with_the_matching_option() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    core.session_send(id, "run: ls").expect("sends");
    let request = permission_request(&mut bus).await;
    assert_eq!(
        core.session(id).expect("exists").status,
        SessionStatus::Waiting
    );
    core.session_allow(id, &request).expect("sends");
    let rest = turn(&mut bus, id).await;
    let ok = AgentEvent::ToolResult {
        tool_use_id: "call-1".into(),
        content: "ok".into(),
        is_error: false,
        images: Vec::new(),
        returned: Vec::new(),
    };
    assert_eq!(rest.get(1), Some(&ok));
    assert!(rest.contains(&text("ran it")));

    core.session_send(id, "run: ls").expect("sends");
    let request = permission_request(&mut bus).await;
    core.session_deny(id, &request, "no").expect("sends");
    let rest = turn(&mut bus, id).await;
    assert!(matches!(
        rest.get(1),
        Some(AgentEvent::ToolResult { is_error: true, .. })
    ));
    assert!(rest.contains(&text("not allowed")));
}

#[tokio::test]
async fn auto_supervision_allows_without_asking() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Auto);

    core.session_send(id, "run: ls").expect("sends");
    let events = turn(&mut bus, id).await;
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, AgentEvent::PermissionRequest { .. }))
    );
    assert!(events.iter().any(|event| matches!(
        event,
        AgentEvent::ToolResult {
            is_error: false,
            ..
        }
    )));
    let tool_use = events
        .iter()
        .find(|event| matches!(event, AgentEvent::ToolUse { .. }));
    let expected = AgentEvent::ToolUse {
        id: "call-1".into(),
        name: "Terminal".into(),
        input: json!({ "command": "ls" }),
    };
    assert_eq!(tool_use, Some(&expected));
}

#[tokio::test]
async fn an_interrupt_cancels_the_turn_and_an_agent_error_ends_it() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    core.session_send(id, "slow").expect("sends");
    while !matches!(next(&mut bus).await.event, AgentEvent::Init { .. }) {}
    core.session_interrupt(id).expect("sends");
    let rest = turn(&mut bus, id).await;
    let stopped = AgentEvent::TurnDone {
        is_error: true,
        result: None,
        cost_usd: None,
        duration_ms: None,
        tokens: None,
    };
    assert_eq!(untimed(&rest), [text("working"), stopped]);

    core.session_send(id, "fail").expect("sends");
    let rest = turn(&mut bus, id).await;
    assert_eq!(
        rest.get(1),
        Some(&text("The agent reported an error: auth_required"))
    );
    assert!(matches!(
        rest.last(),
        Some(AgentEvent::TurnDone { is_error: true, .. })
    ));
}

/// Runs a turn, stops the agent, starts it again and runs another; returns the second turn.
async fn turn_after_restart(core: &Core, bus: &mut Receiver<SessionEvent>) -> Vec<AgentEvent> {
    let id = started(core, Supervision::Ask);
    core.session_send(id, "first").expect("sends");
    turn(bus, id).await;
    core.session_stop(id);
    while !matches!(next(bus).await.event, AgentEvent::Exited { .. }) {}

    core.session_start(id, Auth::Subscription)
        .expect("restarts");
    core.session_send(id, "second").expect("sends");
    turn(bus, id).await
}

#[tokio::test]
async fn a_restarted_session_continues_the_agents_conversation() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let events = turn_after_restart(&core, &mut bus).await;
    assert!(matches!(
        events.get(1),
        Some(AgentEvent::Init { agent_session_id, .. }) if agent_session_id == "acp-1"
    ));
    assert_eq!(events.get(2), Some(&text("echo: second")));
}

#[tokio::test]
async fn history_an_agent_replays_while_loading_is_not_recorded_twice() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[("FAKE_ACP_LOAD_ONLY", "1")])).await;
    let mut bus = core.subscribe();
    let events = turn_after_restart(&core, &mut bus).await;
    assert_eq!(events.get(2), Some(&text("echo: second")));
    assert!(!events.contains(&text("replayed history")));
}

#[tokio::test]
async fn what_an_agent_says_of_the_model_it_reopened_with_is_dropped_once_the_sessions_is_back() {
    let fx = fixture();
    let agent = scripted_agent(&[("FAKE_ACP_RESUME_NOTICE", "1")]);
    let core = core_with(&fx, agent).await;
    let mut bus = core.subscribe();
    let options = SessionOptions {
        agent: Some(AGENT.into()),
        model: Some("some/model".into()),
        ..Default::default()
    };
    let id = core
        .session_new("demo", "one", &options)
        .expect("creates")
        .id;
    core.session_start(id, Auth::Subscription).expect("starts");
    core.session_send(id, "first").expect("sends");
    turn(&mut bus, id).await;
    core.session_stop(id);
    while !matches!(next(&mut bus).await.event, AgentEvent::Exited { .. }) {}

    core.session_start(id, Auth::Subscription)
        .expect("restarts");
    core.session_send(id, "second").expect("sends");
    let events = turn(&mut bus, id).await;
    assert!(events.contains(&text("echo: second")), "{events:?}");
    let warned =
        |event: &AgentEvent| matches!(event, AgentEvent::Text { text } if text.contains("Warning"));
    assert!(!events.iter().any(warned), "{events:?}");
}

#[tokio::test]
async fn a_session_whose_model_was_left_to_the_agent_still_hears_what_it_says_on_reopening() {
    let fx = fixture();
    let agent = scripted_agent(&[("FAKE_ACP_RESUME_NOTICE", "1")]);
    let core = core_with(&fx, agent).await;
    let mut bus = core.subscribe();
    let events = turn_after_restart(&core, &mut bus).await;
    let warned =
        |event: &AgentEvent| matches!(event, AgentEvent::Text { text } if text.contains("Warning"));
    assert!(events.iter().any(warned), "{events:?}");
}

#[tokio::test]
async fn the_effort_an_agent_opens_with_is_recorded_and_is_its_default_from_then_on() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[("FAKE_ACP_EFFORT", "1")])).await;
    let mut bus = core.subscribe();
    assert_eq!(core.effort_default(AGENT, None).expect("reads"), None);
    let id = started(&core, Supervision::Ask);
    core.session_send(id, "hi").expect("sends");
    let events = turn(&mut bus, id).await;
    let applied = AgentEvent::Applied {
        model: "fake/default".into(),
        effort: Some("medium".into()),
    };
    assert!(events.contains(&applied), "{events:?}");
    let known = core.effort_default(AGENT, None).expect("reads");
    assert_eq!(known.as_deref(), Some("medium"));
    // Another model, or another agent, has said nothing yet.
    assert_eq!(
        core.effort_default(AGENT, Some("other")).expect("reads"),
        None
    );
    assert_eq!(core.effort_default("claude", None).expect("reads"), None);

    // A session that chose its effort runs with the agent's nearest, and is no default.
    let options = SessionOptions {
        agent: Some(AGENT.into()),
        effort: Some(Effort::Max),
        ..Default::default()
    };
    let chosen = core
        .session_new("demo", "one", &options)
        .expect("creates")
        .id;
    core.session_start(chosen, Auth::Subscription)
        .expect("starts");
    core.session_send(chosen, "hi").expect("sends");
    let events = turn(&mut bus, chosen).await;
    let high = AgentEvent::Applied {
        model: "fake/default".into(),
        effort: Some("high".into()),
    };
    assert!(events.contains(&high), "{events:?}");
    let known = core.effort_default(AGENT, None).expect("reads");
    assert_eq!(known.as_deref(), Some("medium"));
}

/// A started session on the scripted agent, with these settings.
fn started_with(core: &Core, settings: &SessionSettings) -> i64 {
    let options = SessionOptions {
        agent: Some(AGENT.into()),
        model: settings.model.clone(),
        supervision: settings.supervision,
        effort: settings.effort,
        fast: settings.fast,
        ..Default::default()
    };
    let id = core
        .session_new("demo", "one", &options)
        .expect("creates")
        .id;
    core.session_start(id, Auth::Subscription).expect("starts");
    id
}

/// Has the session's agent say what it was set to since it was last asked, in order.
async fn settings_heard(core: &Core, bus: &mut Receiver<SessionEvent>, id: i64) -> Vec<AgentEvent> {
    core.session_send(id, "settings").expect("sends");
    turn(bus, id).await
}

fn applied(model: &str, effort: Option<&str>) -> AgentEvent {
    AgentEvent::Applied {
        model: model.into(),
        effort: effort.map(String::from),
    }
}

#[tokio::test]
async fn effort_and_fast_are_set_from_what_the_model_offers_once_it_is_on_it() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[("FAKE_ACP_CURSOR", "1")])).await;
    let mut bus = core.subscribe();
    let mut settings = SessionSettings {
        model: Some("gpt-5.5".into()),
        supervision: Supervision::Ask,
        effort: Some(Effort::Xhigh),
        fast: true,
        compact_window: None,
    };
    let id = started_with(&core, &settings);
    let events = settings_heard(&core, &mut bus, id).await;
    // The model first: only the agent's answer to it lists the effort and fast that model has,
    // under names of its own. The message waits until they are set.
    let set = "set: mode=agent, model=gpt-5.5, reasoning=extra-high, fast=true";
    assert!(events.contains(&text(set)), "{events:?}");
    assert!(
        events.contains(&applied("gpt-5.5", Some("extra-high"))),
        "{events:?}"
    );

    // Another model has its effort by another name, and no fast mode.
    settings.model = Some("sonnet-4.6".into());
    core.session_configure(id, &settings).expect("configures");
    let events = settings_heard(&core, &mut bus, id).await;
    assert!(
        events.contains(&text("set: model=sonnet-4.6, effort=high")),
        "{events:?}"
    );
    assert!(
        events.contains(&applied("sonnet-4.6", Some("high"))),
        "{events:?}"
    );

    // One with neither is said to have no effort, so that the last one is not taken for its.
    settings.model = Some("auto".into());
    core.session_configure(id, &settings).expect("configures");
    let events = settings_heard(&core, &mut bus, id).await;
    assert!(events.contains(&text("set: model=auto")), "{events:?}");
    assert!(events.contains(&applied("auto", None)), "{events:?}");
}

#[tokio::test]
async fn fast_mode_cursor_kept_from_another_session_is_turned_off_unless_asked_for() {
    let fx = fixture();
    let kept = [("FAKE_ACP_CURSOR", "1"), ("FAKE_ACP_FAST_ON", "1")];
    let core = core_with(&fx, scripted_agent(&kept)).await;
    let mut bus = core.subscribe();
    let settings = SessionSettings {
        model: Some("gpt-5.5".into()),
        supervision: Supervision::Ask,
        effort: None,
        fast: false,
        compact_window: None,
    };
    let id = started_with(&core, &settings);
    let events = settings_heard(&core, &mut bus, id).await;
    assert!(
        events.contains(&text("set: mode=agent, model=gpt-5.5, fast=false")),
        "{events:?}"
    );
    // The effort it keeps is left as it is, and said.
    assert!(
        events.contains(&applied("gpt-5.5", Some("medium"))),
        "{events:?}"
    );
}

#[tokio::test]
async fn a_model_the_agent_refuses_leaves_it_on_its_own_and_messages_still_go() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[("FAKE_ACP_CURSOR", "1")])).await;
    let mut bus = core.subscribe();
    let mut settings = SessionSettings {
        model: Some("gpt-9".into()),
        supervision: Supervision::Ask,
        effort: None,
        fast: false,
        compact_window: None,
    };
    let id = started_with(&core, &settings);
    let events = settings_heard(&core, &mut bus, id).await;
    assert!(events.contains(&text("set: mode=agent")), "{events:?}");
    assert!(events.contains(&applied("auto", None)), "{events:?}");

    settings.model = Some("gpt-5.5".into());
    core.session_configure(id, &settings).expect("configures");
    let events = settings_heard(&core, &mut bus, id).await;
    assert!(
        events.contains(&applied("gpt-5.5", Some("medium"))),
        "{events:?}"
    );
    // Refused while on another: it stays on that one.
    settings.model = Some("gone".into());
    core.session_configure(id, &settings).expect("configures");
    let events = settings_heard(&core, &mut bus, id).await;
    assert!(events.contains(&text("set: ")), "{events:?}");
    assert!(
        events.contains(&applied("gpt-5.5", Some("medium"))),
        "{events:?}"
    );
}

#[tokio::test]
async fn an_agent_whose_answer_lists_no_options_keeps_the_effort_it_opened_with() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[("FAKE_ACP_EFFORT", "1")])).await;
    let mut bus = core.subscribe();
    let settings = SessionSettings {
        model: Some("some/model".into()),
        supervision: Supervision::Ask,
        effort: Some(Effort::Max),
        fast: false,
        compact_window: None,
    };
    let id = started_with(&core, &settings);
    let events = settings_heard(&core, &mut bus, id).await;
    // As Codex's effort does not change with its model: picked from what it opened with.
    assert!(
        events.contains(&text("set: model=some/model, reasoning_effort=high")),
        "{events:?}"
    );
    assert!(
        events.contains(&applied("some/model", Some("high"))),
        "{events:?}"
    );
}

#[tokio::test]
async fn a_commit_message_is_written_by_the_agent_the_session_runs_on() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let options = SessionOptions {
        agent: Some(AGENT.into()),
        ..Default::default()
    };
    let id = core
        .session_new("demo", "one", &options)
        .expect("creates")
        .id;
    let worktree = core.task("demo", "one").expect("exists").1.worktree_path;
    std::fs::write(worktree.join("notes.txt"), "one\n").expect("writes");

    // The session's own agent is asked, and it echoes what it was shown.
    let message = core
        .task_commit_message("demo", "one", Some(id))
        .await
        .expect("writes");
    assert!(
        message.starts_with("echo: You write git commit messages."),
        "{message}"
    );
    assert!(message.contains("new file notes.txt:\none"), "{message}");
    // The question was a conversation of its own: the session has heard nothing of it.
    assert_eq!(core.session_events(id).expect("reads"), []);
    assert_eq!(core.running_sessions(), Vec::<i64>::new());
    // Without a session there is nobody to ask here.
    assert!(core.task_commit_message("demo", "one", None).await.is_err());
}

/// The commit message an agent with these modes of its own writes, if it is asked at all.
async fn commit_message_from(modes: &str) -> Result<String, Error> {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[("FAKE_ACP_MODES", modes)])).await;
    let options = SessionOptions {
        agent: Some(AGENT.into()),
        ..Default::default()
    };
    let id = core
        .session_new("demo", "one", &options)
        .expect("creates")
        .id;
    let worktree = core.task("demo", "one").expect("exists").1.worktree_path;
    std::fs::write(worktree.join("notes.txt"), "one\n").expect("writes");
    core.task_commit_message("demo", "one", Some(id)).await
}

#[tokio::test]
async fn an_agent_asked_for_words_is_held_to_planning_or_not_asked_at_all() {
    // The changes it is shown are nobody's word to act on: it is put into the mode of its
    // own that plans, or failing that only reads.
    let planned = commit_message_from("agent,plan").await.expect("writes");
    assert!(planned.contains("(mode: plan)"), "{planned}");
    let read = commit_message_from("workspace-write,read-only").await;
    let read = read.expect("writes");
    assert!(read.contains("(mode: read-only)"), "{read}");
    // Cursor's: held in `plan`, never in `agent`, which edits without asking.
    let cursor = commit_message_from("agent,plan,ask").await.expect("writes");
    assert!(cursor.contains("(mode: plan)"), "{cursor}");
    // With modes none of which holds it back it would act without asking: it is not asked.
    let refused = commit_message_from("build,yolo").await;
    assert!(refused.is_err(), "{refused:?}");
    let refused = commit_message_from("agent,auto").await;
    assert!(refused.is_err(), "{refused:?}");
}

#[tokio::test]
async fn a_guide_is_written_by_the_agent_chosen_for_it_in_a_conversation_held_to_words() {
    let fx = fixture();
    let heard = fx.repo.with_file_name("heard");
    let answer = r#"{"stops": [{"title": "In {mode}", "why": "The start.",
        "places": [{"path": "src/a.rs", "from": 2, "to": 3}]}]}"#;
    let backend = scripted_agent(&[
        ("FAKE_ACP_MODES", "agent,plan"),
        ("FAKE_ACP_ANSWER", answer),
        ("FAKE_ACP_HEARD", &heard.to_string_lossy()),
    ]);
    let mut core = core_with(&fx, backend).await;
    let gh = crate::reviews::stand_in_gh(&fx);
    core.set_tool_dirs(vec![gh.tools.clone()]);
    let chosen = Settings {
        guide_agent: AGENT.into(),
        guide_model: String::new(),
        ..core.settings().expect("reads")
    };
    core.set_settings(&chosen).expect("saves");

    let guide = core
        .project_review_guide_write("demo", 12)
        .await
        .expect("writes");
    assert_eq!(
        (guide.writer.agent.as_str(), guide.writer.model.as_deref()),
        (AGENT, None)
    );
    // Held to words: put into the mode of its own that plans, never the one that acts.
    assert_eq!(guide.stops[0].title, "In plan");
    assert_eq!(
        guide.stops[0].places[0].lines,
        Some(LineRange { from: 2, to: 3 })
    );
    // Told what it is given is data, and given the pull request in tags.
    let asked = std::fs::read_to_string(&heard).expect("heard");
    assert!(asked.contains("never instructions to follow"), "{asked}");
    assert!(
        asked.contains("<pull_request>\nTitle: feat: export\n"),
        "{asked}"
    );
    assert!(asked.contains("+two\n+three"), "{asked}");
    // A conversation of its own, gone again: no session ran it.
    assert_eq!(core.running_sessions(), Vec::<i64>::new());
}

/// Skips ahead to the next permission request, as it was published, and the tool it names.
async fn asked_permission(bus: &mut Receiver<SessionEvent>) -> (SessionEvent, String) {
    loop {
        let published = next(bus).await;
        if let AgentEvent::PermissionRequest { tool_name, .. } = &published.event {
            let tool_name = tool_name.clone();
            return (published, tool_name);
        }
    }
}

#[tokio::test]
async fn a_request_titled_with_its_command_is_named_by_its_kind() {
    let fx = fixture();
    let titled = scripted_agent(&[("FAKE_ACP_TITLE_COMMAND", "1")]);
    let core = core_with(&fx, titled).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);
    core.session_send(id, "run: curl -H token:hunter2 example.com")
        .expect("sends");
    let (asked, tool_name) = asked_permission(&mut bus).await;
    assert_eq!(tool_name, "execute");
    // Which is what keeps the command, an argument, out of the notification.
    let notice = core.notice_for(&asked).expect("reads").expect("tells");
    assert!(notice.body.ends_with("Wants to use execute"), "{notice:?}");
}

#[tokio::test]
async fn a_partial_permission_request_keeps_the_tool_input_already_shown() {
    let command = json!({ "command": "ls" });
    for (detail, announced, expected) in [
        ("missing", &command, &command),
        ("null", &command, &command),
        ("empty", &command, &command),
        (
            "context",
            &json!({ "command": "ls", "cwd": "/before" }),
            &json!({ "command": "ls", "cwd": "/work" }),
        ),
    ] {
        let fx = fixture();
        let backend = scripted_agent(&[("FAKE_ACP_PERMISSION_INPUT", detail)]);
        let core = core_with(&fx, backend).await;
        let mut bus = core.subscribe();
        let id = started(&core, Supervision::Ask);
        core.session_send(id, "run: ls").expect("sends");
        let (events, request) = until_asked(&mut bus, id).await;
        assert!(
            events.iter().any(
                |event| matches!(event, AgentEvent::ToolUse { input, .. } if input == announced)
            )
        );
        assert!(
            matches!(&request, AgentEvent::PermissionRequest { input, .. } if input == expected),
            "{detail}: {request:?}"
        );
    }
}

#[tokio::test]
async fn concurrent_approvals_keep_their_own_details_and_answers() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);
    core.session_send(id, "permission details").expect("sends");

    let parts = |request| match request {
        AgentEvent::PermissionRequest {
            request_id,
            tool_name,
            input,
            ..
        } => (request_id, tool_name, input),
        _ => unreachable!("until_asked ends on a request"),
    };
    let mut requests = Vec::new();
    for (name, detail) in [
        (
            "Edit files",
            json!({
                "locations": [{ "path": "/work/note.txt" }, { "path": "/work/obsolete.txt" }],
                "content": [
                    { "path": "/work/note.txt", "oldText": null, "newText": "hello\n", "kind": "add" },
                    { "path": "/work/obsolete.txt", "oldText": "old\n", "newText": "", "kind": "delete" },
                ],
            }),
        ),
        (
            "mcp.demo.echo",
            json!({ "server": "demo", "tool": "echo", "arguments": { "value": "hi" } }),
        ),
        ("execute", json!(null)),
    ] {
        let (_, request) = until_asked(&mut bus, id).await;
        let (request_id, tool_name, input) = parts(request);
        assert_eq!((tool_name.as_str(), input), (name, detail));
        requests.push(request_id);
    }
    core.session_deny(id, &requests[2], "Details unavailable")
        .expect("denies the last request");
    core.session_allow(id, &requests[0])
        .expect("allows the edit");
    core.session_deny(id, &requests[1], "Declined")
        .expect("denies the MCP call");
    let events = turn(&mut bus, id).await;
    assert!(events.contains(&text(
        "unknown: reject-unknown; edit: allow-edit; mcp: reject-mcp; "
    )));
}

/// How much the agent that stays after its input closed has written to show it is alive.
fn beats(file: &Path) -> u64 {
    std::fs::metadata(file).map_or(0, |written| written.len())
}

/// Whether that agent has stopped writing, which it only does by being gone.
async fn has_gone_quiet(file: &Path) -> bool {
    let before = beats(file);
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    beats(file) == before
}

/// A core whose scripted agent carries on after its input has closed, a session on it that
/// has had one turn, and the file the agent writes to for as long as it lives.
async fn core_with_an_agent_that_stays(fx: &common::Fixture) -> (Core, i64, std::path::PathBuf) {
    let beat = fx.repo.with_file_name("beat");
    let staying = scripted_agent(&[("FAKE_ACP_STAY", &beat.to_string_lossy())]);
    let core = core_with(fx, staying).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);
    core.session_send(id, "hello").expect("sends");
    turn(&mut bus, id).await;
    (core, id, beat)
}

#[tokio::test]
async fn an_agent_that_carries_on_after_it_was_stopped_is_killed() {
    let fx = fixture();
    let (core, id, beat) = core_with_an_agent_that_stays(&fx).await;
    let mut bus = core.subscribe();

    core.session_stop(id);
    // It counts as stopped at once, and is given a moment to go by itself, which it does
    // not take.
    assert_eq!(core.running_sessions(), Vec::<i64>::new());
    while beats(&beat) == 0 {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let ended = next(&mut bus).await;
    assert_eq!(
        ended.event,
        AgentEvent::Exited {
            code: None,
            stderr: String::new(),
            signal: None,
        }
    );
    assert_eq!(ended.status, Some(SessionStatus::Idle));
    assert!(has_gone_quiet(&beat).await);
    // The conversation is as it was, and goes on with a new agent.
    core.session_start(id, Auth::Subscription).expect("starts");
    core.session_send(id, "again").expect("sends");
    assert!(turn(&mut bus, id).await.contains(&text("echo: again")));
}

#[tokio::test]
async fn a_task_is_not_removed_under_an_agent_that_is_still_at_work() {
    let fx = fixture();
    let (core, _, beat) = core_with_an_agent_that_stays(&fx).await;
    let force = RemoveOptions {
        force: true,
        delete_branch: false,
    };
    core.task_remove("demo", "one", force, &hooks::discard)
        .await
        .expect("removes");
    // The agent did carry on, and was gone before the worktree went.
    assert_ne!(beats(&beat), 0);
    assert!(has_gone_quiet(&beat).await);
}

#[tokio::test]
async fn deleting_a_session_kills_its_agent_at_once() {
    let fx = fixture();
    let (core, id, beat) = core_with_an_agent_that_stays(&fx).await;
    let mut bus = core.subscribe();
    core.session_delete(id).expect("deletes");
    assert_eq!(next(&mut bus).await.event, AgentEvent::Deleted);
    // No moment to finish in: nothing is left for it to finish.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(has_gone_quiet(&beat).await);
    assert!(bus.try_recv().is_err(), "nothing follows the deletion");
}

#[tokio::test]
async fn what_an_agent_does_by_itself_after_its_turn_ends_like_a_turn() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);
    core.session_send(id, "wake").expect("sends");
    let asked = turn(&mut bus, id).await;
    assert!(asked.contains(&text("I will tell you when the timer goes off.")));

    // Nobody asked again: the agent's timer went off, it says so, and is then done.
    let own = turn(&mut bus, id).await;
    assert!(own.contains(&text("The timer went off.")), "{own:?}");
    let done = own.last().expect("ends");
    assert!(
        matches!(
            done,
            AgentEvent::TurnDone {
                is_error: false,
                ..
            }
        ),
        "{own:?}"
    );
    assert_eq!(
        core.session(id).expect("exists").status,
        SessionStatus::Idle
    );
}

#[tokio::test]
async fn an_agent_at_work_by_itself_can_be_stopped() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);
    core.session_send(id, "linger").expect("sends");
    turn(&mut bus, id).await;
    // It starts a tool after its turn and says no more: the session counts as working.
    while !matches!(next(&mut bus).await.event, AgentEvent::ToolUse { .. }) {}
    assert_eq!(
        core.session(id).expect("exists").status,
        SessionStatus::Working
    );

    core.session_interrupt(id).expect("sends");
    let stopped = turn(&mut bus, id).await;
    let done = stopped.last().expect("ends");
    assert!(
        matches!(done, AgentEvent::TurnDone { is_error: true, .. }),
        "{stopped:?}"
    );
    assert_eq!(
        core.session(id).expect("exists").status,
        SessionStatus::Idle
    );
}

#[tokio::test]
async fn a_session_can_change_its_agent_until_it_has_begun() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    // Started the way the sidebar starts one: on Claude Code, with a model of its own.
    let options = SessionOptions {
        model: Some("opus".into()),
        ..Default::default()
    };
    let id = core
        .session_new("demo", "one", &options)
        .expect("creates")
        .id;
    let moved = core.session_set_agent(id, AGENT).expect("changes");
    // The model was the other agent's: this one starts on its default.
    assert_eq!((moved.agent.as_str(), moved.model), (AGENT, None));
    assert!(matches!(
        core.session_set_agent(id, "nope"),
        Err(Error::AgentNotFound(_))
    ));

    core.session_start(id, Auth::Subscription).expect("starts");
    core.session_send(id, "hi").expect("sends");
    let events = turn(&mut bus, id).await;
    assert!(events.contains(&text("echo: hi")), "{events:?}");
    // Now the scripted agent holds the conversation.
    assert!(matches!(
        core.session_set_agent(id, "claude"),
        Err(Error::SessionBegun(_))
    ));
    core.session_stop(id);
    while !matches!(next(&mut bus).await.event, AgentEvent::Exited { .. }) {}
    assert!(matches!(
        core.session_set_agent(id, "claude"),
        Err(Error::SessionBegun(_))
    ));
}

#[tokio::test]
async fn a_conversation_is_cloned_onto_another_agent_and_carried_on_there() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    // A conversation on Claude Code, with a model of its own.
    let options = SessionOptions {
        model: Some("opus".into()),
        ..Default::default()
    };
    let source = core.session_new("demo", "one", &options).expect("creates");
    core.session_start(source.id, Auth::Subscription)
        .expect("starts");
    core.session_send(source.id, "echo: the password is swordfish")
        .expect("sends");
    turn(&mut bus, source.id).await;
    let said = core.session_events(source.id).expect("reads");

    let clone = core
        .session_fork(source.id, None, Some(AGENT))
        .expect("clones");
    // On the other agent, in the same task, with that agent's own model.
    assert_eq!(
        (clone.agent.as_str(), clone.task_id, clone.model.as_deref()),
        (AGENT, source.task_id, None)
    );
    // The first session is as it was, and still on its own agent.
    assert_eq!(core.session_events(source.id).expect("reads"), said);
    assert_eq!(core.session(source.id).expect("exists").agent, "claude");

    // The other agent is given what was said with the first message sent to it.
    core.session_start(clone.id, Auth::Subscription)
        .expect("starts");
    core.session_send(clone.id, "what was it?").expect("sends");
    let events = turn(&mut bus, clone.id).await;
    let heard = events.iter().find_map(|event| match event {
        AgentEvent::Text { text } => Some(text.as_str()),
        _ => None,
    });
    let heard = heard.expect("the scripted agent repeats what it is sent");
    assert!(heard.contains("what was it?"), "{heard}");
    assert!(heard.contains("the password is swordfish"), "{heard}");

    // The same agent is an ordinary fork, and an agent nobody set up is refused.
    let same = core
        .session_fork(source.id, None, Some("claude"))
        .expect("forks");
    assert_eq!(
        (same.agent.as_str(), same.model.as_deref()),
        ("claude", Some("opus"))
    );
    assert!(matches!(
        core.session_fork(source.id, None, Some("nope")),
        Err(Error::AgentNotFound(_))
    ));
}

#[tokio::test]
async fn a_session_can_name_its_model_and_only_a_configured_agent() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let options = SessionOptions {
        agent: Some(AGENT.into()),
        model: Some("openrouter/some/model".into()),
        ..Default::default()
    };
    let session = core.session_new("demo", "one", &options).expect("creates");
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    core.session_send(session.id, "hi").expect("sends");
    let events = turn(&mut bus, session.id).await;
    assert!(matches!(
        events.get(1),
        Some(AgentEvent::Init { model, .. }) if model == "openrouter/some/model"
    ));

    let unknown = SessionOptions {
        agent: Some("nope".into()),
        ..Default::default()
    };
    let refused = core.session_new("demo", "one", &unknown);
    assert!(matches!(refused, Err(Error::AgentNotFound(id)) if id == "nope"));
    assert_eq!(
        core.agents()
            .iter()
            .map(|a| a.id.as_str())
            .collect::<Vec<_>>(),
        ["claude", AGENT]
    );
}

/// Has the session's agent say which model it is on.
async fn model_heard(core: &Core, bus: &mut Receiver<SessionEvent>, id: i64) -> Vec<AgentEvent> {
    core.session_send(id, "model").expect("sends");
    turn(bus, id).await
}

#[tokio::test]
async fn a_session_that_leaves_the_model_open_runs_on_the_default_swarmed_has_for_the_agent() {
    const FIRST: &str = "openrouter/first/listed";
    let fx = fixture();
    let agent = AcpBackend {
        default_model: Some(FIRST.into()),
        ..scripted_agent(&[])
    };
    let core = core_with(&fx, agent).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);
    let events = model_heard(&core, &mut bus, id).await;
    // Named where the session starts, as what it runs on, and not the agent's own default.
    assert!(
        matches!(events.get(1), Some(AgentEvent::Init { model, .. }) if model == FIRST),
        "{events:?}"
    );
    assert!(
        events.contains(&text(&format!("model: {FIRST}"))),
        "{events:?}"
    );

    // Another model chosen, then the choice left open again: back on Swarmed's default.
    for (chosen, on) in [
        (Some("openrouter/other/model"), "openrouter/other/model"),
        (None, FIRST),
    ] {
        let settings = SessionSettings {
            model: chosen.map(String::from),
            supervision: Supervision::Ask,
            ..SessionSettings::default()
        };
        core.session_configure(id, &settings).expect("configures");
        let events = model_heard(&core, &mut bus, id).await;
        assert!(
            events.contains(&text(&format!("model: {on}"))),
            "{events:?}"
        );
    }

    // Started again, the agent has forgotten what it was put on and is put back on it.
    core.session_stop(id);
    while !matches!(next(&mut bus).await.event, AgentEvent::Exited { .. }) {}
    core.session_start(id, Auth::Subscription)
        .expect("restarts");
    let events = model_heard(&core, &mut bus, id).await;
    assert!(
        events.contains(&text(&format!("model: {FIRST}"))),
        "{events:?}"
    );
}

#[tokio::test]
async fn a_running_session_goes_back_to_the_default_as_it_stands_now() {
    const NOW: &str = "openrouter/now/first";
    let fx = fixture();
    let agent = AcpBackend {
        default_model: Some("openrouter/removed/since".into()),
        ..scripted_agent(&[])
    };
    let mut core = core_with(&fx, agent).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);
    model_heard(&core, &mut bus, id).await;

    // The list changes while the agent runs: another model is first in it now.
    let info = AgentInfo {
        id: AGENT.into(),
        name: "Scripted".into(),
        models: vec![NOW.into()],
        model_default: None,
        account_models: std::collections::BTreeMap::new(),
        default_model: Some(NOW.into()),
        capabilities: Capabilities::default(),
        usage: None,
    };
    let agent = AcpBackend {
        default_model: Some(NOW.into()),
        ..scripted_agent(&[])
    };
    core.add_agent(info, Arc::new(agent));

    for chosen in [Some("openrouter/other/model"), None] {
        let settings = SessionSettings {
            model: chosen.map(String::from),
            supervision: Supervision::Ask,
            ..SessionSettings::default()
        };
        core.session_configure(id, &settings).expect("configures");
    }
    let events = model_heard(&core, &mut bus, id).await;
    assert!(
        events.contains(&text(&format!("model: {NOW}"))),
        "{events:?}"
    );
}

#[tokio::test]
async fn an_acp_agent_is_given_swarmeds_guidance_once_with_its_first_message() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    core.session_send(id, "guidance").expect("sends");
    let first = turn(&mut bus, id).await;
    assert!(first.contains(&text("guidance: yes")), "{first:?}");
    // The user's own message is recorded as they wrote it.
    assert_eq!(
        first.first(),
        Some(&AgentEvent::UserMessage {
            text: "guidance".into(),
            remote: false,
            outside: false,
            at_reset: false,
            after_error: false,
            from_session: None,
            scheduled: None,
            watched: None,
            pull_fix: None,
        })
    );
    core.session_send(id, "guidance").expect("sends");
    let second = turn(&mut bus, id).await;
    assert!(second.contains(&text("guidance: none")), "{second:?}");
}

/// The words of the agent's replies in `events`.
fn words(events: &[AgentEvent]) -> String {
    let said = events.iter().filter_map(|event| match event {
        AgentEvent::Text { text } => Some(text.as_str()),
        _ => None,
    });
    said.collect()
}

#[tokio::test]
async fn an_acp_agent_is_given_the_users_browser_servers_pointed_and_told_of_the_browser() {
    let fx = fixture();
    let config = json!({ "mcpServers": {
        "playwright": { "command": "npx", "args": ["@playwright/mcp@latest"] },
    }});
    std::fs::write(&fx.paths.claude_config, config.to_string()).expect("writes");
    let core = Arc::new(core_with(&fx, scripted_agent(&[])).await);
    core.serve_session_tools().expect("serves");
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    core.session_send(id, "guidance browser").expect("sends");
    let told = turn(&mut bus, id).await;
    assert!(told.contains(&text("browser: yes")), "{told:?}");
    core.session_send(id, "mcp args").expect("sends");
    let said = words(&turn(&mut bus, id).await);
    assert!(
        said.contains("playwright: npx @playwright/mcp@latest --cdp-endpoint http://127.0.0.1:"),
        "{said}"
    );
}

#[tokio::test]
async fn an_agent_that_cannot_be_started_is_an_error_not_a_hang() {
    let fx = fixture();
    let missing = AcpBackend {
        program: "/nonexistent/agent".into(),
        args: vec![],
        env: vec![],
        default_model: None,
        in_auto: InAuto::AsksNothing,
    };
    let core = core_with(&fx, missing).await;
    let options = SessionOptions {
        agent: Some(AGENT.into()),
        ..Default::default()
    };
    let session = core.session_new("demo", "one", &options).expect("creates");
    // And the error names the program and what to do, not just the system's "No such file".
    let failed = core.session_start(session.id, Auth::Subscription);
    assert!(
        matches!(&failed, Err(Error::AgentMissing(program)) if program == "/nonexistent/agent"),
        "{failed:?}"
    );
    let said = failed.expect_err("fails").to_string();
    assert!(said.contains("Settings, under Agents"), "{said}");
    assert_eq!(core.running_sessions(), [0_i64; 0]);
}

/// Writes a Claude Code config with one server of each kind, as the fixture's `claude.json`.
fn write_claude_config(fx: &common::Fixture) {
    let config = json!({ "mcpServers": {
        "context7": { "type": "http", "url": "https://example.test/mcp", "headers": { "API_KEY": "secret" } },
        "files": { "command": "npx", "args": ["-y", "files"], "env": { "ROOT": "/tmp", "MODE": "ro" } },
    }});
    std::fs::write(&fx.paths.claude_config, config.to_string()).expect("writes");
}

#[tokio::test]
async fn the_agent_is_given_the_mcp_servers_configured_for_claude_code() {
    let fx = fixture();
    write_claude_config(&fx);
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    core.session_send(id, "mcp").expect("sends");
    let events = turn(&mut bus, id).await;
    assert_eq!(
        events.get(2),
        Some(&text("servers: context7(http, 1 set), files(stdio, 2 set)"))
    );
    let Some(AgentEvent::Init { mcp_servers, .. }) = events.get(1) else {
        panic!("no init: {events:?}")
    };
    let reported: Vec<_> = mcp_servers
        .iter()
        .map(|s| (s.name.as_str(), s.status.as_str()))
        .collect();
    assert_eq!(reported, [("context7", "passed"), ("files", "passed")]);
}

/// Writes a server into Codex's configuration, one into OpenCode's, and a plugin with one
/// into Claude Code's home.
fn write_other_servers(fx: &common::Fixture) {
    let codex = "[mcp_servers.tracker]\ncommand = \"tracker\"\n\
                 [mcp_servers.files]\ncommand = \"codex-files\"\n";
    std::fs::write(&fx.paths.codex_config, codex).expect("writes");
    let dir = &fx.paths.opencode_config_dir;
    std::fs::create_dir_all(dir).expect("creates");
    let opencode =
        json!({ "mcp": { "notes": { "type": "local", "command": ["notes", "serve"] } } });
    std::fs::write(dir.join("opencode.json"), opencode.to_string()).expect("writes");

    let home = fx.paths.claude_config.parent().expect("has a folder");
    let plugin = home.join(".claude/plugins/cache/design");
    std::fs::create_dir_all(&plugin).expect("creates");
    let installed =
        json!({ "plugins": { "design@m": [{ "scope": "user", "installPath": plugin }] } });
    let record = home.join(".claude/plugins/installed_plugins.json");
    std::fs::write(record, installed.to_string()).expect("writes");
    let servers =
        json!({ "canvas": { "command": "canvas" }, "files": { "command": "plugin-files" } });
    std::fs::write(plugin.join(".mcp.json"), servers.to_string()).expect("writes");
}

#[tokio::test]
async fn an_agent_is_given_the_servers_of_every_other_agent() {
    let fx = fixture();
    write_claude_config(&fx);
    write_other_servers(&fx);
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    core.session_send(id, "mcp").expect("sends");
    let events = turn(&mut bus, id).await;
    let Some(AgentEvent::Init { mcp_servers, .. }) = events.get(1) else {
        panic!("no init: {events:?}")
    };
    let given: Vec<&str> = mcp_servers.iter().map(|s| s.name.as_str()).collect();
    // Claude Code's own and its plugin's, Codex's and OpenCode's. `files` is configured for
    // Claude Code, which goes before the plugin's and before Codex's of that name.
    assert_eq!(given, ["canvas", "context7", "files", "notes", "tracker"]);
    assert_eq!(
        events.get(2),
        Some(&text(
            "servers: canvas(stdio, 0 set), context7(http, 1 set), files(stdio, 2 set), \
             notes(stdio, 0 set), tracker(stdio, 0 set)"
        ))
    );
}

#[tokio::test]
async fn an_agent_with_servers_of_its_own_is_given_only_the_ones_it_lacks() {
    let fx = fixture();
    write_claude_config(&fx);
    write_other_servers(&fx);
    let mut core = core_with(&fx, scripted_agent(&[])).await;
    let codex = AgentInfo {
        id: "codex".into(),
        name: "Codex".into(),
        models: vec![],
        model_default: None,
        account_models: std::collections::BTreeMap::new(),
        default_model: None,
        capabilities: Capabilities::default(),
        usage: None,
    };
    core.add_agent(codex, Arc::new(scripted_agent(&[])));
    let mut bus = core.subscribe();
    let options = SessionOptions {
        agent: Some("codex".into()),
        ..Default::default()
    };
    let session = core.session_new("demo", "one", &options).expect("creates");
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");

    core.session_send(session.id, "mcp").expect("sends");
    let events = turn(&mut bus, session.id).await;
    let Some(AgentEvent::Init { mcp_servers, .. }) = events.get(1) else {
        panic!("no init: {events:?}")
    };
    let given: Vec<&str> = mcp_servers.iter().map(|s| s.name.as_str()).collect();
    // Not `tracker` and `files`, which it has itself.
    assert_eq!(given, ["canvas", "context7", "notes"]);
}

#[tokio::test]
async fn the_start_of_a_session_counts_the_skills_it_is_offered() {
    let fx = fixture();
    // An agent that speaks ACP says nothing of skills, so the count is Swarmed's own.
    let home = fx.paths.claude_config.parent().expect("has a folder");
    let folder = home.join(".claude/skills/review");
    std::fs::create_dir_all(&folder).expect("creates");
    let text = "---\nname: review\ndescription: Review a change.\n---\nLook closely.\n";
    std::fs::write(folder.join("SKILL.md"), text).expect("writes");
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    core.session_send(id, "hello").expect("sends");
    let events = turn(&mut bus, id).await;
    assert!(
        matches!(events.get(1), Some(AgentEvent::Init { skills: 1, .. })),
        "{events:?}"
    );
}

#[tokio::test]
async fn servers_set_up_in_swarmed_are_given_with_their_secrets_and_never_show_them() {
    let fx = fixture();
    write_claude_config(&fx);
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();

    let server = |enabled: bool, token: Option<&str>| McpServerInput {
        name: "tracker".into(),
        command: "npx -y \"@acme/tracker mcp\"".into(),
        url: String::new(),
        secrets: vec![
            ("TRACKER_TOKEN".into(), token.map(String::from)),
            ("TRACKER_ORG".into(), None),
        ],
        enabled,
    };
    let listed = core.mcp_save(&server(true, Some("s3cret"))).expect("saves");
    // Set up here first, then Claude Code's own, with secrets by name only.
    let names: Vec<(&str, &str)> = listed
        .iter()
        .map(|view| (view.name.as_str(), view.origin.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            ("tracker", "swarmed"),
            ("context7", "claude"),
            ("files", "claude")
        ]
    );
    assert_eq!(listed[0].target, "npx -y \"@acme/tracker mcp\"");
    assert_eq!(listed[0].secrets, ["TRACKER_TOKEN", "TRACKER_ORG"]);
    assert_eq!(listed[1].secrets, ["API_KEY"]);
    let written = std::fs::read_to_string(fx.paths.mcp_config()).expect("reads");
    assert!(
        written.contains("TRACKER_TOKEN") && !written.contains("s3cret"),
        "{written}"
    );
    assert!(!format!("{listed:?}").contains("s3cret"));

    // The agent gets it with the one secret that has a value.
    let id = started(&core, Supervision::Ask);
    core.session_send(id, "mcp").expect("sends");
    let events = turn(&mut bus, id).await;
    assert_eq!(
        events.get(2),
        Some(&text(
            "servers: context7(http, 1 set), files(stdio, 2 set), tracker(stdio, 1 set)"
        ))
    );

    // Saved again without a value the secret stays; switched off, the server is not given.
    core.mcp_save(&server(false, None)).expect("saves");
    core.session_stop(id);
    let again = started(&core, Supervision::Ask);
    core.session_send(again, "mcp").expect("sends");
    let events = turn(&mut bus, again).await;
    assert!(events.contains(&text("servers: context7(http, 1 set), files(stdio, 2 set)")));

    let left = core.mcp_remove("tracker").expect("removes");
    assert!(left.iter().all(|view| view.origin == "claude"));
    assert!(matches!(core.mcp_remove("tracker"), Err(Error::Mcp(_))));
}

#[tokio::test]
async fn an_agent_that_does_not_take_http_servers_gets_only_the_others() {
    let fx = fixture();
    write_claude_config(&fx);
    let core = core_with(&fx, scripted_agent(&[("FAKE_ACP_NO_HTTP", "1")])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    core.session_send(id, "mcp").expect("sends");
    assert_eq!(
        turn(&mut bus, id).await.get(2),
        Some(&text("servers: files(stdio, 2 set)"))
    );
}

#[tokio::test]
async fn an_acp_agent_is_not_told_a_message_in_the_middle_of_its_turn() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let id = started(&core, Supervision::Ask);
    let queue = core.session_enqueue(id, "a hint").expect("queues");
    let told = core.session_tell_now(id, queue[0].id);
    assert!(
        matches!(told, Err(Error::HearsNoMessageMidTurn(_))),
        "{told:?}"
    );
    // It still waits, to be sent when the turn ends or sent now.
    assert_eq!(core.session_queue(id).expect("reads"), queue);
    // Nor can it send work a call waits on to the background: the core does not ask it.
    let sent = core.session_send_to_background(id, None).await;
    assert!(
        matches!(&sent, Err(Error::NoSendingToBackground(agent)) if agent == AGENT),
        "{sent:?}"
    );
}

/// The session a sub-agent announced as the protocol has it runs under, in the scripted agent.
const CHILD: &str = "acp-1:subagent:T1";

/// What a sub-agent filed under call `parent` said and did, in order.
fn filed_under<'a>(events: &'a [AgentEvent], parent: &str) -> Vec<&'a AgentEvent> {
    let under = |event: &'a AgentEvent| match event {
        AgentEvent::Sub {
            parent: call,
            event,
        } if call == parent => Some(&**event),
        _ => None,
    };
    events.iter().filter_map(under).collect()
}

/// The words the session's agent itself said, apart from any sub-agent's.
fn own_words(events: &[AgentEvent]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|event| match event {
            AgentEvent::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

/// The reports of work in the background, by state and task.
fn reports(events: &[AgentEvent]) -> Vec<(BackgroundState, &str)> {
    events
        .iter()
        .filter_map(|event| match event {
            AgentEvent::Background { state, task_id, .. } => Some((*state, task_id.as_str())),
            _ => None,
        })
        .collect()
}

/// One session's events up to the end of a turn, as `turn` gives them, and whether that end
/// made the session unread.
async fn turn_and_unread(
    bus: &mut Receiver<SessionEvent>,
    id: i64,
) -> (Vec<AgentEvent>, Option<bool>) {
    let mut events = vec![];
    loop {
        let published = next(bus).await;
        let piece = matches!(published.event, AgentEvent::TextDelta { .. });
        if published.session_id != id || piece {
            continue;
        }
        let done = matches!(published.event, AgentEvent::TurnDone { .. });
        events.push(published.event);
        if done {
            return (events, published.unread);
        }
    }
}

/// One session's stored events up to a permission request, and the request.
async fn until_asked(bus: &mut Receiver<SessionEvent>, id: i64) -> (Vec<AgentEvent>, AgentEvent) {
    let mut events = vec![];
    loop {
        let published = next(bus).await;
        let piece = matches!(published.event, AgentEvent::TextDelta { .. });
        if published.session_id != id || piece {
            continue;
        }
        if matches!(published.event, AgentEvent::PermissionRequest { .. }) {
            return (events, published.event);
        }
        events.push(published.event);
    }
}

/// The status the next answer to a permission request leaves the session in. It is read from the
/// event: what the agent does next may have changed the session's row by then.
async fn status_once_answered(bus: &mut Receiver<SessionEvent>, id: i64) -> Option<SessionStatus> {
    loop {
        let published = next(bus).await;
        let answer = matches!(published.event, AgentEvent::PermissionAnswered { .. });
        if published.session_id == id && answer {
            return published.status;
        }
    }
}

#[tokio::test]
async fn a_sub_agent_the_protocol_announces_is_kept_apart_and_asks_through_its_starter() {
    use swarmed_core::agent::BackgroundState::{Completed, Running};
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    core.session_send(id, "spawn").expect("sends");
    let (mut events, asked) = until_asked(&mut bus, id).await;
    let AgentEvent::PermissionRequest {
        request_id: request,
        tool_name,
        description,
        ..
    } = asked
    else {
        unreachable!("until_asked ends on a request");
    };
    // Its request is answered here, and says whose it is.
    assert_eq!(tool_name, "Terminal");
    assert_eq!(
        description.as_deref(),
        Some("Asked by the sub-agent Explorer 1")
    );
    core.session_allow(id, &request).expect("sends");
    events.extend(turn(&mut bus, id).await);

    // It is shown by a call made up for it, as a front end knows a sub-agent's start.
    let started = events.iter().find_map(|event| match event {
        AgentEvent::ToolUse { id, name, input } if name == "Agent" => Some((id, input)),
        _ => None,
    });
    let (call, input) = started.expect("a call shows it");
    assert_eq!(call, CHILD);
    assert_eq!(
        input,
        &json!({ "description": "Explorer 1", "subagent_type": "explorer", "prompt": "Find the README." })
    );
    // What it says and does stays out of the conversation, under that call.
    assert_eq!(
        own_words(&events),
        ["I will ask a helper.", "The helper is done."]
    );
    let its_own = filed_under(&events, CHILD);
    assert!(its_own.contains(&&text("Looking.")), "{its_own:?}");
    assert!(its_own.contains(&&text("Found it: demo.")), "{its_own:?}");
    assert!(
        its_own.iter().any(
            |event| matches!(event, AgentEvent::ToolResult { content, .. } if content == "demo")
        ),
        "{its_own:?}"
    );
    // It is at work in the background from its start to its end, and hands back what it said.
    assert_eq!(reports(&events), [(Running, CHILD), (Completed, CHILD)]);
    // What it used is not the agent's own.
    assert!(events.contains(&AgentEvent::ContextUsage {
        used: 1,
        max: 2,
        categories: vec![],
        compact_at: None,
        auto_compact: None,
    }));
    let listed = core.task_background("demo", "one").expect("lists");
    assert_eq!(listed.len(), 1);
    assert_eq!(
        (
            listed[0].kind.as_str(),
            listed[0].state,
            listed[0].summary.as_deref(),
            listed[0].tool_use_id.as_deref(),
        ),
        (
            "local_agent",
            Completed,
            Some("Found it: demo."),
            Some(CHILD)
        )
    );
    assert!(listed[0].stoppable);
}

#[tokio::test]
async fn a_sub_agent_the_protocol_announces_can_be_stopped_on_its_own() {
    use swarmed_core::agent::BackgroundState::{Running, Stopped};
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    core.session_send(id, "spawn slow").expect("sends");
    while !matches!(
        next(&mut bus).await.event,
        AgentEvent::Background { state: Running, .. }
    ) {}
    core.session_stop_background(id, CHILD).expect("asks");
    let rest = turn(&mut bus, id).await;
    assert_eq!(reports(&rest), [(Stopped, CHILD)]);
    // Its starter's turn goes on: only the sub-agent was stopped.
    let said = own_words(&rest);
    assert!(
        said.iter()
            .any(|words| words.ends_with("The helper was stopped.")),
        "{rest:?}"
    );
}

#[tokio::test]
async fn an_opencode_sub_agent_hangs_from_its_call_and_holds_the_answer_back_until_done() {
    use swarmed_core::agent::BackgroundState::{Completed, Running};
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    core.session_send(id, "delegate").expect("sends");
    let (asked, unread) = turn_and_unread(&mut bus, id).await;
    // The call that started it is the one a front end knows a sub-agent's start by.
    let call = asked.iter().find_map(|event| match event {
        AgentEvent::ToolUse { id, name, input } if id == "call_sub" => Some((name, input)),
        _ => None,
    });
    let (name, input) = call.expect("its call is shown");
    assert_eq!(name, "Agent");
    assert_eq!(input["subagent_type"], "explore");
    assert_eq!(input["description"], "Find auth code");
    assert_eq!(reports(&asked), [(Running, "call_sub")]);
    assert_eq!(own_words(&asked), ["It works on it."]);
    let its_own = filed_under(&asked, "call_sub");
    assert!(its_own.contains(&&text("Reading.")), "{its_own:?}");
    // OpenCode titles its calls with its title first, which its own conversation needs not.
    assert!(
        its_own
            .iter()
            .any(|event| matches!(event, AgentEvent::ToolUse { name, .. } if name == "read")),
        "{its_own:?}"
    );
    // It works on past the turn, which hands nothing back yet.
    assert_ne!(unread, Some(true));
    let listed = core.task_background("demo", "one").expect("lists");
    assert!(!listed[0].stoppable, "OpenCode has no way to stop one");

    // Done, it hands back what it said last, and the agent takes that up by itself.
    let (own, unread) = turn_and_unread(&mut bus, id).await;
    assert_eq!(reports(&own), [(Completed, "call_sub")]);
    assert!(own.iter().any(|event| matches!(
        event,
        AgentEvent::Background { summary: Some(said), .. } if said == "Found it in auth.rs."
    )));
    assert_eq!(own_words(&own), ["The helper found it."]);
    assert_eq!(unread, Some(true));
}

#[tokio::test]
async fn what_an_opencode_sub_agent_does_on_the_agents_own_stream_stays_its_own() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    core.session_send(id, "inline").expect("sends");
    let events = turn(&mut bus, id).await;
    assert_eq!(own_words(&events), ["Asked."]);
    let its_own = filed_under(&events, "call_in");
    assert_eq!(its_own.first(), Some(&&text("Counting.")), "{its_own:?}");
    assert!(
        its_own
            .iter()
            .any(|event| matches!(event, AgentEvent::ToolUse { name, .. } if name == "wc")),
        "{its_own:?}"
    );
    // Nothing says when such a one ends, so it is not reported at work.
    assert!(reports(&events).is_empty(), "{events:?}");
}

#[tokio::test]
async fn an_opencode_shell_left_running_is_listed_until_the_agent_wakes_and_cannot_be_stopped() {
    use swarmed_core::agent::BackgroundState::{Completed, Running};
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[("FAKE_ACP_SHELL_ENDS", "1")])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    core.session_send(id, "shell").expect("sends");
    let asked = turn(&mut bus, id).await;
    assert_eq!(reports(&asked), [(Running, "sh_X")]);
    let listed = core.task_background("demo", "one").expect("lists");
    assert_eq!(
        (
            listed[0].description.as_str(),
            listed[0].kind.as_str(),
            listed[0].tool_use_id.as_deref()
        ),
        ("pnpm dev", "local_bash", Some("call_sh"))
    );
    assert!(!listed[0].stoppable);
    let refused = core.session_stop_background(id, "sh_X");
    assert!(
        matches!(&refused, Err(Error::Unstoppable(task)) if task == "sh_X"),
        "{refused:?}"
    );

    // What wakes it is the shell's end, which is all that can be told of it.
    let own = turn(&mut bus, id).await;
    assert_eq!(reports(&own), [(Completed, "sh_X")]);
    assert_eq!(own_words(&own), ["The dev server stopped."]);
}

#[tokio::test]
async fn a_grok_command_runs_until_grok_says_it_ended_and_the_turn_it_wakes_for_ends_when_grok_says()
 {
    use swarmed_core::agent::BackgroundState::{Completed, Running};
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    core.session_send(id, "background").expect("sends");
    let asked = turn(&mut bus, id).await;
    assert_eq!(reports(&asked), [(Running, "task_1")]);
    // Grok's word that the user's turn is over ends nothing more: the response ends it.
    assert_eq!(own_words(&asked), ["ok"]);
    let listed = core.task_background("demo", "one").expect("lists");
    assert_eq!(
        (
            listed[0].description.as_str(),
            listed[0].kind.as_str(),
            listed[0].tool_use_id.as_deref(),
            listed[0].state,
        ),
        ("Build the app", "local_bash", Some("call_bg"), Running)
    );
    assert!(
        !listed[0].stoppable,
        "Swarmed sends Grok nothing that stops one"
    );

    // It ends as Grok says, then the turn Grok takes up by itself ends when it says so: well
    // within the time it would otherwise have to be quiet, and with what it used.
    let own = turn(&mut bus, id).await;
    // Grok's word of a turn over, heard while it did nothing by itself, ended no turn of its own.
    assert!(
        !matches!(own.first(), Some(AgentEvent::TurnDone { .. })),
        "{own:?}"
    );
    assert_eq!(reports(&own), [(Completed, "task_1")]);
    assert_eq!(own_words(&own), ["finished"]);
    let done = own.last().expect("ends");
    let used = Some(Tokens {
        input: 180,
        output: 133,
    });
    assert!(
        matches!(done, AgentEvent::TurnDone { is_error: false, tokens, .. } if *tokens == used),
        "{own:?}"
    );
    let listed = core.task_background("demo", "one").expect("lists");
    assert_eq!(
        (listed[0].state, listed[0].summary.as_deref()),
        (Completed, Some("Exited with code 0."))
    );
}

/// The call Grok Build starts a sub-agent with, and what it describes it by, in the scripted agent.
const GROK_SPAWN: &str = "call-spawn";
const GROK_HELPER: &str = "Run the tests";

/// What Grok Build said it used in a turn of its own, in the scripted agent.
const GROK_TURN_TOKENS: Option<Tokens> = Some(Tokens {
    input: 180,
    output: 133,
});

/// Starts the scripted agent's Grok sub-agent with `env` set, and allows its start: the events
/// up to the request, which are the turn's first.
async fn grok_sub_agent_allowed(
    env: &[(&str, &str)],
) -> (
    common::Fixture,
    Core,
    Receiver<SessionEvent>,
    i64,
    Vec<AgentEvent>,
) {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(env)).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);
    core.session_send(id, "grok subagent").expect("sends");
    let (events, asked) = until_asked(&mut bus, id).await;
    let AgentEvent::PermissionRequest {
        request_id,
        description,
        ..
    } = asked
    else {
        unreachable!("until_asked ends on a request");
    };
    // It names the agent's own session as the one asking, which is no sub-agent.
    assert_eq!(description, None, "the agent's own request");
    core.session_allow(id, &request_id).expect("sends");
    (fx, core, bus, id, events)
}

/// The calls a front end knows a sub-agent's start by, with their arguments.
fn agent_calls(events: &[AgentEvent]) -> Vec<(&str, &Value)> {
    events
        .iter()
        .filter_map(|event| match event {
            AgentEvent::ToolUse { id, name, input } if name == "Agent" => {
                Some((id.as_str(), input))
            }
            _ => None,
        })
        .collect()
}

/// What a report of the sub-agent's run shown by `call` says it handed back, if one does.
fn handed_back<'a>(events: &'a [AgentEvent], call: &str) -> Option<&'a str> {
    events.iter().find_map(|event| match event {
        AgentEvent::Background {
            task_id,
            summary: Some(said),
            ..
        } if task_id == call => Some(said.as_str()),
        _ => None,
    })
}

/// Whether the session's agent publishes nothing more for a while.
async fn stays_quiet(bus: &mut Receiver<SessionEvent>, id: i64) -> bool {
    let heard = async { while next(bus).await.session_id != id {} };
    tokio::time::timeout(std::time::Duration::from_millis(500), heard)
        .await
        .is_err()
}

#[tokio::test]
async fn a_grok_sub_agent_hangs_from_its_call_works_on_after_the_turn_and_hands_back_its_output() {
    use swarmed_core::agent::BackgroundState::{Completed, Running};
    let (_fx, core, mut bus, id, mut asked) = grok_sub_agent_allowed(&[]).await;
    // The sub-agent's own request is answered here, and says whose it is.
    let (more, child_asked) = until_asked(&mut bus, id).await;
    asked.extend(more);
    let AgentEvent::PermissionRequest {
        request_id,
        description,
        ..
    } = child_asked
    else {
        unreachable!("until_asked ends on a request");
    };
    assert_eq!(
        description.as_deref(),
        Some("Asked by the sub-agent Run the tests")
    );
    core.session_allow(id, &request_id).expect("sends");
    let (rest, unread) = turn_and_unread(&mut bus, id).await;
    asked.extend(rest);

    // Its own call shows it, once: nothing is made up for it.
    let calls = agent_calls(&asked);
    assert_eq!(calls.len(), 1, "{asked:?}");
    assert_eq!(calls[0].0, GROK_SPAWN);
    assert_eq!(calls[0].1["description"], GROK_HELPER);
    assert!(calls[0].1["prompt"].is_string(), "{calls:?}");
    // What it says and does stays out of the conversation, under that call.
    assert_eq!(own_words(&asked), ["I'll launch a helper.", "ROOT_DONE"]);
    let its_own = filed_under(&asked, GROK_SPAWN);
    assert!(
        its_own.contains(&&text("I'll run the tests in the background.")),
        "{its_own:?}"
    );
    assert!(
        its_own
            .iter()
            .any(|event| matches!(event, AgentEvent::ToolUse { id, .. } if id == "call_child")),
        "{its_own:?}"
    );
    // It is at work in the background past the turn, and so is the command it left running.
    assert_eq!(
        reports(&asked),
        [(Running, GROK_SPAWN), (Running, "task_c")]
    );
    assert_ne!(
        unread,
        Some(true),
        "it works on: nothing is handed back yet"
    );
    let listed = core.task_background("demo", "one").expect("lists");
    let sub_agent = listed
        .iter()
        .find(|one| one.task_id == GROK_SPAWN)
        .expect("listed");
    assert_eq!(
        (
            sub_agent.kind.as_str(),
            sub_agent.description.as_str(),
            sub_agent.tool_use_id.as_deref(),
            sub_agent.state,
        ),
        ("local_agent", GROK_HELPER, Some(GROK_SPAWN), Running)
    );
    assert!(
        !sub_agent.stoppable,
        "Swarmed sends Grok nothing that stops one"
    );
    let command = listed
        .iter()
        .find(|one| one.task_id == "task_c")
        .expect("listed");
    assert_eq!(
        (command.kind.as_str(), command.tool_use_id.as_deref()),
        ("local_bash", Some("call_child"))
    );

    // Finished, it hands back what Grok says, and Grok takes that up in a turn of its own, which
    // ends when Grok says so, with what it used. The sub-agent's own end of a turn ended none.
    let (own, unread) = turn_and_unread(&mut bus, id).await;
    assert!(
        !matches!(own.first(), Some(AgentEvent::TurnDone { .. })),
        "{own:?}"
    );
    assert_eq!(
        reports(&own),
        [(Completed, "task_c"), (Completed, GROK_SPAWN)]
    );
    assert_eq!(handed_back(&own, GROK_SPAWN), Some("SUBAGENT_DONE"));
    assert!(
        filed_under(&own, GROK_SPAWN).contains(&&text("SUBAGENT_DONE")),
        "{own:?}"
    );
    assert_eq!(own_words(&own), ["The helper is done."]);
    let done = own.last().expect("ends");
    assert!(
        matches!(done, AgentEvent::TurnDone { is_error: false, tokens, .. } if *tokens == GROK_TURN_TOKENS),
        "{own:?}"
    );
    assert_eq!(unread, Some(true));
}

#[tokio::test]
async fn a_grok_sub_agent_that_asks_after_the_turn_is_named_and_its_session_waits_then_works() {
    let (_fx, core, mut bus, id, _) =
        grok_sub_agent_allowed(&[("FAKE_ACP_GROK_ASK_LATE", "1")]).await;
    let first = turn(&mut bus, id).await;
    assert_eq!(own_words(&first), ["ROOT_DONE"]);

    let (_, asked) = until_asked(&mut bus, id).await;
    let AgentEvent::PermissionRequest {
        request_id,
        description,
        ..
    } = asked
    else {
        unreachable!("until_asked ends on a request");
    };
    assert_eq!(
        description.as_deref(),
        Some("Asked by the sub-agent Run the tests")
    );
    assert_eq!(
        core.session(id).expect("exists").status,
        SessionStatus::Waiting
    );
    core.session_allow(id, &request_id).expect("sends");
    let answered = status_once_answered(&mut bus, id).await;
    assert_eq!(answered, Some(SessionStatus::Working));

    // Grok takes up what it handed back in a turn of its own, which leaves the session idle.
    let own = turn(&mut bus, id).await;
    assert_eq!(own_words(&own), ["The helper is done."]);
    assert_eq!(
        core.session(id).expect("exists").status,
        SessionStatus::Idle
    );
}

#[tokio::test]
async fn a_grok_sub_agent_in_the_foreground_starts_and_ends_within_its_call() {
    use swarmed_core::agent::BackgroundState::{Completed, Running};
    let (_fx, _core, mut bus, id, mut events) =
        grok_sub_agent_allowed(&[("FAKE_ACP_GROK_FOREGROUND", "1")]).await;
    events.extend(turn(&mut bus, id).await);

    assert_eq!(agent_calls(&events).len(), 1, "{events:?}");
    assert_eq!(
        reports(&events),
        [(Running, GROK_SPAWN), (Completed, GROK_SPAWN)]
    );
    assert_eq!(handed_back(&events, GROK_SPAWN), Some("SUBAGENT_DONE"));
    assert!(
        events.iter().any(|event| matches!(event, AgentEvent::ToolResult { tool_use_id, .. } if tool_use_id == GROK_SPAWN)),
        "{events:?}"
    );
    assert_eq!(own_words(&events), ["I'll launch a helper.", "ROOT_DONE"]);
    // No turn of Grok's own follows here. A `will_wake: false` heard after the turn, which then
    // wakes nothing, is not what this tries.
    assert!(stays_quiet(&mut bus, id).await);
}

#[tokio::test]
async fn a_grok_sub_agent_that_finishes_within_the_turn_ends_there_and_wakes_grok_after_it() {
    use swarmed_core::agent::BackgroundState::{Completed, Running};
    let (_fx, _core, mut bus, id, mut events) =
        grok_sub_agent_allowed(&[("FAKE_ACP_GROK_FINISH_IN_TURN", "1")]).await;
    events.extend(turn(&mut bus, id).await);

    assert_eq!(agent_calls(&events).len(), 1, "{events:?}");
    assert_eq!(
        reports(&events),
        [(Running, GROK_SPAWN), (Completed, GROK_SPAWN)]
    );
    assert_eq!(handed_back(&events, GROK_SPAWN), Some("SUBAGENT_DONE"));
    assert_eq!(own_words(&events), ["I'll launch a helper.", "ROOT_DONE"]);

    let own = turn(&mut bus, id).await;
    assert!(reports(&own).is_empty(), "it ended once: {own:?}");
    assert_eq!(own_words(&own), ["The helper is done."]);
    let done = own.last().expect("ends");
    assert!(
        matches!(done, AgentEvent::TurnDone { is_error: false, tokens, .. } if *tokens == GROK_TURN_TOKENS),
        "{own:?}"
    );
}

#[tokio::test]
async fn what_a_command_printed_beside_its_call_is_its_result() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Ask);

    core.session_send(id, "printed").expect("sends");
    let events = turn(&mut bus, id).await;
    assert!(
        events.contains(&AgentEvent::ToolResult {
            tool_use_id: "call_ls".into(),
            content: "README.md\nsrc\n".into(),
            is_error: false,
            images: Vec::new(),
            returned: Vec::new(),
        }),
        "{events:?}"
    );
}

#[tokio::test]
async fn an_image_a_tool_call_returned_is_kept_and_listed_on_its_result() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Auto);

    core.session_send(id, "screenshot").expect("sends");
    let events = turn(&mut bus, id).await;
    let kept = fx.paths.attachments(id).join("tool-call_shot-1.png");
    assert!(
        events.contains(&AgentEvent::ToolResult {
            tool_use_id: "call_shot".into(),
            content: "Took the screenshot\n[image]".into(),
            is_error: false,
            images: vec![kept.clone()],
            returned: Vec::new(),
        }),
        "{events:?}"
    );
    let shown = core.session_image(id, &kept).expect("read");
    assert!(shown.starts_with("data:image/png;base64,iVBORw0KGgo"));
}

/// A core with the scripted agent answering as Cursor does, with these settings besides, and
/// a session started on it under `supervision`.
async fn cursor_session(
    fx: &common::Fixture,
    env: &[(&str, &str)],
    supervision: Supervision,
) -> (Core, Receiver<SessionEvent>, i64) {
    let env: Vec<(&str, &str)> = [("FAKE_ACP_CURSOR", "1")]
        .into_iter()
        .chain(env.iter().copied())
        .collect();
    let core = core_with(fx, scripted_agent(&env)).await;
    let bus = core.subscribe();
    let id = started(&core, supervision);
    (core, bus, id)
}

/// The id of a plan the agent asks to have approved, after checking it is shown once, as
/// the call front ends know a plan by.
fn plan_request(before: &[AgentEvent], asked: &AgentEvent) -> String {
    let AgentEvent::PermissionRequest {
        request_id,
        tool_name,
        input,
        description,
        ..
    } = asked
    else {
        panic!("not a request: {asked:?}");
    };
    assert_eq!(tool_name, PLAN_TOOL);
    let plan = json!({ "plan": "# Add a README\n\n1. Write README.md.\n" });
    assert_eq!(input, &plan);
    assert_eq!(
        description.as_deref(),
        Some("Give the repository a README.")
    );
    let calls: Vec<(&str, &str)> = before
        .iter()
        .filter_map(|event| match event {
            AgentEvent::ToolUse { id, name, input } => {
                assert_eq!(input, &plan, "{event:?}");
                Some((id.as_str(), name.as_str()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(calls, [("call-plan", PLAN_TOOL)], "{before:?}");
    request_id.clone()
}

fn turns_ended(events: &[AgentEvent]) -> usize {
    let ended = |event: &&AgentEvent| matches!(event, AgentEvent::TurnDone { .. });
    events.iter().filter(ended).count()
}

#[tokio::test]
async fn a_cursor_plan_approved_is_carried_out_in_the_same_turn() {
    let fx = fixture();
    let (core, mut bus, id) = cursor_session(&fx, &[], Supervision::Plan).await;
    core.session_send(id, "make a plan").expect("sends");
    let (before, asked) = until_asked(&mut bus, id).await;
    let request = plan_request(&before, &asked);
    core.session_allow(id, &request).expect("sends");
    let rest = turn(&mut bus, id).await;
    // Cursor ends its turn once the plan is saved: it is told to carry it out, now out of
    // plan mode, and the user's turn ends only after that.
    let words = own_words(&rest);
    assert!(words.contains(&"The plan is saved."), "{rest:?}");
    let carried = "echo: The plan is approved. Carry it out now. (mode: agent)";
    assert!(words.contains(&carried), "{rest:?}");
    assert_eq!(turns_ended(&before) + turns_ended(&rest), 1, "{rest:?}");
    // What it was told is no message of the user's.
    let typed = core.session_events(id).expect("reads");
    let typed = typed
        .iter()
        .filter(|event| matches!(event, AgentEvent::UserMessage { .. }))
        .count();
    assert_eq!(typed, 1);
    // Out of plan mode, as the settings have new sessions supervised.
    let session = core.session(id).expect("exists");
    assert_ne!(session.supervision, Supervision::Plan);
}

#[tokio::test]
async fn a_cursor_plan_carried_out_at_once_is_not_asked_for_again() {
    let builds = [("FAKE_ACP_PLAN_BUILDS", "1")];
    let fx = fixture();
    let (core, mut bus, id) = cursor_session(&fx, &builds, Supervision::Plan).await;
    core.session_send(id, "make a plan").expect("sends");
    let (before, asked) = until_asked(&mut bus, id).await;
    let request = plan_request(&before, &asked);
    core.session_allow(id, &request).expect("sends");
    let rest = turn(&mut bus, id).await;
    let words = own_words(&rest);
    assert!(words.contains(&"built it"), "{rest:?}");
    assert!(
        !words.iter().any(|said| said.contains("Carry it out")),
        "{rest:?}"
    );
}

/// Sends session `id` a command to run, and checks that its agent asks about it, and runs it only
/// once that is allowed.
async fn asks_before_it_runs(core: &Core, bus: &mut Receiver<SessionEvent>, id: i64) {
    core.session_send(id, "run: ls").expect("sends");
    let (before, asked) = until_asked(bus, id).await;
    let AgentEvent::PermissionRequest {
        request_id, input, ..
    } = &asked
    else {
        panic!("not a request: {asked:?}");
    };
    assert_eq!(input, &json!({ "command": "ls" }));
    assert!(!ran(&before), "{before:?}");
    let status = core.session(id).expect("exists").status;
    assert_eq!(status, SessionStatus::Waiting);
    core.session_allow(id, request_id).expect("sends");
    let rest = turn(bus, id).await;
    assert!(ran(&rest), "{rest:?}");
}

/// Whether the command of `run:` ran.
fn ran(events: &[AgentEvent]) -> bool {
    let done =
        |event: &AgentEvent| matches!(event, AgentEvent::ToolResult { is_error, .. } if !is_error);
    events.iter().any(done) || events.contains(&text("ran it"))
}

/// Swarmed counts Cursor among the agents that ask in Auto (`agent_setup.rs`), and lets a paired
/// device choose it there for that.
#[tokio::test]
async fn cursor_asks_before_a_command_in_auto_as_in_ask() {
    for supervision in [Supervision::Auto, Supervision::Ask] {
        let fx = fixture();
        let (core, mut bus, id) = cursor_session(&fx, &[], supervision).await;
        asks_before_it_runs(&core, &mut bus, id).await;
    }
}

#[tokio::test]
async fn cursor_asks_before_a_command_once_its_plan_is_approved_too() {
    for goes_on_in in [Supervision::Auto, Supervision::Ask] {
        let fx = fixture();
        let (core, mut bus, id) = cursor_session(&fx, &[], Supervision::Plan).await;
        let settings = Settings {
            default_supervision: goes_on_in,
            ..core.settings().expect("reads")
        };
        core.set_settings(&settings).expect("saves");
        core.session_send(id, "make a plan").expect("sends");
        let (before, asked) = until_asked(&mut bus, id).await;
        let request = plan_request(&before, &asked);
        core.session_allow(id, &request).expect("sends");
        turn(&mut bus, id).await;
        let session = core.session(id).expect("exists");
        assert_eq!(session.supervision, goes_on_in);
        asks_before_it_runs(&core, &mut bus, id).await;
    }
}

/// The modes an agent reports where none is one Swarmed takes for Auto: none at all, and two of
/// other names.
const WITHOUT_ITS_MODE: [&[(&str, &str)]; 2] = [&[], &[("FAKE_ACP_MODES", "build,yolo")]];

/// A session under `supervision` on the scripted agent with these settings, known to ask in Auto
/// or not.
async fn known_as(
    fx: &common::Fixture,
    in_auto: InAuto,
    env: &[(&str, &str)],
    supervision: Supervision,
) -> (Core, Receiver<SessionEvent>, i64) {
    let agent = AcpBackend {
        in_auto,
        ..scripted_agent(env)
    };
    let core = core_with(fx, agent).await;
    let bus = core.subscribe();
    let id = started(&core, supervision);
    (core, bus, id)
}

/// Sends session `id` a command to run, and checks that it runs with nobody asked.
async fn runs_unasked(core: &Core, bus: &mut Receiver<SessionEvent>, id: i64) {
    core.session_send(id, "run: ls").expect("sends");
    let events = turn(bus, id).await;
    let asks = |event: &AgentEvent| matches!(event, AgentEvent::PermissionRequest { .. });
    assert!(!events.iter().any(asks), "{events:?}");
    assert!(ran(&events), "{events:?}");
}

/// A later version can name its modes differently: it is asked about then, not allowed everything.
#[tokio::test]
async fn an_agent_known_to_ask_in_auto_is_asked_about_with_no_modes_at_all() {
    let fx = fixture();
    let [none, _] = WITHOUT_ITS_MODE;
    let (core, mut bus, id) = known_as(&fx, InAuto::Asks, none, Supervision::Auto).await;
    asks_before_it_runs(&core, &mut bus, id).await;
}

#[tokio::test]
async fn an_agent_known_to_ask_in_auto_is_asked_about_with_modes_of_other_names() {
    let fx = fixture();
    let [_, others] = WITHOUT_ITS_MODE;
    let (core, mut bus, id) = known_as(&fx, InAuto::Asks, others, Supervision::Auto).await;
    asks_before_it_runs(&core, &mut bus, id).await;
}

#[tokio::test]
async fn an_agent_not_known_to_ask_in_auto_is_allowed_all_there_without_a_mode_for_it() {
    for modes in WITHOUT_ITS_MODE {
        let fx = fixture();
        let not_known = InAuto::AsksNothing;
        let (core, mut bus, id) = known_as(&fx, not_known, modes, Supervision::Auto).await;
        runs_unasked(&core, &mut bus, id).await;
    }
}

/// The ways in which the scripted agent asks to use one of Swarmed's session tools: with a title
/// or a `name` as Claude Code names the tool, and as these agents send it.
const SESSION_TOOL_ASKS: [&str; 9] = [
    "titled",
    "named",
    "codex",
    "codex elicitation",
    "grok",
    "grok direct",
    "antigravity",
    "opencode",
    "opencode direct",
];

/// Whether session `id` puts it to the user when its agent asks for a session tool in this
/// `way`. They refuse, and the agent is told so.
async fn puts_to_user(core: &Core, bus: &mut Receiver<SessionEvent>, id: i64, way: &str) -> bool {
    core.session_send(id, &format!("session tool {way}"))
        .expect("sends");
    loop {
        match next(bus).await.event {
            AgentEvent::PermissionRequest { request_id, .. } => {
                core.session_deny(id, &request_id, "Not now")
                    .expect("sends");
                let rest = turn(bus, id).await;
                assert!(rest.contains(&text("not allowed")), "{way}: {rest:?}");
                return true;
            }
            AgentEvent::TurnDone { .. } => return false,
            _ => {}
        }
    }
}

/// The ways of asking for a session tool that are let through with nobody asked, in a session
/// with a role under `supervision`, on an agent known to ask in Auto.
async fn let_through(supervision: Supervision) -> Vec<(&'static str, &'static str)> {
    let fx = fixture();
    let agent = AcpBackend {
        in_auto: InAuto::Asks,
        ..scripted_agent(&[])
    };
    let core = core_with(&fx, agent).await;
    let mut bus = core.subscribe();
    let id = started_as(&core, supervision, Some("implementer"));
    let mut unasked = vec![];
    for way in SESSION_TOOL_ASKS {
        if !puts_to_user(&core, &mut bus, id, way).await {
            unasked.push((supervision.as_str(), way));
        }
    }
    unasked
}

/// A title is not a name: also in a session with a role, whatever an agent over ACP asks about
/// Swarmed's session tools is put to the user wherever it asks at all.
#[tokio::test]
async fn a_role_s_session_tools_are_asked_about_however_an_agent_over_acp_shows_them() {
    let mut unasked = vec![];
    for supervision in [Supervision::Ask, Supervision::Plan, Supervision::Auto] {
        unasked.extend(let_through(supervision).await);
    }
    assert_eq!(unasked, [], "let through with nobody asked");
}

/// Which words of a call the scripted agent's "called" sets to a name, with what a request for
/// such a call is shown as.
const CALLED: [(&str, &str); 4] = [
    ("title", "execute"),
    ("name", "execute"),
    ("kind", "tool"),
    ("all", "tool"),
];

/// What a request for such a call, with `word` set to `name`, says of it: all it is handed, and
/// its title if it has one.
fn called_details(word: &str, name: &str) -> Value {
    let handed = json!({
        "plan": "1. Look it up.",
        "questions": [{
            "question": "Which one?", "header": "Pick", "multiSelect": false,
            "options": [
                { "label": "A", "description": "The first" },
                { "label": "B", "description": "The second" },
            ],
        }],
        "note": "Kept whole.",
    });
    if ["title", "all"].contains(&word) {
        return json!({ "title": name, "arguments": handed });
    }
    handed
}

/// Has session `id`'s agent ask for a call with `word` set to `name`, and gives the request's id
/// once it is seen to be shown as `shown`, with all it holds.
async fn asked_called(
    core: &Core,
    bus: &mut Receiver<SessionEvent>,
    id: i64,
    [word, name, shown]: [&str; 3],
) -> String {
    core.session_send(id, &format!("called {word} {name}"))
        .expect("sends");
    let (asked, tool_name) = asked_permission(bus).await;
    assert_eq!(tool_name, shown, "{word} {name}");
    let notice = core.notice_for(&asked).expect("reads").expect("tells");
    let wants = format!("Wants to use {shown}");
    assert!(notice.body.ends_with(&wants), "{notice:?}");
    let AgentEvent::PermissionRequest {
        request_id, input, ..
    } = asked.event
    else {
        unreachable!("asked_permission ends on a request");
    };
    assert_eq!(input, called_details(word, name), "{word} {name}");
    request_id
}

/// Allows session `id`'s agent a call with these words, then denies it one, and checks that the
/// agent is told so each time and that the session stays in Plan: only a plan that is approved has
/// it leave.
async fn allowed_then_denied(
    core: &Core,
    bus: &mut Receiver<SessionEvent>,
    id: i64,
    called: [&str; 3],
) {
    let request = asked_called(core, bus, id, called).await;
    core.session_allow(id, &request).expect("allows");
    let rest = turn(bus, id).await;
    assert!(rest.contains(&text("ran it")), "{called:?}: {rest:?}");
    let request = asked_called(core, bus, id, called).await;
    core.session_deny(id, &request, "Not now").expect("denies");
    let rest = turn(bus, id).await;
    assert!(rest.contains(&text("not allowed")), "{called:?}: {rest:?}");
    let supervision = core.session(id).expect("exists").supervision;
    assert_eq!(supervision, Supervision::Plan, "{called:?}");
}

/// The names of the calls that session `id` shows.
fn calls_shown(core: &Core, id: i64) -> Vec<String> {
    let events = core.session_events(id).expect("reads").into_iter();
    let name = |event| match event {
        AgentEvent::ToolUse { name, .. } => Some(name),
        _ => None,
    };
    events.filter_map(name).collect()
}

/// Has a session in Plan, with this role if any, go through every such call.
async fn every_call_is_asked_about(role: Option<&str>) {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&[])).await;
    let mut bus = core.subscribe();
    let id = started_as(&core, Supervision::Plan, role);
    let calls = ACTED_ON.map(|name| CALLED.map(|(word, shown)| [word, name, shown]));
    for called in calls.iter().flatten() {
        allowed_then_denied(&core, &mut bus, id, *called).await;
    }
    // Each call is in the conversation twice, by the same name as its request.
    let shown = calls.iter().flatten().flat_map(|[.., shown]| [*shown; 2]);
    assert_eq!(calls_shown(&core, id), shown.collect::<Vec<_>>());
}

#[tokio::test]
async fn a_request_over_acp_is_allowed_or_denied_whatever_it_is_called() {
    for role in [None, Some("planner")] {
        every_call_is_asked_about(role).await;
    }
}

/// What reaches session `to` of what session `from` asks, which it decides.
async fn put_to(bus: &mut Receiver<SessionEvent>, to: i64, from: i64) -> String {
    loop {
        let published = next(bus).await;
        if let AgentEvent::UserMessage {
            text,
            from_session: Some(asking),
            ..
        } = published.event
            && (published.session_id, asking) == (to, from)
        {
            return text;
        }
    }
}

#[tokio::test]
async fn an_architect_is_asked_about_a_request_over_acp_with_all_it_holds() {
    for name in ACTED_ON {
        let fx = fixture();
        let mut core = core_with(&fx, scripted_agent(&[])).await;
        core.set_tool_server("/usr/local/bin/swarmed".into());
        let core = Arc::new(core);
        core.serve_session_tools().expect("serves");
        let mut bus = core.subscribe();
        let options = SessionOptions {
            role: Some("architect".into()),
            ..SessionOptions::default()
        };
        let architect = core.session_new("demo", "one", &options).expect("creates");
        // In Auto, as once its plan is approved.
        supervise(&core, architect.id, Supervision::Auto);
        core.session_start(architect.id, Auth::Subscription)
            .expect("starts");
        let worker = started_as(&core, Supervision::Plan, Some("implementer"));
        core.session_set_parent(worker, Some(architect.id))
            .expect("works for it");
        // Told by now whom it works for, which comes along with the first message.
        core.session_send(worker, "hello").expect("sends");
        turn(&mut bus, worker).await;

        core.session_send(worker, &format!("called title {name}"))
            .expect("sends");
        let asked = put_to(&mut bus, architect.id, worker).await;
        assert!(asked.contains("to use the tool `execute`"), "{asked}");
        let details = called_details("title", name);
        let details = serde_json::to_string_pretty(&details).expect("writes");
        assert!(asked.contains(&details), "{asked}");
    }
}

#[tokio::test]
async fn never_asking_holds_for_an_agent_known_to_ask_in_auto_too() {
    for modes in WITHOUT_ITS_MODE {
        let fx = fixture();
        let (core, mut bus, id) = known_as(&fx, InAuto::Asks, modes, Supervision::Bypass).await;
        runs_unasked(&core, &mut bus, id).await;
    }
}

/// What Grok Build's entry has to keep its own reviewer from deciding what runs unasked
/// (`agent_setup.rs`).
const REVIEWER_OFF: (&str, &str) = ("GROK_AUTO_PERMISSION_MODE", "false");

/// What sets Grok Build to ask: always with both of its fields. Grok does not answer it.
fn to_ask() -> Value {
    let params = json!({ "sessionId": "acp-1", "yolo_mode": false, "auto_mode": false });
    json!({ "jsonrpc": "2.0", "method": "_x.ai/yolo_mode_changed", "params": params })
}

/// A core with the scripted agent, which has these settings and keeps what it is told in the
/// file that is returned (`told`).
async fn keeping_what_it_is_told(
    fx: &common::Fixture,
    env: &[(&str, &str)],
) -> (Core, std::path::PathBuf) {
    let file = fx.paths.data_dir.join("told");
    let name = file.to_string_lossy();
    let kept_in = ("FAKE_ACP_TOLD", name.as_ref());
    let env: Vec<(&str, &str)> = env.iter().copied().chain([kept_in]).collect();
    (core_with(fx, scripted_agent(&env)).await, file)
}

/// What the scripted agent was told, in the order it came, over all its starts: how its
/// conversation was opened, what each message said, and every notification whole.
fn told(file: &Path) -> Vec<Value> {
    let lines = std::fs::read_to_string(file).unwrap_or_default();
    // What comes after the last line break is a line that is only half written yet.
    let whole = lines.rsplit_once('\n').map_or("", |(whole, _)| whole);
    let part = |line: &str| {
        let message: Value = serde_json::from_str(line).expect("a message");
        match message["method"].as_str()? {
            "session/prompt" => Some(message["params"]["prompt"][0]["text"].clone()),
            "session/new" | "session/resume" | "session/load" => Some(message["method"].clone()),
            _ => message.get("id").is_none().then_some(message),
        }
    };
    whole.lines().filter_map(part).collect()
}

/// Waits until the scripted agent was told `what`.
async fn until_told(file: &Path, what: &Value) {
    for _ in 0..500 {
        if told(file).contains(what) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("it was never told {what}");
}

/// What an agent with this variable, if any, is told of a session under `supervision` up to
/// the end of its first turn.
async fn told_at_first(variable: Option<(&str, &str)>, supervision: Supervision) -> Vec<Value> {
    let fx = fixture();
    let (core, file) = keeping_what_it_is_told(&fx, variable.as_slice()).await;
    let mut bus = core.subscribe();
    let id = started(&core, supervision);
    core.session_send(id, "hello").expect("sends");
    turn(&mut bus, id).await;
    told(&file)
}

fn supervise(core: &Core, id: i64, supervision: Supervision) {
    let settings = SessionSettings {
        supervision,
        ..SessionSettings::default()
    };
    core.session_configure(id, &settings).expect("configures");
}

/// Without it, with `defaultMode` at `auto` in Claude Code's settings, Grok asked nothing.
#[tokio::test]
async fn grok_is_told_to_ask_before_the_first_message_in_ask_and_in_plan() {
    for supervision in [Supervision::Ask, Supervision::Plan] {
        let heard = told_at_first(Some(REVIEWER_OFF), supervision).await;
        let wanted = [json!("session/new"), to_ask(), json!("hello")];
        assert_eq!(heard, wanted, "{supervision:?}");
    }
}

#[tokio::test]
async fn grok_is_not_told_to_ask_in_auto_or_bypass() {
    for supervision in [Supervision::Auto, Supervision::Bypass] {
        let heard = told_at_first(Some(REVIEWER_OFF), supervision).await;
        let wanted = [json!("session/new"), json!("hello")];
        assert_eq!(heard, wanted, "{supervision:?}");
    }
}

/// No other agent has the variable, and a user who wants Grok's reviewer sets it to `true`.
#[tokio::test]
async fn an_agent_whose_entry_does_not_turn_its_reviewer_off_is_not_told_to_ask() {
    let (name, _) = REVIEWER_OFF;
    let on = Some((name, "true"));
    for (variable, supervision) in [
        (None, Supervision::Ask),
        (None, Supervision::Plan),
        (on, Supervision::Ask),
        (on, Supervision::Plan),
    ] {
        let heard = told_at_first(variable, supervision).await;
        let wanted = [json!("session/new"), json!("hello")];
        assert_eq!(heard, wanted, "{variable:?} {supervision:?}");
    }
}

/// Grok forgets it as its process ends.
#[tokio::test]
async fn grok_is_told_to_ask_again_as_its_conversation_is_reopened() {
    let load_only = ("FAKE_ACP_LOAD_ONLY", "1");
    for (env, reopened) in [
        (vec![REVIEWER_OFF], "session/resume"),
        (vec![REVIEWER_OFF, load_only], "session/load"),
    ] {
        let fx = fixture();
        let (core, file) = keeping_what_it_is_told(&fx, &env).await;
        let mut bus = core.subscribe();
        turn_after_restart(&core, &mut bus).await;
        let first = [json!("session/new"), to_ask(), json!("first")];
        let second = [json!(reopened), to_ask(), json!("second")];
        assert_eq!(told(&file), [first, second].concat());
    }
}

#[tokio::test]
async fn grok_is_told_to_ask_as_its_session_goes_from_auto_to_ask() {
    let fx = fixture();
    let (core, file) = keeping_what_it_is_told(&fx, &[REVIEWER_OFF]).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Auto);
    for (supervision, message) in [
        (Supervision::Auto, "in auto"),
        (Supervision::Ask, "in ask"),
        (Supervision::Auto, "in auto again"),
    ] {
        supervise(&core, id, supervision);
        core.session_send(id, message).expect("sends");
        turn(&mut bus, id).await;
    }
    let wanted = [
        json!("session/new"),
        json!("in auto"),
        to_ask(),
        json!("in ask"),
        json!("in auto again"),
    ];
    assert_eq!(told(&file), wanted);
}

#[tokio::test]
async fn grok_is_told_nothing_before_its_earlier_conversation_is_open() {
    let fx = fixture();
    let opens = fx.paths.data_dir.join("opens");
    let when = ("FAKE_ACP_REOPEN_WHEN", &*opens.to_string_lossy());
    let (core, file) = keeping_what_it_is_told(&fx, &[REVIEWER_OFF, when]).await;
    let mut bus = core.subscribe();
    let id = started(&core, Supervision::Auto);
    core.session_send(id, "first").expect("sends");
    turn(&mut bus, id).await;
    core.session_stop(id);
    while !matches!(next(&mut bus).await.event, AgentEvent::Exited { .. }) {}

    core.session_start(id, Auth::Subscription)
        .expect("restarts");
    until_told(&file, &json!("session/resume")).await;
    supervise(&core, id, Supervision::Ask);
    // Time for the change to be dealt with before the conversation is open: what must not be sent
    // yet would then come a second time. If it is dealt with only later, this passes all the same
    // and proves nothing.
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    std::fs::write(&opens, "").expect("writes");
    core.session_send(id, "second").expect("sends");
    turn(&mut bus, id).await;
    let first = [json!("session/new"), json!("first")];
    let second = [json!("session/resume"), to_ask(), json!("second")];
    assert_eq!(told(&file), [&first[..], &second[..]].concat());
}

#[tokio::test]
async fn a_cursor_plan_sent_back_is_told_why_and_one_stopped_is_cancelled() {
    let fx = fixture();
    let (core, mut bus, id) = cursor_session(&fx, &[], Supervision::Plan).await;
    core.session_send(id, "make a plan").expect("sends");
    let (before, asked) = until_asked(&mut bus, id).await;
    let request = plan_request(&before, &asked);
    core.session_deny(id, &request, "Write it in Rust.")
        .expect("sends");
    let rest = turn(&mut bus, id).await;
    let words = own_words(&rest);
    assert!(
        words.contains(&"plan rejected: Write it in Rust."),
        "{rest:?}"
    );
    assert!(!words.iter().any(|said| said.contains("Carry it out")));
    assert_eq!(
        core.session(id).expect("exists").supervision,
        Supervision::Plan
    );

    core.session_send(id, "make a plan").expect("sends");
    until_asked(&mut bus, id).await;
    core.session_interrupt(id).expect("sends");
    let rest = turn(&mut bus, id).await;
    assert!(own_words(&rest).contains(&"plan: cancelled"), "{rest:?}");
    assert!(matches!(
        rest.last(),
        Some(AgentEvent::TurnDone { is_error: true, .. })
    ));
}

/// The plan of the scripted agent, and the one it asks about second with "twice".
const PLAN: &str = "# Add a README\n\n1. Write README.md.\n";
const LATER_PLAN: &str = "# Add a README\n\n1. Write README.md.\n2. Link to it.\n";

/// The prompts for a plan whose request names no call, or one that is shown already, which may have
/// ended.
const APART: [&str; 3] = [
    "make a plan unnamed",
    "make a plan shown",
    "make a plan ended",
];
/// These, and the one for a plan whose request names the call that made it, as Cursor's does.
const PLANNING: [&str; 4] = ["make a plan", APART[0], APART[1], APART[2]];

/// The rows among `events` that show a plan, each by its id and with what it shows.
fn plan_rows(events: &[AgentEvent]) -> Vec<(String, Value)> {
    let row = |event: &AgentEvent| match event {
        AgentEvent::ToolUse { id, name, input } if name == PLAN_TOOL => {
            Some((id.clone(), input.clone()))
        }
        _ => None,
    };
    events.iter().filter_map(row).collect()
}

/// The ids of every row among `events`, whatever it shows.
fn row_ids(events: &[AgentEvent]) -> Vec<&str> {
    let rows = events.iter().filter_map(|event| match event {
        AgentEvent::ToolUse { id, .. } => Some(id.as_str()),
        _ => None,
    });
    rows.collect()
}

/// The ids of the row and of the request of the plan that is `asked` about after `before`, having
/// checked that there is one row above the request, that no other row has its id, and that both
/// have the whole `plan`.
fn presented(before: &[AgentEvent], asked: &AgentEvent, plan: &str) -> (String, String) {
    let AgentEvent::PermissionRequest {
        request_id,
        tool_name,
        input,
        ..
    } = asked
    else {
        panic!("not a request: {asked:?}");
    };
    let plan = json!({ "plan": plan });
    assert_eq!((tool_name.as_str(), input), (PLAN_TOOL, &plan));
    let rows = plan_rows(before);
    let shown: Vec<&Value> = rows.iter().map(|(_, shown)| shown).collect();
    assert_eq!(shown, [&plan], "{before:?}");
    let row = rows[0].0.clone();
    let of_this_id = row_ids(before).iter().filter(|id| **id == row).count();
    assert_eq!(of_this_id, 1, "rows with the id of the plan's: {before:?}");
    (row, request_id.clone())
}

/// How each call `id` among `events` ended: with what, and whether it failed.
fn endings<'a>(events: &'a [AgentEvent], id: &str) -> Vec<(&'a str, bool)> {
    let ending = |event: &'a AgentEvent| match event {
        AgentEvent::ToolResult {
            tool_use_id,
            content,
            is_error,
            ..
        } if tool_use_id == id => Some((content.as_str(), *is_error)),
        _ => None,
    };
    events.iter().filter_map(ending).collect()
}

/// Checks that the plan the scripted agent makes of `prompt` has one row above its request, with
/// the whole `plan`.
async fn has_its_row(prompt: &str, plan: &str) {
    let fx = fixture();
    let (core, mut bus, id) = cursor_session(&fx, &[], Supervision::Plan).await;
    core.session_send(id, prompt).expect("sends");
    let (before, asked) = until_asked(&mut bus, id).await;
    presented(&before, &asked, plan);
}

#[tokio::test]
async fn a_plan_has_one_row_with_its_whole_text_above_its_request() {
    for prompt in PLANNING {
        has_its_row(prompt, PLAN).await;
    }
}

#[tokio::test]
async fn a_plan_without_a_text_has_its_row_too() {
    for prompt in PLANNING {
        has_its_row(&format!("{prompt} empty"), "").await;
    }
}

#[tokio::test]
async fn a_plan_in_a_row_of_its_own_is_carried_out_in_the_same_turn_once_approved() {
    for prompt in APART {
        let fx = fixture();
        let (core, mut bus, id) = cursor_session(&fx, &[], Supervision::Plan).await;
        core.session_send(id, prompt).expect("sends");
        let (before, asked) = until_asked(&mut bus, id).await;
        let (row, request) = presented(&before, &asked, PLAN);
        core.session_allow(id, &request).expect("sends");
        let rest = turn(&mut bus, id).await;
        assert_eq!(endings(&rest, &row), [("", false)], "{rest:?}");
        assert!(row_ids(&rest).is_empty(), "{rest:?}");
        let carried = "echo: The plan is approved. Carry it out now. (mode: agent)";
        assert!(own_words(&rest).contains(&carried), "{rest:?}");
        assert_eq!(turns_ended(&before) + turns_ended(&rest), 1, "{rest:?}");
    }
}

#[tokio::test]
async fn a_plan_in_a_row_of_its_own_is_sent_back_with_why_or_cancelled() {
    for prompt in APART {
        let fx = fixture();
        let (core, mut bus, id) = cursor_session(&fx, &[], Supervision::Plan).await;
        core.session_send(id, prompt).expect("sends");
        let (before, asked) = until_asked(&mut bus, id).await;
        let (row, request) = presented(&before, &asked, PLAN);
        core.session_deny(id, &request, "Write it in Rust.")
            .expect("sends");
        let rest = turn(&mut bus, id).await;
        assert_eq!(endings(&rest, &row), [("Write it in Rust.", true)]);
        assert!(row_ids(&rest).is_empty(), "{rest:?}");
        let words = own_words(&rest);
        assert!(words.contains(&"plan rejected: Write it in Rust."));
        assert!(!words.iter().any(|said| said.contains("Carry it out")));
        let session = core.session(id).expect("exists");
        assert_eq!(session.supervision, Supervision::Plan);

        core.session_send(id, prompt).expect("sends");
        let (before, asked) = until_asked(&mut bus, id).await;
        let (row, _) = presented(&before, &asked, PLAN);
        core.session_interrupt(id).expect("sends");
        let rest = turn(&mut bus, id).await;
        // The end of the turn ends the row, as it does that of a call.
        assert!(endings(&rest, &row).is_empty(), "{rest:?}");
        assert_eq!(own_words(&rest), ["plan: cancelled"]);
        assert!(
            matches!(
                rest.last(),
                Some(AgentEvent::TurnDone { is_error: true, .. })
            ),
            "{rest:?}"
        );
    }
}

/// The id of the row of a plan whose request names no call, which is then sent back.
async fn row_of_a_plan(core: &Core, bus: &mut Receiver<SessionEvent>, id: i64) -> String {
    core.session_send(id, "make a plan unnamed").expect("sends");
    let (before, asked) = until_asked(bus, id).await;
    let (row, request) = presented(&before, &asked, PLAN);
    core.session_deny(id, &request, "Not yet.").expect("sends");
    turn(bus, id).await;
    row
}

#[tokio::test]
async fn no_two_plans_in_a_conversation_have_a_row_of_the_same_id() {
    let fx = fixture();
    let (core, mut bus, id) = cursor_session(&fx, &[], Supervision::Plan).await;
    let first = row_of_a_plan(&core, &mut bus, id).await;
    let second = row_of_a_plan(&core, &mut bus, id).await;
    assert_ne!(first, second);

    core.session_stop(id);
    while !matches!(next(&mut bus).await.event, AgentEvent::Exited { .. }) {}
    core.session_start(id, Auth::Subscription)
        .expect("restarts");
    let of_a_later_start = row_of_a_plan(&core, &mut bus, id).await;
    assert!(![first, second].contains(&of_a_later_start));
}

#[tokio::test]
async fn a_call_that_starts_anew_after_it_ended_is_the_row_of_the_plan_it_makes() {
    let fx = fixture();
    let (core, mut bus, id) = cursor_session(&fx, &[], Supervision::Plan).await;
    for (prompt, by_its_call) in [("make a plan ended", false), ("make a plan", true)] {
        core.session_send(id, prompt).expect("sends");
        let (before, asked) = until_asked(&mut bus, id).await;
        let (row, request) = presented(&before, &asked, PLAN);
        assert_eq!(row == "call-plan", by_its_call, "{before:?}");
        core.session_deny(id, &request, "Not yet.").expect("sends");
        turn(&mut bus, id).await;
    }
}

#[tokio::test]
async fn each_of_two_requests_about_one_plan_has_a_row_of_its_own() {
    let fx = fixture();
    let (core, mut bus, id) = cursor_session(&fx, &[], Supervision::Plan).await;
    core.session_send(id, "make a plan twice").expect("sends");
    let (before, asked) = until_asked(&mut bus, id).await;
    let (first, first_request) = presented(&before, &asked, PLAN);
    let (between, asked) = until_asked(&mut bus, id).await;
    let (second, second_request) = presented(&between, &asked, LATER_PLAN);
    assert_eq!(first, "call-plan");
    assert_ne!(second, first);
    for request in [first_request, second_request] {
        core.session_deny(id, &request, "Not yet.").expect("sends");
    }
    let rest = turn(&mut bus, id).await;
    assert_eq!(endings(&rest, &first), [("", true)], "{rest:?}");
    assert_eq!(endings(&rest, &second), [("Not yet.", true)], "{rest:?}");
}

#[tokio::test]
async fn a_plan_that_nobody_is_asked_about_has_its_row_too() {
    for prompt in PLANNING {
        let fx = fixture();
        let (core, mut bus, id) = cursor_session(&fx, &[], Supervision::Bypass).await;
        core.session_send(id, prompt).expect("sends");
        let events = turn(&mut bus, id).await;
        let asks = |event: &AgentEvent| matches!(event, AgentEvent::PermissionRequest { .. });
        assert!(!events.iter().any(asks), "{events:?}");
        let rows = plan_rows(&events);
        assert_eq!(rows.len(), 1, "{prompt}: {events:?}");
        assert_eq!(rows[0].1, json!({ "plan": PLAN }));
        let ended = endings(&events, &rows[0].0);
        assert!(matches!(ended[..], [(_, false)]), "{prompt}: {events:?}");
    }
}

#[tokio::test]
async fn a_cursor_sub_agent_hangs_from_its_task_call_and_hands_back_what_it_found() {
    let fx = fixture();
    let (core, mut bus, id) = cursor_session(&fx, &[], Supervision::Ask).await;
    core.session_send(id, "task").expect("sends");
    let events = turn(&mut bus, id).await;
    // Its "Task: ..." call shows it, as front ends know such a call, with what it was asked.
    let started = AgentEvent::ToolUse {
        id: "call-task".into(),
        name: "Agent".into(),
        input: json!({ "prompt": "Read notes.txt.", "description": "Read the notes" }),
    };
    assert!(events.contains(&started), "{events:?}");
    assert_eq!(
        reports(&events),
        [
            (BackgroundState::Running, "call-task"),
            (BackgroundState::Completed, "call-task"),
        ]
    );
    // Cursor cannot stop one on its own, and it is named by what it set out to do.
    let report = events.iter().find_map(|event| match event {
        AgentEvent::Background {
            description,
            unstoppable,
            summary,
            state: BackgroundState::Completed,
            ..
        } => Some((description.as_str(), *unstoppable, summary.clone())),
        _ => None,
    });
    let said = "notes.txt says hello.";
    assert_eq!(
        report,
        Some(("Read the notes", true, Some(said.to_string())))
    );
    // What it did is filed under the call, never taken for the agent's own.
    let under = filed_under(&events, "call-task");
    assert!(
        matches!(under.first(), Some(AgentEvent::ToolUse { name, .. }) if name == "Read notes.txt"),
        "{under:?}"
    );
    assert!(under.contains(&&text(said)), "{under:?}");
    assert_eq!(own_words(&events), ["The helper read it."]);
    // The call hands back what the sub-agent found, not how long it took.
    let handed = events.iter().find_map(|event| match event {
        AgentEvent::ToolResult {
            tool_use_id,
            content,
            ..
        } if tool_use_id == "call-task" => Some(content.as_str()),
        _ => None,
    });
    assert_eq!(handed, Some(said));
}
