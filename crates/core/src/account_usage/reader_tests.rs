use std::cell::Cell;
use std::pin::{Pin, pin};
use std::sync::Arc;

use serde_json::json;

use super::*;
use crate::agent::FakeBackend;
use crate::{AgentInfo, NewTaskOptions, Paths, SessionOptions, SessionStatus};

async fn fixture() -> (tempfile::TempDir, Core, i64, i64) {
    let dir = tempfile::tempdir().expect("creates fixture");
    let root = dir.path();
    let paths = Paths {
        data_dir: root.join("data"),
        worktrees_root: root.join("worktrees"),
        claude_config: root.join("claude.json"),
        codex_config: root.join("codex.toml"),
        opencode_config_dir: root.join("opencode"),
        grok_config: root.join("grok/config.toml"),
        cursor_mcp: root.join("cursor/mcp.json"),
        chrome_caches: None,
    };
    let mut core = Core::with_backend(paths, Arc::new(FakeBackend::default())).expect("opens");
    core.add_agent(
        AgentInfo {
            id: "codex".into(),
            name: "Codex".into(),
            models: vec![],
            model_default: None,
            account_models: BTreeMap::new(),
            default_model: None,
            hears_mid_turn: false,
            sends_to_background: false,
            usage: None,
        },
        Arc::new(FakeBackend::default()),
    );
    let task = core
        .chat_new("usage", &NewTaskOptions::default())
        .await
        .expect("creates chat");
    let claude = core
        .session_insert(task.id, &SessionOptions::default())
        .expect("creates Claude session")
        .id;
    let codex = core
        .session_insert(
            task.id,
            &SessionOptions {
                agent: Some("codex".into()),
                ..SessionOptions::default()
            },
        )
        .expect("creates Codex session")
        .id;
    (dir, core, claude, codex)
}

fn snapshot() -> AccountUsage {
    AccountUsage {
        windows: vec![UsageWindow {
            kind: "seven_day".into(),
            name: "weekly".into(),
            used: 0.63,
            resets_at: Some(2_000_000_000),
            status: "allowed".into(),
            heard_at: 100,
            asked: true,
        }],
        ..AccountUsage::default()
    }
}

#[tokio::test]
async fn providers_with_the_same_window_names_stay_apart_live_and_after_restart() {
    let (_dir, core, claude, codex) = fixture().await;
    let event = AgentEvent::RateLimit {
        status: "allowed".into(),
        resets_at: Some(2_000_000_000),
        raw: json!({"unifiedWindows": {"seven_day": {"utilization": 0.25}}}),
    };
    core.live
        .note(&core.store, claude, event)
        .expect("records Claude report");
    let before = core.account_usage().expect("reads Claude");
    assert_eq!(before.windows[0].used, 0.25);
    let mut bus = core.subscribe();
    core.live
        .note(
            &core.store,
            codex,
            AgentEvent::AgentUsage {
                agent: "codex".into(),
                usage: snapshot(),
            },
        )
        .expect("records Codex snapshot");
    assert_eq!(core.account_usage().expect("reads Claude"), before);
    assert_eq!(core.agent_usage("codex").expect("reads Codex"), snapshot());
    let stored = bus.recv().await.expect("published after storing");
    assert_eq!(stored.session_id, codex);
    assert_eq!(stored.status, None);
    assert_eq!(stored.unread, None);
    assert_eq!(bus.recv().await.expect("published apart").session_id, 0);
    assert_eq!(core.running_sessions(), Vec::<i64>::new());
    core.session_set_agent(codex, "claude")
        .expect("an unstarted session can switch agents");
    let reopened =
        Core::with_backend(core.paths.clone(), Arc::new(FakeBackend::default())).expect("reopens");
    assert_eq!(reopened.account_usage().expect("reads Claude"), before);
    assert_eq!(
        reopened.agent_usage("codex").expect("reads Codex"),
        snapshot()
    );
}

#[tokio::test]
async fn reader_failures_and_mismatched_snapshots_never_replace_other_accounts() {
    let (_dir, core, claude, codex) = fixture().await;
    core.live
        .note(
            &core.store,
            codex,
            AgentEvent::AgentUsage {
                agent: "codex".into(),
                usage: snapshot(),
            },
        )
        .expect("records");
    core.live
        .note(
            &core.store,
            codex,
            AgentEvent::UsageReadFailed {
                error: "Sign in again".into(),
            },
        )
        .expect("reports failure");
    assert_eq!(
        core.agent_usage("codex").expect("keeps last figures"),
        snapshot()
    );
    assert_eq!(
        core.session(codex).expect("exists").status,
        SessionStatus::Idle
    );
    core.live
        .note(
            &core.store,
            claude,
            AgentEvent::AgentUsage {
                agent: "claude".into(),
                usage: AccountUsage::default(),
            },
        )
        .expect("records mismatched event");
    assert_eq!(
        core.agent_usage("codex").expect("keeps own figures"),
        snapshot()
    );
    assert_eq!(
        core.account_usage().expect("reads Claude").windows,
        Vec::<UsageWindow>::new()
    );
    assert!(core.agent_usage("other").is_err());
}

