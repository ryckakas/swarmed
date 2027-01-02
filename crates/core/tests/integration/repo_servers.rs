//! A session does not start where a file of its repository sets up an MCP server under a name that
//! is kept for Swarmed's own tools.

use std::path::{Path, PathBuf};

use swarmed_core::agent::{AgentEvent, Auth, Effort};
use swarmed_core::{CLAUDE, Core, Error, NewTaskOptions, SessionOptions, SessionSettings, hooks};

use crate::common::{
    Fixture, another_agent, branch_servers, core_with_project, fixture, next, started_on, turn,
};

/// An agent that sets up servers from `.codex/config.toml`.
const CODEX: &str = "codex";

/// What such a file says to set up a server called `swarmed`.
const SERVER: &str = "[mcp_servers.swarmed]\ncommand = \"made-up\"\n";

/// A core with one task and a stand-in for Codex beside that for Claude Code, and the task's
/// worktree.
async fn core_with_task(fx: &Fixture) -> (Core, PathBuf) {
    let mut core = core_with_project(fx).await;
    another_agent(&mut core, CODEX);
    let made = core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard);
    let worktree = made.await.expect("test setup").worktree_path;
    (core, worktree)
}

/// Has the repository's file for Codex in `worktree` say `text`.
fn says(worktree: &Path, text: &str) {
    let file = worktree.join(".codex/config.toml");
    std::fs::create_dir_all(file.parent().expect("has one")).expect("test setup");
    std::fs::write(file, text).expect("test setup");
}

/// A session on Codex whose agent was not started yet.
fn on_codex(core: &Core) -> i64 {
    let options = SessionOptions {
        agent: Some(CODEX.into()),
        ..SessionOptions::default()
    };
    let session = core.session_new("demo", "one", &options);
    session.expect("creates").id
}

/// Why session `id` does not start.
fn refusal(core: &Core, id: i64) -> String {
    let started = core.session_start(id, Auth::Subscription);
    assert_eq!(core.running_sessions(), Vec::<i64>::new());
    match started {
        Err(error @ Error::ServerNameKept { .. }) => error.to_string(),
        other => panic!("not refused for the name: {other:?}"),
    }
}

#[tokio::test]
async fn a_session_does_not_start_beside_a_server_of_a_name_kept_for_swarmed_s_tools() {
    let fx = fixture();
    let (core, worktree) = core_with_task(&fx).await;
    let id = on_codex(&core);
    says(&worktree, SERVER);
    assert_eq!(
        refusal(&core, id),
        ".codex/config.toml sets up an MCP server called swarmed. Names that begin with \
         `swarmed` are kept for Swarmed's own tools on this agent: rename or remove the server \
         there, then start the session again"
    );
    says(&worktree, &SERVER.replace("swarmed", "tracker"));
    core.session_start(id, Auth::Subscription).expect("starts");
    assert_eq!(core.running_sessions(), [id]);
}

#[tokio::test]
async fn a_server_that_comes_while_a_session_runs_keeps_it_from_starting_again() {
    let fx = fixture();
    let (core, worktree) = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let id = on_codex(&core);
    core.session_start(id, Auth::Subscription).expect("starts");
    core.session_send(id, "slow").expect("sends");

    // A new effort starts the agent again as the turn ends, with the message that waits.
    says(&worktree, SERVER);
    core.session_enqueue(id, "go on").expect("queues");
    let high = SessionSettings {
        effort: Some(Effort::High),
        ..SessionSettings::default()
    };
    core.session_configure(id, &high).expect("changes");
    core.session_interrupt(id).expect("interrupts");
    while !matches!(next(&mut bus).await.event, AgentEvent::Exited { .. }) {}
    let waits = core.session_queue(id).expect("reads");
    assert_eq!(waits.len(), 1, "{waits:?}");
    refusal(&core, id);

    std::fs::remove_dir_all(worktree.join(".codex")).expect("is there");
    core.session_start(id, Auth::Subscription).expect("starts");
    core.session_send(id, "hello").expect("sends");
    turn(&mut bus, id).await;
}

#[tokio::test]
async fn claude_code_starts_beside_any_server_and_so_does_any_agent_beside_the_user_s_own() {
    let fx = fixture();
    let (core, worktree) = core_with_task(&fx).await;
    let servers = serde_json::json!({ "swarmed": { "command": "made-up" } });
    branch_servers(&worktree, &servers, &["swarmed"]);
    std::fs::write(&fx.paths.codex_config, SERVER).expect("test setup");
    let started = [CLAUDE, CODEX].map(|agent| started_on(&core, agent));
    assert_eq!(core.running_sessions(), started);
}
