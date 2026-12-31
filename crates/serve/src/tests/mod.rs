//! The server over a core with the scripted agent and one git repository, listening on
//! `127.0.0.1` at a port the system picks, called as a browser elsewhere calls it. The argument
//! names are the ones `ui/src/api/tauri.ts` sends, as in the app's own tests over IPC.

mod alike;
mod bypass;
mod callers;
mod client;
mod commands;
mod compressed;
mod core_types;
mod fingerprint;
mod kept;
mod listed;
mod panes;
mod phone_asks;
mod phone_beside;
mod phone_calls;
mod phone_connected;
mod phone_cut_off;
mod phone_direct;
mod phone_leaves;
mod phone_limits;
mod phone_listens;
mod phone_met;
mod phone_off;
mod phone_pairing;
mod phone_push;
mod phone_quiet;
mod phone_raw;
mod phone_relays;
mod phone_said;
mod phone_shell;
mod phone_strangers;
mod phone_world;
mod presses;
mod push_client;
mod push_held;
mod push_last;
mod push_told;
mod push_world;
mod security;
mod shared;
mod shell;
mod unasked_auto;
mod views;
mod working;

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use swarmed_core::agent::FakeBackend;
use swarmed_core::{AgentInfo, Core, Paths};
use tempfile::TempDir;
use tokio::runtime::Runtime;

use crate::Assets;
use crate::desk::Desk;
use crate::presses::Limits;
use crate::server::Listening;
use crate::watched::Watched;
use client::{Answer, Asked};
use phone_calls::Caller;

/// How long a wait for something the agent does may take: the whole suite runs at once.
const WAIT_LIMIT: Duration = Duration::from_secs(10);

/// The page the tests serve as the UI.
const INDEX: &str =
    "<!doctype html><title>Swarmed</title><script type=module src=/app.js></script>";

/// The agent `id`, of which nothing else is known.
fn agent(id: &str) -> AgentInfo {
    AgentInfo {
        id: id.to_owned(),
        name: id.to_owned(),
        models: vec![],
        model_default: None,
        account_models: BTreeMap::new(),
        default_model: None,
        hears_mid_turn: false,
        sends_to_background: false,
        usage: None,
    }
}

/// The UI's files, as the tests have them.
struct Files;

impl Assets for Files {
    fn get(&self, path: &str) -> Option<(Vec<u8>, String)> {
        match path {
            "index.html" => Some((INDEX.as_bytes().to_vec(), "text/html".to_owned())),
            "app.js" => Some((b"export {};".to_vec(), "text/javascript".to_owned())),
            _ => None,
        }
    }
}

/// A core served on loopback.
struct Served {
    _dir: TempDir,
    repo: PathBuf,
    core: Arc<Core>,
    runtime: Runtime,
    /// What the server shares with the phone app's way in.
    desk: Arc<Desk>,
    listening: Option<Listening>,
    address: SocketAddr,
    /// Where agents' views are served.
    views: SocketAddr,
    /// The phone that is in, once there is one ([`Served::phone`]).
    phone: OnceLock<Caller>,
    /// The commands called through [`Served::call`], to check that every one served was.
    called: Mutex<BTreeSet<String>>,
}

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .status()
        .expect("git runs");
    assert!(status.success(), "git {args:?} failed");
}

/// Where a core keeps its data, all of it in `root`.
fn paths_in(root: &Path) -> Paths {
    Paths {
        data_dir: root.join("data"),
        worktrees_root: root.join("worktrees"),
        claude_config: root.join("claude.json"),
        codex_config: root.join("codex.toml"),
        opencode_config_dir: root.join("opencode"),
        grok_config: root.join("grok/config.toml"),
        cursor_mcp: root.join("cursor/mcp.json"),
        chrome_caches: None,
    }
}

/// The server, over a core with the scripted agent and repository `demo`, added.
fn served() -> Served {
    served_with(Arc::new(Files))
}

/// The same, serving `assets` as the UI's files.
fn served_with(assets: Arc<dyn Assets>) -> Served {
    served_from(|core| Desk::new(core, assets))
}