/// Codex's reader, on a program of the test's own.
#[cfg(unix)]
#[derive(Debug)]
struct Scripted(std::path::PathBuf);

#[cfg(unix)]
impl readers::Standalone for Scripted {
    fn id(&self) -> &'static str {
        "codex"
    }

    fn fetch(&self, env: crate::secrets::SecretEnv) -> readers::Fetch {
        let program = self.0.clone();
        Box::pin(async move { codex::read(&program, &env).await })
    }
}

#[cfg(unix)]
#[tokio::test]
async fn a_standalone_reader_does_not_start_or_change_the_sessions_agent() {
    let (_dir, core, claude, codex) = fixture().await;
    let source = core.paths.data_dir.join("fixture");
    let program = core.paths.data_dir.join("codex");
    std::fs::write(&source, r#"#!/bin/sh
IFS= read -r request
printf '%s\n' '{"id":1,"result":{}}'
IFS= read -r request
IFS= read -r request
printf '%s\n' '{"id":2,"result":{"rateLimits":{"secondary":{"usedPercent":63,"windowDurationMins":10080}}}}'
"#).expect("writes fixture");
    assert!(
        std::process::Command::new("install")
            .args(["-m", "755"])
            .arg(&source)
            .arg(&program)
            .status()
            .expect("installs fixture")
            .success()
    );
    let mut bus = core.subscribe();
    readers::Alone(Scripted(program))
        .refresh(&core, codex, Auth::default())
        .expect("starts reader");
    let answer = tokio::time::timeout(std::time::Duration::from_secs(5), bus.recv())
        .await
        .expect("reader answers")
        .expect("published");
    assert!(matches!(answer.event, AgentEvent::AgentUsage { .. }));
    assert_eq!(core.running_sessions(), Vec::<i64>::new());
    assert_eq!(
        core.session(codex).expect("exists").status,
        SessionStatus::Idle
    );
    assert_eq!(core.session_events(codex).expect("reads").len(), 1);
    assert_eq!(
        core.session_events(claude).expect("reads"),
        Vec::<AgentEvent>::new()
    );
}

#[tokio::test]
async fn an_agent_says_how_its_usage_is_shown_before_any_figure_is_heard() {
    let (_dir, mut core, ..) = fixture().await;
    // Not for whoever registers an agent to say: this one has no reader.
    let claimed = core.usage_shown("claude").ok();
    core.add_agent(
        AgentInfo {
            id: "other".into(),
            name: "Other".into(),
            models: vec![],
            model_default: None,
            account_models: BTreeMap::new(),
            default_model: None,
            hears_mid_turn: false,
            sends_to_background: false,
            usage: claimed,
        },
        Arc::new(FakeBackend::default()),
    );
    let agents = core.agents();
    let shown = |id: &str| {
        let agent = agents.iter().find(|agent| agent.id == id);
        agent.expect("offered").usage.clone()
    };
    assert_eq!(shown("other"), None);
    assert!(core.usage_shown("other").is_err());

    // Claude Code's are as they were before there were other readers.
    let claude = shown("claude").expect("has a reader");
    assert_eq!((claude.shows, claude.extra), (UsageSide::Used, true));
    assert_eq!(
        claude.unheard,
        "no usage heard yet: Claude Code reports it after a turn, and `/usage` asks for it"
    );
    assert_eq!(
        claude.no_answer,
        "Claude Code gave no usage figures: it gives them when signed in to a Claude plan"
    );
    // A standalone reader's are the same for each, under its agent's own name.
    let codex = shown("codex").expect("has a reader");
    assert_eq!((codex.shows, codex.extra), (UsageSide::Remaining, false));
    assert_eq!(
        codex.unheard,
        "no usage heard yet for codex: use --refresh SESSION_ID to ask for it"
    );
    assert_eq!(
        codex.no_answer,
        "Codex gave no usage figures. Check its sign-in and try again"
    );
    assert_eq!(core.usage_shown("codex").ok(), Some(codex));
}

/// Claude Code's limits when asked, with the 5-hour window at `percent`.
fn limits(percent: u32) -> AgentEvent {
    AgentEvent::UsageLimits {
        limits: vec![UsageLimit {
            kind: "session".into(),
            model: None,
            percent,
            resets_at: None,
            severity: "normal".into(),
        }],
    }
}

fn extra(used: u64) -> AgentEvent {
    AgentEvent::ExtraUsage {
        enabled: true,
        used,
        limit: Some(40_000),
        currency: "EUR".into(),
        decimals: 2,
        limit_reached: false,
    }
}

/// Long enough for a waiting task to take in what was just recorded.
async fn a_moment() {
    tokio::time::sleep(std::time::Duration::from_millis(60)).await;
}

/// Whether `wait` goes on once it has taken in all that was recorded. It is looked at here and now:
/// a task of its own might not have run yet, however long it is given.
async fn goes_on(wait: Pin<&mut impl Future>) -> bool {
    let looked_at = tokio::time::timeout(std::time::Duration::ZERO, wait);
    looked_at.await.is_err()
}

#[tokio::test]
async fn a_held_back_question_is_answered_by_what_comes_after_it_went_extra_usage_and_all() {
    let (_dir, core, claude, _) = fixture().await;
    let note = |event| {
        core.live.note(&core.store, claude, event).expect("records");
    };
    let reader = readers::reader("claude").expect("has a reader");
    let gone = Cell::new(false);
    let mut wait = pin!(answer::answered(reader, core.subscribe(), claude, || gone.get()));
    // Claude Code is asked at every start, and answers that from its copy of a minute ago.
    note(limits(10));
    note(extra(100));
    assert!(
        goes_on(wait.as_mut()).await,
        "the start's answer ended the wait"
    );
    gone.set(true);
    note(limits(50));
    assert!(
        goes_on(wait.as_mut()).await,
        "the extra usage was not waited for"
    );
    note(extra(4126));
    wait.await.expect("answered");
    let usage = core.account_usage().expect("reads");
    assert_eq!(usage.windows[0].used, 0.5);
    assert_eq!(usage.extra.map(|extra| extra.used), Some(4126));
}

#[tokio::test]
async fn an_answer_without_extra_usage_clears_what_was_heard_live_and_after_restart() {
    let (_dir, core, claude, _) = fixture().await;
    let note = |event| {
        core.live.note(&core.store, claude, event).expect("records");
    };
    note(limits(80));
    note(extra(40_018));
    let before = core.account_usage().expect("reads");
    assert_eq!(before.extra.map(|extra| extra.used), Some(40_018));

    // The sign-in changed under the same account, and its answer has no extra usage.
    let reader = readers::reader("claude").expect("has a reader");
    // The wait below ends without a last event too, only later, so it does not show this.
    assert_eq!(
        reader.answer(&AgentEvent::NoExtraUsage),
        readers::Answer::Whole
    );
    let wait = tokio::spawn(answer::answered(reader, core.subscribe(), claude, || true));
    a_moment().await;
    note(limits(9));
    note(AgentEvent::NoExtraUsage);
    wait.await.expect("waits").expect("answered");
    let now = core.account_usage().expect("reads");
    assert_eq!((now.extra.as_ref(), now.windows[0].used), (None, 0.09));

    let reopened =
        Core::with_backend(core.paths.clone(), Arc::new(FakeBackend::default())).expect("reopens");
    let kept = reopened.account_usage().expect("reads");
    assert_eq!((kept.extra.as_ref(), kept.windows[0].used), (None, 0.09));
}

#[tokio::test]
async fn asking_and_waiting_returns_the_agents_fresh_figures_or_why_there_are_none() {
    let (_dir, core, claude, codex) = fixture().await;
    // The scripted Claude Code gives limits and no extra usage: nothing follows them.
    let usage = core
        .session_usage_fresh(claude, Auth::default())
        .await
        .expect("answered");
    assert_eq!(usage.windows[0].used, 0.36);
    assert_eq!(usage.extra, None);

    let reader = readers::reader("codex").expect("has a reader");
    let wait = tokio::spawn(answer::answered(reader, core.subscribe(), codex, || true));
    let failed = AgentEvent::UsageReadFailed {
        error: "Sign in again".into(),
    };
    core.live.note(&core.store, codex, failed).expect("records");
    let refused = wait.await.expect("waits");
    assert!(
        matches!(&refused, Err(Error::UsageRead(why)) if why == "Sign in again"),
        "{refused:?}"
    );
    let wait = tokio::spawn(answer::answered(reader, core.subscribe(), codex, || true));
    let snapshot = AgentEvent::AgentUsage {
        agent: "codex".into(),
        usage: snapshot(),
    };
    core.live
        .note(&core.store, codex, snapshot)
        .expect("records");
    wait.await.expect("waits").expect("answered");
}
