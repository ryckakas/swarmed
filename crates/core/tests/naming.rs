//! Naming through task and session operations, with a stand-in for each agent's account.

mod common;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{core_with_project, fixture, register};
use swarmed_core::agent::{
    AgentBackend, AgentEvent, AgentHandle, Auth, FakeBackend, Naming, SessionSpec,
};
use swarmed_core::secrets::SecretEnv;
use swarmed_core::{
    Core, Environment, EnvironmentChoice, NewTaskOptions, SessionEvent, SessionOptions, Settings,
    hooks,
};
use tokio::sync::{broadcast, mpsc, oneshot};

#[derive(Debug, PartialEq)]
struct Call {
    model: Option<String>,
    inherit: bool,
    provider_keys: Vec<String>,
    source: Option<PathBuf>,
}

#[derive(Debug)]
struct Probe {
    default: &'static str,
    calls: Arc<Mutex<Vec<Call>>>,
}

impl AgentBackend for Probe {
    fn start(&self, spec: SessionSpec) -> swarmed_core::Result<AgentHandle> {
        FakeBackend::default().start(spec)
    }

    fn name_with_auth(
        &self,
        _: String,
        model: Option<String>,
        auth: Auth,
        env: SecretEnv,
        source: Option<PathBuf>,
    ) -> Naming {
        let title = model.as_deref().unwrap_or(self.default).to_string();
        self.calls.lock().expect("calls").push(Call {
            model,
            inherit: matches!(auth, Auth::Inherit),
            provider_keys: env.0.into_iter().map(|(key, _)| key).collect(),
            source,
        });
        Box::pin(async move { (title != "unavailable").then_some(title) })
    }
}

fn probe(core: &mut Core, id: &str, default: &'static str) -> Arc<Mutex<Vec<Call>>> {
    let calls = Arc::default();
    register(
        core,
        id,
        Probe {
            default,
            calls: Arc::clone(&calls),
        },
    );
    calls
}

async fn suggested(core: &Core, agent: Option<&str>) -> Option<String> {
    core.task_name_for(
        "demo",
        "the first message",
        agent,
        &EnvironmentChoice::Default,
    )
    .await
    .expect("asks")
    .map(|n| n.title)
}

#[tokio::test]
async fn naming_uses_only_the_chosen_agents_account_and_persisted_model() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let mut settings = core.settings().expect("old settings");
    assert!(settings.naming_models.is_empty());
    settings
        .naming_models
        .insert("codex".into(), "Explicit model".into());
    core.set_settings(&settings).expect("saves");
    drop(core);
    let mut core =
        Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("reopens");
    let claude = probe(&mut core, "claude", "unavailable");
    let codex = probe(&mut core, "codex", "Codex default");
    core.set_api_key("OPENROUTER_API_KEY", "fixture") // gitleaks:allow
        .expect("stores");

    assert_eq!(
        suggested(&core, Some("codex")).await.as_deref(),
        Some("Explicit model")
    );
    assert!(claude.lock().expect("calls").is_empty());
    assert_eq!(suggested(&core, None).await, None);
    // Resetting a single agent leaves the agent's own default to answer.
    core.set_settings(&Settings::default()).expect("clears");
    assert_eq!(
        suggested(&core, Some("codex")).await.as_deref(),
        Some("Codex default")
    );
    assert_eq!(
        codex.lock().expect("calls").as_slice(),
        [
            Call {
                model: Some("Explicit model".into()),
                inherit: false,
                provider_keys: vec!["OPENROUTER_API_KEY".into()],
                source: Some(fx.repo.clone())
            },
            Call {
                model: None,
                inherit: false,
                provider_keys: vec!["OPENROUTER_API_KEY".into()],
                source: Some(fx.repo.clone())
            },
        ]
    );
    assert_eq!(
        claude.lock().expect("calls").as_slice(),
        [Call {
            model: None,
            inherit: false,
            provider_keys: vec![],
            source: Some(fx.repo.clone())
        },]
    );

    settings
        .naming_models
        .insert("codex".into(), "unavailable".into());
    core.set_settings(&settings).expect("saves");
    assert_eq!(suggested(&core, Some("codex")).await, None);
    assert_eq!(
        codex.lock().expect("calls").len(),
        3,
        "one request, even on failure"
    );
    assert_eq!(claude.lock().expect("calls").len(), 1);
    settings.auto_title = false;
    core.set_settings(&settings).expect("disables naming");
    assert_eq!(suggested(&core, Some("codex")).await, None);
    assert_eq!(codex.lock().expect("calls").len(), 3);
}