/// The same, remembering presses as far as `limits` say.
fn served_remembering(limits: Limits) -> Served {
    served_from(|core| Desk::remembering(core, Arc::new(Files), limits))
}

/// The same, with `agents` to run sessions on beside Claude Code.
fn served_with_agents(agents: &[&str]) -> Served {
    served_made(agents, |core| Desk::new(core, Arc::new(Files)))
}

/// The same, with the desk `desk` makes over the core.
fn served_from(desk: impl FnOnce(Weak<Core>) -> Desk) -> Served {
    served_made(&[], desk)
}

/// The same, with `agents` and the desk `desk` makes over the core.
fn served_made(agents: &[&str], desk: impl FnOnce(Weak<Core>) -> Desk) -> Served {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().canonicalize().expect("temp dir resolves");
    let repo = root.join("demo");
    std::fs::create_dir(&repo).expect("repo dir");
    git(&repo, &["init", "--quiet", "-b", "main"]);
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "user.email", "test@example.com"]);
    std::fs::write(repo.join("README.md"), "demo\n").expect("readme");
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "--quiet", "-m", "init"]);
    let paths = paths_in(&root);
    let mut core = Core::with_backend(paths, Arc::new(FakeBackend::default())).expect("core opens");
    for id in agents {
        core.add_agent(agent(id), Arc::new(FakeBackend::default()));
    }
    let core = Arc::new(core);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    runtime
        .block_on(core.project_add(&repo, Some("demo")))
        .expect("adds the repository");
    let loopback: SocketAddr = "127.0.0.1:0".parse().expect("an address");
    let desk = Arc::new(desk(Arc::downgrade(&core)));
    let listening = runtime
        .block_on(async { Listening::start(&desk, &[loopback], false) })
        .expect("listens");
    let address = listening.bound()[0];
    let views = listening.views_bound()[0];
    Served {
        _dir: dir,
        repo,
        core,
        runtime,
        desk,
        listening: Some(listening),
        address,
        views,
        phone: OnceLock::new(),
        called: Mutex::new(BTreeSet::new()),
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        if let Some(phone) = self.phone.take() {
            self.runtime.block_on(phone.goes());
        }
        if let Some(listening) = self.listening.take() {
            self.runtime.block_on(listening.stop());
        }
    }
}

impl Served {
    /// Serves terminals, Claude Code's screens and the tasks' browsers and emulators too, or no
    /// longer, as the look in `lib.rs` says it to the server (`remote_shell`).
    fn shells(&self, shell: bool) {
        let listening = self.listening.as_ref().expect("listening");
        listening.shells_served(shell);
    }

    /// Has the server listen anew at another port, as when the port is changed in the settings.
    fn moves(&mut self) {
        let listening = self.listening.take().expect("listening");
        self.runtime.block_on(listening.stop());
        let loopback: SocketAddr = "127.0.0.1:0".parse().expect("an address");
        let listening = self
            .runtime
            .block_on(async { Listening::start(&self.desk, &[loopback], false) })
            .expect("listens");
        self.address = listening.bound()[0];
        self.views = listening.views_bound()[0];
        self.listening = Some(listening);
    }

    /// What each paired device shows, as the server noted it.
    fn watched(&self) -> &Watched {
        self.listening.as_ref().expect("listening").watched()
    }

    /// Sends `asked` to the server.
    fn send(&self, asked: &Asked<'_>) -> Answer {
        asked.send(self.address)
    }

    /// A token of a device paired as a browser pairs: a code made on the Mac, redeemed here.
    fn paired(&self) -> String {
        let code = self.core.pairing_start().expect("a code").code;
        let pairing = json!({ "code": code, "name": "Phone" });
        let answer = self.send(&Asked::new("POST", "/api/pair").json(&pairing));
        assert_eq!(answer.status, 200, "{answer:?}");
        let token = answer.json()["token"].as_str().expect("a token").to_owned();
        assert_ne!(token, "");
        token
    }

