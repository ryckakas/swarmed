//! Shared fixtures for the integration tests.
#![allow(unreachable_pub, reason = "pub marks the helpers the test files call")]

use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use swarmed_core::agent::{
    AgentEvent, Answering, Auth, FakeBackend, ModelsAsking, Namer, TextAsked, TextKind,
};
use swarmed_core::{
    AgentInfo, CLAUDE, Capabilities, ChromeCaches, Core, Paths, SessionEvent, SessionOptions,
};
use tempfile::TempDir;
use tokio::sync::broadcast::Receiver;

/// A temporary directory holding a git repository called `demo` and Swarmed's own directories.
pub struct Fixture {
    _dir: TempDir,
    pub repo: PathBuf,
    pub paths: Paths,
}

/// An executable file at `path` holding `contents`, put there by a child process. A file this
/// process held open for writing would be inherited by a process another test starts at that
/// moment, and running it would then fail on Linux with "Text file busy".
pub fn executable(path: &Path, contents: &str) {
    let source = path.with_extension("source");
    std::fs::write(&source, contents).expect("test setup");
    let status = Command::new("install")
        .args(["-m", "755"])
        .arg(&source)
        .arg(path)
        .status()
        .expect("test setup");
    assert!(status.success(), "install {} failed", path.display());
    std::fs::remove_file(&source).expect("test setup");
}

pub fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .status()
        .expect("test setup");
    assert!(status.success(), "git {args:?} failed");
}

pub fn fixture() -> Fixture {
    fixture_at(TempDir::new().expect("test setup"))
}

/// A fixture in `dir`, which goes with it: for one that must be outside the system's temporary
/// folder, which some listings leave out.
pub fn fixture_at(dir: TempDir) -> Fixture {
    // macOS temp dirs are symlinks; git reports the resolved path.
    let root = dir.path().canonicalize().expect("test setup");
    let repo = root.join("demo");
    std::fs::create_dir(&repo).expect("test setup");
    git(&repo, &["init", "--quiet", "-b", "main"]);
    // Commits Swarmed makes for the user are the user's git's: give it a name, as a user has.
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "user.email", "test@example.com"]);
    std::fs::write(repo.join("README.md"), "demo\n").expect("test setup");
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "--quiet", "-m", "init"]);
    let paths = Paths {
        data_dir: root.join("data"),
        worktrees_root: root.join("worktrees"),
        claude_config: root.join("claude.json"),
        codex_config: root.join("codex.toml"),
        opencode_config_dir: root.join("opencode"),
        grok_config: root.join("grok/config.toml"),
        cursor_mcp: root.join("cursor/mcp.json"),
        // As on macOS: Chrome keeps the caches of profiles in the data directory apart.
        chrome_caches: Some(ChromeCaches {
            profiles: root.clone(),
            caches: root.join("caches"),
        }),
    };
    Fixture {
        _dir: dir,
        repo,
        paths,
    }
}

pub fn write_config(fx: &Fixture, toml: &str) {
    let path = fx.paths.project_config("demo");
    std::fs::create_dir_all(path.parent().expect("test setup")).expect("test setup");
    std::fs::write(path, toml).expect("test setup");
}

/// Claude Code's folder for the main account in the fixture, beside its config file.
pub fn claude_home(fx: &Fixture) -> PathBuf {
    fx.paths.claude_config.with_file_name(".claude")
}

/// Installs a plugin called `plugin` for the user in Claude Code's folder `home`, the only one
/// there, which brings the MCP servers `servers`.
pub fn claude_plugin(home: &Path, plugin: &str, servers: &serde_json::Value) {
    let root = home.join("plugins/cache").join(plugin);
    std::fs::create_dir_all(&root).expect("test setup");
    std::fs::write(root.join(".mcp.json"), servers.to_string()).expect("test setup");
    let installed = serde_json::json!({ "plugins": {
        format!("{plugin}@market"): [{ "scope": "user", "installPath": root }]
    }});
    let record = home.join("plugins/installed_plugins.json");
    std::fs::write(record, installed.to_string()).expect("test setup");
}

/// Has the branch in `worktree` bring the MCP servers `servers` in its `.mcp.json`, of which the
/// user approved `approved` in Claude Code: it writes that down where git does not track it.
pub fn branch_servers(worktree: &Path, servers: &serde_json::Value, approved: &[&str]) {
    let file = serde_json::json!({ "mcpServers": servers });
    std::fs::write(worktree.join(".mcp.json"), file.to_string()).expect("test setup");
    let settings = worktree.join(".claude");
    std::fs::create_dir_all(&settings).expect("test setup");
    let answers = serde_json::json!({ "enabledMcpjsonServers": approved });
    std::fs::write(settings.join("settings.local.json"), answers.to_string()).expect("test setup");
}

pub async fn core_with_project(fx: &Fixture) -> Core {
    let core =
        Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("test setup");
    core.project_add(&fx.repo, None).await.expect("test setup");
    core
}