#[tokio::test]
async fn the_first_message_uses_the_sessions_agent_and_not_its_conversation_model() {
    let fx = fixture();
    let mut core = core_with_project(&fx).await;
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("creates");
    let claude = probe(&mut core, "claude", "unavailable");
    probe(&mut core, "codex", "Codex default");
    let mut settings = core.settings().expect("reads");
    settings
        .naming_models
        .insert("claude".into(), "Claude title".into());
    core.set_settings(&settings).expect("saves");
    for (agent, expected) in [("codex", "Codex default"), ("claude", "Claude title")] {
        let options = SessionOptions {
            agent: Some(agent.into()),
            model: Some("Conversation model".into()),
            ..SessionOptions::default()
        };
        let session = core.session_new("demo", "one", &options).expect("creates");
        let mut bus = core.subscribe();
        core.session_start(session.id, Auth::Inherit)
            .expect("starts");
        core.session_send(session.id, "the first message")
            .expect("sends");
        wait_for_title(&mut bus, session.id).await;
        assert_eq!(core.session(session.id).expect("exists").title, expected);
    }
    assert_eq!(
        claude.lock().expect("calls").as_slice(),
        [Call {
            model: Some("Claude title".into()),
            inherit: true,
            provider_keys: vec![],
            source: Some(fx.paths.worktree("demo", "one"))
        },]
    );
}

async fn wait_for_title(bus: &mut broadcast::Receiver<SessionEvent>, session: i64) {
    loop {
        let event = common::next(bus).await;
        if event.session_id == session && matches!(event.event, AgentEvent::Renamed { .. }) {
            return;
        }
    }
}

/// Hands the test each pending request so it can answer or observe cancellation.
#[derive(Debug)]
struct Held(mpsc::UnboundedSender<Pending>);

#[derive(Debug)]
struct Pending {
    reply: oneshot::Sender<String>,
    received: oneshot::Receiver<()>,
}

impl AgentBackend for Held {
    fn start(&self, spec: SessionSpec) -> swarmed_core::Result<AgentHandle> {
        FakeBackend::default().start(spec)
    }

    fn name(&self, _: String, _: Option<String>) -> Naming {
        let (reply, waiting) = oneshot::channel();
        let (done, received) = oneshot::channel();
        self.0
            .send(Pending { reply, received })
            .expect("test still listening");
        Box::pin(async move {
            let title = waiting.await.ok()?;
            done.send(()).ok();
            Some(title)
        })
    }
}

#[tokio::test]
async fn timed_out_requests_leave_task_and_session_fallbacks_in_place() {
    let fx = fixture();
    let mut core = core_with_project(&fx).await;
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("creates");
    let (requests, mut pending) = mpsc::unbounded_channel();
    register(&mut core, "claude", Held(requests));
    tokio::time::pause();
    let start = tokio::time::Instant::now();
    assert_eq!(suggested(&core, None).await, None);
    assert!(start.elapsed() <= Duration::from_secs(9));
    assert!(
        pending
            .recv()
            .await
            .expect("task request")
            .reply
            .is_closed()
    );

    let session = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    core.session_start(session.id, Auth::default())
        .expect("starts");
    core.session_send(session.id, "first message")
        .expect("sends");
    let mut reply = pending.recv().await.expect("session request");
    tokio::time::timeout(Duration::from_secs(31), reply.reply.closed())
        .await
        .expect("cancelled");
    assert_eq!(
        core.session(session.id).expect("exists").title,
        "first message"
    );
}

