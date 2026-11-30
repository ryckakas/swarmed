//! Naming through the installed agents' process and protocol boundaries.

use std::path::Path;
use std::time::Duration;

use swarmed_core::agent::{AcpBackend, AgentBackend, Auth, ClaudeBackend};
use swarmed_core::secrets::SecretEnv;

const REQUEST: &str = "/deploy production";

fn claude() -> Box<dyn AgentBackend> {
    let program = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/naming_claude.py");
    Box::new(ClaudeBackend { program })
}

#[tokio::test]
async fn claude_names_with_its_default_or_the_requested_model() {
    let backend = claude();
    for (model, expected) in [(None, "CLI default"), (Some("chosen"), "chosen")] {
        let answer = backend.name(REQUEST.into(), model.map(String::from)).await;
        assert_eq!(answer.as_deref(), Some(expected));
    }
}

fn acp(scenario: &str) -> AcpBackend {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/naming_acp.py");
    AcpBackend {
        program: "python3".into(),
        args: vec![fixture.display().to_string(), scenario.to_string()],
        env: vec![
            ("NAMING_FIXTURE_ACCOUNT".into(), "configured".into()),
            ("SWARMED_SESSION".into(), "configured control".into()),
        ],
        default_model: None,
    }
}

#[tokio::test]
async fn acp_names_on_its_own_account_and_confirms_the_model_before_prompting() {
    assert_eq!(
        acp("normal").name(REQUEST.into(), None).await.as_deref(),
        Some("ACP native model")
    );
    let backend = AcpBackend {
        default_model: Some("configured model".into()),
        ..acp("normal")
    };
    for (model, expected) in [
        (None, "configured model"),
        (Some("chosen"), "chosen"),
        (Some("chosen[high]"), "chosen"),
    ] {
        let answer = backend.name(REQUEST.into(), model.map(String::from)).await;
        assert_eq!(answer.as_deref(), Some(expected));
    }
}

#[tokio::test]
async fn codex_accepts_a_final_title_after_progress_on_either_side_of_the_turn_acknowledgement() {
    for scenario in ["early-start", "late-start"] {
        let result = acp(scenario).name(REQUEST.into(), None).await;
        assert_eq!(result.as_deref(), Some("ACP native model"), "{scenario}");
    }
}

#[tokio::test]
async fn an_uncontained_adapter_never_receives_the_prompt_or_opens_a_session() {
    let fixture = tempfile::tempdir().expect("fixture");
    let trace = fixture.path().join("requests");
    let mut backend = acp("unknown-adapter");
    backend
        .env
        .push(("NAMING_FIXTURE_TRACE".into(), trace.display().to_string()));
    assert_eq!(
        backend.name(REQUEST.into(), Some("chosen".into())).await,
        None
    );
    assert_eq!(
        std::fs::read_to_string(trace).expect("discovery"),
        "initialize\n"
    );
}

#[tokio::test]
async fn claude_reads_only_the_project_model_and_preserves_the_explicit_override() {
    let source = tempfile::tempdir().expect("workspace");
    let settings = source.path().join(".claude");
    std::fs::create_dir(&settings).expect("settings");
    std::fs::write(
        settings.join("settings.json"),
        r#"{"model":"shared","hooks":{"Stop":[]}}"#,
    )
    .expect("shared settings");
    std::fs::write(
        settings.join("settings.local.json"),
        r#"{"model":"local","env":{"UNRELATED":"do not transfer"}}"#,
    )
    .expect("local settings");
    for (model, expected) in [(None, "local"), (Some("chosen"), "chosen")] {
        let result = claude()
            .name_with_auth(
                REQUEST.into(),
                model.map(String::from),
                Auth::Subscription,
                SecretEnv::default(),
                Some(source.path().to_path_buf()),
            )
            .await;
        assert_eq!(result.as_deref(), Some(expected));
    }
}