    /// Calls `command` with `arguments` as the device with `token`: over HTTP, or over iroh as the
    /// phone that is in ([`Served::phone`]).
    fn call(&self, token: &str, command: &str, arguments: &Value) -> Answer {
        let phone = self.phone.get().filter(|phone| phone.is(token));
        let answer = if let Some(phone) = phone {
            self.runtime.block_on(phone.calls(command, arguments))
        } else {
            let path = format!("/api/call/{command}");
            self.send(&Asked::new("POST", &path).token(token).json(arguments))
        };
        if answer.status != 404 {
            let mut called = self.called.lock().expect("the list of calls");
            called.insert(command.to_owned());
        }
        answer
    }

    /// What `command` answers, which must not be a refusal.
    #[allow(
        clippy::needless_pass_by_value,
        reason = "the tests write each call's arguments in place, with `json!`"
    )]
    fn ok(&self, token: &str, command: &str, arguments: Value) -> Value {
        let answer = self.call(token, command, &arguments);
        assert_eq!(answer.status, 200, "`{command}` failed: {answer:?}");
        answer.json()
    }

    /// The words `command` is refused with by the core.
    #[allow(
        clippy::needless_pass_by_value,
        reason = "the tests write each call's arguments in place, with `json!`"
    )]
    fn refused(&self, token: &str, command: &str, arguments: Value) -> String {
        let answer = self.call(token, command, &arguments);
        assert_eq!(answer.status, 422, "`{command}`: {answer:?}");
        answer.error()
    }

    /// Waits for session `id` to report an event `wanted` holds to, and returns it.
    #[track_caller]
    fn wait_for(&self, token: &str, id: &Value, wanted: impl Fn(&Value) -> bool) -> Value {
        self.wait_for_after(token, id, 0, wanted)
    }

    /// Waits for session `id` to report an event `wanted` holds to after its first `seen`
    /// events, and returns it: a restarted agent counts its requests from one again.
    #[track_caller]
    fn wait_for_after(
        &self,
        token: &str,
        id: &Value,
        seen: usize,
        wanted: impl Fn(&Value) -> bool,
    ) -> Value {
        let found = polled(|| {
            let events = self.ok(token, "session_events", json!({ "id": id }))["events"].take();
            let events = events.as_array().map_or(&[][..], Vec::as_slice);
            let after = events.get(seen..).unwrap_or_default();
            after.iter().rev().find(|e| wanted(e)).cloned()
        });
        found.unwrap_or_else(|| {
            let events = self.ok(token, "session_events", json!({ "id": id }))["events"].take();
            panic!("session {id} never reported what was waited for: {events}");
        })
    }

    #[track_caller]
    fn wait_for_event(&self, token: &str, id: &Value, kind: &str) -> Value {
        self.wait_for(token, id, |e| e["type"] == kind)
    }

    /// Waits until the turn in which session `id`'s agent said `text` has ended.
    #[track_caller]
    fn wait_for_end_of(&self, token: &str, id: &Value, text: &str) {
        self.wait_for(token, id, |e| e["type"] == "text" && e["text"] == text);
        let ended = polled(|| {
            let events = self.ok(token, "session_events", json!({ "id": id }))["events"].take();
            let events = events.as_array().cloned().unwrap_or_default();
            let said = events
                .iter()
                .rposition(|e| e["type"] == "text" && e["text"] == text)?;
            events[said..]
                .iter()
                .any(|e| e["type"] == "turn_done")
                .then_some(())
        });
        assert!(
            ended.is_some(),
            "the turn of session {id} that said `{text}` never ended"
        );
    }

    /// A task `name` of `demo` with one session asking before it acts, and the session's id.
    fn session_in(&self, token: &str, name: &str) -> Value {
        let task = json!({ "project": "demo", "name": name, "branch": null });
        self.ok(token, "task_new", task);
        let how = json!({ "model": null, "supervision": "ask", "effort": null });
        let options =
            json!({ "project": "demo", "task": name, "agent": null, "role": null, "how": how });
        self.ok(token, "session_new", options)["id"].clone()
    }
}

/// What `look` finds, looked for again every few milliseconds until [`WAIT_LIMIT`].
fn polled<T>(mut look: impl FnMut() -> Option<T>) -> Option<T> {
    let deadline = Instant::now() + WAIT_LIMIT;
    while Instant::now() < deadline {
        if let Some(found) = look() {
            return Some(found);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    None
}