#[tokio::test]
async fn a_pending_naming_answer_cannot_overwrite_a_manual_rename() {
    let fx = fixture();
    let mut core = core_with_project(&fx).await;
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("creates");
    let (requests, mut pending) = mpsc::unbounded_channel();
    register(&mut core, "claude", Held(requests));
    let session = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    core.session_start(session.id, Auth::default())
        .expect("starts");
    let mut bus = core.subscribe();
    core.session_send(session.id, "first message")
        .expect("sends");
    let reply = pending.recv().await.expect("session request");
    common::turn(&mut bus, session.id).await;
    // Even a manual title that happens to match the first-message fallback is final.
    core.session_rename(session.id, "first message")
        .expect("renames");
    reply
        .reply
        .send("Automatic".into())
        .expect("request was pending");
    reply
        .received
        .await
        .expect("naming task consumed the answer");
    assert_eq!(
        core.session(session.id).expect("exists").title,
        "first message"
    );
    let titles: Vec<_> = std::iter::from_fn(|| bus.try_recv().ok())
        .filter_map(|event| match event.event {
            AgentEvent::Renamed { title } => Some(title),
            _ => None,
        })
        .collect();
    assert_eq!(titles, ["first message"]);
}

#[tokio::test]
async fn agents_loaded_in_fake_mode_keep_the_stand_in_even_after_configuration_changes() {
    let fx = fixture();
    let backend = common::AskedNamer::fixed("Stand in");
    std::fs::create_dir_all(&fx.paths.data_dir).expect("creates");
    std::fs::write(
        fx.paths.agents_config(),
        "[custom]\nname = 'Custom agent'\ncommand = 'missing-executable'\nmodels = ['custom-model']\n",
    ).expect("writes");
    let mut core = Core::with_backend(fx.paths.clone(), Arc::new(backend)).expect("opens");
    core.set_tool_dirs(vec![]);
    core.project_add(&fx.repo, None).await.expect("adds");
    let custom = core
        .configured_agents()
        .into_iter()
        .find(|info| info.id == "custom")
        .expect("listed");
    assert_eq!(custom.models, ["custom-model"]);
    assert!(!core.agents().iter().any(|info| info.id == custom.id));
    assert_eq!(
        suggested(&core, Some("custom")).await.as_deref(),
        Some("Stand in")
    );
    core.agent_configure("codex", None).expect("reloads agents");
    assert_eq!(
        suggested(&core, Some("codex")).await.as_deref(),
        Some("Stand in")
    );
}

/// Reports only a synthetic account name so the test can observe environment precedence.
#[derive(Debug)]
struct Account {
    env_key: &'static str,
}

impl AgentBackend for Account {
    fn start(&self, spec: SessionSpec) -> swarmed_core::Result<AgentHandle> {
        FakeBackend::default().start(spec)
    }

    fn name_with_auth(
        &self,
        _: String,
        _: Option<String>,
        _: Auth,
        env: SecretEnv,
        _: Option<PathBuf>,
    ) -> Naming {
        assert!(!env.0.iter().any(|(key, _)| key.starts_with("SWARMED_")));
        let port = env.0.iter().find(|(name, _)| name == "WEB_PORT");
        let port = port.map_or_else(String::new, |(_, value)| format!(" port {value}"));
        let selected = env
            .0
            .into_iter()
            .rev()
            .find(|(key, _)| key == self.env_key)
            .map_or_else(|| "Inherited selector".to_string(), |(_, value)| value);
        Box::pin(async move { Some(format!("{selected}{port}")) })
    }
}