/// Sets up the agent `id` beside Claude Code, run by a stand-in of which nothing is known. Its own
/// files are read by its id, as the real one's are.
pub fn another_agent(core: &mut Core, id: &str) {
    let info = AgentInfo {
        id: id.into(),
        name: id.into(),
        models: vec![],
        model_default: None,
        account_models: std::collections::BTreeMap::new(),
        default_model: None,
        capabilities: Capabilities::default(),
        usage: None,
    };
    core.add_agent(info, Arc::new(FakeBackend::default()));
}

/// A session of the task `one` on `agent`, with its agent running.
pub fn started_on(core: &Core, agent: &str) -> i64 {
    let options = SessionOptions {
        agent: Some(agent.into()),
        ..SessionOptions::default()
    };
    let session = core.session_new("demo", "one", &options).expect("creates");
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    session.id
}

/// The next published event, failing the test instead of hanging if the agent goes quiet.
pub async fn next(bus: &mut Receiver<SessionEvent>) -> SessionEvent {
    tokio::time::timeout(Duration::from_secs(5), bus.recv())
        .await
        .expect("the agent went quiet")
        .expect("the event stream closed")
}

/// One session's events up to and including the end of the turn, as they are stored: without
/// the pieces of replies that are only published.
pub async fn turn(bus: &mut Receiver<SessionEvent>, session_id: i64) -> Vec<AgentEvent> {
    let mut events = vec![];
    loop {
        let published = next(bus).await;
        let piece = matches!(published.event, AgentEvent::TextDelta { .. });
        if published.session_id != session_id || piece {
            continue;
        }
        let done = matches!(published.event, AgentEvent::TurnDone { .. });
        events.push(published.event);
        if done {
            return events;
        }
    }
}

/// Has `answers` come up with every short text Claude Code is asked for from now on, given what is
/// asked and the directory of the account it is asked on; and has new tasks and sessions named.
pub fn writes(
    core: &mut Core,
    answers: impl Fn(TextAsked, Option<PathBuf>) -> Answering + Send + Sync + 'static,
) {
    let claude = core.agents().into_iter().find(|agent| agent.id == CLAUDE);
    let backend = Arc::new(FakeBackend::writing(answers));
    core.add_agent(claude.expect("always there"), backend);
    core.set_names_sessions();
}

/// The answer `text` to a request for a short text, or that none came back.
pub fn answered(text: Option<String>) -> Answering {
    Box::pin(std::future::ready(text))
}

/// Has Claude Code answer every request to name a conversation with `answer` from now on, and keeps
/// what it was asked to name in `asked`.
pub fn names(core: &mut Core, answer: &'static str, asked: &Arc<std::sync::Mutex<Vec<String>>>) {
    let asked = Arc::clone(asked);
    writes(core, move |text, _account| {
        let named = (text.kind == TextKind::Title).then(|| {
            asked.lock().expect("not poisoned").push(text.input);
            answer.to_string()
        });
        answered(named)
    });
}

/// Has `answers` say from now on which models Claude Code offers, given the directory of the account
/// it is asked on, `None` for its own sign-in.
pub fn lists(
    core: &mut Core,
    answers: impl Fn(Option<PathBuf>) -> ModelsAsking + Send + Sync + 'static,
) {
    core.set_namer(Arc::new(Lists(answers)));
}

/// What [`lists`] has Claude Code's models asked of.
struct Lists<F>(F);

impl<F> fmt::Debug for Lists<F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Lists").finish_non_exhaustive()
    }
}

impl<F: Fn(Option<PathBuf>) -> ModelsAsking + Send + Sync> Namer for Lists<F> {
    fn models(&self, account: Option<PathBuf>) -> Option<ModelsAsking> {
        Some((self.0)(account))
    }
}

/// Waits until `folder` holds `count` entries at most, as the deletions moved out of the
/// way go on.
pub async fn until_left(folder: &Path, count: usize) {
    for _ in 0..500 {
        let left = std::fs::read_dir(folder).map_or(0, Iterator::count);
        if left <= count {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("{} still holds more than {count}", folder.display());
}

/// Has `minutes` go by for what sends a pull request's news by itself: all that was said in a
/// session, sent and paused is that much older.
pub fn minutes_pass(fx: &Fixture, minutes: i64) {
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    let older = "UPDATE session_events SET created_at = datetime(created_at, ?1)";
    db.execute(older, [format!("-{minutes} minutes")])
        .expect("writes");
    let mut kept = db
        .prepare("SELECT id, pull_fixes FROM tasks WHERE pull_fixes IS NOT NULL")
        .expect("reads");
    let kept = kept.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
    let kept: rusqlite::Result<Vec<(i64, String)>> = kept.expect("reads").collect();
    for (task, state) in kept.expect("reads") {
        let mut state: serde_json::Value = serde_json::from_str(&state).expect("json");
        let earlier = |at: &serde_json::Value| (at.as_i64().expect("a time") - minutes * 60).into();
        for sent in state["sent"].as_array_mut().expect("a list") {
            *sent = earlier(sent);
        }
        if let Some(paused_at) = state.get_mut("paused_at") {
            *paused_at = earlier(paused_at);
        }
        let write = "UPDATE tasks SET pull_fixes = ?2 WHERE id = ?1";
        db.execute(write, rusqlite::params![task, state.to_string()])
            .expect("writes");
    }
}