#[tokio::test]
async fn claude_declines_an_escaping_or_oversized_project_model_file() {
    let fixture = tempfile::tempdir().expect("fixture");
    let outside = fixture.path().join("settings.json");
    std::fs::write(&outside, r#"{"model":"outside"}"#).expect("outside settings");
    let linked = fixture.path().join("linked");
    let oversized = fixture.path().join("oversized");
    for source in [&linked, &oversized] {
        std::fs::create_dir_all(source.join(".claude")).expect("settings directory");
    }
    std::os::unix::fs::symlink(&outside, linked.join(".claude/settings.local.json"))
        .expect("escaping symlink");
    let bytes = format!(
        r#"{{"model":"oversized","padding":"{}"}}"#,
        " ".repeat(1024 * 1024)
    );
    std::fs::write(oversized.join(".claude/settings.local.json"), bytes)
        .expect("oversized settings");
    for source in [linked, oversized] {
        let result = claude()
            .name_with_auth(
                REQUEST.into(),
                None,
                Auth::Subscription,
                SecretEnv::default(),
                Some(source),
            )
            .await;
        assert_eq!(result, None);
    }
}

#[tokio::test]
async fn codex_resolves_project_configuration_without_opening_its_thread_in_the_project() {
    let source = tempfile::tempdir().expect("workspace");
    for (scenario, model, expected) in [
        ("normal", None, Some("project model")),
        ("normal", Some("chosen"), Some("chosen")),
        ("different-provider", None, None),
    ] {
        let mut backend = acp(scenario);
        backend.env.push((
            "NAMING_FIXTURE_PROJECT".into(),
            source.path().display().to_string(),
        ));
        let result = backend
            .name_with_auth(
                REQUEST.into(),
                model.map(String::from),
                Auth::Subscription,
                SecretEnv::default(),
                Some(source.path().to_path_buf()),
            )
            .await;
        assert_eq!(result.as_deref(), expected);
    }
}

#[tokio::test]
async fn claude_discards_failed_and_incomplete_results() {
    for model in [
        "quota",
        "wrong-stop",
        "bad-exit",
        "broken-json",
        "blank",
        "switched-model",
        "mismatched-model",
        "tools-offered",
        "missing-init",
        "missing-answer",
    ] {
        let answer = claude().name(REQUEST.into(), Some(model.into())).await;
        assert_eq!(answer, None, "{model}");
    }
}

#[tokio::test]
async fn naming_uses_session_credentials_and_an_acp_agents_configured_env_wins() {
    let auth = Auth::ApiKey("fixture".into());
    let result = claude()
        .name_with_auth(
            REQUEST.into(),
            Some("check-account".into()),
            auth,
            SecretEnv(vec![
                ("NAMING_FIXTURE_TASK".into(), "used".into()),
                ("SWARMED_BROWSER".into(), "task control".into()),
                ("ANTHROPIC_API_KEY".into(), "blocked".into()),
            ]),
            None,
        )
        .await;
    assert_eq!(result.as_deref(), Some("Claude fixture account"));

    let stored = SecretEnv(vec![
        ("NAMING_FIXTURE_ACCOUNT".into(), "lower priority".into()),
        ("NAMING_FIXTURE_PROVIDER".into(), "stored".into()),
    ]);
    let result = acp("check-account")
        .name_with_auth(REQUEST.into(), None, Auth::Subscription, stored, None)
        .await;
    assert_eq!(result.as_deref(), Some("ACP native model"));
}

#[tokio::test]
async fn codex_adapter_provider_and_model_overrides_reach_the_native_thread() {
    for (scenario, expected) in [
        ("adapter-settings", Some("adapter model")),
        ("rerouted-provider", None),
    ] {
        let mut backend = acp(scenario);
        backend
            .env
            .push(("MODEL_PROVIDER".into(), "configured-provider".into()));
        backend.env.push(("CODEX_CONFIG".into(),
            r#"{"model":"adapter model","model_provider":"secondary","model_providers":{"configured-provider":{"name":"Fixture"}}}"#.into()));
        assert_eq!(
            backend.name(REQUEST.into(), None).await.as_deref(),
            expected
        );
    }
}

#[tokio::test]
async fn acp_discards_failed_model_selections_and_incomplete_or_tool_using_turns() {
    for scenario in [
        "unsupported",
        "ignored",
        "history",
        "workspace",
        "global-mcp",
        "tools-enabled",
        "unknown-engine",
        "rerouted",
        "auth",
        "limit",
        "partial",
        "only-partial-phase",
        "disconnected",
        "permissions",
        "tool",
        "blank",
    ] {
        let answer = acp(scenario)
            .name(REQUEST.into(), Some("chosen".into()))
            .await;
        assert_eq!(answer, None, "{scenario}");
    }
}

async fn read_started(record: &Path) -> String {
    loop {
        if let Ok(recorded) = std::fs::read_to_string(record)
            && !recorded.is_empty()
        {
            return recorded;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn cancelling_a_naming_future_cleans_its_directory_and_an_adapters_children() {
    let fixture = tempfile::tempdir().expect("fixture");
    let record = fixture.path().join("started");
    let mut backend = acp("wait");
    backend.env.push((
        "NAMING_FIXTURE_STARTED".into(),
        record.display().to_string(),
    ));
    let task = tokio::spawn(backend.name(REQUEST.into(), None));
    let started = tokio::time::timeout(Duration::from_secs(5), read_started(&record))
        .await
        .expect("agent waiting for a reply");
    task.abort();
    assert!(task.await.expect_err("cancelled").is_cancelled());
    assert!(!Path::new(&started).is_dir());
    // The adapter's child would write here even after its parent exited.
    let leftover = fixture.path().join("leftover");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(
        !leftover.exists(),
        "a naming subprocess outlived its request"
    );
}

#[tokio::test]
async fn acp_never_launches_claude_even_when_the_model_fails() {
    const NAME: &str = "acp_never_launches_claude_even_when_the_model_fails";
    const MARKER: &str = "NAMING_FIXTURE_CLAUDE_CALL";
    // Only the child test gets the replacement Claude executable. Other tests run concurrently.
    if std::env::var_os(MARKER).is_some() {
        let named = acp("normal").name(REQUEST.into(), None).await;
        assert_eq!(named.as_deref(), Some("ACP native model"));
        let failed = acp("unsupported")
            .name(REQUEST.into(), Some("chosen".into()))
            .await;
        assert_eq!(failed, None);
        return;
    }
    let fixture = tempfile::tempdir().expect("fixture");
    let marker = fixture.path().join("claude-was-called");
    let program = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/naming_claude.py");
    let child = std::process::Command::new(std::env::current_exe().expect("test binary"))
        .args(["--exact", NAME])
        .env("SWARMED_CLAUDE_BIN", program)
        .env("SWARMED_BROWSER", "inherited control")
        .env(MARKER, &marker)
        .output()
        .expect("starts isolated test");
    assert!(
        child.status.success(),
        "{}",
        String::from_utf8_lossy(&child.stdout)
    );
    assert!(!marker.exists());
}