#[tokio::test]
async fn pre_task_and_session_naming_use_the_selected_environment_over_provider_keys() {
    let fx = fixture();
    let mut core = core_with_project(&fx).await;
    register(
        &mut core,
        "codex",
        Account {
            env_key: "OPENAI_API_KEY",
        },
    );
    core.set_api_key("OPENAI_API_KEY", "Stored")
        .expect("stores"); // gitleaks:allow
    let project_env = r#"
[ports]
web = 3000
[hooks]
setup = 'test -n "${ARTIFACTS}" && test -n "$OPENAI_API_KEY"'
[env]
WEB_PORT = '{{port.web}}'
ARTIFACTS = '{{repo}}/build'
"#;
    let account_env = [project_env, "OPENAI_API_KEY = 'Project {{project}}'\n"].concat();
    common::write_config(&fx, &account_env);
    let name = "team";
    let env = Environment {
        env: [
            ("OPENAI_API_KEY".into(), "Team {{project}}".into()),
            ("SWARMED_SESSION".into(), "{{worktree}}".into()),
        ]
        .into(),
        ..Environment::default()
    };
    core.environment_save("demo", name, &env).expect("saves");
    core.environment_set_default("demo", Some(name))
        .expect("sets default");
    let named = EnvironmentChoice::Named(name.into());
    for (choice, title) in [
        (&EnvironmentChoice::Own, "Project demo"),
        (&EnvironmentChoice::Default, "Team demo"),
        (&named, "Team demo"),
    ] {
        let answer = core
            .task_name_for("demo", "message", Some("codex"), choice)
            .await
            .expect("asks")
            .expect("names");
        assert_eq!(answer.title, title);
    }
    let own = EnvironmentChoice::Own;
    // An unresolved account location or key must not select the project's or stored account.
    for (setting, base) in [
        ("CODEX_HOME = '{{worktree}}/.codex'", account_env.as_str()),
        ("TEAM_SELECTOR = '{{worktree}}/login'", account_env.as_str()),
        ("OPENAI_API_KEY = 'Task {{task}}'", project_env),
    ] {
        common::write_config(&fx, &format!("{base}{setting}\n"));
        let answer = core
            .task_name_for("demo", "message", Some("codex"), &own)
            .await
            .expect("fallback");
        assert_eq!(answer, None);
    }
    core.task_new(
        "demo",
        "one",
        NewTaskOptions {
            environment: own,
            ..NewTaskOptions::default()
        },
        &hooks::discard,
    )
    .await
    .expect("creates");
    let session = core
        .session_new(
            "demo",
            "one",
            &SessionOptions {
                agent: Some("codex".into()),
                ..SessionOptions::default()
            },
        )
        .expect("creates");
    let mut bus = core.subscribe();
    core.session_start(session.id, Auth::default())
        .expect("starts");
    core.session_send(session.id, "message").expect("sends");
    wait_for_title(&mut bus, session.id).await;
    assert_eq!(
        core.session(session.id).expect("exists").title,
        "Task one port 3100"
    );
}

#[tokio::test]
async fn an_unresolved_provider_selector_also_used_by_a_hook_prevents_pre_task_naming() {
    let fx = fixture();
    let mut core = core_with_project(&fx).await;
    register(
        &mut core,
        "codex",
        Account {
            env_key: "TEAM_SELECTOR",
        },
    );
    let config = r#"
[env]
OPENAI_API_KEY = 'Resolved' # gitleaks:allow
TEAM_SELECTOR = '{{worktree}}/login'
[hooks]
setup = 'test "$TEAM_SELECTOR" = "$SWARMED_WORKTREE/login" && test "$OPENAI_API_KEY" = Resolved'
"#;
    common::write_config(
        &fx,
        &config.replace("{{worktree}}/login", "Selected account"),
    );
    assert_eq!(
        suggested(&core, Some("codex")).await.as_deref(),
        Some("Selected account")
    );
    common::write_config(&fx, config);
    assert_eq!(suggested(&core, Some("codex")).await, None);
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("setup receives the resolved selector and account");
}

#[tokio::test]
async fn a_rename_that_cannot_record_its_event_keeps_the_previous_title() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("creates");
    let session = core
        .session_new(
            "demo",
            "one",
            &SessionOptions {
                title: Some("Original".into()),
                ..SessionOptions::default()
            },
        )
        .expect("creates");
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    db.execute_batch(
        "CREATE TRIGGER refuse_rename BEFORE INSERT ON session_events
         WHEN NEW.event LIKE '{\"type\":\"renamed\"%'
         BEGIN SELECT RAISE(FAIL, 'fixture refusal'); END",
    )
    .expect("installs fixture");
    let mut bus = core.subscribe();
    assert!(core.session_rename(session.id, "Lost").is_err());
    assert_eq!(core.session(session.id).expect("exists").title, "Original");
    assert!(bus.try_recv().is_err());
}
