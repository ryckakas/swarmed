//! Calls the app's commands the way the UI does, by name with JSON arguments, on Tauri's mock
//! runtime. The argument names here are the ones `ui/src/api/tauri.ts` sends: if a command's
//! parameters are renamed, this is where it shows. Every command gets a call here: nobody can
//! look inside the native window from CI.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use swarmed_core::agent::{AgentEvent, FakeBackend, ModelsAsking, ModelsOffered};
use swarmed_core::{Core, Paths};
use tauri::http::HeaderMap;
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponse};
use tauri::test::{
    INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context, noop_assets,
};
use tauri::webview::InvokeRequest;
use tauri::{Listener, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tempfile::TempDir;

use crate::inbox::InboxPoke;
use crate::with_core;

#[path = "../../core/tests/fixtures/emulator_ports.rs"]
mod emulator_ports;

struct App {
    _dir: TempDir,
    repo: std::path::PathBuf,
    window: WebviewWindow<MockRuntime>,
    /// The page the commands are called from; Tauri checks it against what it serves.
    origin: Url,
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

/// The app on the mock runtime, over a core with the scripted agent and one git repository.
fn app() -> App {
    // Nothing listens on the discard port: a look for a new version fails at once.
    app_updating_from("https://127.0.0.1:9/latest.json")
}

/// The same app, looking for new versions of itself at `endpoint`.
fn app_updating_from(endpoint: &str) -> App {
    app_built(endpoint, |_| {})
}

/// The app, its core changed by `change` first.
fn app_built(endpoint: &str, change: impl FnOnce(&mut Core)) -> App {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().canonicalize().expect("temp dir resolves");
    let repo = root.join("demo");
    std::fs::create_dir(&repo).expect("repo dir");
    git(&repo, &["init", "--quiet", "-b", "main"]);
    // Commits Swarmed makes for the user are the user's git's: give it a name, as a user has.
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "user.email", "test@example.com"]);
    std::fs::write(repo.join("README.md"), "demo\n").expect("readme");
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
        chrome_caches: None,
    };
    let mut core = Core::with_backend(paths, Arc::new(FakeBackend::default())).expect("core opens");
    change(&mut core);
    let mut context = mock_context(noop_assets());
    let updater = json!({ "pubkey": "none", "endpoints": [endpoint] });
    context
        .config_mut()
        .plugins
        .0
        .insert("updater".to_string(), updater);
    let plugins = mock_builder().plugin(tauri_plugin_updater::Builder::new().build());
    let app = with_core(plugins, Arc::new(core))
        .build(context)
        .expect("app builds");
    let window = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
        .build()
        .expect("window builds");
    // The address Tauri serves the app from; a call from anywhere else counts as remote and is
    // refused. It differs by platform.
    let local = if cfg!(windows) {
        "http://tauri.localhost"
    } else {
        "tauri://localhost"
    };
    let origin = local.parse().expect("url parses");
    App {
        _dir: dir,
        repo,
        window,
        origin,
    }
}

impl App {
    /// A call of a command from the page at `url`, carrying `key` as the window's key.
    fn request(command: &str, arguments: Value, url: Url, key: &str) -> InvokeRequest {
        InvokeRequest {
            cmd: command.to_string(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url,
            body: InvokeBody::Json(arguments),
            headers: HeaderMap::default(),
            invoke_key: key.to_string(),
        }
    }

    /// Invokes a command as the UI would; `Err` holds the error the UI would be shown.
    fn invoke(&self, command: &str, arguments: Value) -> Result<Value, Value> {
        self.invoke_from(&self.origin, command, arguments)
    }

    /// Invokes a command as a page at `url` would, with the window's key.
    fn invoke_from(&self, url: &Url, command: &str, arguments: Value) -> Result<Value, Value> {
        let request = Self::request(command, arguments, url.clone(), INVOKE_KEY);
        let body = get_ipc_response(&self.window, request)?;
        body.deserialize::<Value>()
            .map_err(|e| json!(e.to_string()))
    }

    /// Whether a call of `command` carrying `key` is answered at all. A command that runs off
    /// the main thread answers a moment later, so it is waited for; a call that is refused
    /// over its key is never answered, however long that wait.
    fn answers(&self, command: &str, key: &str) -> bool {
        let request = Self::request(command, json!({}), self.origin.clone(), key);
        let (answered, answer) = std::sync::mpsc::channel::<bool>();
        let window: &tauri::Webview<MockRuntime> = self.window.as_ref();
        window.clone().on_message(
            request,
            Box::new(move |_webview, _command, response, _callback, _error| {
                answered
                    .send(matches!(response, InvokeResponse::Ok(_)))
                    .ok();
            }),
        );
        answer
            .recv_timeout(Duration::from_millis(500))
            .unwrap_or(false)
    }

    /// The folder Swarmed keeps its own files in, beside the repository.
    fn data_dir(&self) -> std::path::PathBuf {
        self.repo.with_file_name("data")
    }

    /// Calls `command` without waiting for its answer, which comes on the receiver: for one that
    /// waits on what the test does next, as a pick waits for the click.
    fn invoke_waiting(
        &self,
        command: &str,
        arguments: Value,
    ) -> std::sync::mpsc::Receiver<Result<Value, Value>> {
        let request = Self::request(command, arguments, self.origin.clone(), INVOKE_KEY);
        let (answered, answer) = std::sync::mpsc::channel();
        let window: &tauri::Webview<MockRuntime> = self.window.as_ref();
        window.clone().on_message(
            request,
            Box::new(move |_webview, _command, response, _callback, _error| {
                let value = match response {
                    InvokeResponse::Ok(body) => body
                        .deserialize::<Value>()
                        .map_err(|e| json!(e.to_string())),
                    InvokeResponse::Err(error) => Err(error.0),
                };
                answered.send(value).ok();
            }),
        );
        answer
    }

    fn ok(&self, command: &str, arguments: Value) -> Value {
        self.invoke(command, arguments)
            .unwrap_or_else(|error| panic!("`{command}` failed: {error}"))
    }

    /// Waits for the session to report an event of this type and returns it.
    fn wait_for_event(&self, id: &Value, kind: &str) -> Value {
        wait_for(self, id, kind, |e| e["type"] == kind)
    }

    /// Waits for the session's agent to say exactly `text` and returns that event.
    fn wait_for_text(&self, id: &Value, text: &str) -> Value {
        wait_for(self, id, text, |e| e["type"] == "text" && e["text"] == text)
    }
}

/// How long [`wait_for`] waits. Generous, since the whole suite runs at once: stopping a turn
/// and sending the next message took longer than two seconds under that load.
const WAIT_LIMIT: Duration = Duration::from_secs(10);

/// Asks session `id`'s agent for the account's usage, as the coins do: the answer is the
/// session's, and what it says is the account's usage for every session.
fn usage_asked(app: &App, id: &Value) {
    // Claude Code keeps no copy of the figures here, so the question goes at once.
    let ask = app.ok("session_usage_refresh", json!({ "id": id }));
    assert_eq!(ask, json!({ "waits_until": null, "copy_fetched_at": null }));
    let usage = app.wait_for_event(id, "usage_limits");
    assert_eq!(usage["limits"][0]["kind"], "session");
    let accounts = app.ok("account_usages", json!({}));
    let claude = json!({ "agent": "claude", "account": null });
    assert_eq!(accounts[0]["agent"], claude["agent"]);
    assert_eq!(accounts[0]["account"], claude["account"]);
    assert_eq!(accounts[0]["usage"]["windows"][0]["kind"], "five_hour");
    assert_eq!(accounts[0]["usage"]["windows"][0]["used"], 0.36);
    assert_eq!(accounts[1]["agent"], "codex");
    assert_eq!(accounts[1]["usage"]["windows"], json!([]));
}

/// Lets session `id`, which a usage limit stops, go on by itself when the limit resets, as the
/// limit's line in the transcript does, and cancels that, as the clock in the sidebar does.
fn continued_at_reset(app: &App, id: &Value) {
    app.ok("session_send", json!({ "id": id, "text": "refuse 3600" }));
    let refused = |e: &Value| e["type"] == "turn_done" && e["result"] == "usage limit reached";
    wait_for(app, id, "the refused turn's end", refused);
    let at = app.ok("session_continue_at_reset", json!({ "id": id }));
    let set = app.wait_for_event(id, "continuation");
    assert_eq!(set["at"], at);
    let continue_at = |app: &App| {
        let tasks = &app.ok("overview", json!({}))[0]["tasks"];
        let sessions = tasks
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|task| task["sessions"].as_array().cloned().unwrap_or_default());
        let session = sessions.into_iter().find(|session| &session["id"] == id);
        session.map(|session| session["continue_at"].clone())
    };
    assert_eq!(continue_at(app), Some(at));
    app.ok("session_continue_cancel", json!({ "id": id }));
    assert_eq!(continue_at(app), Some(json!(null)));
}

/// Goes on with session `id` once its agent stopped with an error, as the inbox's and the
/// transcript's Go on do; refused before, while it has not.
/// Changes `session`'s settings as the header does, its compact window with them, and checks
/// what comes back. A new session is on Claude Code's own `auto`.
fn configured(app: &App, id: &Value, session: &Value) {
    assert_eq!(session["compact_window"], json!(null));
    let how = json!({
        "model": "opus", "supervision": "ask", "effort": "high", "fast": true,
        "compact_window": 1_000_000,
    });
    let changed = app.ok("session_configure", json!({ "id": id, "how": how }));
    assert_eq!(
        (&changed["model"], &changed["supervision"], &changed["fast"]),
        (&json!("opus"), &json!("ask"), &json!(true))
    );
    assert_eq!(changed["compact_window"], 1_000_000);
}

fn went_on(app: &App, id: &Value) {
    let refused = app.invoke("session_go_on", json!({ "id": id }));
    let said = refused.expect_err("it has not stopped with an error");
    assert!(
        said.as_str()
            .is_some_and(|said| said.contains("has not stopped with an error")),
        "{said}"
    );
    app.ok("session_send", json!({ "id": id, "text": "crash" }));
    let failed = |e: &Value| e["type"] == "exited" && e["code"] == 1;
    wait_for(app, id, "the agent's exit with an error", failed);
    agent_gone(app, id);
    app.ok("session_go_on", json!({ "id": id }));
    let sent = |e: &Value| e["type"] == "user_message" && e["after_error"] == true;
    wait_for(app, id, "the message that goes on", sent);
    let answered =
        |e: &Value| e["type"] == "text" && e["text"] == "echo: Continue where you stopped.";
    wait_for(app, id, "the agent's answer", answered);
}

/// Waits until the agent of session `id` has gone from this process: the lock it held while it
/// ran (`elsewhere.rs`) is free again. Its exit is recorded a moment before.
fn agent_gone(app: &App, id: &Value) {
    let lock = app.data_dir().join(format!("run/sessions/{id}.lock"));
    let deadline = Instant::now() + WAIT_LIMIT;
    while Instant::now() < deadline {
        let file = std::fs::File::open(&lock).expect("the run's lock");
        if file.try_lock().is_ok() {
            file.unlock().expect("lets go");
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the agent of session {id} never went");
}

/// Turns Remote Control of session `id` on, as the session's header does, and off again.
fn remote_control(app: &App, id: &Value) {
    app.ok("session_remote_control", json!({ "id": id, "on": true }));
    let on = |e: &Value| e["type"] == "remote_control" && e["state"] == "on";
    let reached = wait_for(app, id, "Remote Control's address", on);
    let url = reached["url"].as_str().unwrap_or_default();
    assert!(url.starts_with("https://claude.ai/code/"), "{reached}");
    app.ok("session_remote_control", json!({ "id": id, "on": false }));
    let off = |e: &Value| e["type"] == "remote_control" && e["state"] == "off";
    wait_for(app, id, "Remote Control off", off);
}

/// Waits until the turn in which session `id`'s agent said `text` has ended. A message sent
/// before that goes into a turn under way, which the window never does: it queues it.
fn wait_for_end_of(app: &App, id: &Value, text: &str) {
    let deadline = Instant::now() + WAIT_LIMIT;
    while Instant::now() < deadline {
        let events = app.ok("session_events", json!({ "id": id }))["events"].take();
        let events = events.as_array().cloned().unwrap_or_default();
        let said = events
            .iter()
            .rposition(|e| e["type"] == "text" && e["text"] == text);
        let ended = said.is_some_and(|at| events[at..].iter().any(|e| e["type"] == "turn_done"));
        if ended {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the turn of session {id} that said `{text}` never ended");
}

fn wait_for(app: &App, id: &Value, what: &str, wanted: impl Fn(&Value) -> bool) -> Value {
    let deadline = Instant::now() + WAIT_LIMIT;
    while Instant::now() < deadline {
        let events = app.ok("session_events", json!({ "id": id }))["events"].take();
        let found = events
            .as_array()
            .into_iter()
            .flatten()
            .rev()
            .find(|e| wanted(e));
        if let Some(event) = found {
            return event.clone();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("session {id} never reported `{what}`");
}

#[test]
fn the_ui_can_go_from_an_empty_app_to_an_answered_permission_request() {
    let app = app();
    assert_eq!(app.ok("overview", json!({})), json!([]));
    assert_eq!(app.ok("agents", json!({}))[0]["id"], "claude");

    let project = app.ok("project_add", json!({ "path": app.repo, "name": null }));
    assert_eq!(project["name"], "demo");
    git(&app.repo, &["branch", "feature/existing"]);
    let choices = app.ok("branch_choices", json!({ "project": "demo" }));
    assert_eq!(
        choices,
        json!({ "base": "main", "existing": ["feature/existing"] })
    );
    let on_branch = json!({ "project": "demo", "name": "two", "branch": "feature/existing" });
    assert_eq!(app.ok("task_new", on_branch)["branch"], "feature/existing");
    let task = app.ok(
        "task_new",
        json!({ "project": "demo", "name": "one", "branch": null }),
    );
    assert_eq!(
        (&task["name"], &task["setup"]),
        (&json!("one"), &json!("ok"))
    );
    let session = app.ok(
        "session_new",
        json!({ "project": "demo", "task": "one", "agent": null, "how": { "model": null, "supervision": "ask", "effort": null } }),
    );
    let id = &session["id"];

    app.ok("session_send", json!({ "id": id, "text": "run: ls" }));
    let request = app.wait_for_event(id, "permission_request");
    waits_only_for(&app, id, &request);
    let overview = app.ok("overview", json!({}));
    assert_eq!(overview[0]["tasks"][1]["running"], json!([id]));
    assert_eq!(overview[0]["tasks"][1]["sessions"][0]["title"], "run: ls");

    // Each command comes with what Swarmed does with it when it is sent.
    for asked_for in [json!({ "id": id }), json!({ "id": null })] {
        let commands = app.ok("slash_commands", asked_for);
        let listed = commands.as_array().expect("a list");
        let shown = json!({ "name": "context", "kind": "screen", "note": "" });
        let sent = json!({ "name": "review", "kind": "prompt", "note": "" });
        assert!(
            listed.contains(&shown) && listed.contains(&sent),
            "{commands}"
        );
    }
    app.ok(
        "session_allow",
        json!({ "id": id, "requestId": request["request_id"] }),
    );
    let result = app.wait_for_event(id, "tool_result");
    assert_eq!(result["is_error"], false);
    app.wait_for_event(id, "turn_done");

    unread_until_marked_read(&app, id);
}

/// A read of what session `id` still waits on holds `request` alone, and goes as far as a read
/// of everything.
fn waits_only_for(app: &App, id: &Value, request: &Value) {
    let whole = app.ok("session_events", json!({ "id": id, "waiting": false }));
    assert!(whole["events"].as_array().is_some_and(|all| all.len() > 1));
    let waiting = app.ok("session_events", json!({ "id": id, "waiting": true }));
    let expected = json!({ "events": [request], "upto": whole["upto"] });
    assert_eq!(waiting, expected);
}

/// The finished turn of session `id`, the second task's first, is unread until the UI says the
/// user has seen it; the overview says when the session was last active and since when it
/// stands as it does, in seconds since 1970, and marking it read keeps the latter current.
fn unread_until_marked_read(app: &App, id: &Value) {
    let listed = || app.ok("overview", json!({}))[0]["tasks"][1]["sessions"][0].clone();
    let since = |session: &Value| session["status_since"].as_i64().expect("a time");
    let answered = listed();
    assert_eq!(answered["unread"], true);
    let active_at = answered["active_at"].as_i64().expect("a time");
    assert!(active_at > 1_700_000_000, "{answered}");
    assert!(since(&answered) > 1_700_000_000, "{answered}");
    app.ok("session_mark_read", json!({ "id": id }));
    let read = listed();
    assert_eq!(read["unread"], false);
    assert!(since(&read) >= since(&answered), "{read}");
}

/// The first bytes of a PNG, which is all the core looks at, in base64.
const PNG: &str = "iVBORw0KGgo=";

#[test]
fn the_ui_can_paste_an_image_into_a_message_and_show_it_again() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    app.ok(
        "task_new",
        json!({ "project": "demo", "name": "one", "branch": null }),
    );
    let session = app.ok(
        "session_new",
        json!({ "project": "demo", "task": "one", "agent": null, "how": { "model": null, "supervision": "ask", "effort": null } }),
    );
    let id = &session["id"];
    let root = app.ok("attachments_root", json!({}));
    let root = Path::new(root.as_str().expect("a path"));
    let folder = root.join(id.to_string());

    let kept = app.ok("session_images_keep", json!({ "id": id, "images": [PNG] }));
    let path = kept[0].as_str().expect("a path").to_string();
    assert_eq!(Path::new(&path), folder.join("pasted-1.png"));
    let shown = app.ok("session_image", json!({ "id": id, "path": path }));
    assert_eq!(shown, json!(format!("data:image/png;base64,{PNG}")));
    // A format agents do not read is refused, saying what it is; so is reading elsewhere.
    let tiff = app.invoke(
        "session_images_keep",
        json!({ "id": id, "images": ["SUkqAA=="] }),
    );
    assert_eq!(
        tiff,
        Err(json!(
            "a TIFF image cannot be attached: agents read only PNG, JPEG, GIF and WebP images"
        ))
    );
    let readme = app.repo.join("README.md");
    for command in ["session_image", "session_image_open"] {
        let outside = app.invoke(command, json!({ "id": id, "path": readme }));
        assert!(outside.is_err(), "{command}: {outside:?}");
    }

    // Its path is attached like any file's.
    let sent = json!({ "id": id, "text": "look", "files": [path] });
    app.ok("session_send", sent);
    let message = app.wait_for_event(id, "user_message");
    assert_eq!(
        message["text"],
        format!("look\n\nAttached files:\n- {path}")
    );
    // The folder goes with the session, when it goes for good.
    app.ok("session_close", json!({ "id": id, "withWorkers": false }));
    assert!(folder.exists());
    app.ok("session_delete", json!({ "id": id }));
    assert!(!folder.exists());
}

#[test]
fn the_ui_can_read_an_image_attached_from_the_worktree_to_draw_on_it() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = app.ok(
        "task_new",
        json!({ "project": "demo", "name": "one", "branch": null }),
    );
    let session = app.ok(
        "session_new",
        json!({ "project": "demo", "task": "one", "agent": null, "how": { "model": null, "supervision": "ask", "effort": null } }),
    );
    let id = &session["id"];
    let worktree = Path::new(task["worktree_path"].as_str().expect("a path"));
    let shot = worktree.join("shot.png");
    std::fs::write(&shot, b"\x89PNG\r\n\x1a\n").expect("writes");

    let shown = app.ok("session_worktree_image", json!({ "id": id, "path": shot }));
    assert_eq!(shown, json!(format!("data:image/png;base64,{PNG}")));
    // A file in the worktree that is no image is refused, saying which.
    let readme = worktree.join("README.md");
    let refused = app.invoke(
        "session_worktree_image",
        json!({ "id": id, "path": readme }),
    );
    assert_eq!(
        refused,
        Err(json!(
            "`README.md` cannot be attached: agents read only PNG, JPEG, GIF and WebP images"
        ))
    );
    // A pasted image is read by `session_image`, not here: it is not in the worktree.
    let kept = app.ok("session_images_keep", json!({ "id": id, "images": [PNG] }));
    let pasted = kept[0].as_str().expect("a path").to_string();
    let outside = app.invoke(
        "session_worktree_image",
        json!({ "id": id, "path": pasted }),
    );
    assert_eq!(
        outside,
        Err(json!(format!(
            "`{pasted}` is not a path inside the worktree"
        )))
    );
    let up = app.invoke(
        "session_worktree_image",
        json!({ "id": id, "path": "../x" }),
    );
    assert_eq!(up, Err(json!("`../x` is not a path inside the worktree")));
}

#[test]
fn the_ui_can_export_a_conversation_to_the_path_the_save_dialog_chose() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    app.ok(
        "task_new",
        json!({ "project": "demo", "name": "one", "branch": null }),
    );
    let session = app.ok(
        "session_new",
        json!({ "project": "demo", "task": "one", "agent": null, "how": { "model": null, "supervision": "ask", "effort": null } }),
    );
    let id = &session["id"];
    app.ok("session_send", json!({ "id": id, "text": "hello there" }));
    app.wait_for_event(id, "turn_done");
    let parts = json!({ "thinking": false, "tools": true, "results": false, "terminal": false, "images": false });
    let path = app.data_dir().join("conversation.md");
    let saved = app.ok(
        "session_export",
        json!({ "id": id, "format": "markdown", "parts": parts, "path": path }),
    );
    assert_eq!(saved, Value::Null);
    let written = std::fs::read_to_string(&path).expect("written");
    assert!(written.starts_with("# hello there\n"), "{written}");
    assert!(written.contains("### User\n\nhello there\n"), "{written}");
    // Only a whole path ending as the format's files do is written to.
    let text = app.data_dir().join("conversation.txt");
    let refused = app.invoke(
        "session_export",
        json!({ "id": id, "format": "markdown", "parts": parts, "path": text }),
    );
    assert_eq!(
        refused,
        Err(json!(format!(
            "an export goes to a whole path ending in .md or .markdown, not {}",
            text.display()
        )))
    );
    assert!(!text.exists());
}

#[test]
fn the_ui_can_show_the_image_a_tool_returned_from_the_path_on_its_result() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    app.ok(
        "task_new",
        json!({ "project": "demo", "name": "one", "branch": null }),
    );
    let session = app.ok(
        "session_new",
        json!({ "project": "demo", "task": "one", "agent": null, "how": { "model": null, "supervision": "auto", "effort": null } }),
    );
    let id = &session["id"];
    app.ok("session_send", json!({ "id": id, "text": "screenshot" }));
    let result = app.wait_for_event(id, "tool_result");
    assert_eq!(result["content"], "Took the viewport screenshot\n[image]");
    // The paths alone: what the image shows never reaches the window but by asking for it.
    assert_eq!(result.get("returned"), None);
    let path = result["images"][0].as_str().expect("a path").to_string();
    let shown = app.ok("session_image", json!({ "id": id, "path": path }));
    assert!(
        shown
            .as_str()
            .expect("an address")
            .starts_with("data:image/png;base64,")
    );
    let usage = app.ok("usage", json!({}));
    assert!(usage["images_bytes"].as_u64().expect("a size") > 0);
}

/// Closed, a session is still kept; deleted, it is gone for good.
fn deleted_for_good(app: &App, id: &Value) {
    assert_eq!(app.ok("overview", json!({}))[0]["tasks"][0]["closed"], 1);
    app.ok("session_delete", json!({ "id": id }));
    assert_eq!(app.ok("overview", json!({}))[0]["tasks"][0]["closed"], 0);
    assert!(app.invoke("session_events", json!({ "id": id })).is_err());
}

/// Calls the commands of a Claude Code opened in the session's terminal, as the UI does. The
/// fake agent's screen is `echo`, which ends by itself: typed into, it may be gone already.
fn claude_code_in_a_terminal(app: &App, id: &Value, size: &Value) {
    let mut open = size.clone();
    open["command"] = json!("vim");
    let opened = app.ok("claude_terminal_open", open.clone());
    assert_eq!((&opened["replay"], &opened["end"]), (&json!(""), &json!(0)));
    let gone = Err(json!(format!("session {id} has no terminal open")));
    for (command, arguments) in [
        ("claude_terminal_write", json!({ "id": id, "data": "q" })),
        ("claude_terminal_resize", size.clone()),
    ] {
        let answer = app.invoke(command, arguments);
        assert!(answer.is_ok() || answer == gone, "{command}: {answer:?}");
    }
    app.ok("claude_terminal_close", json!({ "id": id }));
    // A session that is no interactive helper has no helper's terminal to show.
    assert_eq!(
        app.invoke("helper_terminal_open", size.clone()),
        Err(json!("that session is no interactive helper"))
    );
    // One Swarmed refuses is not opened this way either.
    open["command"] = json!("cd");
    assert_eq!(
        app.invoke("claude_terminal_open", open),
        Err(json!(
            "/cd is not opened in Claude Code's own terminal from Swarmed"
        ))
    );
}

#[test]
fn the_ui_can_put_projects_tasks_and_sessions_in_order() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    for name in ["one", "two"] {
        let task = json!({ "project": "demo", "name": name, "branch": null });
        app.ok("task_new", task);
    }
    let tasks = |app: &App| -> Vec<Value> {
        let overview = app.ok("overview", json!({}));
        let tasks = overview[0]["tasks"].as_array().cloned().unwrap_or_default();
        tasks.iter().map(|task| task["name"].clone()).collect()
    };
    app.ok(
        "task_move",
        json!({ "project": "demo", "task": "two", "by": -1 }),
    );
    assert_eq!(tasks(&app), [json!("two"), json!("one")]);
    // One repository has nowhere to go, which is no error.
    app.ok("project_move", json!({ "project": "demo", "by": 1 }));

    let how = json!({ "model": null, "supervision": "auto", "effort": null });
    let new = |app: &App| {
        let options = json!({ "project": "demo", "task": "one", "agent": null, "how": how });
        app.ok("session_new", options)["id"].clone()
    };
    let (first, second) = (new(&app), new(&app));
    app.ok("session_move", json!({ "id": second, "by": -1 }));
    let overview = app.ok("overview", json!({}));
    let one = &overview[0]["tasks"][1]["sessions"];
    assert_eq!((&one[0]["id"], &one[1]["id"]), (&second, &first));
    app.invoke("cloud_task_move", json!({ "id": 999, "by": 1 }))
        .expect_err("no such cloud task");
}

#[test]
fn the_ui_can_pin_projects_tasks_and_sessions() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    for name in ["one", "two"] {
        let task = json!({ "project": "demo", "name": name, "branch": null });
        app.ok("task_new", task);
    }
    app.ok("project_pin", json!({ "project": "demo", "pinned": true }));
    app.ok(
        "task_pin",
        json!({ "project": "demo", "task": "two", "pinned": true }),
    );
    let how = json!({ "model": null, "supervision": "auto", "effort": null });
    let options = json!({ "project": "demo", "task": "two", "agent": null, "how": how });
    let (first, second) = (
        app.ok("session_new", options.clone())["id"].clone(),
        app.ok("session_new", options)["id"].clone(),
    );
    app.ok("session_pin", json!({ "id": second, "pinned": true }));
    let overview = app.ok("overview", json!({}));
    let demo = &overview[0];
    assert_eq!(demo["pinned"], json!(true));
    let two = &demo["tasks"][0];
    assert_eq!(
        (&two["name"], &two["pinned"]),
        (&json!("two"), &json!(true))
    );
    let sessions = &two["sessions"];
    assert_eq!((&sessions[0]["id"], &sessions[1]["id"]), (&second, &first));
    assert_eq!(sessions[0]["pinned"], json!(true));
    app.ok("session_pin", json!({ "id": second, "pinned": false }));
    app.invoke("session_pin", json!({ "id": 999, "pinned": true }))
        .expect_err("no such session");
}

#[test]
fn the_ui_can_mute_a_repository_and_try_how_a_notice_sounds() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let muted = || app.ok("overview", json!({}))[0]["muted"].clone();
    assert_eq!(muted(), json!(false));
    app.ok("project_mute", json!({ "project": "demo", "muted": true }));
    assert_eq!(muted(), json!(true));
    app.ok("project_mute", json!({ "project": "demo", "muted": false }));
    assert_eq!(muted(), json!(false));
    app.invoke(
        "project_mute",
        json!({ "project": "nowhere", "muted": true }),
    )
    .expect_err("no such project");

    // The sounds of this system, if it has any: none off macOS.
    let sounds = app.ok("notify_sounds", json!({}));
    assert!(sounds.is_array(), "{sounds}");
    // Shown by the system, on macOS alone and never under test.
    assert_eq!(
        app.ok("notify_try", json!({ "sound": "Glass" })),
        json!(null)
    );
}

#[test]
fn the_ui_can_highlight_tasks_and_sessions_where_they_are() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);
    let how = json!({ "model": null, "supervision": "auto", "effort": null });
    let options = json!({ "project": "demo", "task": "one", "agent": null, "how": how });
    let (first, second) = (
        app.ok("session_new", options.clone())["id"].clone(),
        app.ok("session_new", options)["id"].clone(),
    );
    app.ok(
        "task_highlight",
        json!({ "project": "demo", "task": "one", "colour": "purple" }),
    );
    app.ok(
        "session_highlight",
        json!({ "id": second, "colour": "blue" }),
    );
    let one = &app.ok("overview", json!({}))[0]["tasks"][0];
    assert_eq!(one["highlight"], json!("purple"));
    let sessions = &one["sessions"];
    // Highlighted, it stays where it was.
    assert_eq!((&sessions[0]["id"], &sessions[1]["id"]), (&first, &second));
    assert_eq!(
        (&sessions[0]["highlight"], &sessions[1]["highlight"]),
        (&json!(null), &json!("blue"))
    );
    app.ok("session_highlight", json!({ "id": second, "colour": null }));
    app.ok(
        "task_highlight",
        json!({ "project": "demo", "task": "one", "colour": "none" }),
    );
    let one = &app.ok("overview", json!({}))[0]["tasks"][0];
    assert_eq!(
        (&one["highlight"], &one["sessions"][1]["highlight"]),
        (&json!(null), &json!(null))
    );
    app.invoke(
        "session_highlight",
        json!({ "id": second, "colour": "teal" }),
    )
    .expect_err("not a colour");
    app.invoke("session_highlight", json!({ "id": 999, "colour": "red" }))
        .expect_err("no such session");
}

#[test]
fn the_ui_can_snooze_a_session_and_wake_it() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);
    let how = json!({ "model": null, "supervision": "auto", "effort": null });
    let options = json!({ "project": "demo", "task": "one", "agent": null, "how": how });
    let (first, second) = (
        app.ok("session_new", options.clone())["id"].clone(),
        app.ok("session_new", options)["id"].clone(),
    );
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after 1970")
        .as_secs();
    let later = i64::try_from(now).expect("fits") + 3600;
    app.ok("session_snooze", json!({ "id": second, "until": later }));
    let sessions = &app.ok("overview", json!({}))[0]["tasks"][0]["sessions"];
    // Still among its task's sessions: the window decides what is out of sight.
    assert_eq!((&sessions[0]["id"], &sessions[1]["id"]), (&first, &second));
    assert_eq!(
        (&sessions[0]["snoozed_until"], &sessions[1]["snoozed_until"]),
        (&json!(null), &json!(later))
    );
    app.ok("session_snooze", json!({ "id": second, "until": null }));
    let sessions = &app.ok("overview", json!({}))[0]["tasks"][0]["sessions"];
    assert_eq!(sessions[1]["snoozed_until"], json!(null));
    app.invoke(
        "session_snooze",
        json!({ "id": second, "until": later - 7200 }),
    )
    .expect_err("a time that has passed");
    app.ok(
        "session_close",
        json!({ "id": first, "withWorkers": false }),
    );
    app.invoke("session_snooze", json!({ "id": first, "until": later }))
        .expect_err("a closed session");
    app.invoke("session_snooze", json!({ "id": 999, "until": later }))
        .expect_err("no such session");
}

#[test]
fn the_ui_can_have_a_session_work_for_another_across_tasks() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    for name in ["one", "two"] {
        app.ok(
            "task_new",
            json!({ "project": "demo", "name": name, "branch": null }),
        );
    }
    let how = json!({ "model": null, "supervision": "auto", "effort": null });
    let new = |task: &str| {
        let options = json!({ "project": "demo", "task": task, "agent": null, "how": how });
        app.ok("session_new", options)["id"].clone()
    };
    let (planner, implementer) = (new("one"), new("two"));
    let set = app.ok(
        "session_set_parent",
        json!({ "id": implementer, "parent": planner }),
    );
    assert_eq!(set["parent"], planner);
    let two = &app.ok("overview", json!({}))[0]["tasks"][1];
    assert_eq!(two["sessions"][0]["parent"], planner);
    assert_eq!(two["sessions"][0]["spawned"], json!(false));
    app.invoke(
        "session_set_parent",
        json!({ "id": planner, "parent": implementer }),
    )
    .expect_err("a session cannot work for one that works for it");
    let unset = app.ok(
        "session_set_parent",
        json!({ "id": implementer, "parent": null }),
    );
    assert_eq!(unset["parent"], json!(null));
}

#[test]
fn the_ui_can_close_a_session_with_those_that_work_for_it_and_put_a_task_away_with_them() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    for name in ["one", "two"] {
        app.ok(
            "task_new",
            json!({ "project": "demo", "name": name, "branch": null }),
        );
    }
    let how = json!({ "model": null, "supervision": "auto", "effort": null });
    let new = |task: &str| {
        let options = json!({ "project": "demo", "task": task, "agent": null, "how": how });
        app.ok("session_new", options)["id"].clone()
    };
    // An architect in one, a planner for it in two, an implementer for that in one.
    let (architect, planner, implementer) = (new("one"), new("two"), new("one"));
    for (id, parent) in [(&planner, &architect), (&implementer, &planner)] {
        app.ok("session_set_parent", json!({ "id": id, "parent": parent }));
    }

    let under = app.ok(
        "session_descendants",
        json!({ "id": architect, "closed": false }),
    );
    let listed: Vec<_> = under
        .as_array()
        .expect("a list")
        .iter()
        .map(|one| {
            (
                one["session"]["id"].clone(),
                one["depth"].clone(),
                one["closed"].clone(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            (planner.clone(), json!(1), json!(false)),
            (implementer.clone(), json!(2), json!(false))
        ]
    );
    let elsewhere = app.ok(
        "task_descendants_elsewhere",
        json!({ "project": "demo", "name": "one" }),
    );
    assert_eq!(elsewhere[0]["session"]["id"], planner);
    assert_eq!(elsewhere.as_array().map(Vec::len), Some(1));

    // Closed alone, the planner leaves the implementer open; with them, the deepest first.
    let closed = app.ok(
        "session_close",
        json!({ "id": planner, "withWorkers": false }),
    );
    assert_eq!(closed, json!([planner]));
    let left = app.ok(
        "session_descendants",
        json!({ "id": architect, "closed": true }),
    );
    assert_eq!(left[0]["closed"], json!(true));
    assert_eq!(left[1]["session"]["id"], implementer);
    let closed = app.ok(
        "session_close",
        json!({ "id": architect, "withWorkers": true }),
    );
    assert_eq!(closed, json!([implementer, architect]));

    let done = json!({ "project": "demo", "name": "two", "closeWorkers": true });
    assert_eq!(app.ok("task_done", done), json!([]));
}

#[test]
fn the_ui_can_give_a_session_a_role_at_its_start_and_after() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    app.ok(
        "task_new",
        json!({ "project": "demo", "name": "one", "branch": null }),
    );
    let roles = app.ok("roles", json!({}));
    let names: Vec<&str> = roles
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|role| role["name"].as_str())
        .collect();
    assert_eq!(names, ["architect", "planner", "implementer", "reviewer"]);
    assert_eq!(
        roles[1]["starts"],
        json!(["implementer", "reviewer", "planner"])
    );
    assert_eq!(roles[1]["child"], "implementer");
    assert_eq!(roles[1]["changes_files"], false);
    assert_eq!(roles[1]["approved_supervision"], "auto");
    // A reviewer starts in Auto, and starts no sessions: the session it works for hands its
    // fixes on.
    let reviewer = (
        &roles[3]["supervision"],
        &roles[3]["starts"],
        &roles[3]["child"],
    );
    assert_eq!(reviewer, (&json!("auto"), &json!([]), &json!(null)));
    assert_eq!(roles[3]["approved_supervision"], json!(null));
    assert!(roles[1]["description"].is_string());

    let how = json!({ "model": null, "supervision": "auto", "effort": null });
    let options = json!({
        "project": "demo", "task": "one", "agent": null, "role": "planner", "how": how,
    });
    let session = app.ok("session_new", options);
    assert_eq!(session["role"], "planner");
    let id = &session["id"];
    let changed = app.ok("session_set_role", json!({ "id": id, "role": "reviewer" }));
    assert_eq!(changed["role"], "reviewer");
    assert_eq!(changed["supervision"], "auto");
    let tree = app.ok("overview", json!({}));
    assert_eq!(tree[0]["tasks"][0]["sessions"][0]["role"], "reviewer");
    app.invoke("session_set_role", json!({ "id": id, "role": "boss" }))
        .expect_err("no such role");
    let off = app.ok("session_set_role", json!({ "id": id, "role": null }));
    assert_eq!(off["role"], json!(null));

    // A task's first session is given one as it starts.
    let start = json!({
        "branch": null, "environment": null, "agent": null, "role": "architect",
        "how": { "model": null, "supervision": "plan", "effort": null, "fast": false },
        "title": null, "prompt": "Shape the export", "files": [], "images": [],
    });
    let started = app.ok(
        "task_start",
        json!({ "project": "demo", "name": "export", "start": start }),
    );
    assert_eq!(started["session"]["role"], "architect");
}

#[test]
fn the_ui_can_put_a_task_away_and_bring_it_back() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);
    let which = json!({ "project": "demo", "name": "one" });
    let done = json!({ "project": "demo", "name": "one", "closeWorkers": false });
    assert_eq!(app.ok("task_done", done), json!([]));
    let one = &app.ok("overview", json!({}))[0]["tasks"][0];
    assert!(one["done_at"].is_i64(), "{one}");
    assert_eq!(one["done_why"], json!("hand"));
    app.ok("task_undone", which);
    let one = &app.ok("overview", json!({}))[0]["tasks"][0];
    assert_eq!(
        (&one["done_at"], &one["done_why"]),
        (&json!(null), &json!(null))
    );
    app.invoke(
        "task_done",
        json!({ "project": "demo", "name": "nope", "closeWorkers": false }),
    )
    .expect_err("no such task");
}

#[test]
fn the_ui_can_deny_interrupt_and_remove() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    app.ok(
        "task_new",
        json!({ "project": "demo", "name": "one", "branch": null }),
    );
    let session = app.ok(
        "session_new",
        json!({ "project": "demo", "task": "one", "agent": null, "how": { "model": null, "supervision": "auto", "effort": "high" } }),
    );
    let id = &session["id"];
    assert_eq!(session["supervision"], "auto");
    // Before anything is said the agent can still be chosen; one that is not set up cannot.
    let same = app.ok("session_set_agent", json!({ "id": id, "agent": "claude" }));
    assert_eq!(same["agent"], "claude");
    let unknown = json!({ "id": id, "agent": "nope" });
    app.invoke("session_set_agent", unknown)
        .expect_err("not an agent");

    app.ok("session_send", json!({ "id": id, "text": "run: rm -rf /" }));
    let request = app.wait_for_event(id, "permission_request");
    let deny = json!({ "id": id, "requestId": request["request_id"], "reason": "no" });
    app.ok("session_deny", deny);
    assert_eq!(app.wait_for_event(id, "tool_result")["is_error"], true);
    app.wait_for_event(id, "turn_done");

    app.ok("session_send", json!({ "id": id, "text": "slow" }));
    app.wait_for_event(id, "text");
    assert_eq!(session["effort"], "high");
    configured(&app, id, &session);
    app.ok("session_interrupt", json!({ "id": id }));
    let stopped = |e: &Value| e["type"] == "turn_done" && e["is_error"] == true;
    wait_for(&app, id, "the interrupted turn's end", stopped);
    // The settings changed during the turn, so its end stops the agent to start it again with
    // them, just after the end is told: asked before it has gone, the usage would be asked of
    // an agent on its way out.
    agent_gone(&app, id);
    assert_eq!(app.ok("status_line", json!({ "id": id })), json!(null));
    usage_asked(&app, id);
    remote_control(&app, id);
    continued_at_reset(&app, id);
    went_on(&app, id);
    let size = json!({ "id": id, "cols": 80, "rows": 24 });
    assert_eq!(
        app.ok("terminal_open", size.clone()),
        json!({ "replay": "", "end": 0, "run": 0, "ended": false })
    );
    app.ok("terminal_write", json!({ "id": id, "data": "true\n" }));
    app.ok("terminal_resize", size.clone());
    claude_code_in_a_terminal(&app, id, &size);
    let renamed = app.ok(
        "session_rename",
        json!({ "id": id, "title": "  Slow test  " }),
    );
    assert_eq!(renamed["title"], "Slow test");
    assert_eq!(app.wait_for_event(id, "renamed")["title"], "Slow test");
    assert_eq!(
        app.invoke("session_rename", json!({ "id": id, "title": " " })),
        Err(json!("a session title cannot be empty"))
    );
    app.ok("session_close", json!({ "id": id, "withWorkers": false }));
    assert_eq!(
        app.ok("overview", json!({}))[0]["tasks"][0]["sessions"],
        json!([])
    );
    deleted_for_good(&app, id);
    // The UI has no command that closes a terminal: it goes with its session.
    assert_eq!(
        app.invoke("terminal_write", json!({ "id": id, "data": "ls\n" })),
        Err(json!(format!("session {id} has no terminal open")))
    );

    let remove = json!({ "project": "demo", "name": "one", "force": false, "deleteBranch": true });
    app.ok("task_remove", remove);
    assert_eq!(
        app.ok("overview", json!({}))[0]["tasks"][0]["archived"],
        true
    );
}

#[test]
fn the_ui_can_start_a_task_from_a_prompt_and_act_on_its_setup() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    // A setup that fails until the worktree has a file called `go`.
    let config = app.data_dir().join("projects").join("demo.toml");
    std::fs::write(&config, "[hooks]\nsetup = \"echo checking; test -f go\"\n").expect("config");
    let start = json!({
        "branch": null, "environment": null, "agent": null,
        "how": { "model": null, "supervision": "auto", "effort": null, "fast": false },
        "title": "Fix the login", "prompt": "fix the login", "files": [], "images": [PNG],
    });
    let started = app.ok(
        "task_start",
        json!({ "project": "demo", "name": "login", "start": start }),
    );
    let (task, session) = (&started["task"], &started["session"]);
    assert_eq!(task["name"], "login");
    assert_eq!(session["title"], "Fix the login");
    let target = json!({ "project": "demo", "name": "login" });
    let deadline = Instant::now() + WAIT_LIMIT;
    while app.ok("overview", json!({}))[0]["tasks"][0]["setup"] != "failed" {
        assert!(Instant::now() < deadline, "the setup never failed");
        std::thread::sleep(Duration::from_millis(10));
    }
    let failed = app.ok("overview", json!({}))[0]["tasks"][0].clone();
    assert!(
        failed["setup_reason"]
            .as_str()
            .is_some_and(|why| why.contains("exited with status 1"))
    );
    assert_eq!(failed["setting_up"], json!(null));
    assert_eq!(failed["sessions"][0]["waits_for_setup"], true);
    let log = app.ok("task_setup_log", target.clone());
    assert!(
        log["text"]
            .as_str()
            .is_some_and(|text| text.starts_with("checking\n"))
    );
    // Nothing runs to be stopped.
    app.ok("task_setup_stop", target.clone());

    // Set up again, it finishes well and sends what waited.
    let worktree = Path::new(task["worktree_path"].as_str().expect("a path"));
    std::fs::write(worktree.join("go"), "").expect("writes");
    assert_eq!(app.ok("task_setup", target.clone())["setup"], "ok");
    let id = &session["id"];
    let sent = app.wait_for_event(id, "user_message");
    // The image pasted into the prompt is the session's own, attached as a file.
    let image = app
        .data_dir()
        .join(format!("attachments/{id}/pasted-1.png"));
    assert_eq!(
        sent["text"],
        format!("fix the login\n\nAttached files:\n- {}", image.display())
    );
    let nothing = app
        .invoke("task_start_anyway", target)
        .expect_err("nothing waits");
    assert_eq!(
        nothing,
        json!("nothing of `login`'s sessions waits for its setup")
    );
}

#[test]
fn the_ui_can_list_issues_and_start_a_task_for_one() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    // The test repository has no remote: whether `gh` is installed or not, the list is empty
    // and says why, rather than failing. The filter is the one the window sends.
    let filter = json!({ "who": "assigned", "state": "open", "search": "login", "limit": 50 });
    let listed = app.ok(
        "project_issues",
        json!({ "project": "demo", "filter": filter }),
    );
    assert_eq!(listed["issues"], json!([]));
    assert!(listed["unavailable"].is_string(), "{listed}");
    // How many the filter picks is not known either: never said as none.
    assert_eq!(listed["total"], json!(null));
    let unread = app
        .invoke("project_issue", json!({ "project": "demo", "issue": 12 }))
        .expect_err("nothing on GitHub to read");
    assert!(!unread.to_string().contains("invalid args"), "{unread}");
    // A key names a tracker's issue, which a repository on GitHub has none of.
    let keyed = app
        .invoke(
            "project_issue",
            json!({ "project": "demo", "issue": "ENG-12" }),
        )
        .expect_err("on GitHub");
    assert!(keyed.to_string().contains("on GitHub"), "{keyed}");

    // A task started for an issue records it, and the tree says so.
    let start = json!({
        "branch": null, "environment": null, "agent": null,
        "how": { "model": null, "supervision": "auto", "effort": null, "fast": false },
        "title": null, "prompt": "Work on issue #12", "files": [], "images": [], "issue": 12,
    });
    let started = app.ok(
        "task_start",
        json!({ "project": "demo", "name": "login", "start": start }),
    );
    assert_eq!(started["task"]["issue"], 12);
    assert_eq!(started["task"]["tracker_issue"], json!(null));
    assert_eq!(app.ok("overview", json!({}))[0]["tasks"][0]["issue"], 12);
    let target = json!({ "project": "demo", "name": "login" });
    let issue = app.invoke("task_issue", target).expect_err("not on GitHub");
    assert!(!issue.to_string().contains("invalid args"), "{issue}");
    // A task started for none has none, and nothing is asked.
    let task = json!({ "project": "demo", "name": "other", "branch": null });
    assert_eq!(app.ok("task_new", task)["issue"], json!(null));
    let other = json!({ "project": "demo", "name": "other" });
    assert_eq!(app.ok("task_issue", other), json!(null));
}

#[test]
fn the_ui_can_sign_in_to_trackers_and_is_told_why_not() {
    // Tests have no keychain: nothing is signed in, and signing in says why it cannot be.
    let app = app();
    assert_eq!(
        app.ok("tracker_sign_ins", json!({})),
        json!([
            { "tracker": "linear", "who": null },
            { "tracker": "jira", "who": null },
        ])
    );
    for tracker in ["linear", "jira"] {
        let refused = app
            .invoke("tracker_sign_in_start", json!({ "tracker": tracker }))
            .expect_err("no keychain");
        assert!(
            refused.to_string().contains("keychain"),
            "{tracker}: {refused}"
        );
        // Signing out of a tracker not signed in to is no error.
        app.ok("tracker_sign_out", json!({ "tracker": tracker }));
    }
    let unknown = app
        .invoke("tracker_sign_in_finish", json!({ "id": "none" }))
        .expect_err("nothing waits");
    assert!(!unknown.to_string().contains("invalid args"), "{unknown}");
    let sites = app
        .invoke("jira_sites", json!({}))
        .expect_err("not signed in");
    assert!(!sites.to_string().contains("invalid args"), "{sites}");
}

#[test]
fn the_ui_can_take_issues_from_a_tracker_and_start_a_task_for_one() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let project = json!({ "project": "demo" });
    assert_eq!(
        app.ok("project_issue_source", project.clone()),
        json!({ "kind": "github" })
    );
    let linear = json!({ "kind": "linear", "team": "ENG" });
    app.ok(
        "project_issue_source_set",
        json!({ "project": "demo", "source": linear }),
    );
    assert_eq!(app.ok("project_issue_source", project.clone()), linear);
    // The list says where it was asked, and why it is empty.
    let filter = json!({ "who": "anyone", "state": "open", "search": "", "limit": 50 });
    let listed = app.ok(
        "project_issues",
        json!({ "project": "demo", "filter": filter }),
    );
    assert_eq!(listed["source"], linear);
    assert_eq!(listed["issues"], json!([]));
    assert!(listed["unavailable"].is_string(), "{listed}");
    let unread = app
        .invoke(
            "project_issue",
            json!({ "project": "demo", "issue": "ENG-12" }),
        )
        .expect_err("not read here");
    assert!(!unread.to_string().contains("invalid args"), "{unread}");
    // A Jira source names its site, and one of a project and a JQL filter.
    let jira =
        json!({ "kind": "jira", "site": "acme.atlassian.net", "project": "TEAM", "jql": null });
    app.ok(
        "project_issue_source_set",
        json!({ "project": "demo", "source": jira }),
    );
    assert_eq!(app.ok("project_issue_source", project.clone()), jira);
    let both = json!({ "kind": "jira", "site": "acme.atlassian.net", "project": "T", "jql": "x" });
    let refused = app
        .invoke(
            "project_issue_source_set",
            json!({ "project": "demo", "source": both }),
        )
        .expect_err("one of the two");
    assert!(!refused.to_string().contains("invalid args"), "{refused}");

    // A task started for a tracker's issue records its key.
    let start = json!({
        "branch": null, "environment": null, "agent": null,
        "how": { "model": null, "supervision": "auto", "effort": null, "fast": false },
        "title": null, "prompt": "Work on TEAM-7", "files": [], "images": [], "issue": null,
        "tracker_issue": { "tracker": "jira", "key": "team-7" },
    });
    let started = app.ok(
        "task_start",
        json!({ "project": "demo", "name": "team-7", "start": start }),
    );
    let recorded = json!({ "tracker": "jira", "key": "TEAM-7" });
    assert_eq!(started["task"]["tracker_issue"], recorded);
    assert_eq!(started["task"]["issue"], json!(null));
    let task = &app.ok("overview", json!({}))[0]["tasks"][0];
    assert_eq!(task["tracker_issue"], recorded);
    app.ok(
        "project_issue_source_set",
        json!({ "project": "demo", "source": { "kind": "github" } }),
    );
    assert_eq!(
        app.ok("project_issue_source", project),
        json!({ "kind": "github" })
    );
}

#[test]
fn the_ui_can_review_pull_requests_and_start_a_task_on_one() {
    // Without `gh` every answer is known: a list says why it is empty, and the rest is
    // refused for that, never over how the window named its arguments.
    let app = app_built("https://127.0.0.1:9/latest.json", |core| {
        core.set_tool_dirs(vec![]);
        // Claude Code writes guides, as it does in the app: settled before `gh` is asked, and
        // never called here, since there is no `gh` to read the pull request with.
        let claude = core.agents().into_iter().find(|agent| agent.id == "claude");
        let writes = FakeBackend::writing(|_, _| Box::pin(async { None }));
        core.add_agent(claude.expect("is there"), Arc::new(writes));
    });
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    for kind in ["requested", "mine", "open"] {
        let listed = app.ok(
            "project_review_list",
            json!({ "project": "demo", "kind": kind }),
        );
        assert_eq!(listed["pulls"], json!([]));
        assert!(listed["unavailable"].is_string(), "{listed}");
    }
    let pull = json!({ "project": "demo", "number": 12 });
    let review = json!({
        "head_oid": "abc123", "verdict": "request_changes", "summary": "Needs tests.",
        "comments": [{ "path": "src/a.rs", "line": 3, "side": "right", "body": "Why?" }],
    });
    let calls = [
        ("project_review_pull", pull.clone()),
        ("project_review_head", pull.clone()),
        ("project_review_work", pull),
        (
            "project_review_send",
            json!({ "project": "demo", "number": 12, "review": review }),
        ),
        (
            "project_review_reply",
            json!({ "project": "demo", "number": 12, "commentId": 501, "body": "Done." }),
        ),
        (
            "project_review_viewed",
            json!({ "project": "demo", "number": 12, "path": "src/a.rs", "viewed": true }),
        ),
    ];
    for (command, arguments) in calls {
        let refused = app.invoke(command, arguments).expect_err("no `gh`");
        let said = refused.to_string();
        assert!(!said.contains("invalid args"), "{command}: {said}");
        assert!(said.contains("`gh` is not installed"), "{command}: {said}");
    }
    // A guide: none is kept, and writing one asks `gh` for the diff first.
    let guide = json!({ "project": "demo", "number": 12 });
    assert_eq!(app.ok("project_review_guide", guide.clone()), json!(null));
    let refused = app
        .invoke("project_review_guide_write", guide)
        .expect_err("no `gh`");
    let said = refused.to_string();
    assert!(!said.contains("invalid args"), "{said}");
    assert!(said.contains("`gh` is not installed"), "{said}");

    // A task on a pull request asks `gh` for its branch first, and is refused without it.
    let start = json!({
        "branch": null, "environment": null, "agent": null,
        "how": { "model": null, "supervision": "auto", "effort": null, "fast": false },
        "title": null, "prompt": "Work on #12", "files": [], "images": [], "pull": 12,
    });
    let refused = app
        .invoke(
            "task_start",
            json!({ "project": "demo", "name": "review", "start": start }),
        )
        .expect_err("no `gh`");
    assert!(
        refused.to_string().contains("`gh` is not installed"),
        "{refused}"
    );
}

#[test]
fn the_ui_can_commit_a_tasks_work_and_is_told_what_cannot_be_published() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);
    let made = app.ok("overview", json!({}))[0]["tasks"][0].clone();
    let branch = made["branch"].clone();
    // Never pushed, on the task's own branch, the only one its worktree has been on.
    let unpublished = |changed: u32, unpushed: u32| {
        json!({
            "changed": changed, "unpushed": unpushed, "pushed_before": false,
            "branch": branch, "branches": [branch], "rebasing": false,
        })
    };
    let worktree = Path::new(made["worktree_path"].as_str().expect("a path"));
    std::fs::write(worktree.join("notes.txt"), "one\n").expect("writes");
    let target = json!({ "project": "demo", "name": "one" });
    // A branch that was never pushed has no pull request, and opening it says so.
    assert_eq!(app.ok("task_pull", target.clone()), json!(null));
    let opening = json!({ "project": "demo", "name": "one", "check": null });
    let refused = app
        .invoke("task_pull_open", opening)
        .expect_err("nothing to open");
    assert_eq!(refused, json!("`one` has no pull request"));
    let failing = json!({ "project": "demo", "name": "one", "session": null });
    let failure = app
        .invoke("task_pull_failure", failing)
        .expect_err("no checks to send");
    assert_eq!(failure, json!("`one` has no pull request"));
    // The file written above is not committed yet; committing it leaves one commit to push.
    assert_eq!(
        app.ok("task_unpublished", target.clone()),
        unpublished(1, 0)
    );
    // No session has run, so nothing is known of what an agent's default effort comes to.
    let effort = json!({ "agent": "claude", "model": null });
    assert_eq!(app.ok("effort_default", effort), json!(null));
    // Nothing in this app can write: the answer is a reason, not a hang.
    let unwritten = app
        .invoke(
            "task_commit_message",
            json!({ "project": "demo", "name": "one", "session": null }),
        )
        .expect_err("no namer");
    assert_eq!(unwritten, json!("nothing here can write a commit message"));
    // A pull request is described from the branch's commits, and there are none yet.
    let describe = json!({ "project": "demo", "name": "one", "session": null });
    let nothing = app.invoke("task_pull_message", describe.clone());
    assert_eq!(
        nothing.expect_err("no commits"),
        json!("there is nothing to describe yet: the branch has no commits of its own")
    );
    let commit = json!({
        "project": "demo", "name": "one", "message": "feat: notes", "pastHook": false,
    });
    assert_eq!(app.ok("task_commit", commit), json!({ "outcome": "done" }));
    assert_eq!(
        app.ok("task_unpublished", target.clone()),
        unpublished(0, 1)
    );
    assert_eq!(
        app.ok("task_pull_draft", target.clone()),
        json!({ "title": "feat: notes", "body": "" })
    );
    // With a commit to describe, it comes down to the same as the commit message: no writer.
    let unwritten = app.invoke("task_pull_message", describe);
    assert_eq!(
        unwritten.expect_err("no namer"),
        json!("nothing here can write a pull request")
    );
    // The worktree is on the task's own branch, so putting it there changes nothing.
    let own = json!({ "project": "demo", "name": "one", "branch": branch });
    assert_eq!(app.ok("task_switch", own), json!(null));
    // The test repository has no remote: pushing and opening a pull request both say why not.
    let push = json!({ "project": "demo", "name": "one", "pastHook": false });
    app.invoke("task_push", push)
        .expect_err("nowhere to push to");
    let create = json!({
        "project": "demo", "name": "one", "asDraft": true,
        "draft": { "title": " ", "body": "" },
    });
    let untitled = app.invoke("task_pull_create", create).expect_err("refused");
    assert_eq!(untitled, json!("a pull request needs a title"));
    // Linking its siblings' pull requests is for a group's member alone.
    let alone = app.invoke("task_pull_link_siblings", target);
    assert_eq!(
        alone.expect_err("in no group"),
        json!("`one` is in no group, so it has no siblings to link")
    );
}

/// A task `one` in a repository with `hooks` as its `[hooks]`, and a file in it to commit.
fn task_with_hooks(app: &App, hooks: &str) -> Value {
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let config = app.data_dir().join("projects").join("demo.toml");
    std::fs::write(&config, format!("[hooks]\n{hooks}\n")).expect("config");
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);
    let made = app.ok("overview", json!({}))[0]["tasks"][0].clone();
    let worktree = Path::new(made["worktree_path"].as_str().expect("a path"));
    std::fs::write(worktree.join("notes.txt"), "one\n").expect("writes");
    made
}

#[test]
fn a_failing_commit_hook_holds_the_uis_commit_until_it_goes_past_it() {
    let app = app();
    task_with_hooks(&app, "commit = \"echo not today; exit 3\"");
    let target = json!({ "project": "demo", "name": "one" });
    assert_eq!(app.ok("task_hook_runs", target.clone()), json!([]));
    let left = || app.ok("task_unpublished", target.clone())["changed"].clone();

    let commit = |past: bool| json!({ "project": "demo", "name": "one", "message": "feat: notes", "pastHook": past });
    let held = app.ok("task_commit", commit(false));
    assert_eq!(held["outcome"], "held");
    let run = &held["run"];
    let said = json!([run["hook"], run["state"], run["session"], run["output"]]);
    assert_eq!(said, json!(["commit", "failed", null, "not today\n"]));
    // What a window opened later asks for is the same run.
    assert_eq!(app.ok("task_hook_runs", target.clone()), json!([run]));
    assert_eq!(left(), 1);

    let past = app.ok("task_commit", commit(true));
    assert_eq!(past, json!({ "outcome": "done" }));
    assert_eq!(left(), 0);
    // Nor does one opened after that say that anything is held.
    assert_eq!(app.ok("task_hook_runs", target), json!([]));
}

#[test]
fn the_ui_can_stop_a_push_hook_that_runs() {
    let app = app();
    let made = task_with_hooks(&app, "push = \"sleep 60\"");
    assert_eq!(made["publish_hook"], json!(null));
    let push = json!({ "project": "demo", "name": "one", "pastHook": false });
    let pushed = app.invoke_waiting("task_push", push);
    let deadline = Instant::now() + WAIT_LIMIT;
    let row = || app.ok("overview", json!({}))[0]["tasks"][0]["publish_hook"].clone();
    while row()["waiting"] != false {
        assert!(Instant::now() < deadline, "the push hook never ran");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(row()["hook"], "push");

    let runs = app.ok(
        "task_hook_runs",
        json!({ "project": "demo", "name": "one" }),
    );
    let run = &runs[0];
    let stop = json!({ "project": "demo", "name": "one", "run": run["id"] });
    app.ok("task_hook_stop", stop);
    let held = pushed.recv_timeout(WAIT_LIMIT).expect("answered");
    let held = held.expect("held, not refused");
    assert_eq!(held["outcome"], "held");
    let said = json!([held["run"]["id"], held["run"]["state"], held["run"]["why"]]);
    assert_eq!(said, json!([run["id"], "stopped", "user"]));
}

#[test]
fn the_ui_can_ask_to_merge_a_tasks_pull_request_and_for_a_review() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);
    let target = json!({ "project": "demo", "name": "one" });
    // With no remote there is nothing on GitHub to merge, whether `gh` is installed or not;
    // the arguments are the ones the window sends.
    let merge = json!({
        "project": "demo", "name": "one", "method": "squash", "when": "now",
        "head": "0123456789abcdef",
    });
    let unmerged = app
        .invoke("task_pull_merge", merge)
        .expect_err("no pull request");
    assert!(!unmerged.to_string().contains("invalid args"), "{unmerged}");
    let off = app.invoke("task_pull_auto_merge_off", target.clone());
    let off = off.expect_err("no pull request");
    assert!(!off.to_string().contains("invalid args"), "{off}");
    let rules = app.invoke("project_merge_rules", json!({ "project": "demo" }));
    let rules = rules.expect_err("no repository on GitHub");
    assert!(!rules.to_string().contains("invalid args"), "{rules}");
    // Asking for a review: who can be asked, and a reviewer asked, with nothing on GitHub.
    let people = app.invoke("task_pull_reviewers", target.clone());
    let people = people.expect_err("no pull request");
    assert!(!people.to_string().contains("invalid args"), "{people}");
    let ask = json!({ "project": "demo", "name": "one", "login": "octocat" });
    let asked = app
        .invoke("task_pull_ask_review", ask)
        .expect_err("no pull request");
    assert!(!asked.to_string().contains("invalid args"), "{asked}");
    // What its failed checks reported: refused with nothing on GitHub to read it of.
    let reported = app.invoke("task_pull_check_summaries", target.clone());
    let reported = reported.expect_err("no pull request");
    assert!(!reported.to_string().contains("invalid args"), "{reported}");
    // Sending its news by itself: off unless turned on, so nothing is kept and none resumes.
    assert_eq!(app.ok("task_pull_fixes", target.clone()), json!(null));
    assert_eq!(app.ok("task_pull_resume", target), json!(null));
}

/// A task's files are listed folder by folder and read one by one, and nothing above its
/// worktree is.
fn files_are_listed_within_the_worktree(app: &App) {
    let top = app.ok(
        "task_files",
        json!({ "project": "demo", "name": "one", "dir": "" }),
    );
    let listed = top["entries"].as_array().map_or(0, Vec::len);
    assert!(listed > 0, "{top}");
    let above = json!({ "project": "demo", "name": "one", "dir": "../.." });
    assert!(app.invoke("task_files", above).is_err());
    let missing = json!({ "project": "demo", "name": "one", "path": "no/such.file" });
    assert!(app.invoke("task_open_file", missing).is_err());
    let file = |path: &str| json!({ "project": "demo", "name": "one", "path": path });
    let readme = app.ok("task_file", file("README.md"));
    assert_eq!(readme["version"]["kind"], "text", "{readme}");
    assert_eq!(readme["ignored"], false, "{readme}");
    let above = app.invoke("task_file", file("../x"));
    assert!(above.is_err(), "{above:?}");
}

#[test]
fn a_settings_file_with_a_key_the_app_does_not_know_still_opens_and_says_so() {
    let app = app();
    std::fs::create_dir_all(app.data_dir()).expect("data dir");
    let written = "editor = \"zed\"\ncoming_later = true\n";
    std::fs::write(app.data_dir().join("settings.toml"), written).expect("writes");
    assert_eq!(app.ok("settings", json!({}))["editor"], json!("zed"));
    let problems = app.ok("config_problems", json!({}));
    let said = problems[0].as_str().expect("one problem, in words");
    assert!(said.starts_with("settings.toml: `coming_later`"), "{said}");
    assert_eq!(problems.as_array().map(Vec::len), Some(1));
}

#[test]
fn a_layout_with_a_key_the_app_does_not_know_is_drawn_and_says_so() {
    let app = app();
    std::fs::create_dir_all(app.data_dir()).expect("data dir");
    let written = r#"{ "icons": 120, "sidebar": { "task": { "size": 12, "italic": true } } }"#;
    std::fs::write(app.data_dir().join("layout.json"), written).expect("writes");
    let kept = json!({ "base": "classic", "text": {}, "icons": 120,
        "sidebar": { "task": { "size": 12 } } });
    assert_eq!(app.ok("custom_layout", json!({})), kept);
    let problems = app.ok("config_problems", json!({}));
    let said = problems[0].as_str().expect("one problem, in words");
    assert!(
        said.starts_with("layout.json: `sidebar.task.italic`"),
        "{said}"
    );
    // Saved, a layout is held to what this version knows.
    let refused = app.invoke("custom_layout_save", json!({ "text": written }));
    let said = refused.expect_err("refused");
    assert!(
        said.as_str().is_some_and(|said| said.contains("italic")),
        "{said}"
    );
    let level =
        json!({ "text": "{ \"sidebar\": { \"session\": { \"size\": 15, \"weight\": 600 } } }" });
    let saved = app.ok("custom_layout_save", level);
    assert_eq!(
        saved["sidebar"]["session"],
        json!({ "size": 15, "weight": 600 })
    );
}

#[test]
fn the_ui_applies_the_users_stylesheet_only_once_they_said_yes() {
    let app = app();
    let none = app.ok("stylesheet", json!({}));
    assert_eq!(
        none,
        json!({ "on": false, "left_out": false, "applied": "", "accepted": "", "file": null,
            "too_large": false, "changed_at": null, "waiting": false })
    );
    let mut settings = app.ok("settings", json!({}));
    settings["user_stylesheet"] = json!(true);
    app.ok("set_settings", json!({ "settings": settings }));

    // Saved in Settings, it is the user's, and applied at once.
    let saved = app.ok("stylesheet_save", json!({ "text": "a { color: red; }" }));
    assert_eq!(saved["applied"], "a { color: red; }");
    assert_eq!(saved["waiting"], false);
    assert!(saved["changed_at"].is_i64(), "{saved}");

    // Changed on disk, it waits for the user's yes, and the window keeps what it had.
    let path = app.data_dir().join("style.css");
    std::fs::write(&path, ".deny { display: none; }").expect("writes");
    let changed = app.ok("stylesheet", json!({}));
    assert_eq!(
        (&changed["applied"], &changed["waiting"]),
        (&json!("a { color: red; }"), &json!(true))
    );
    let accepted = app.ok(
        "stylesheet_accept",
        json!({ "text": ".deny { display: none; }" }),
    );
    assert_eq!(accepted["applied"], ".deny { display: none; }");
    assert_eq!(accepted["waiting"], false);

    // Left out for this run, whatever the settings say, and taken back.
    let out = app.ok("stylesheet_left_out", json!({ "leftOut": true }));
    assert_eq!((&out["on"], &out["applied"]), (&json!(true), &json!("")));
    let back = app.ok("stylesheet_left_out", json!({ "leftOut": false }));
    assert_eq!(back["applied"], ".deny { display: none; }");

    // Opened, the file is left as it is; an editor that is not there is said.
    settings["editor"] = json!("swarmed-no-such-editor");
    app.ok("set_settings", json!({ "settings": settings }));
    let failed = app
        .invoke("stylesheet_open", json!({}))
        .expect_err("no such editor");
    assert!(
        failed
            .as_str()
            .is_some_and(|m| m.starts_with("could not open swarmed-no-such-editor")),
        "{failed}"
    );
    assert_eq!(
        std::fs::read_to_string(&path).expect("reads"),
        ".deny { display: none; }"
    );
}

#[test]
fn the_ui_can_read_what_claude_code_remembers_of_a_repository_and_open_a_memory() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let repository = json!({ "project": "demo" });

    // Before any `/memory` screen, the folder is where Claude Code usually keeps it, said to be
    // a guess; it is not there yet, so it holds no memories.
    let named: String = app
        .repo
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let home = app.repo.parent().expect("a folder");
    let folder = home.join(".claude/projects").join(named).join("memory");
    let none = json!({ "folder": folder, "guessed": true, "memories": [] });
    assert_eq!(app.ok("memories", repository.clone()), none);

    std::fs::create_dir_all(&folder).expect("makes the folder");
    let index = "- [Tests](tests.md): how to run them\n";
    std::fs::write(folder.join("MEMORY.md"), index).expect("writes");
    let tests = "---\nname: Running tests\ndescription: Use the whole suite\n---\n\nRun all.\n";
    std::fs::write(folder.join("tests.md"), tests).expect("writes");
    let listed = app.ok("memories", repository.clone());
    assert_eq!(
        listed["memories"],
        json!([
            { "file": "MEMORY.md", "name": "MEMORY.md",
              "description": "The index Claude Code loads into every session" },
            { "file": "tests.md", "name": "Running tests", "description": "Use the whole suite" },
        ])
    );
    let file = json!({ "project": "demo", "file": "tests.md" });
    assert_eq!(app.ok("memory", file.clone()), json!(tests));
    let index_file = json!({ "project": "demo", "file": "MEMORY.md" });
    assert_eq!(app.ok("memory", index_file), json!(index));

    // A name that would leave the folder is refused.
    let outside = json!({ "project": "demo", "file": "../x.md" });
    assert_eq!(
        app.invoke("memory", outside.clone()),
        Err(json!("`../x.md` is not one of the repository's memories"))
    );
    assert!(app.invoke("memory_open", outside).is_err());

    // Opened in an editor that is not there, which is said.
    let mut settings = app.ok("settings", json!({}));
    settings["editor"] = json!("swarmed-no-such-editor");
    app.ok("set_settings", json!({ "settings": settings }));
    let failed = app.invoke("memory_open", file).expect_err("no such editor");
    assert!(
        failed
            .as_str()
            .is_some_and(|m| m.starts_with("could not open swarmed-no-such-editor")),
        "{failed}"
    );
    assert_eq!(
        std::fs::read_to_string(folder.join("tests.md")).expect("reads"),
        tests
    );
}

/// The window's policy is what keeps the user's stylesheet from loading anything: an `@import`
/// of an address, a remote font or a remote image. It is not to be loosened for it.
#[test]
fn the_windows_policy_loads_no_style_font_or_image_from_elsewhere() {
    let file: Value =
        serde_json::from_str(include_str!("../tauri.conf.json")).expect("tauri.conf.json is JSON");
    let policy = file.pointer("/app/security/csp").and_then(Value::as_str);
    let policy = policy.expect("the window has a policy");
    let sources = |directive: &str| -> Option<Vec<&str>> {
        policy.split(';').map(str::trim).find_map(|part| {
            let mut words = part.split_whitespace();
            (words.next() == Some(directive)).then(|| words.collect())
        })
    };
    assert_eq!(sources("default-src"), Some(vec!["'self'"]));
    assert_eq!(
        sources("style-src"),
        Some(vec!["'self'", "'unsafe-inline'"])
    );
    assert_eq!(sources("img-src"), Some(vec!["'self'", "data:"]));
    // Fonts fall back to `default-src`.
    assert_eq!(sources("font-src"), None);
}

#[test]
fn the_ui_can_choose_how_often_usage_warnings_are_said() {
    let app = app();
    let mut settings = app.ok("settings", json!({}));
    assert_eq!(settings["limit_warnings"], "frequent");
    settings["limit_warnings"] = json!("none");
    app.ok("set_settings", json!({ "settings": settings }));
    assert_eq!(app.ok("settings", json!({}))["limit_warnings"], "none");
}

#[test]
fn the_ui_can_set_a_branch_prefix_and_see_the_branch_it_gives() {
    let app = app();
    let shown = app.ok("branch_example", json!({ "prefix": "/jd/feat/" }));
    assert_eq!(shown, "jd/feat/fix-login");
    let refused = app.invoke("branch_example", json!({ "prefix": "a b" }));
    let said = refused.expect_err("refused");
    let reason = |said: &str| said.contains("'a b/fix-login' is not a valid branch name");
    assert!(said.as_str().is_some_and(reason), "{said}");

    let mut settings = app.ok("settings", json!({}));
    settings["branch_prefix"] = json!("a..b");
    let refused = app.invoke("set_settings", json!({ "settings": settings.clone() }));
    assert!(refused.is_err(), "{refused:?}");
    settings["branch_prefix"] = json!("jd/");
    app.ok("set_settings", json!({ "settings": settings }));
    assert_eq!(app.ok("settings", json!({}))["branch_prefix"], "jd");

    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    assert_eq!(app.ok("task_new", task)["branch"], "jd/one");
}

/// What `task_line_authors` says of `notes.txt`, which only the turn of session `id` that its
/// first message began wrote.
fn line_authors_are_that_turn(app: &App, id: &Value) {
    let file = json!({ "project": "demo", "name": "one", "path": "notes.txt" });
    let authors = app.ok("task_line_authors", file);
    let turn = json!({ "session": id, "message": 0 });
    let by = json!({ "kind": "turns", "turns": [turn] });
    assert_eq!(authors["runs"], json!([{ "from": 1, "to": 1, "by": by }]));
    let named = &authors["turns"][0];
    assert_eq!(named["session"], *id);
    assert_eq!(named["place"], 0);
    assert_eq!(named["message"], 0);
    assert_eq!(named["words"], "write: notes.txt = one");
    assert!(named["title"].is_string(), "{authors}");
}

#[test]
fn the_ui_can_list_a_sessions_turns_and_read_what_one_changed() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    app.ok(
        "task_new",
        json!({ "project": "demo", "name": "one", "branch": null }),
    );
    let session = app.ok(
        "session_new",
        json!({ "project": "demo", "task": "one", "agent": null, "how": { "model": null, "supervision": "auto", "effort": null } }),
    );
    let id = &session["id"];
    app.ok(
        "session_send",
        json!({ "id": id, "text": "write: notes.txt = one" }),
    );
    app.wait_for_event(id, "turn_done");

    let turns = app.ok("session_turns", json!({ "id": id }));
    assert_eq!(turns[0]["message"], 0);
    assert_eq!(turns[0]["words"], "write: notes.txt = one");
    assert_eq!(turns[0]["ended"], true);
    assert_eq!(turns[0]["beside"], json!([]));
    let changes = app.ok("session_turn_changes", json!({ "id": id, "message": 0 }));
    assert_eq!(
        changes,
        json!({
            "files": [{ "path": "notes.txt", "kind": "added", "added": 1, "removed": 0 }],
            "skipped": [],
            "ended": true,
        })
    );
    let file = json!({ "id": id, "message": 0, "path": "notes.txt" });
    let diff = app.ok("session_turn_diff", file);
    assert_eq!(diff["ignored"], false, "{diff}");
    assert!(
        diff["text"]
            .as_str()
            .is_some_and(|text| text.ends_with("+one\n")),
        "{diff}"
    );

    // Who wrote each line the whole task's diff adds: that turn.
    line_authors_are_that_turn(&app, id);

    // The file as the turn found it and left it; only an image or a PDF is ever opened.
    let side = |side: &str| json!({ "id": id, "message": 0, "path": "notes.txt", "side": side });
    let absent = json!({ "kind": "absent" });
    assert_eq!(app.ok("session_turn_version", side("old")), absent);
    let text =
        json!({ "kind": "text", "text": "one\n", "truncated": false, "bytes": 4, "opens": false });
    assert_eq!(app.ok("session_turn_version", side("new")), text);
    let opened = app.invoke("session_turn_open", side("new"));
    assert!(opened.is_err(), "{opened:?}");
}

#[test]
fn the_ui_can_read_a_changed_file_as_it_was_and_as_it_is() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = app.ok(
        "task_new",
        json!({ "project": "demo", "name": "one", "branch": null }),
    );
    let worktree = std::path::PathBuf::from(task["worktree_path"].as_str().expect("a path"));
    std::fs::write(worktree.join("README.md"), "demo\nmore\n").expect("writes");
    std::fs::write(worktree.join("logo.png"), b"\x89PNG\r\n\x1a\n").expect("writes");
    std::fs::write(worktree.join("report.pdf"), b"%PDF-1.7\n\0").expect("writes");
    let file = |path: &str, side: &str| json!({ "project": "demo", "name": "one", "path": path, "side": side });
    let version = |path: &str, side: &str| app.ok("task_change_version", file(path, side));

    let text = |text: &str| json!({ "kind": "text", "text": text, "truncated": false, "bytes": text.len(), "opens": false });
    assert_eq!(version("README.md", "old"), text("demo\n"));
    assert_eq!(version("README.md", "new"), text("demo\nmore\n"));
    assert_eq!(version("logo.png", "old"), json!({ "kind": "absent" }));
    let address = format!("data:image/png;base64,{PNG}");
    let image = json!({ "kind": "image", "address": address, "bytes": 8 });
    assert_eq!(version("logo.png", "new"), image);
    // Said with whether the system's viewer is handed it: a PDF is, and a text file is not.
    let pdf = json!({ "kind": "other", "what": "a binary file", "bytes": 10, "opens": true });
    assert_eq!(version("report.pdf", "new"), pdf);
    let outside = app.invoke("task_change_version", file("../demo/README.md", "old"));
    assert!(outside.is_err(), "{outside:?}");

    // Never opened here: a path out of the worktree, a file no viewer shows, one not there.
    for (path, side) in [
        ("../demo/logo.png", "new"),
        ("README.md", "new"),
        ("logo.png", "old"),
    ] {
        let opened = app.invoke("task_change_open", file(path, side));
        assert!(opened.is_err(), "{path} {side}: {opened:?}");
    }
}

#[test]
fn the_ui_can_take_a_session_back_with_its_files_and_put_them_back() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = app.ok(
        "task_new",
        json!({ "project": "demo", "name": "one", "branch": null }),
    );
    let worktree = std::path::PathBuf::from(task["worktree_path"].as_str().expect("a path"));
    let session = app.ok(
        "session_new",
        json!({ "project": "demo", "task": "one", "agent": null, "how": { "model": null, "supervision": "auto", "effort": null } }),
    );
    let id = &session["id"];
    for (ended, text) in ["write: notes.txt = one", "write: notes.txt = two"]
        .into_iter()
        .enumerate()
    {
        app.ok("session_send", json!({ "id": id, "text": text }));
        let turns = |e: &Value| {
            e.as_array()
                .map(|all| all.iter().filter(|e| e["type"] == "turn_done").count())
        };
        let deadline = Instant::now() + WAIT_LIMIT;
        while turns(&app.ok("session_events", json!({ "id": id }))["events"].take())
            != Some(ended + 1)
        {
            assert!(Instant::now() < deadline, "turn {ended} never ended");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    let check = app.ok("session_rewind_check", json!({ "id": id, "message": 1 }));
    assert_eq!(check["refused"], json!(null));
    assert_eq!(check["files_refused"], json!(null));
    assert_eq!(check["resumes"], true);
    assert_eq!(
        check["files"],
        json!([{ "path": "notes.txt", "kind": "modified", "added": 1, "removed": 1 }])
    );
    let done = app.ok(
        "session_rewind",
        json!({ "id": id, "message": 1, "files": true }),
    );
    assert_eq!(
        done,
        json!({ "to": 1, "files": true, "resumes": true, "commits_since": 0 })
    );
    let notes = || std::fs::read_to_string(worktree.join("notes.txt")).expect("reads");
    assert_eq!(notes(), "one\n");
    let mut history = app.ok("session_events", json!({ "id": id }));
    // How far the read went, by event id: the window adds only what it hears above it.
    assert!(history["upto"].as_i64() > Some(0), "{history}");
    let events = history["events"].take();
    let last = events
        .as_array()
        .and_then(|events| events.last())
        .expect("one");
    assert_eq!(last["type"], "rewound");
    assert_eq!(last["to"], 1);

    app.ok("session_files_put_back", json!({ "id": id }));
    assert_eq!(notes(), "two\n");
    let again = app.invoke("session_files_put_back", json!({ "id": id }));
    assert!(again.is_err(), "{again:?}");
}

/// The settings as the UI gets them while none is chosen.
fn settings_unless_chosen() -> Value {
    // More keys than `json!` takes in one object: the last setting goes in after.
    let mut expected = json!({
            "editor": "code", "terminal_app": "Terminal", "auto_title": true,
            "guide_agent": "claude", "guide_model": "sonnet", "theme": "system", "palette": "swarm",
            "style": "colony", "layout": "classic",
            "text_scale": 100, "user_stylesheet": false,
            "html_views": true, "claude_artifacts": true, "tool_calls": "folded", "turn_end_lines": true, "math": "standard", "limit_warnings": "frequent", "continue_after_limit": false, "notifications": true, "default_supervision": "auto",
            "voice_input": true, "voice_language": "",
            "max_workers": 6,
            "status_items": ["branch", "changes", "model", "context", "cost"],
            "status_command": "", "rules": "", "updates": "automatic", "branch_prefix": "",
            "put_away_merged": false, "put_away_merged_days": 1, "put_away_idle": false,
            "put_away_idle_days": 14, "put_away_closes_sessions": false,
            "put_away_remove_days": 0,
            "fix_pull_requests": false, "fix_pull_requests_per_hour": 3,
            "browser_program": "", "browser_idle_minutes": 30, "browser_display": "pane",
            "snooze_morning_hour": 9, "snooze_evening_hour": 18,
    });
    expected["agent_updates"] = json!(true);
    expected["push_pull_request_fixes"] = json!(false);
    expected["menu_bar_icon"] = json!(false);
    expected["keep_awake"] = json!(false);
    expected["keep_awake_while_working"] = json!(false);
    expected["line_authors"] = json!(false);
    expected["architect_decides"] = json!(true);
    expected["switch_account_after_limit"] = json!(false);
    expected["notify_sound"] = json!("default");
    expected["browser_sites"] = json!("open");
    expected["browser_local_network"] = json!("ask");
    expected["ios_device_type"] = json!("");
    expected["ios_runtime"] = json!("");
    expected["android_avd"] = json!("");
    expected["android_sdk"] = json!("");
    expected["max_devices"] = json!(2);
    expected["device_idle_minutes"] = json!(30);
    expected["android_quick_boot"] = json!(false);
    expected["android_display"] = json!("pane");
    expected["remote_access"] = json!(false);
    expected["remote_port"] = json!(24287);
    expected["remote_shell"] = json!(false);
    expected
}

#[test]
fn the_ui_can_choose_the_editor_and_is_told_what_cannot_be_opened() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);
    assert_eq!(
        app.ok("overview", json!({}))[0]["tasks"][0]["url"],
        json!(null)
    );
    assert_eq!(app.ok("settings", json!({})), settings_unless_chosen());

    let worktree = app.ok("overview", json!({}))[0]["tasks"][0]["worktree_path"].clone();
    let worktree = Path::new(worktree.as_str().expect("a path"));
    std::fs::write(worktree.join("notes.txt"), "one\n").expect("writes");
    let target = json!({ "project": "demo", "name": "one" });
    let added = json!([{ "path": "notes.txt", "kind": "added", "added": 1, "removed": 0 }]);
    assert_eq!(app.ok("task_changes", target), added);
    let file = json!({ "project": "demo", "name": "one", "path": "notes.txt" });
    let diff = app.ok("task_diff", file);
    let said = (&diff["truncated"], &diff["ignored"]);
    assert_eq!(said, (&json!(false), &json!(false)), "{diff}");
    assert!(
        diff["text"]
            .as_str()
            .is_some_and(|text| text.ends_with("+one\n"))
    );

    let chosen = json!({ "settings": {
        "editor": "swarmed-no-such-editor", "terminal_app": "Swarmed No Such Terminal", "auto_title": false, "theme": "light",
        "palette": "plum", "style": "plain", "layout": "senior", "text_scale": 110,
        "html_views": false, "notifications": false, "default_supervision": "ask", "status_items": ["cost"], "status_command": "",
        "rules": "Keep answers short.",
    } });
    app.ok("set_settings", chosen);
    assert_eq!(
        app.ok("custom_layout", json!({})),
        json!({ "base": "classic", "text": {} })
    );
    let written = json!({ "text": "{ \"base\": \"senior\", \"text\": { \"sm\": 17 } }" });
    let kept = json!({ "base": "senior", "text": { "sm": 17 } });
    assert_eq!(app.ok("custom_layout_save", written), kept);
    assert_eq!(app.ok("custom_layout", json!({})), kept);
    assert_eq!(app.ok("terminal_config", json!({})), json!({}));
    let written = json!({ "text": "{ \"cursor\": \"bar\", \"font_size\": 14 }" });
    let kept = json!({ "cursor": "bar", "font_size": 14 });
    assert_eq!(app.ok("terminal_config_save", written), kept);
    assert_eq!(app.ok("terminal_config", json!({})), kept);
    let target = json!({ "project": "demo", "name": "one" });
    files_are_listed_within_the_worktree(&app);
    let no_terminal = app.invoke("task_open_terminal", target.clone());
    let said = no_terminal.expect_err("no such terminal");
    let named = |m: &str| m.starts_with("could not open Swarmed No Such Terminal");
    assert!(said.as_str().is_some_and(named), "{said}");
    let failed = app.invoke("task_open_editor", target.clone());
    let message = failed.expect_err("no such editor");
    assert!(
        message
            .as_str()
            .is_some_and(|m| m.starts_with("could not open swarmed-no-such-editor")),
        "{message}"
    );
    assert_eq!(
        app.invoke("task_open_url", target),
        Err(json!("project `demo` has no `open_url` in its config"))
    );
}

#[test]
fn the_ui_sets_how_loudly_each_kind_of_notice_tells_and_the_sound_they_play() {
    let app = app();
    let mut settings = app.ok("settings", json!({}));
    // None chosen yet, and none is left out.
    assert_eq!(settings.get("notify"), None);
    assert_eq!(settings["notify_sound"], "default");
    let chosen = json!({ "finished": "quiet", "checks_passed": "off", "needs_you": "sound" });
    settings["notify"] = chosen.clone();
    settings["notify_sound"] = json!("Glass");
    app.ok("set_settings", json!({ "settings": settings.clone() }));
    let read = app.ok("settings", json!({}));
    assert_eq!(
        (&read["notify"], &read["notify_sound"]),
        (&chosen, &json!("Glass"))
    );
    // A blank sound is the system's.
    settings["notify_sound"] = json!(" ");
    app.ok("set_settings", json!({ "settings": settings.clone() }));
    assert_eq!(app.ok("settings", json!({}))["notify_sound"], "default");
    // A level there is not is refused, and nothing changes.
    settings["notify"] = json!({ "finished": "loud" });
    let refused = app.invoke("set_settings", json!({ "settings": settings }));
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(app.ok("settings", json!({}))["notify"], chosen);
}

#[test]
fn the_ui_sets_how_many_sessions_may_work_for_one_within_what_the_core_takes() {
    let app = app();
    assert_eq!(app.ok("settings", json!({}))["max_workers"], 6);
    let mut settings = app.ok("settings", json!({}));
    settings["max_workers"] = json!(9);
    app.ok("set_settings", json!({ "settings": settings.clone() }));
    assert_eq!(app.ok("settings", json!({}))["max_workers"], 9);
    settings["max_workers"] = json!(21);
    assert_eq!(
        app.invoke("set_settings", json!({ "settings": settings })),
        Err(json!(
            "how many open sessions may work for one session is from 1 to 20, not 21"
        ))
    );
    assert_eq!(app.ok("settings", json!({}))["max_workers"], 9);
}

#[test]
fn the_ui_sets_a_role_s_default_model_and_effort_and_is_told_what_no_agent_offers() {
    let app = app();
    let mut settings = app.ok("settings", json!({}));
    // None yet, and none is left out.
    assert_eq!(settings.get("role_defaults"), None);
    let reviewer = json!({
        "reviewer": { "model": "fable", "effort": "medium", "supervision": "plan" },
    });
    settings["role_defaults"] = reviewer.clone();
    app.ok("set_settings", json!({ "settings": settings.clone() }));
    assert_eq!(app.ok("settings", json!({}))["role_defaults"], reviewer);

    // As the window sends one it cleared: a model left out, the effort kept.
    settings["role_defaults"] = json!({ "reviewer": { "model": null, "effort": "low" } });
    app.ok("set_settings", json!({ "settings": settings.clone() }));
    assert_eq!(
        app.ok("settings", json!({}))["role_defaults"],
        json!({ "reviewer": { "effort": "low" } })
    );

    settings["role_defaults"] = json!({ "reviewer": { "model": "gpt-x" } });
    let refused = app.invoke("set_settings", json!({ "settings": settings.clone() }));
    let said = refused.expect_err("refused");
    let said = said.as_str().expect("words");
    assert!(
        said.starts_with("no agent offers the model `gpt-x` chosen for the reviewer's sessions"),
        "{said}"
    );
    settings["role_defaults"] = json!({ "critic": { "effort": "low" } });
    let refused = app.invoke("set_settings", json!({ "settings": settings.clone() }));
    assert!(refused.is_err(), "{refused:?}");

    // A supervision only for a role that changes no files, and only plan mode or Auto.
    for (role, supervision) in [("implementer", "auto"), ("planner", "bypass")] {
        settings["role_defaults"] = json!({ role: { "supervision": supervision } });
        let refused = app.invoke("set_settings", json!({ "settings": settings.clone() }));
        let said = refused.expect_err("refused");
        let said = said.as_str().expect("words");
        let start = format!("the {role}'s sessions cannot be set to start in `{supervision}`");
        assert!(said.starts_with(&start), "{said}");
    }
    assert_eq!(
        app.ok("settings", json!({}))["role_defaults"],
        json!({ "reviewer": { "effort": "low" } })
    );
    // One alone is kept.
    let planner = json!({ "planner": { "supervision": "auto" } });
    settings["role_defaults"] = planner.clone();
    app.ok("set_settings", json!({ "settings": settings }));
    assert_eq!(app.ok("settings", json!({}))["role_defaults"], planner);
}

#[test]
fn the_ui_can_list_what_was_left_running_and_cannot_stop_what_no_agent_runs() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    app.ok(
        "task_new",
        json!({ "project": "demo", "name": "one", "branch": null }),
    );
    let target = json!({ "project": "demo", "name": "one" });
    assert_eq!(app.invoke("task_background", target), Ok(json!([])));
    let stop = json!({ "id": 999, "taskId": "b1" });
    assert!(app.invoke("session_stop_background", stop).is_err());
    let send = json!({ "id": 999, "toolUseId": "toolu_1" });
    assert!(app.invoke("session_send_to_background", send).is_err());
    // Output is read only of what a session's own agent named: nothing here did.
    let output = json!({ "id": 999, "taskId": "b1", "from": null });
    assert!(app.invoke("session_background_output", output).is_err());
}

#[test]
fn nothing_is_known_of_updates_until_asked_and_a_build_from_the_sources_is_not_updated() {
    let app = app();
    assert_eq!(
        app.invoke("update_state", json!({})),
        Ok(json!({ "state": "unknown" }))
    );
    let refused = app.invoke("update_restart", json!({}));
    let message = refused.expect_err("refused");
    assert!(
        message
            .as_str()
            .is_some_and(|m| m.contains("not updated: install a release")),
        "{message}"
    );
}

/// Answers every request on a port of this machine with `body`, as JSON, and returns its
/// address. It goes with the test's process.
fn serving(body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = listener.local_addr().expect("its address");
    std::thread::spawn(move || {
        for mut asked in listener.incoming().flatten() {
            // What is asked does not matter, only that it was read to the end of its headers.
            let lines = BufReader::new(&asked).lines().map_while(Result::ok);
            lines.take_while(|line| !line.is_empty()).for_each(drop);
            let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close";
            let answer = format!("{head}\r\nContent-Length: {}\r\n\r\n{body}", body.len());
            asked.write_all(answer.as_bytes()).ok();
        }
    });
    format!("http://{address}/latest.json")
}

#[test]
fn a_look_that_gets_no_answer_says_so_and_the_state_agrees() {
    let app = app();
    let looked = app
        .invoke("update_check", json!({}))
        .expect("update_check answers");
    assert_eq!(looked["state"], "failed", "{looked}");
    assert!(looked["reason"].is_string(), "{looked}");
    assert_eq!(app.invoke("update_state", json!({})), Ok(looked));
}

/// A build from the sources looks when asked, and downloads nothing.
#[test]
fn a_look_finds_a_newer_version_and_none_in_an_older_one() {
    let newer = r#"{"version":"999.0.0","url":"http://127.0.0.1:9/a.tar.gz","signature":"none"}"#;
    let app = app_updating_from(&serving(newer));
    let out = json!({ "state": "available", "version": "999.0.0" });
    assert_eq!(app.invoke("update_check", json!({})), Ok(out.clone()));
    assert_eq!(app.invoke("update_state", json!({})), Ok(out));

    let older = r#"{"version":"0.0.1","url":"http://127.0.0.1:9/a.tar.gz","signature":"none"}"#;
    let app = app_updating_from(&serving(older));
    let current = json!({ "state": "up_to_date" });
    assert_eq!(app.invoke("update_check", json!({})), Ok(current));
}

/// A configuration the updater refused would stop the app as it starts, in a release only.
#[test]
fn the_updater_accepts_its_configuration_with_its_key_and_the_signed_version() {
    let file: Value =
        serde_json::from_str(include_str!("../tauri.conf.json")).expect("tauri.conf.json is JSON");
    let section = file.pointer("/plugins/updater").cloned();
    let config: tauri_plugin_updater::Config =
        serde_json::from_value(section.expect("configured")).expect("accepted");
    assert!(config.require_signed_version);
    // Without it no update could be checked, and the release would only find out when built.
    assert!(!config.pubkey.is_empty(), "plugins.updater.pubkey is empty");
    let endpoints: Vec<&str> = config.endpoints.iter().map(Url::as_str).collect();
    assert_eq!(
        endpoints,
        ["https://github.com/ryckakas/swarmed/releases/latest/download/latest.json"]
    );
}

#[test]
fn a_link_that_is_not_a_web_link_is_not_opened() {
    let app = app();
    let refused = app.invoke("open_link", json!({ "url": "file:///etc/passwd" }));
    let message = refused.expect_err("refused");
    assert!(
        message
            .as_str()
            .is_some_and(|m| m.contains("only web and mail links")),
        "{message}"
    );
}

/// A `swarmed://` link the system hands the app waits for the main window, which is told and
/// reads it once, resolved by the core; a link of any other scheme is not kept, and the oldest
/// go past the most that wait.
#[test]
fn links_handed_to_the_app_wait_for_the_window_until_it_reads_them() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    assert_eq!(app.ok("links_waiting", json!({})), json!([]));
    let (sender, told) = std::sync::mpsc::channel();
    app.window.listen(crate::links::LINK_WAITING, move |_| {
        sender.send(()).ok();
    });

    let handed = [
        "swarmed://open/demo",
        "https://example.com/",
        "swarmed://open/shop?mode=bypassPermissions",
    ];
    crate::links::opened(app.window.app_handle(), handed);
    told.recv_timeout(Duration::from_secs(5))
        .expect("the window is told");
    assert_eq!(
        app.ok("links_waiting", json!({})),
        json!([
            {
                "target": { "kind": "repository", "project": "demo" },
                "refused": null,
                "ignored": [],
            },
            { "target": null, "refused": "no repository named shop", "ignored": ["mode"] },
        ])
    );
    assert_eq!(app.ok("links_waiting", json!({})), json!([]), "read once");

    // Nothing kept, nothing told.
    crate::links::opened(
        app.window.app_handle(),
        ["mailto:a@example.com".to_string()],
    );
    assert!(told.recv_timeout(Duration::from_millis(100)).is_err());

    let many = (1..=20).map(|id| format!("swarmed://session/{id}"));
    crate::links::opened(app.window.app_handle(), many);
    let waiting = app.ok("links_waiting", json!({}));
    let refused: Vec<&str> = waiting
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|opened| opened["refused"].as_str())
        .collect();
    assert_eq!(refused.len(), crate::links::MAX_WAITING);
    assert_eq!(refused.first(), Some(&"no session 5"), "the oldest went");
    assert_eq!(refused.last(), Some(&"no session 20"));
}

#[test]
fn the_ui_can_remove_a_repository_with_its_tasks() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);
    app.ok("project_remove", json!({ "name": "demo", "force": true }));
    assert_eq!(app.ok("overview", json!({})), json!([]));
    assert_eq!(
        app.invoke("project_remove", json!({ "name": "demo", "force": false })),
        Err(json!("project `demo` not found"))
    );
}

#[test]
fn the_ui_can_add_a_group_of_repositories_and_remove_it() {
    let app = app();
    let web = app.repo.with_file_name("web");
    std::fs::create_dir(&web).expect("repo dir");
    git(&web, &["init", "--quiet", "-b", "main"]);
    std::fs::write(web.join("index.html"), "web\n").expect("page");
    git(&web, &["add", "."]);
    git(&web, &["commit", "--quiet", "-m", "init"]);
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    app.ok("project_add", json!({ "path": web, "name": "web" }));

    let group = app.ok(
        "group_add",
        json!({ "name": "shop", "members": ["web", "demo"] }),
    );
    assert_eq!(group["name"], "shop");
    assert_eq!(group["group"], true);
    let overview = app.ok("overview", json!({}));
    let listed = overview.as_array().expect("a list");
    let shop = listed.iter().find(|project| project["name"] == "shop");
    assert_eq!(shop.expect("listed")["members"], json!(["web", "demo"]));
    let demo = listed.iter().find(|project| project["name"] == "demo");
    assert_eq!(demo.expect("listed")["members"], json!([]));
    assert_eq!(
        app.invoke("group_add", json!({ "name": "mall", "members": ["demo"] })),
        Err(json!("a group names at least two repositories"))
    );
    assert_eq!(
        app.invoke("project_remove", json!({ "name": "demo", "force": false })),
        Err(json!(
            "`demo` is in the group `shop`: remove the group first"
        ))
    );

    // Removed as a repository is; its repositories stay.
    app.ok("project_remove", json!({ "name": "shop", "force": false }));
    let overview = app.ok("overview", json!({}));
    let names: Vec<&Value> = (overview.as_array().expect("a list").iter())
        .map(|project| &project["name"])
        .collect();
    assert_eq!(names, [&json!("demo"), &json!("web")]);
}

#[test]
fn the_ui_lists_the_sessions_a_message_can_mention_and_sends_them_checked() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);
    let how = json!({ "model": null, "supervision": "ask", "effort": null });
    let new = json!({ "project": "demo", "task": "one", "agent": null, "how": how });
    let here = app.ok("session_new", new.clone());
    let found = app.ok("session_new", new);
    let (id, other) = (&here["id"], &found["id"]);

    // The list leaves the session itself out; a new task's has every one of the repository.
    let listed = app.ok("session_reachable", json!({ "id": id }));
    assert_eq!(listed[0]["id"], *other);
    assert_eq!(listed[0]["same_task"], true);
    assert_eq!(listed.as_array().map(Vec::len), Some(1));
    let for_new_task = app.ok("project_reachable", json!({ "project": "demo" }));
    assert_eq!(for_new_task.as_array().map(Vec::len), Some(2));

    // A session that is not there, or not to be read from here, is refused before anything goes.
    let refused = app.invoke(
        "session_send",
        json!({ "id": id, "text": "look", "files": [], "sessions": [404] }),
    );
    assert_eq!(
        refused,
        Err(json!(
            "session 404 cannot be mentioned here: it is not another open session this one can read"
        ))
    );
    let mentioned = json!({ "id": id, "text": "look", "files": [], "sessions": [other] });
    app.ok("session_send", mentioned);
    let message = app.wait_for_event(id, "user_message");
    let text = message["text"].as_str().unwrap_or_default();
    assert!(text.starts_with("look\n\nSessions mentioned"), "{text}");
    assert!(text.contains(&format!("- session {other} (")), "{text}");
    // Its turn ends first: ending after "later" is queued, it would send "later" out of the queue.
    app.wait_for_event(id, "turn_done");

    // Queued and edited with the mention, and sent now with one.
    app.ok("session_send", json!({ "id": id, "text": "slow" }));
    let queue = app.ok(
        "session_enqueue",
        json!({ "id": id, "text": "later", "files": [], "sessions": [other] }),
    );
    assert!(
        queue[0]["text"]
            .as_str()
            .is_some_and(|text| text.contains("Sessions mentioned"))
    );
    let edited = app.ok(
        "session_queue_edit",
        json!({ "id": id, "message": queue[0]["id"], "text": "then", "files": [], "sessions": [other] }),
    );
    assert!(
        edited[0]["text"]
            .as_str()
            .is_some_and(|text| text.starts_with("then\n\nSessions"))
    );
    app.ok(
        "session_message_now",
        json!({ "id": id, "text": "now", "files": [], "sessions": [other] }),
    );
    wait_for(&app, id, "the message sent now", |e| {
        e["type"] == "user_message" && e["text"].as_str().is_some_and(|t| t.starts_with("now\n\n"))
    });

    // A new task's first message mentions as well.
    let start = json!({
        "branch": null, "environment": null, "agent": null,
        "how": { "model": null, "supervision": "auto", "effort": null, "fast": false },
        "title": null, "prompt": "carry on", "files": [], "sessions": [other], "images": [],
    });
    let started = app.ok(
        "task_start",
        json!({ "project": "demo", "name": "carry", "start": start }),
    );
    let first = app.wait_for_event(&started["session"]["id"], "user_message");
    assert!(
        first["text"]
            .as_str()
            .is_some_and(|text| text.starts_with("carry on\n\nSessions"))
    );
}

#[test]
fn the_ui_lists_pull_requests_and_issues_to_mention_and_sends_only_those_read() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);
    let how = json!({ "model": null, "supervision": "ask", "effort": null });
    let new = json!({ "project": "demo", "task": "one", "agent": null, "how": how });
    let here = app.ok("session_new", new);
    let id = &here["id"];

    // The test repository has no remote: whether `gh` is installed or not, the menu is offered
    // nothing and says why, rather than failing.
    let listed = app.ok(
        "project_github_items",
        json!({ "project": "demo", "query": "" }),
    );
    assert_eq!(listed["items"], json!([]));
    assert!(listed["unavailable"].is_string(), "{listed}");
    let unread = app
        .invoke(
            "project_github_read",
            json!({ "project": "demo", "numbers": [142] }),
        )
        .expect_err("nothing on GitHub to read");
    assert!(
        unread
            .to_string()
            .starts_with("\"#142 cannot be mentioned: "),
        "{unread}"
    );

    // A number nobody read is refused by every way a message goes, before anything goes.
    let refusal = json!("#142 cannot be mentioned: it was not read from GitHub: pick it with #");
    let message = json!({ "id": id, "text": "see", "files": [], "sessions": [], "github": [142] });
    for command in ["session_send", "session_message_now", "session_enqueue"] {
        assert_eq!(
            app.invoke(command, message.clone()),
            Err(refusal.clone()),
            "{command}"
        );
    }
    let start = json!({
        "branch": null, "environment": null, "agent": null,
        "how": { "model": null, "supervision": "auto", "effort": null, "fast": false },
        "title": null, "prompt": "review", "files": [], "sessions": [], "github": [142],
        "images": [],
    });
    let started = app.invoke(
        "task_start",
        json!({ "project": "demo", "name": "review", "start": start }),
    );
    assert_eq!(started, Err(refusal));
    // Nothing at all named goes as before.
    let plain = json!({ "id": id, "text": "hello", "files": [], "sessions": [], "github": [] });
    app.ok("session_send", plain);
    app.wait_for_event(id, "user_message");
}

#[test]
fn the_ui_can_queue_messages_and_change_them_while_they_wait() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);
    let session = app.ok(
        "session_new",
        json!({ "project": "demo", "task": "one", "agent": null, "how": { "model": null, "supervision": "ask", "effort": null } }),
    );
    let id = &session["id"];
    app.ok("session_send", json!({ "id": id, "text": "run: ls" }));
    let request = app.wait_for_event(id, "permission_request");

    let queue = app.ok("session_enqueue", json!({ "id": id, "text": "then" }));
    assert_eq!(queue[0]["text"], "then");
    let edited = app.ok(
        "session_queue_edit",
        json!({ "id": id, "message": queue[0]["id"], "text": "next" }),
    );
    assert_eq!(edited[0]["text"], "next");
    assert_eq!(app.ok("session_queue", json!({ "id": id })), edited);
    // Opened for editing and left as it was: nothing was held back, so nothing goes.
    let held = json!({ "id": id, "message": queue[0]["id"] });
    assert_eq!(app.ok("session_queue_hold", held.clone()), json!(true));
    assert_eq!(app.ok("session_queue_let_go", held), json!(null));

    app.ok(
        "session_allow",
        json!({ "id": id, "requestId": request["request_id"] }),
    );
    // When the turn ends the waiting message goes out by itself.
    let sent = app.wait_for_text(id, "echo: next");
    assert_eq!(sent["type"], "text");
    wait_for_end_of(&app, id, "echo: next");
    assert_eq!(app.ok("session_queue", json!({ "id": id })), json!([]));
    // With nothing waiting, sending the next one is not an error.
    app.ok("session_send_queued", json!({ "id": id }));

    // One sent now stops the turn under way and goes ahead of the others.
    app.ok("session_send", json!({ "id": id, "text": "slow" }));
    app.ok("session_enqueue", json!({ "id": id, "text": "later" }));
    let queue = app.ok("session_enqueue", json!({ "id": id, "text": "now" }));
    app.ok(
        "session_send_now",
        json!({ "id": id, "message": queue[1]["id"] }),
    );
    app.wait_for_text(id, "echo: now");
    app.wait_for_text(id, "echo: later");
    wait_for_end_of(&app, id, "echo: later");

    // What is typed can be sent now too, without waiting in the queue first.
    app.ok("session_send", json!({ "id": id, "text": "slow" }));
    app.ok(
        "session_message_now",
        json!({ "id": id, "text": "typed", "files": [] }),
    );
    app.wait_for_text(id, "echo: typed");

    // Told now, a waiting message is taken into the turn under way, which goes on.
    let earlier = request["request_id"].clone();
    app.ok("session_send", json!({ "id": id, "text": "run: ls" }));
    let request = wait_for(&app, id, "a second request", |e| {
        e["type"] == "permission_request" && e["request_id"] != earlier
    });
    let queue = app.ok("session_enqueue", json!({ "id": id, "text": "a hint" }));
    let told = json!({ "id": id, "message": queue[0]["id"] });
    assert_eq!(app.ok("session_tell_now", told), json!(null));
    app.ok(
        "session_allow",
        json!({ "id": id, "requestId": request["request_id"] }),
    );
    app.wait_for_text(id, "heard: a hint");

    // A command a call waits on can be sent to the background, and the turn goes on.
    app.ok(
        "session_send",
        json!({ "id": id, "text": "foreground bash" }),
    );
    wait_for(&app, id, "the call", |e| {
        e["type"] == "tool_use" && e["id"] == "tool-fg-bash"
    });
    let sent = json!({ "id": id, "toolUseId": "tool-fg-bash" });
    assert_eq!(app.ok("session_send_to_background", sent), json!(true));
    app.wait_for_text(id, "It goes on in the background.");
    // With no call waiting, a call's work does not go; asked for every call, it is taken.
    let gone = json!({ "id": id, "toolUseId": "tool-fg-bash" });
    assert_eq!(app.ok("session_send_to_background", gone), json!(false));
    let every = json!({ "id": id, "toolUseId": null });
    assert_eq!(app.ok("session_send_to_background", every), json!(true));
}

#[test]
fn the_ui_can_send_the_agents_own_commands_and_answer_what_they_ask() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);
    let session = app.ok(
        "session_new",
        json!({ "project": "demo", "task": "one", "agent": null, "how": { "model": null, "supervision": "ask", "effort": null } }),
    );
    let id = &session["id"];
    // A screen is asked of the agent and arrives as an event; nothing is said to it.
    app.ok("session_send", json!({ "id": id, "text": "/usage" }));
    let screen = app.wait_for_event(id, "screen");
    assert_eq!(screen["command"], "usage");
    assert_eq!(screen["sections"][0]["rows"][0]["value"], "usage");

    // A setting is asked about where the conversation stands, and set by the answer.
    app.ok("session_send", json!({ "id": id, "text": "/model" }));
    let asked = app.wait_for_event(id, "command_asked");
    let question = asked["questions"][0]["question"]
        .as_str()
        .expect("a question");
    assert_eq!(asked["questions"][0]["multiSelect"], false);
    app.ok(
        "session_command_answer",
        json!({ "id": id, "requestId": asked["request_id"], "answers": { question: "opus" } }),
    );
    let answered = app.wait_for_event(id, "command_answered");
    assert_eq!(answered["request_id"], asked["request_id"]);
    assert_eq!(answered["said"], "This session's model is now opus.");

    // Put aside, it changes nothing.
    app.ok("session_send", json!({ "id": id, "text": "/effort" }));
    let asked = app.wait_for_event(id, "command_asked");
    app.ok(
        "session_command_answer",
        json!({ "id": id, "requestId": asked["request_id"], "answers": null }),
    );
    let aside = app.wait_for_event(id, "command_answered");
    assert_eq!(aside["said"], "Nothing was changed.");

    let events = app.ok("session_events", json!({ "id": id }))["events"].take();
    let said = |e: &&Value| e["type"] == "user_message";
    assert_eq!(
        events.as_array().into_iter().flatten().filter(said).count(),
        0
    );
}

#[test]
fn the_ui_can_answer_what_an_agent_asks() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);
    let session = app.ok(
        "session_new",
        json!({ "project": "demo", "task": "one", "agent": null, "how": { "model": null, "supervision": "ask", "effort": null } }),
    );
    let id = &session["id"];
    app.ok("session_send", json!({ "id": id, "text": "run: ls" }));
    let request = app.wait_for_event(id, "permission_request");

    let answers = json!({ "Which one?": "The second" });
    app.ok(
        "session_answer",
        json!({ "id": id, "requestId": request["request_id"], "answers": answers }),
    );
    let result = app.wait_for_event(id, "tool_result");
    assert_eq!(
        result["content"],
        r#"answered: {"Which one?": "The second"}"#
    );
    assert_eq!(
        app.wait_for_event(id, "permission_answered")["allowed"],
        true
    );
}

#[test]
fn the_ui_can_ask_for_a_task_name_and_is_told_when_there_is_none() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    // The scripted agent comes without anything that names, so the UI names the task itself.
    let asked = json!({ "project": "demo", "prompt": "fix the login redirect", "agent": "claude" });
    assert_eq!(app.ok("task_name_for", asked), json!(null));
    assert_eq!(
        app.invoke(
            "task_name_for",
            json!({ "project": "nowhere", "prompt": "x", "agent": null })
        ),
        Err(json!("project `nowhere` not found"))
    );
}

// `agent_install` and `openrouter_models` are not called here: one would install software on
// whoever runs the tests and the other needs the network. The core tests them with stand-ins.
// `models_refresh` is only asked about an agent there is none of here: for a real one it
// would start that agent's program, if whoever runs the tests has it.
#[test]
fn the_ui_can_see_which_agents_can_be_set_up_and_choose_their_models() {
    let app = app();
    let setups = app.ok("agent_setups", json!({}));
    // Claude Code first; whether it is installed depends on who runs the tests.
    assert_eq!(setups[0]["id"], "claude");
    assert_eq!(setups[0]["built_in"], true);
    assert_eq!(setups[2]["id"], "opencode");
    assert_eq!(setups[2]["configured"], false);
    // Each says how it is kept up to date, which the UI can turn off. Nothing looks here.
    let kept_up = |setup: &Value| {
        let upkeep = &setup["upkeep"];
        let has = |key| upkeep.get(key).is_some();
        has("method") && has("held") && upkeep["update"].is_null() && upkeep["models"].is_null()
    };
    let all = setups.as_array().expect("a list");
    assert!(all.iter().all(kept_up), "{setups}");
    let mut settings = app.ok("settings", json!({}));
    assert_eq!(settings["agent_updates"], true);
    settings["agent_updates"] = json!(false);
    app.ok("set_settings", json!({ "settings": settings }));
    assert_eq!(app.ok("settings", json!({}))["agent_updates"], false);

    let chosen = json!({ "id": "opencode", "models": ["openrouter/x-ai/grok-4.7"] });
    let setup = app.ok("agent_configure", chosen);
    assert_eq!(setup["configured"], true);
    assert_eq!(setup["models"], json!(["openrouter/x-ai/grok-4.7"]));
    // Whether the agent menu offers it depends on its program being on this machine, which
    // the core's own tests cover: here it may or may not be.
    let agents = app.ok("agents", json!({}));
    assert_eq!(agents[0]["id"], "claude");

    let kept = app.ok(
        "agent_configure",
        json!({ "id": "opencode", "models": null }),
    );
    assert_eq!(kept["models"], json!(["openrouter/x-ai/grok-4.7"]));
    assert_eq!(kept["default_model"], "openrouter/x-ai/grok-4.7");

    // Whatever is chosen as the default is listed first.
    let two = json!({ "id": "opencode", "models": ["openrouter/a/one", "openrouter/b/two"] });
    app.ok("agent_configure", two);
    let chosen = json!({ "id": "opencode", "model": "openrouter/b/two" });
    let setup = app.ok("agent_default_model", chosen);
    assert_eq!(
        setup["models"],
        json!(["openrouter/b/two", "openrouter/a/one"])
    );
    assert_eq!(setup["default_model"], "openrouter/b/two");
    let unknown = json!({ "id": "opencode", "model": "openrouter/c/three" });
    let refused = app.invoke("agent_default_model", unknown);
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(
        app.invoke("agent_configure", json!({ "id": "nope", "models": null })),
        Err(json!("agent `nope` is not configured"))
    );
    assert_eq!(
        app.invoke(
            "models_refresh",
            json!({ "agent": "nope", "account": null })
        ),
        Err(json!("agent `nope` is not configured"))
    );
}

#[test]
fn the_ui_is_refused_an_account_for_an_agent_that_has_none() {
    // No program is found here, so that none would be started even if it were not refused.
    let app = app_built("https://127.0.0.1:9/latest.json", |core| {
        core.set_tool_dirs(Vec::new());
    });
    assert_eq!(
        app.invoke(
            "models_refresh",
            json!({ "agent": "codex", "account": "work" })
        ),
        Err(json!(
            "accounts are for Claude Code only for now, not for `codex`"
        ))
    );
}

/// What Claude Code answers when asked which models it offers: one short list.
fn short_list() -> ModelsAsking {
    let fable = swarmed_core::ModelInfo {
        name: "Fable 5.1".to_string(),
        pinned: true,
        ..swarmed_core::ModelInfo::plain("claude-fable-5-1")
    };
    let list = swarmed_core::ModelList {
        default: None,
        models: vec![fable],
    };
    let offered = ModelsOffered {
        list,
        version: Some("2.1.348".to_string()),
    };
    Box::pin(async move { Ok(offered) })
}

#[test]
fn the_ui_can_read_again_which_models_claude_code_offers_an_account() {
    let app = app_built("https://127.0.0.1:9/latest.json", |core| {
        let claude = core.agents().into_iter().find(|agent| agent.id == "claude");
        let lists = FakeBackend::listing(|_account| short_list());
        core.add_agent(claude.expect("is there"), Arc::new(lists));
    });
    // Until a list is read, the four aliases.
    let agents = app.ok("agents", json!({}));
    assert_eq!(agents[0]["models"][0]["value"], "opus");
    assert_eq!(agents[0]["account_models"], json!({}));
    let list = app.ok(
        "models_refresh",
        json!({ "agent": "claude", "account": null }),
    );
    assert_eq!(list["models"][0]["value"], "claude-fable-5-1");
    assert_eq!(list["models"][0]["name"], "Fable 5.1");
    assert_eq!(list["models"][0]["pinned"], true);
    assert_eq!(list["default"], json!(null));
    let agents = app.ok("agents", json!({}));
    assert_eq!(agents[0]["models"], list["models"]);
    assert_eq!(agents[0]["model_default"], json!(null));
    assert_eq!(
        app.invoke(
            "models_refresh",
            json!({ "agent": "claude", "account": "nope" })
        ),
        Err(json!(
            "there is no account `nope`: add it again, or choose another account (`main` is \
             Claude Code's own sign-in)"
        ))
    );
}

#[test]
fn the_ui_can_see_what_swarmed_takes_up() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);
    // Nothing has run, so nothing was spent; the figures are there all the same.
    let costs = app.ok("costs", json!({}));
    assert_eq!(costs["total"], json!(0.0));
    assert_eq!(costs["tasks"], json!([]));
    assert_eq!(app.ok("analytics", json!({})), json!([]));
    let usage = app.ok("usage", json!({}));
    let positive = |value: &Value| value.as_u64().is_some_and(|bytes| bytes > 0);
    assert!(positive(&usage["database_bytes"]), "{usage}");
    assert_eq!(usage["worktrees"][0]["task"], "one");
    assert!(positive(&usage["worktrees"][0]["bytes"]), "{usage}");
    // The process running this test is the app, and it is using some memory.
    assert!(positive(&usage["running"]["memory_bytes"]), "{usage}");
    assert_eq!(usage["sessions"], json!([]));
}

#[test]
fn the_ui_can_clean_up_what_removed_tasks_left() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    app.ok(
        "task_new",
        json!({ "project": "demo", "name": "one", "branch": null }),
    );
    let task = json!({ "project": "demo", "name": "one", "force": true, "deleteBranch": false });
    app.ok("task_remove", task);

    assert_eq!(app.ok("cleanup_run", json!({})), Value::Null);
    let listed = app.ok("cleanup", json!({}));
    let branches = listed["branches"].as_array().expect("a list");
    assert_eq!(branches.len(), 1, "{listed}");
    assert_eq!(
        (&branches[0]["task"], &branches[0]["at_risk"]),
        (&json!("one"), &json!(false))
    );
    assert_eq!(listed["stale"], json!([]));
    assert_eq!(listed["snapshots"], json!([]));
    assert_eq!(listed["schedule_images"], json!([]));
    let key = branches[0]["key"].clone();
    let cleaned = app.ok(
        "cleanup_clean",
        json!({ "kind": "branches", "keys": [key], "atRisk": [] }),
    );
    assert_eq!(
        cleaned,
        json!({ "deleted": [key], "kept": [], "notes": [] })
    );
    // How it ended stays, for a window that opens after it.
    let run = app.ok("cleanup_run", json!({}));
    assert_eq!(
        (&run["kind"], &run["total"], &run["finished"], &run["ended"]),
        (&json!("branches"), &json!(1), &json!(1), &json!(true)),
        "{run}"
    );
    assert_eq!((&run["cleaned"], &run["failed"]), (&cleaned, &Value::Null));
    assert_eq!(app.ok("cleanup", json!({}))["branches"], json!([]));
}

#[test]
fn the_ui_can_remove_tasks_put_away_from_the_clean_up() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    for name in ["one", "two"] {
        app.ok(
            "task_new",
            json!({ "project": "demo", "name": name, "branch": null }),
        );
    }
    let done = json!({ "project": "demo", "name": "one", "closeWorkers": false });
    app.ok("task_done", done);

    let usage = app.ok("usage", json!({}));
    let put_away = |task: &str| {
        let worktrees = usage["worktrees"].as_array().expect("a list");
        let worktree = worktrees.iter().find(|worktree| worktree["task"] == task);
        worktree.expect("listed")["put_away"].clone()
    };
    assert_eq!(
        (put_away("one"), put_away("two")),
        (json!(true), json!(false))
    );
    let listed = app.ok("cleanup", json!({}))["put_away"].clone();
    assert_eq!(listed[0]["key"], json!("demo:one"), "{listed}");
    assert_eq!(listed.as_array().map(Vec::len), Some(1), "{listed}");
    let cleaned = app.ok(
        "cleanup_clean",
        json!({ "kind": "put_away", "keys": ["demo:one"], "atRisk": [] }),
    );
    assert_eq!(cleaned["deleted"], json!(["demo:one"]));
    let tasks = app.ok("overview", json!({}))[0]["tasks"].clone();
    let archived = |task: &str| {
        let tasks = tasks.as_array().expect("a list");
        let found = tasks.iter().find(|one| one["name"] == task);
        found.expect("listed")["archived"].clone()
    };
    assert_eq!(
        (archived("one"), archived("two")),
        (json!(true), json!(false))
    );
}

#[test]
fn the_ui_can_set_up_an_mcp_server_and_never_reads_its_secrets_back() {
    let app = app();
    assert_eq!(app.ok("mcp_servers", json!({})), json!([]));
    let server = json!({ "server": {
        "name": "tracker", "command": "npx -y tracker", "url": "",
        "secrets": [["TRACKER_TOKEN", "s3cret"]], "enabled": true,
    } });
    let listed = app.ok("mcp_save", server);
    assert_eq!(listed[0]["name"], "tracker");
    assert_eq!(listed[0]["origin"], "swarmed");
    assert_eq!(listed[0]["target"], "npx -y tracker");
    assert_eq!(listed[0]["secrets"], json!(["TRACKER_TOKEN"]));
    assert!(!listed.to_string().contains("s3cret"));

    // An untouched secret field comes back as null and keeps what is stored.
    let off = json!({ "server": {
        "name": "tracker", "command": "npx -y tracker", "url": "",
        "secrets": [["TRACKER_TOKEN", null]], "enabled": false,
    } });
    assert_eq!(app.ok("mcp_save", off)[0]["enabled"], false);
    assert_eq!(
        app.invoke(
            "mcp_save",
            json!({ "server": { "name": "a b", "command": "x", "enabled": true } })
        ),
        Err(json!("a server's name is made of letters, digits, - and _"))
    );
    assert_eq!(
        app.ok("mcp_remove", json!({ "name": "tracker" })),
        json!([])
    );
}

/// A stand-in for repolore's command line, answering from files in `__STATE__` as repolore
/// 0.5.1 does: the built-in's home is told from the user's own by `REPOLORE_HOME`. A home with
/// no file is one never set up, answered with the whole doctor, as an answer has to be: no
/// configuration file there, and its index check failing. Its doctor exits 1 when a check
/// failed, as repolore's does. Its page never says where it is, so no test opens a browser.
const FAKE_REPOLORE: &str = r#"#!/bin/sh
state="__STATE__"
which=old
if [ -n "$REPOLORE_HOME" ]; then which=builtin; fi
server='{"running": false, "starting": false, "pid": null, "url": null, "version": null, "started_at": null, "model_ready": null, "sessions": 0}'
case "$1" in
  version) echo "repolore 0.5.1" ;;
  doctor)
    answer="$state/doctor-$which.json"
    if [ -f "$answer" ]; then
      cat "$answer"
      if grep -q '"ok": *false' "$answer"; then exit 1; fi
      exit 0
    fi
    cat <<JSON
{"version": "0.5.1", "managed_by": null, "db": "default",
 "paths": {"config_file": "$state/never/repolore.toml",
   "questions_file": "$state/never/evals/questions.yaml", "data_dir": "$state/never",
   "config_from": "default", "data_from": "default"},
 "ok": false,
 "checks": [{"name": "index default", "ok": false, "warning": false,
   "detail": "none at $state/never/db/default.db", "fix": "run repolore refresh"}],
 "server": $server, "registrations": []}
JSON
    exit 1 ;;
  server) echo "$server" ;;
  copy) mkdir -p "$2" && echo "repos = []" > "$2/repolore.toml" ;;
  session-start) ;;
  ui) echo "no page in this stand-in" ;;
  *) exit 2 ;;
esac
"#;

/// The registration OpenCode has, which has no remove command: a step for the user.
const OPENCODE_KEY: &str = "opencode:user:repolore";

/// Puts `text` in place as the program `path`, by a child process (see [`stand_in_chrome`]).
fn executable(path: &Path, text: &str) {
    let source = path.with_extension("source");
    std::fs::write(&source, text).expect("writes");
    let status = Command::new("install")
        .args(["-m", "755"])
        .arg(&source)
        .arg(path)
        .status()
        .expect("install runs");
    assert!(status.success());
}

/// What the stand-in's doctor says of the built-in's `home`, registered in OpenCode too or
/// not, indexed or not. Whether the home is set up is read from it too: its configuration
/// file, which the stand-in's copy writes.
fn builtin_doctor(home: &Path, opencode: bool, indexed: bool) -> String {
    let registration = json!({
        "client": "opencode", "client_name": "OpenCode", "name": "repolore",
        "command": ["repolore-mcp"], "scope": "user", "for_every_project": true,
        "remove": "delete repolore from /Users/me/.config/opencode/opencode.json",
    });
    let registrations = if opencode { vec![registration] } else { vec![] };
    json!({
        "version": "0.5.1", "managed_by": "Swarmed", "db": "default",
        "paths": {
            "config_file": home.join("repolore.toml"),
            "questions_file": home.join("evals").join("questions.yaml"),
            "data_dir": home, "config_from": "REPOLORE_HOME", "data_from": "REPOLORE_HOME",
        },
        "ok": !opencode && indexed,
        "checks": [
            { "name": "repolore.toml", "ok": true, "warning": false, "detail": "", "fix": null },
            { "name": "index default", "ok": indexed, "warning": false, "detail": "", "fix": null },
        ],
        "server": { "running": false, "starting": false, "pid": null, "url": null,
            "version": null, "started_at": null, "model_ready": null, "sessions": 0 },
        "registrations": registrations,
    })
    .to_string()
}

/// Whether the error `said` has `words` in it.
fn says(said: &Value, words: &str) -> bool {
    said.as_str().is_some_and(|said| said.contains(words))
}

// No test installs repolore for real: with no tool directories it is missing, and its
// installer cannot run, as `browser_install` cannot.
#[test]
fn the_ui_can_see_that_the_built_in_repolore_is_not_installed() {
    let app = app_built("https://127.0.0.1:9/latest.json", |core| {
        core.set_tool_dirs(vec![]);
    });
    let which = json!({ "name": "repolore" });
    let rows = app.ok("builtin_mcp_servers", json!({}));
    let row = &rows[0];
    assert_eq!(
        (&row["name"], &row["state"]),
        (&json!("repolore"), &json!("missing"))
    );
    assert!(
        says(
            &row["install_command"],
            "brew install uv && uv tool install"
        ),
        "{row}"
    );
    let refused = app.invoke("builtin_mcp_install", which.clone());
    let said = refused.expect_err("nothing installs it");
    assert!(says(&said, "Homebrew"), "{said}");
    let checked = app.ok(
        "builtin_mcp_check",
        json!({ "name": "repolore", "full": false }),
    );
    assert_eq!(checked["state"], "missing");
    let unknown = app.invoke(
        "builtin_mcp_check",
        json!({ "name": "lore", "full": false }),
    );
    assert!(says(&unknown.expect_err("no such built-in"), "`lore`"));

    let on = app.invoke(
        "builtin_mcp_turn_on",
        json!({ "name": "repolore", "copy": false }),
    );
    assert!(says(&on.expect_err("not installed"), "not installed"));
    let removed = json!({ "name": "repolore", "key": OPENCODE_KEY });
    let removed = app.invoke("builtin_mcp_remove_registration", removed);
    assert!(says(&removed.expect_err("not installed"), "not installed"));
    let restarted = app.ok("builtin_mcp_restart_sessions", which.clone());
    assert_eq!(restarted["sessions"], json!([]));
    let opened = app.invoke("builtin_mcp_open", which.clone());
    assert!(says(&opened.expect_err("off"), "on first"));
    let trashed = app.invoke("builtin_mcp_trash_old", which.clone());
    assert!(says(
        &trashed.expect_err("not on"),
        "only once the built-in"
    ));
    assert_eq!(app.ok("builtin_mcp_turn_off", which)["state"], "missing");
}

#[test]
fn the_ui_can_turn_the_built_in_repolore_on_and_off() {
    let stand = TempDir::new().expect("temp dir");
    let (tools, state) = (stand.path().join("tools"), stand.path().join("state"));
    std::fs::create_dir_all(&tools).expect("tools dir");
    std::fs::create_dir_all(&state).expect("state dir");
    let script = FAKE_REPOLORE.replace("__STATE__", &state.to_string_lossy());
    executable(&tools.join("repolore"), &script);
    executable(&tools.join("repolore-mcp"), "#!/bin/sh\nexit 0\n");
    let app = app_built("https://127.0.0.1:9/latest.json", |core| {
        core.set_tool_dirs(vec![tools.clone()]);
    });
    let home = app.repo.with_file_name("data").join("repolore");
    let doctor = state.join("doctor-builtin.json");
    std::fs::write(&doctor, builtin_doctor(&home, true, false)).expect("writes");

    let row = &app.ok("builtin_mcp_servers", json!({}))[0];
    assert_eq!(row["state"], "off", "{row}");
    assert_eq!(row["home"], json!(home));
    assert_eq!(row["home_ready"], false, "{row}");
    // The index's times are among the checks: the row has no fields of its own for them.
    assert!(row.get("built_at").is_none() && row.get("refreshed_at").is_none());
    built_in_waits_for_opencode(&app, &home);

    // The user took OpenCode's out: nothing is left in the way.
    std::fs::write(&doctor, builtin_doctor(&home, false, true)).expect("writes");
    built_in_on_then_off(&app, &home);
}

/// Turned on from a copy of the user's setup, it waits on OpenCode's registration, which only
/// the user can take out.
fn built_in_waits_for_opencode(app: &App, home: &Path) {
    let waiting = app.ok(
        "builtin_mcp_turn_on",
        json!({ "name": "repolore", "copy": true }),
    );
    assert_eq!(waiting["state"], "waiting", "{waiting}");
    assert!(home.join("repolore.toml").is_file());
    // Set up by the configuration file the copy wrote, though it has no index yet.
    assert_eq!(waiting["home_ready"], true, "{waiting}");
    let left = &waiting["registrations"][0];
    assert_eq!(
        (&left["key"], &left["runs_here"]),
        (&json!(OPENCODE_KEY), &json!(false))
    );
    let removed = json!({ "name": "repolore", "key": OPENCODE_KEY });
    let refused = app.invoke("builtin_mcp_remove_registration", removed);
    let said = refused.expect_err("the user's step");
    assert!(says(&said, "delete repolore from /Users/me/"), "{said}");
    let restarted = app.ok(
        "builtin_mcp_restart_sessions",
        json!({ "name": "repolore" }),
    );
    assert_eq!(restarted["sessions"], json!([]));
}

/// On after a full check, its folder counted; then off again, its home kept.
fn built_in_on_then_off(app: &App, home: &Path) {
    let which = json!({ "name": "repolore" });
    let on = app.ok(
        "builtin_mcp_check",
        json!({ "name": "repolore", "full": true }),
    );
    assert_eq!(
        (&on["state"], &on["checked"]),
        (&json!("on"), &json!("full")),
        "{on}"
    );
    // The stand-in's page never says where it is: it is ended, and no browser opens.
    let opened = app.invoke("builtin_mcp_open", which.clone());
    let said = opened.expect_err("no address");
    assert!(says(&said, "did not say where it is"), "{said}");
    let usage = app.ok("usage", json!({}));
    let counted = usage["repolore_bytes"].as_u64();
    assert!(counted.is_some_and(|bytes| bytes > 0), "{usage}");
    // No setup from before was found, so nothing goes to the Trash.
    let trashed = app.invoke("builtin_mcp_trash_old", which.clone());
    let said = trashed.expect_err("nothing to move");
    assert!(says(&said, "no old setup was found"), "{said}");

    let off = app.ok("builtin_mcp_turn_off", which);
    assert_eq!(off["state"], "off", "{off}");
    assert!(home.join("repolore.toml").is_file());
}

/// A mark is asked for by its colour's name; `none` takes it off.
fn marks_are_put_on_and_taken_off(app: &App, id: &Value) {
    let marked = app.ok(
        "session_mark",
        json!({ "id": id, "colour": "green", "label": " tests pass " }),
    );
    assert_eq!(
        marked["mark"],
        json!({ "colour": "green", "label": "tests pass" })
    );
    assert_eq!(app.wait_for_event(id, "marked")["colour"], "green");
    let no_colour = json!({ "id": id, "colour": "teal", "label": "" });
    app.invoke("session_mark", no_colour)
        .expect_err("not a colour");
    let cleared = app.ok(
        "session_mark",
        json!({ "id": id, "colour": "none", "label": "" }),
    );
    assert_eq!(cleared["mark"], json!(null));
}

#[test]
fn the_ui_can_start_a_chat_and_carry_it_on_in_a_repository() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    // A chat is asked for as a task in `.chats`, which no repository can be called.
    let none = json!({ "project": ".chats", "prompt": "What is a monad?", "agent": null });
    app.ok("task_name_for", none);
    let chat =
        json!({ "project": ".chats", "name": "monads", "branch": null, "environment": null });
    let made = app.ok("task_new", chat);
    assert_eq!(made["branch"], "");
    let overview = app.ok("overview", json!({}));
    let home = overview
        .as_array()
        .and_then(|projects| projects.iter().find(|project| project["chats"] == true))
        .expect("the chats are listed")
        .clone();
    assert_eq!(home["name"], ".chats");
    assert_eq!(home["tasks"][0]["name"], "monads");
    assert_eq!(overview[0]["chats"], false);
    // What only a repository has is refused, in words the UI can show.
    let refused = app
        .invoke("branch_choices", json!({ "project": ".chats" }))
        .expect_err("no branches");
    assert!(refused.to_string().contains("no repository"), "{refused}");

    let session = app.ok(
        "session_new",
        json!({ "project": ".chats", "task": "monads", "agent": null, "how": { "model": null, "supervision": "ask", "effort": null } }),
    );
    let id = &session["id"];
    app.ok(
        "task_new",
        json!({ "project": "demo", "name": "one", "branch": null }),
    );
    let into = json!({ "id": id, "project": "demo", "task": "one" });
    let carried = app.ok("session_fork_into", into);
    assert_ne!(carried["id"], *id);
    let tasks = app.ok("overview", json!({}))[0]["tasks"].clone();
    assert_eq!(tasks[0]["sessions"][0]["id"], carried["id"]);

    let remove =
        json!({ "project": ".chats", "name": "monads", "force": false, "deleteBranch": true });
    app.ok("task_remove", remove);
}

/// Writes Claude Code's transcript of conversation `id`, run in `folder`, where Claude Code
/// keeps it for that folder under the home beside `app`'s Claude Code config file.
fn transcript_of(app: &App, id: &str, folder: &str) {
    let recorded =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/claude/compacted.jsonl");
    let text = std::fs::read_to_string(recorded).expect("reads the fixture");
    let text = text.replace("/Users/someone/swarmed/demo/task-a", folder);
    let named: String = folder
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let home = app.repo.parent().expect("a folder");
    let kept = home.join(".claude/projects").join(named);
    std::fs::create_dir_all(&kept).expect("makes the folder");
    std::fs::write(kept.join(format!("{id}.jsonl")), text).expect("writes the transcript");
}

/// The conversation `id` in a page of `outside_sessions`, if listed.
fn listed_in<'a>(page: &'a Value, id: &str) -> Option<&'a Value> {
    let sessions = page["sessions"].as_array()?;
    sessions.iter().find(|session| session["id"] == id)
}

/// The conversation of Claude Code's run in a task's worktree, which is moved if taken in.
const MOVED: &str = "8b4d62f1-1e2c-4d9f-8a3b-2c3d4e5f6071";

/// The conversation of Claude Code's run in a folder inside that worktree, carried on there as
/// a copy if taken in.
const COPIED: &str = "5c1e0a9d-2b3f-4c8e-9d7a-6f5e4d3c2b1a";

/// The repository `demo` with its task `one`, and the transcripts of [`MOVED`], run in its
/// worktree, and of [`COPIED`], run in a folder inside it; with that worktree and that folder.
/// (The repository's own checkout is in the system's temporary folder here, whose
/// conversations are left out; core's tests take one in from a checkout elsewhere.)
fn conversations_from_a_terminal(app: &App) -> (String, String) {
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    let made = app.ok("task_new", task);
    let worktree = made["worktree_path"].as_str().expect("a path").to_string();
    transcript_of(app, MOVED, &worktree);
    let inside = Path::new(&worktree).join("docs");
    std::fs::create_dir(&inside).expect("makes a folder in the worktree");
    let inside = inside.to_str().expect("a path").to_string();
    transcript_of(app, COPIED, &inside);
    (worktree, inside)
}

/// A page of `outside_sessions` with nothing in it.
fn nothing_outside() -> Value {
    json!({ "sessions": [], "problems": [], "older": null })
}

#[test]
fn the_ui_can_list_conversations_from_a_terminal_for_a_repository_or_everywhere_page_by_page() {
    let app = app();
    let repository = json!({ "project": "demo", "before": null });
    let everywhere = json!({ "project": null, "before": null });
    // Nothing run anywhere yet.
    assert_eq!(
        app.ok("outside_sessions", everywhere.clone()),
        nothing_outside()
    );
    let (worktree, inside) = conversations_from_a_terminal(&app);

    let listed = app.ok("outside_sessions", repository);
    assert_eq!(listed["problems"], json!([]));
    assert_eq!(listed["older"], Value::Null);
    let found = listed_in(&listed, MOVED).expect("the worktree's is listed");
    assert_eq!(
        (&found["agent"], &found["folder"]),
        (&json!("claude"), &json!(worktree))
    );
    let moved = json!({ "kind": "task", "project": "demo", "task": "one" });
    assert_eq!(found["goes"], moved);
    assert_eq!(found["first_message"], "Write the release notes");
    assert_eq!(found["messages"], 4);
    assert_eq!(found["open_elsewhere"], false);
    let found = listed_in(&listed, COPIED).expect("the one inside it is listed");
    let in_task = json!({ "kind": "in_task", "project": "demo", "task": "one" });
    assert_eq!(
        (&found["folder"], &found["goes"]),
        (&json!(inside), &in_task)
    );
    // Every one on the machine: the same two.
    let all = app.ok("outside_sessions", everywhere);
    assert_eq!(all["sessions"].as_array().map(Vec::len), Some(2));
    // From where an earlier page ended: only those older than it.
    let ended = json!({ "project": null, "before": { "changed_at": 0, "id": MOVED } });
    assert_eq!(app.ok("outside_sessions", ended), nothing_outside());
    let later = json!({ "changed_at": 9_999_999_999_i64, "id": MOVED });
    let after = app.ok(
        "outside_sessions",
        json!({ "project": "demo", "before": later }),
    );
    assert_eq!(after["sessions"].as_array().map(Vec::len), Some(2));
}

#[test]
fn the_ui_can_take_in_a_conversation_from_a_terminal_moved_or_as_a_copy() {
    let app = app();
    let (_, inside) = conversations_from_a_terminal(&app);
    let move_in = json!({ "project": "demo", "agent": "claude", "id": MOVED, "task": "one", "changes": "copied" });
    let session = app.ok("session_take_in", move_in.clone());
    assert_eq!(session["agent_session_id"], MOVED);
    assert_eq!(session["title"], "Write the release notes");
    let events = app.ok("session_events", json!({ "id": session["id"] }))["events"].take();
    let last = events.as_array().and_then(|events| events.last());
    assert_eq!(last.map(|event| &event["type"]), Some(&json!("taken_in")));

    // A copy, where its folder says it goes, as the UI asks for one: with the box to leave a
    // folder's uncommitted changes out ticked, which a copy into a task there already ignores.
    let copy = json!({ "project": null, "agent": "claude", "id": COPIED, "task": null, "changes": "left_out" });
    let carried = app.ok("session_take_in", copy);
    // Its own id comes with its first start, which forks the conversation.
    assert_eq!(carried["agent_session_id"], Value::Null);
    let events = app.ok("session_events", json!({ "id": carried["id"] }))["events"].take();
    let last = events.as_array().and_then(|events| events.last());
    let filled = last.expect("the copy is filled");
    assert_eq!(
        (&filled["type"], &filled["from"]),
        (&json!("taken_in"), &json!(inside))
    );
    let tasks = app.ok("overview", json!({}))[0]["tasks"].clone();
    assert_eq!(tasks[0]["name"], "one");
    let ids = tasks[0]["sessions"].as_array().map(|sessions| {
        let ids = sessions.iter().map(|session| session["id"].clone());
        ids.collect::<Vec<_>>()
    });
    assert_eq!(
        ids,
        Some(vec![session["id"].clone(), carried["id"].clone()])
    );

    // Held now: no longer listed, and a second take-in is refused in words the UI can show.
    let everywhere = json!({ "project": null, "before": null });
    assert_eq!(app.ok("outside_sessions", everywhere), nothing_outside());
    let refused = app
        .invoke("session_take_in", move_in)
        .expect_err("held already");
    let holds = format!("session {} holds this conversation already", session["id"]);
    assert!(refused.to_string().contains(&holds), "{refused}");
}

#[test]
fn the_ui_can_list_closed_sessions_and_reopen_one() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    app.ok(
        "task_new",
        json!({ "project": "demo", "name": "one", "branch": null }),
    );
    let session = app.ok(
        "session_new",
        json!({ "project": "demo", "task": "one", "agent": null, "how": { "model": null, "supervision": "ask", "effort": null } }),
    );
    let id = &session["id"];
    app.ok("session_close", json!({ "id": id, "withWorkers": false }));

    // Closed is not gone: it is counted, listed, and can be put back.
    let closed = |app: &App| app.ok("overview", json!({}))[0]["tasks"][0]["closed"].clone();
    assert_eq!(closed(&app), 1);
    let task = json!({ "project": "demo", "task": "one" });
    assert_eq!(app.ok("sessions_closed", task.clone())[0]["id"], *id);
    // Nothing was said in it, so nothing is found, which is an answer and not an error.
    let nothing = app.ok("sessions_search", json!({ "query": "zeppelin" }));
    assert_eq!(nothing, json!([]));
    assert_eq!(app.ok("session_reopen", json!({ "id": id }))["id"], *id);
    let fork = app.ok("session_fork", json!({ "id": id, "from": null }));
    assert_ne!(fork["id"], *id);
    assert_eq!(fork["title"], json!("Fork"));
    // A fork may name the agent to carry on with: the session's own, or one that is set up.
    let same = json!({ "id": id, "from": null, "agent": "claude" });
    assert_eq!(app.ok("session_fork", same)["agent"], "claude");
    let unknown = json!({ "id": id, "from": null, "agent": "nope" });
    app.invoke("session_fork", unknown)
        .expect_err("not an agent");
    marks_are_put_on_and_taken_off(&app, id);
    assert_eq!(app.ok("sessions_closed", task), json!([]));
    assert_eq!(closed(&app), 0);
}

#[test]
fn the_ui_can_ask_a_side_question_and_keep_the_side_chat_as_a_fork() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    app.ok(
        "task_new",
        json!({ "project": "demo", "name": "one", "branch": null }),
    );
    let session = app.ok(
        "session_new",
        json!({ "project": "demo", "task": "one", "agent": null, "how": { "model": null, "supervision": "ask", "effort": null } }),
    );
    let id = &session["id"];
    // There is nothing to ask the scripted agent for an answer: the core says so, which it does
    // only once the arguments were taken.
    let earlier = json!([{ "question": "why?", "answer": "It was stale." }]);
    let asked = json!({ "id": id, "earlier": earlier, "question": "what was decided?" });
    let refused = app
        .invoke("session_side_question", asked)
        .expect_err("nothing answers");
    let said = refused.to_string();
    assert!(!said.contains("invalid args"), "{said}");
    assert!(
        said.contains("nothing here can answer a side question"),
        "{said}"
    );

    // Closing the side chat stops a question still being answered; none is, which is fine.
    assert_eq!(
        app.ok("session_side_stop", json!({ "id": id })),
        json!(null)
    );

    let side = json!([{ "question": "what was decided?", "answer": "To drop the cache." }]);
    let fork = app.ok("session_side_keep", json!({ "id": id, "side": side }));
    assert_ne!(fork["id"], *id);
    assert_eq!(fork["title"], json!("Fork"));
    let events = app.ok("session_events", json!({ "id": fork["id"] }))["events"].take();
    let kinds: Vec<&str> = events
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|event| event["type"].as_str())
        .collect();
    assert_eq!(kinds, ["user_message", "text", "forked"]);
    assert_eq!(events[0]["text"], "what was decided?");
    assert_eq!(events[1]["text"], "To drop the cache.");
    // The session asked about has nothing of it.
    assert_eq!(
        app.ok("session_events", json!({ "id": id }))["events"].take(),
        json!([])
    );
    let nothing = json!({ "id": id, "side": [] });
    let refused = app
        .invoke("session_side_keep", nothing)
        .expect_err("nothing to keep");
    assert!(
        refused.to_string().contains("no side question to keep"),
        "{refused}"
    );
}

#[test]
fn the_ui_can_find_a_task_by_its_name() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    app.ok(
        "task_new",
        json!({ "project": "demo", "name": "fix-login", "branch": null }),
    );
    let found = app.ok("find", json!({ "words": "LOGIN" }));
    assert_eq!(found[0]["kind"], "task");
    assert_eq!(found[0]["project"], "demo");
    assert_eq!(found[0]["task"], "fix-login");
    assert_eq!(found[0]["put_away"], false);
    // No words find nothing, which is an answer and not an error.
    assert_eq!(app.ok("find", json!({ "words": " " })), json!([]));
}

#[test]
fn the_ui_can_point_the_agent_at_files_with_a_message() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);
    let session = app.ok(
        "session_new",
        json!({ "project": "demo", "task": "one", "agent": null, "how": { "model": null, "supervision": "ask", "effort": null } }),
    );
    let id = &session["id"];
    let readme = app.repo.join("README.md");
    app.ok(
        "session_send",
        json!({ "id": id, "text": "what is this?", "files": [readme] }),
    );
    let said = app.wait_for_event(id, "user_message");
    let expected = format!("what is this?\n\nAttached files:\n- {}", readme.display());
    assert_eq!(said["text"], expected);
    // A file that is not there is refused before anything is sent.
    let missing = json!({ "id": id, "text": "x", "files": ["/nonexistent/file.txt"] });
    assert_eq!(
        app.invoke("session_send", missing),
        Err(json!(
            "/nonexistent/file.txt cannot be attached: there is no such file"
        ))
    );
}

#[test]
fn the_ui_can_keep_a_note_on_a_project_and_on_a_task() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);

    let on_project = json!({ "project": "demo", "task": null });
    let on_task = json!({ "project": "demo", "task": "one" });
    assert_eq!(app.ok("note", on_project.clone()), "");
    app.ok(
        "set_note",
        json!({ "project": "demo", "task": null, "text": "for the repository" }),
    );
    app.ok(
        "set_note",
        json!({ "project": "demo", "task": "one", "text": "for the task" }),
    );
    assert_eq!(app.ok("note", on_project), "for the repository");
    assert_eq!(app.ok("note", on_task.clone()), "for the task");
    let overview = app.ok("overview", json!({}));
    assert_eq!(overview[0]["has_note"], true);
    assert_eq!(overview[0]["tasks"][0]["has_note"], true);

    app.ok(
        "set_note",
        json!({ "project": "demo", "task": "one", "text": "" }),
    );
    assert_eq!(app.ok("note", on_task), "");
    assert_eq!(
        app.ok("overview", json!({}))[0]["tasks"][0]["has_note"],
        false
    );
}

#[test]
fn the_ui_can_store_and_remove_a_key_without_ever_reading_it() {
    let app = app();
    let stored = |app: &App| {
        let keys = app.ok("api_keys", json!({}));
        let openrouter = keys
            .as_array()
            .and_then(|keys| keys.iter().find(|key| key["name"] == "OPENROUTER_API_KEY"));
        openrouter.cloned().expect("OpenRouter is offered")
    };
    assert_eq!(
        stored(&app),
        json!({ "name": "OPENROUTER_API_KEY", "provider": "OpenRouter", "stored": false })
    );
    // Cursor's key is one of them, so it need not be written into agents.toml.
    let keys = app.ok("api_keys", json!({}));
    let cursor = keys.as_array().and_then(|keys| {
        let cursor = |key: &&Value| key["name"] == "CURSOR_API_KEY";
        keys.iter().find(cursor)
    });
    assert_eq!(cursor.map(|key| &key["provider"]), Some(&json!("Cursor")));
    let key = json!({ "name": "OPENROUTER_API_KEY", "key": " sk-or-test " });
    app.ok("set_api_key", key);
    assert_eq!(stored(&app)["stored"], true);
    assert!(
        !app.ok("api_keys", json!({}))
            .to_string()
            .contains("sk-or-test")
    );

    app.ok("delete_api_key", json!({ "name": "OPENROUTER_API_KEY" }));
    assert_eq!(stored(&app)["stored"], false);
    assert_eq!(
        app.invoke("set_api_key", json!({ "name": "AWS_SECRET", "key": "x" })),
        Err(json!("`AWS_SECRET` is not an API key Swarmed can store"))
    );
    assert_eq!(
        app.invoke(
            "set_api_key",
            json!({ "name": "OPENAI_API_KEY", "key": "  " })
        ),
        Err(json!("an API key cannot be empty"))
    );
}

#[test]
fn the_ui_can_keep_replace_and_remove_a_repository_s_secret_without_ever_reading_it() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let on_demo = json!({ "project": "demo" });
    assert_eq!(app.ok("project_secrets", on_demo.clone()), json!([]));
    let secret =
        |name: &str, value: &str| json!({ "project": "demo", "name": name, "value": value });
    app.ok("set_project_secret", secret("STRIPE_TEST_KEY", "made up"));
    app.ok("set_project_secret", secret("A_TOKEN", "also made up"));
    app.ok(
        "set_project_secret",
        secret("STRIPE_TEST_KEY", "made up again"),
    );
    let listed = app.ok("project_secrets", on_demo.clone());
    assert_eq!(listed, json!(["A_TOKEN", "STRIPE_TEST_KEY"]));
    assert!(!listed.to_string().contains("made up"), "{listed}");

    // Refused with the name said and never the value, and nothing kept.
    assert_eq!(
        app.invoke("set_project_secret", secret("SWARMED_TASK", "made up")),
        Err(json!(
            "`SWARMED_TASK` is Swarmed's own: a secret's name cannot start with SWARMED_"
        ))
    );
    assert_eq!(
        app.invoke("set_project_secret", secret("EMPTY", "  ")),
        Err(json!("a secret cannot be empty"))
    );
    let elsewhere = json!({ "project": "nope", "name": "KEY", "value": "made up" });
    assert_eq!(
        app.invoke("set_project_secret", elsewhere),
        Err(json!("project `nope` not found"))
    );

    let gone = json!({ "project": "demo", "name": "A_TOKEN" });
    app.ok("delete_project_secret", gone.clone());
    // Removing one that is not there is no error.
    app.ok("delete_project_secret", gone);
    let listed = app.ok("project_secrets", on_demo);
    assert_eq!(listed, json!(["STRIPE_TEST_KEY"]));

    // A proposal that is not open, such as one from before the app was started again.
    let answer = json!({ "requestId": "config-0-0", "value": "made up" });
    let refused = app.invoke("config_answer_secret", answer);
    let said = refused.expect_err("no proposal is open").to_string();
    assert!(said.contains("no longer open"), "{said}");
    assert!(!said.contains("made up"), "{said}");
}

#[test]
fn an_agents_html_is_served_from_its_own_origin_under_its_own_policy() {
    let dir = TempDir::new().expect("temp dir");
    let paths = Paths {
        data_dir: dir.path().join("data"),
        worktrees_root: dir.path().join("worktrees"),
        claude_config: dir.path().join("claude.json"),
        codex_config: dir.path().join("codex.toml"),
        opencode_config_dir: dir.path().join("opencode"),
        grok_config: dir.path().join("grok/config.toml"),
        cursor_mcp: dir.path().join("cursor/mcp.json"),
        chrome_caches: None,
    };
    let core = Core::with_backend(paths, Arc::new(FakeBackend::default())).expect("core opens");
    let id = core.view_put("<p>sorted</p>".to_string());

    let found = crate::view_response(&core, "localhost", &format!("/{id}"));
    assert_eq!(found.status(), 200);
    assert_eq!(found.body().as_ref(), b"<p>sorted</p>");
    let policy = found.headers()["content-security-policy"]
        .to_str()
        .expect("text");
    assert_eq!(policy, swarmed_core::VIEW_POLICY);
    assert!(!policy.contains("connect-src"), "{policy}");
    assert_eq!(found.headers()["connection-allowlist"], "()");
    // A view's id under an app's host is no app.
    let no_app = format!("app-{id}");
    for (host, path) in [("localhost", "/missing"), (no_app.as_str(), "/")] {
        let missing = crate::view_response(&core, host, path);
        assert_eq!(missing.status(), 404, "{host}");
        let sent = |name: &str| missing.headers()[name].to_str().expect("text");
        assert_eq!(sent("content-security-policy"), swarmed_core::VIEW_POLICY);
        assert_eq!(sent("connection-allowlist"), "()");
    }
}

#[test]
fn a_list_of_connections_that_cannot_be_sent_lets_nothing_through() {
    let listed = r#"("https://api.example.com")"#;
    assert_eq!(crate::allowlist(listed), listed);
    for odd in ["(\"https://a.example.com\"\n)", "(\0)", "()\r\nX: y"] {
        assert_eq!(crate::allowlist(odd), "()", "{odd:?}");
    }
}

/// An app an MCP server attached to a call is served from a host of its own, under the
/// policy the core built from its server's declaration; the UI shows it and calls the tools of
/// its server through the session's agent, as it does.
#[test]
fn the_ui_can_show_the_app_of_a_call_and_call_its_servers_tools() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    app.ok(
        "task_new",
        json!({ "project": "demo", "name": "one", "branch": null }),
    );
    let session = app.ok(
        "session_new",
        json!({ "project": "demo", "task": "one", "agent": null, "how": { "model": null, "supervision": "auto", "effort": null } }),
    );
    let id = &session["id"];
    app.ok("session_send", json!({ "id": id, "text": "app" }));
    let shown = app.wait_for_event(id, "app");
    // The file it is kept in: the HTML never reaches the window but by its frame.
    assert_eq!(shown.get("html"), None);
    assert_eq!(shown["callable"], json!(["chart", "refresh", "clear"]));
    let csp = json!({ "connect": ["https://api.example.com", "http://plain.example.com"],
                      "resources": [], "frames": [], "base_uris": [] });
    let put =
        json!({ "id": id, "toolUseId": "tool-app", "document": shown["document"], "csp": csp });
    let served = app.ok("app_put", put);
    assert_eq!(served["reaches"], json!(["https://api.example.com"]));
    assert_eq!(served["refused"].as_array().map(Vec::len), Some(1));
    let app_id = served["id"].as_str().expect("an id");
    let core = Manager::state::<Arc<Core>>(&app.window);
    let found = crate::view_response(&core, &format!("app-{app_id}"), "/");
    assert_eq!(found.status(), 200);
    assert_eq!(found.body().as_ref(), b"<!doctype html><h1>Chart</h1>");
    let policy = found.headers()["content-security-policy"]
        .to_str()
        .expect("text");
    assert!(
        policy.contains("connect-src https://api.example.com;"),
        "{policy}"
    );
    assert!(policy.contains("frame-src 'none'"), "{policy}");
    assert_ne!(policy, swarmed_core::VIEW_POLICY);
    let connections = &found.headers()["connection-allowlist"];
    assert_eq!(connections, r#"("https://api.example.com")"#);
    // Nothing else is served from its host.
    let elsewhere = crate::view_response(&core, &format!("app-{app_id}"), "/app.js");
    assert_eq!(elsewhere.status(), 404);

    let call =
        json!({ "id": id, "toolUseId": "tool-app", "tool": "refresh", "arguments": { "page": 2 } });
    let called = app.ok("session_app_call", call);
    assert_eq!(called["structuredContent"], json!({ "page": 2 }));
    let refused =
        json!({ "id": id, "toolUseId": "tool-app", "tool": "drop_tables", "arguments": {} });
    assert_eq!(
        app.invoke("session_app_call", refused),
        Err(json!("this app may not call the tool `drop_tables`"))
    );
    // Only a file kept as an app in the session's own folder is served.
    let readme = json!({ "id": id, "toolUseId": "tool-app", "document": app.repo.join("README.md"), "csp": csp });
    assert!(app.invoke("app_put", readme).is_err());
}

// `view_open` is the one command not called here: it would open a browser on whoever runs the
// tests. What it writes is tested in the core.
#[test]
fn the_ui_can_hand_over_html_for_a_frame() {
    let app = app();
    let id = app.ok("view_put", json!({ "document": "<p>hi</p>" }));
    assert_eq!(id.as_str().map(str::len), Some(16));
}

#[test]
fn a_window_shows_views_by_what_its_page_finds_on_a_look_at_itself() {
    let app = app();
    let told = |found: Value| app.ok("view_rule", json!({ "found": found }));
    let off = json!({ "peerConnectionsOff": true, "preconnectOff": true });
    assert_eq!(told(off), json!({ "rule": "held" }));
    let one = json!({ "peerConnectionsOff": true, "preconnectOff": false });
    assert_eq!(told(one), json!({ "rule": "after_press" }));
    // What a page elsewhere says counts for nothing here, and never has the check loaded.
    assert_eq!(told(json!("somewhere")), json!({ "rule": "after_press" }));
}

#[test]
fn asking_for_the_changes_of_a_cloud_task_that_is_not_there_says_so() {
    let app = app();
    let diff = app.invoke("cloud_task_diff", json!({ "id": 404 }));
    assert_eq!(
        diff.expect_err("refused"),
        json!("there is no cloud task 404")
    );
    let apply = json!({ "id": 404, "project": "demo", "name": "one" });
    let applied = app.invoke("cloud_task_apply", apply);
    assert_eq!(
        applied.expect_err("refused"),
        json!("there is no cloud task 404")
    );
    // Opening one would start a browser; one that is not there is refused before that.
    let opened = app.invoke("cloud_task_open", json!({ "id": 404 }));
    assert_eq!(
        opened.expect_err("refused"),
        json!("there is no cloud task 404")
    );
    // Forgetting takes a task off the list; one that is not on it is off it already.
    assert_eq!(
        app.ok("cloud_task_forget", json!({ "id": 404 })),
        json!(null)
    );
}

// Delegating for real would hand the prompt to a provider's cloud. The test repository is not
// on GitHub, which the core finds out from git alone and refuses before anything leaves the
// machine; with no tasks delegated, asking for their statuses again asks nobody either.
#[test]
fn the_ui_can_list_cloud_tasks_and_cannot_delegate_from_a_repository_that_is_not_on_github() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let listing = json!({ "project": "demo", "refresh": true });
    assert_eq!(app.ok("cloud_tasks", listing), json!([]));
    for provider in ["codex", "claude"] {
        let delegate = json!({
            "project": "demo", "prompt": "fix the redirect", "task": null, "provider": provider,
        });
        let refused = app.invoke("cloud_delegate", delegate).expect_err("refused");
        let said = |m: &str| m.starts_with("this repository is not on GitHub");
        assert!(refused.as_str().is_some_and(said), "{refused}");
    }
    assert_eq!(
        app.ok(
            "cloud_tasks",
            json!({ "project": "demo", "refresh": false })
        ),
        json!([])
    );
}

// Nothing was said in a new session, which the core finds out before anything leaves the machine.
#[test]
fn the_ui_cannot_hand_on_a_conversation_in_which_nothing_was_said() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);
    let how = json!({ "model": null, "supervision": "ask", "effort": null });
    let new = json!({ "project": "demo", "task": "one", "agent": null, "how": how });
    let id = app.ok("session_new", new)["id"].clone();
    let hand_on = json!({ "id": id, "instruction": "", "provider": "codex" });
    let refused = app
        .invoke("cloud_delegate_conversation", hand_on)
        .expect_err("refused");
    let said = |m: &str| m.starts_with("nothing was said in this session yet");
    assert!(refused.as_str().is_some_and(said), "{refused}");
}

#[test]
fn the_ui_can_keep_a_prompt_move_it_and_drop_it() {
    let app = app();
    assert_eq!(app.ok("templates", json!({})), json!([]));
    let kept = app.ok(
        "template_save",
        json!({ "name": "review", "text": "Review {{file}}.", "label": "Review this" }),
    );
    assert_eq!(
        kept,
        json!([{ "name": "review", "label": "Review this", "text": "Review {{file}}." }])
    );
    assert_eq!(app.ok("templates", json!({})), kept);
    app.ok(
        "template_save",
        json!({ "name": "explain", "text": "Explain it.", "label": "" }),
    );
    let moved = app.ok("template_move", json!({ "name": "explain", "by": -1 }));
    assert_eq!(moved[0]["name"], "explain");
    assert_eq!(moved[0]["label"], "");
    assert_eq!(
        app.ok("template_remove", json!({ "name": "review" })),
        json!([{ "name": "explain", "label": "", "text": "Explain it." }])
    );
}

/// Whether the inbox was poked since this was last asked: a poke left with nobody waiting is
/// kept for the next to wait.
fn poked(app: &App) -> bool {
    let poke = Arc::clone(&app.window.state::<InboxPoke>().0);
    tauri::async_runtime::block_on(async move {
        tokio::time::timeout(Duration::from_millis(50), poke.notified())
            .await
            .is_ok()
    })
}

/// Saving the settings changes the Dock's count or the menu bar's icon without an event, so it
/// pokes the inbox. Marking a session read pokes nothing itself: the core tells an unread one
/// read as `TreeChanged`, from a paired device too, and what `forward_events` hands
/// `inbox::heard` of it has the inbox read again. Nothing follows the inbox here, and no icon
/// is built: the tests run no setup.
#[test]
fn the_settings_and_a_session_read_have_the_inbox_read_again_without_a_tray() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);
    let how = json!({ "model": null, "supervision": "auto", "effort": null });
    let options = json!({ "project": "demo", "task": "one", "agent": null, "how": how });
    let id = app.ok("session_new", options)["id"].clone();
    assert!(!poked(&app), "nothing poked yet");

    let mut settings = app.ok("settings", json!({}));
    settings["menu_bar_icon"] = json!(true);
    app.ok("set_settings", json!({ "settings": settings }));
    assert_eq!(app.ok("settings", json!({}))["menu_bar_icon"], true);
    assert!(poked(&app), "saving the settings pokes");

    app.ok("session_send", json!({ "id": id, "text": "hello" }));
    app.wait_for_event(&id, "turn_done");
    let listed = || app.ok("overview", json!({}))[0]["tasks"][0]["sessions"][0].clone();
    assert_eq!(listed()["unread"], true);
    let mut bus = app.window.state::<Arc<Core>>().subscribe();
    app.ok("session_mark_read", json!({ "id": id }));
    assert_eq!(listed()["unread"], false);
    assert!(!poked(&app), "marking a session read pokes nothing itself");
    let told = std::iter::from_fn(|| bus.try_recv().ok())
        .find(|event| matches!(event.event, AgentEvent::TreeChanged))
        .expect("an unread session marked read is told");
    crate::inbox::heard(app.window.app_handle(), &told);
    assert!(
        poked(&app),
        "what the core tells of it has the inbox read again"
    );

    app.invoke("session_mark_read", json!({ "id": 999 }))
        .expect_err("no such session");
    assert!(!poked(&app), "a session that is not there changes nothing");
}

/// A session pops out into a window of its own with its draft, which that window takes once,
/// and docks back with it, as `ui/src/api/tauri.ts` calls them.
#[test]
fn a_session_pops_out_into_a_window_of_its_own_and_docks_back() {
    let app = app();
    let draft = json!({ "text": "half a thought", "files": [], "images": [] });
    let opening = json!({ "id": 7, "draft": draft.clone() });
    assert_eq!(app.ok("session_window_open", opening), json!(true));
    assert!(app.window.get_webview_window("session-7").is_some());
    assert_eq!(app.ok("session_windows", json!({})), json!([7]));
    // A second time, the window there is brought forward, and takes nothing; nor does a call
    // that brings no draft take away the one waiting.
    let again = json!({ "id": 7, "draft": { "text": "other" } });
    assert_eq!(app.ok("session_window_open", again), json!(false));
    let bare = json!({ "id": 7, "draft": null });
    assert_eq!(app.ok("session_window_open", bare), json!(false));
    assert_eq!(app.ok("session_window_draft", json!({ "id": 7 })), draft);
    assert_eq!(
        app.ok("session_window_draft", json!({ "id": 7 })),
        json!(null)
    );

    let back = json!({ "text": "a whole thought", "files": [], "images": [] });
    let docking = json!({ "id": 7, "draft": back.clone(), "open": true });
    assert_eq!(app.ok("session_window_dock", docking), json!(null));
    assert_eq!(app.ok("session_window_draft", json!({ "id": 7 })), back);
    // A session with no window, as one docked already, docks no second time: nothing is
    // handed back, and nothing waits to open.
    let none = json!({ "id": 8, "draft": { "text": "twice" }, "open": true });
    assert_eq!(app.ok("session_window_dock", none), json!(null));
    assert_eq!(
        app.ok("session_window_draft", json!({ "id": 8 })),
        json!(null)
    );
}

/// Bringing a session's window forward never opens one: the main window opens the session itself.
#[test]
fn a_sessions_window_is_brought_forward_and_never_opened_so() {
    let app = app();
    let forward = |id: i64| app.ok("session_window_forward", json!({ "id": id }));
    assert_eq!(forward(7), json!(false));
    assert!(app.window.get_webview_window("session-7").is_none());
    app.ok("session_window_open", json!({ "id": 7, "draft": null }));
    assert_eq!(forward(7), json!(true));
}

/// A window of no session is refused: it would show the whole app.
#[test]
fn no_window_opens_for_a_session_of_no_number() {
    let app = app();
    for id in [0, -5] {
        let refused = app.invoke("session_window_open", json!({ "id": id, "draft": null }));
        assert!(refused.is_err(), "{id}");
    }
    assert_eq!(app.ok("session_windows", json!({})), json!([]));
}

/// Settings saved with a theme reach the sessions' own windows' title bars.
#[test]
fn a_theme_saved_reaches_the_session_windows() {
    let app = app();
    app.ok("session_window_open", json!({ "id": 7, "draft": null }));
    let mut settings = app.ok("settings", json!({}));
    settings["theme"] = json!("dark");
    assert_eq!(
        app.ok("set_settings", json!({ "settings": settings })),
        json!(null)
    );
    assert_eq!(app.ok("settings", json!({}))["theme"], "dark");
}

/// A session window shows another session where it is, as a clicked notice would.
#[test]
fn a_session_is_shown_where_it_is() {
    let app = app();
    assert_eq!(app.ok("session_show", json!({ "id": 3 })), json!(null));
    assert_eq!(app.ok("session_windows", json!({})), json!([]));
}

#[test]
fn a_core_error_reaches_the_ui_as_its_message() {
    let app = app();
    let missing = app.invoke(
        "task_new",
        json!({ "project": "nope", "name": "one", "branch": null }),
    );
    assert_eq!(missing, Err(json!("project `nope` not found")));
    let not_running = app.invoke("session_interrupt", json!({ "id": 7 }));
    assert_eq!(not_running, Err(json!("session 7 is not running")));
}

#[test]
fn the_ui_can_keep_an_action_as_it_holds_it_and_answer_a_proposal() {
    let app = app();
    assert_eq!(app.ok("actions", json!({ "project": null })), json!([]));
    // The UI sends an action back whole, with the flag only the core decides.
    let action = json!({
        "name": "Tests", "icon": "🧪", "prompt": "", "command": "make test", "of_project": true
    });
    let kept = app.ok("action_save", json!({ "project": null, "action": action }));
    assert_eq!(kept[0]["name"], "Tests");
    assert_eq!(kept[0]["of_project"], false);
    let second = json!({ "name": "Lint", "icon": "", "prompt": "", "command": "make lint", "of_project": false });
    app.ok("action_save", json!({ "project": null, "action": second }));
    let moved = app.ok(
        "action_move",
        json!({ "project": null, "name": "Lint", "by": -1 }),
    );
    assert_eq!(
        (&moved[0]["name"], &moved[1]["name"]),
        (&json!("Lint"), &json!("Tests"))
    );
    app.ok("action_remove", json!({ "project": null, "name": "Lint" }));
    assert_eq!(
        app.ok("action_remove", json!({ "project": null, "name": "Tests" })),
        json!([])
    );
    // A proposal that is not open, such as one from before the app was started again.
    let gone = app.invoke(
        "config_answer",
        json!({ "requestId": "config-0-0", "accepted": true }),
    );
    assert!(gone.is_err());
}

#[test]
fn the_ui_can_run_an_action_in_the_background_read_what_it_printed_and_stop_it() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);
    let how = json!({ "model": null, "supervision": "auto", "effort": null });
    let options = json!({ "project": "demo", "task": "one", "agent": null, "how": how });
    let session = app.ok("session_new", options)["id"].clone();
    let action = json!({
        "name": "Hello", "icon": "👋", "prompt": "", "command": "echo printed-out-of-sight",
        "background": true, "of_project": false
    });
    let kept = app.ok("action_save", json!({ "project": null, "action": action }));
    assert_eq!(kept[0]["background"], true);
    let run = app.ok(
        "action_run",
        json!({ "sessionId": session, "name": "Hello" }),
    );
    let id = run["id"].clone();
    // The shell of whoever runs the tests reads its files first, which can take longer than the call
    // waits, and far longer while every other test runs too.
    let target = json!({ "project": "demo", "name": "one" });
    let until = Instant::now() + Duration::from_mins(1);
    let listed = loop {
        let listed = app.ok("task_background", target.clone());
        if listed[0]["state"] != "running" || Instant::now() > until {
            break listed;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(listed[0]["run"], id);
    let output = app.ok("action_run_output", json!({ "run": id, "from": null }));
    let text = output["text"].as_str().unwrap_or_default();
    assert_eq!(
        (&listed[0]["kind"], &listed[0]["state"]),
        (&json!("action"), &json!("completed")),
        "it printed: {text:?}"
    );
    assert!(text.contains("printed-out-of-sight"), "{text}");
    // Stopping one that ended does nothing; one that is not there is refused.
    app.ok("action_run_stop", json!({ "run": id }));
    assert!(
        app.invoke("action_run_stop", json!({ "run": 999 }))
            .is_err()
    );
    let none = app.ok("action_run_output", json!({ "run": 999, "from": null }));
    assert_eq!(none, Value::Null);
    // Only an action set to run in the background runs so.
    let typed =
        json!({ "name": "Typed", "icon": "", "prompt": "", "command": "ls", "of_project": false });
    app.ok("action_save", json!({ "project": null, "action": typed }));
    let refused = app.invoke(
        "action_run",
        json!({ "sessionId": session, "name": "Typed" }),
    );
    assert!(refused.is_err(), "{refused:?}");
}

/// Why a schedule or a watch the UI read is paused, in words and as a kind.
fn pause_of(item: &Value) -> Value {
    json!([item["paused"], item["paused_kind"]])
}

#[test]
fn the_ui_can_keep_edit_pause_run_and_remove_a_schedule() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    let task_id = app.ok("task_new", task)["id"].clone();
    let how = json!({ "model": null, "supervision": "auto", "effort": null });
    let options = json!({ "project": "demo", "task": "one", "agent": null, "how": how });
    let session = app.ok("session_new", options)["id"].clone();
    assert_eq!(app.ok("schedules", json!({})), json!([]));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after 1970")
        .as_secs();
    let later = i64::try_from(now).expect("fits") + 3600;
    // As the window sends it: the rule and the place tagged by `kind`.
    let schedule = json!({
        "prompt": "Run the flaky tests",
        "rule": { "kind": "once", "at": later },
        "target": { "kind": "session", "session_id": session },
    });
    let kept = app.ok("schedule_add", json!({ "schedule": schedule }));
    let id = kept[0]["id"].clone();
    assert_eq!(
        kept[0]["where"],
        json!(format!("Session {session} (demo / one)"))
    );
    // Where it goes in parts too, and as kinds what it says in words: none before a pause or
    // a run.
    let parts = json!({ "session_title": null, "repository": "demo", "task": "one" });
    assert_eq!(kept[0]["target_parts"], parts);
    assert_eq!(kept[0]["next_at"], json!(later));
    assert_eq!(pause_of(&kept[0]), json!([null, null]));
    assert_eq!(kept[0]["last_kind"], json!(null));
    assert_eq!(kept[0]["missed"], json!(0));
    let start = json!({ "agent": null, "model": null, "supervision": "ask", "effort": null });
    let edited = json!({
        "prompt": "Check the dependencies",
        "rule": { "kind": "weekdays", "days": ["mon", "thu"], "time": "09:00" },
        "target": { "kind": "new_session", "task_id": task_id, "start": start },
    });
    let kept = app.ok("schedule_edit", json!({ "id": id, "schedule": edited }));
    let place = json!([kept[0]["where"], kept[0]["target_parts"]["task"]]);
    assert_eq!(place, json!(["A new session in demo / one", "one"]));
    assert_eq!(kept[0]["rule"]["days"], json!(["mon", "thu"]));
    let paused = app.ok("schedule_pause", json!({ "id": id, "paused": true }));
    assert_eq!(pause_of(&paused[0]), json!(["Paused by you", "by_you"]));
    assert_eq!(paused[0]["next_at"], json!(null));
    let resumed = app.ok("schedule_pause", json!({ "id": id, "paused": false }));
    assert_eq!(pause_of(&resumed[0]), json!([null, null]));
    app.ok("schedule_run_now", json!({ "id": id }));
    assert_eq!(app.ok("schedules", json!({})), resumed);
    // A repeating schedule may not start a new task each time.
    let project_id = app.ok("overview", json!({}))[0]["id"].clone();
    let repeating = json!({
        "prompt": "x",
        "rule": { "kind": "daily", "time": "09:00" },
        "target": { "kind": "new_task", "project_id": project_id, "start": start },
    });
    app.invoke("schedule_add", json!({ "schedule": repeating }))
        .expect_err("refused");
    assert_eq!(app.ok("schedule_remove", json!({ "id": id })), json!([]));
    app.invoke("schedule_run_now", json!({ "id": id }))
        .expect_err("gone");
}

#[test]
fn the_ui_can_keep_a_new_task_whole_with_its_pasted_images_until_it_runs() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let project_id = app.ok("overview", json!({}))[0]["id"].clone();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after 1970")
        .as_secs();
    let later = i64::try_from(now).expect("fits") + 3600;
    let file = app.repo.join("README.md");
    let start = json!({
        "agent": null, "model": null, "supervision": "auto", "effort": null, "fast": false,
        "role": "planner",
    });
    // As Send later in New task sends it: the task set up whole, images newly pasted apart.
    let task = json!({ "issue": 12, "files": [file], "environment": "default" });
    let target =
        json!({ "kind": "new_task", "project_id": project_id, "start": start, "task": task });
    let schedule = json!({
        "prompt": "Fix the login",
        "rule": { "kind": "once", "at": later },
        "target": target,
        "images": [PNG],
    });
    let kept = app.ok("schedule_add", json!({ "schedule": schedule }));
    let id = kept[0]["id"].clone();
    let whole = json!({
        "name": null, "branch": null, "environment": "default", "issue": 12, "pull": null,
        "files": [file], "sessions": [], "github": [], "images": ["pasted-1.png"],
    });
    assert_eq!(kept[0]["target"]["task"], whole);
    assert_eq!(kept[0]["target"]["start"]["role"], "planner");
    let folder = app.data_dir().join("schedules").join(id.to_string());
    assert!(folder.join("pasted-1.png").is_file());
    // An edit names the images it keeps, and pastes none anew.
    let edited = json!({
        "prompt": "Fix the login, then the logout",
        "rule": { "kind": "once", "at": later },
        "target": { "kind": "new_task", "project_id": project_id, "start": start, "task": whole },
    });
    let kept = app.ok("schedule_edit", json!({ "id": id, "schedule": edited }));
    assert_eq!(kept[0]["target"]["task"], whole);
    assert!(folder.join("pasted-1.png").is_file());

    // The images of a schedule that is there are none to clean up; a gone one's are.
    assert_eq!(app.ok("cleanup", json!({}))["schedule_images"], json!([]));
    let gone = app.data_dir().join("schedules").join("9999");
    std::fs::create_dir_all(&gone).expect("folder");
    std::fs::write(gone.join("pasted-1.png"), "image").expect("image");
    let listed = app.ok("cleanup", json!({}))["schedule_images"].clone();
    let key = listed[0]["key"].clone();
    assert_eq!(key, json!(gone.to_string_lossy()), "{listed}");
    let cleaned = app.ok(
        "cleanup_clean",
        json!({ "kind": "schedule_images", "keys": [key], "atRisk": [] }),
    );
    assert_eq!(cleaned["deleted"], json!([key]));
    assert!(!gone.exists());

    assert_eq!(app.ok("schedule_remove", json!({ "id": id })), json!([]));
    assert!(!folder.exists());
}

#[test]
fn the_ui_can_keep_edit_pause_and_remove_a_watch() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    let task_id = app.ok("task_new", task)["id"].clone();
    let how = json!({ "model": null, "supervision": "auto", "effort": null });
    let options = json!({ "project": "demo", "task": "one", "agent": null, "how": how });
    let session = app.ok("session_new", options)["id"].clone();
    let project_id = app.ok("overview", json!({}))[0]["id"].clone();
    assert_eq!(app.ok("watches", json!({})), json!([]));
    // As the window sends it: what it looks for and the place tagged by `kind`.
    let watch = json!({
        "project_id": project_id,
        "looks_for": { "kind": "issues", "label": "bug" },
        "prompt": "Look into {{issue.title}}",
        "target": { "kind": "session", "session_id": session },
        "per_hour": 3,
    });
    let kept = app.ok("watch_add", json!({ "watch": watch }));
    let id = kept[0]["id"].clone();
    assert_eq!(kept[0]["project"], "demo");
    assert_eq!(
        kept[0]["where"],
        json!(format!("Session {session} (demo / one)"))
    );
    let parts = json!({ "session_title": null, "repository": "demo", "task": "one" });
    let read = json!([kept[0]["target_parts"], kept[0]["paused_kind"]]);
    assert_eq!(read, json!([parts, null]));
    assert_eq!(kept[0]["looked_at"], json!(null));
    assert_eq!(kept[0]["started"], json!([]));
    let start = json!({ "agent": null, "model": null, "supervision": "ask", "effort": null });
    let edited = json!({
        "project_id": project_id,
        "looks_for": { "kind": "failed_runs", "branch": "main", "workflow": null },
        "prompt": "Fix {{run.name}}: {{run.url}}",
        "target": { "kind": "new_session", "task_id": task_id, "start": start },
        "per_hour": 5,
    });
    let kept = app.ok("watch_edit", json!({ "id": id, "watch": edited }));
    assert_eq!(kept[0]["where"], "A new session in demo / one");
    assert_eq!(kept[0]["looks_for"]["kind"], "failed_runs");
    assert_eq!(kept[0]["per_hour"], 5);
    let paused = app.ok("watch_pause", json!({ "id": id, "paused": true }));
    assert_eq!(pause_of(&paused[0]), json!(["Paused by you", "by_you"]));
    let resumed = app.ok("watch_pause", json!({ "id": id, "paused": false }));
    assert_eq!(pause_of(&resumed[0]), json!([null, null]));
    assert_eq!(app.ok("watches", json!({})), resumed);
    // A place the kind lacks is refused.
    let wrong = json!({
        "project_id": project_id,
        "looks_for": { "kind": "pulls", "not_mine": true },
        "prompt": "Fix {{issue.title}}",
        "target": { "kind": "new_task", "project_id": project_id, "start": start },
    });
    app.invoke("watch_add", json!({ "watch": wrong }))
        .expect_err("refused");
    assert_eq!(app.ok("watch_remove", json!({ "id": id })), json!([]));
    app.invoke("watch_remove", json!({ "id": id }))
        .expect_err("gone");
}

#[test]
fn the_ui_can_keep_a_skill_change_it_hold_it_back_and_remove_it() {
    let app = app();
    assert_eq!(app.ok("skills", json!({})), json!([]));
    let skill = json!({
        "name": "house-style", "description": "How we write commits.", "body": "Use the imperative.",
    });
    let kept = app.ok("skill_save", skill);
    assert_eq!(
        (&kept[0]["name"], &kept[0]["origin"], &kept[0]["shared"]),
        (&json!("house-style"), &json!("swarmed"), &json!(true))
    );
    assert_eq!(app.ok("skills", json!({})), kept);
    assert_eq!(
        app.ok("skill_body", json!({ "name": "house-style" })),
        "Use the imperative."
    );
    let held_back = json!({ "origin": "swarmed", "name": "house-style", "shared": false });
    assert_eq!(app.ok("skill_share", held_back)[0]["shared"], false);
    assert_eq!(
        app.ok("skill_remove", json!({ "name": "house-style" })),
        json!([])
    );
    app.invoke("skill_body", json!({ "name": "house-style" }))
        .expect_err("removed");
    let unnamed = json!({ "name": "Bad Name", "description": "d", "body": "b" });
    app.invoke("skill_save", unnamed).expect_err("refused");
}

#[test]
fn the_ui_can_keep_an_environment_start_a_task_in_it_and_snapshot_what_its_setup_left() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let project = json!({ "project": "demo" });
    assert_eq!(app.ok("environments", project.clone()), json!({}));
    // Its setup leaves one file that git ignores, as an install or a build would.
    let environment = json!({
        "setup": "echo .cache > .gitignore && echo built > .cache",
        "start": "", "stop": "", "teardown": "", "open_url": "", "ports": {}, "env": {},
        "max_stacks": 3,
    });
    let save = json!({ "project": "demo", "name": "cached", "environment": environment });
    assert_eq!(app.ok("environment_save", save), json!(null));
    assert_eq!(
        app.ok("environments", project.clone())["cached"],
        environment
    );

    let task = app.ok(
        "task_new",
        json!({
            "project": "demo", "name": "one", "branch": null,
            "environment": { "named": "cached" },
        }),
    );
    assert_eq!(
        (&task["environment"], &task["setup"]),
        (&json!("cached"), &json!("ok"))
    );
    // Set up well with no snapshot to start from, the task is kept as its environment's.
    let first = app.ok("snapshots", project.clone());
    assert_eq!(
        (&first[0]["environment"], &first[0]["task"]),
        (&json!("cached"), &json!("one"))
    );
    // Taken again by hand, it takes the first one's place.
    let taken = app.ok("snapshot_save", json!({ "project": "demo", "task": "one" }));
    assert_eq!(
        (&taken["environment"], &taken["task"], &taken["entries"]),
        (&json!("cached"), &json!("one"), &json!(1))
    );
    assert_eq!(app.ok("snapshots", project.clone()), json!([taken]));
    let forget = json!({ "project": "demo", "environment": "cached" });
    assert_eq!(app.ok("snapshot_remove", forget), json!(null));
    assert_eq!(app.ok("snapshots", project.clone()), json!([]));

    // Not while a task uses it; once the task is gone, it can go too.
    let remove = json!({ "project": "demo", "name": "cached" });
    app.invoke("environment_remove", remove.clone())
        .expect_err("refused while the task uses it");
    let task = json!({ "project": "demo", "name": "one", "force": true, "deleteBranch": false });
    assert_eq!(app.ok("task_remove", task), json!([]));
    assert_eq!(app.ok("environment_remove", remove), json!(null));
    assert_eq!(app.ok("environments", project), json!({}));
    let unnamed = json!({ "project": "demo", "name": "Bad Name", "environment": environment });
    app.invoke("environment_save", unnamed)
        .expect_err("refused");
}

#[test]
fn the_ui_can_make_an_environment_the_default_that_tasks_choosing_none_are_set_up_in() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let project = json!({ "project": "demo" });
    assert_eq!(app.ok("environment_default", project.clone()), json!(null));
    let environment = json!({
        "setup": "", "start": "", "stop": "", "teardown": "", "open_url": "", "ports": {}, "env": {},
    });
    let save = json!({ "project": "demo", "name": "docker", "environment": environment });
    app.ok("environment_save", save);
    app.invoke(
        "environment_set_default",
        json!({ "project": "demo", "name": "nope" }),
    )
    .expect_err("no such environment");
    let set = json!({ "project": "demo", "name": "docker" });
    assert_eq!(app.ok("environment_set_default", set), json!(null));
    assert_eq!(
        app.ok("environment_default", project.clone()),
        json!("docker")
    );

    // The window sends what the menu says: the default, the project's own setup, or a name.
    let new = |name: &str, environment: Value| {
        let start = json!({
            "project": "demo", "name": name, "branch": null, "environment": environment,
        });
        app.ok("task_new", start)["environment"].clone()
    };
    assert_eq!(new("one", json!("default")), json!("docker"));
    assert_eq!(new("two", json!("own")), json!(null));

    let none = json!({ "project": "demo", "name": null });
    assert_eq!(app.ok("environment_set_default", none), json!(null));
    assert_eq!(app.ok("environment_default", project), json!(null));
    assert_eq!(new("three", json!("default")), json!(null));
}

#[test]
fn the_ui_can_add_an_account_and_remove_it_once_nothing_runs_on_it() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    assert_eq!(app.ok("accounts", json!({})), json!([]));
    let dir = app.data_dir().join("claude-work");
    let work = json!({ "name": "work", "agent": "claude", "dir": dir });
    let added = app.ok("account_add", work.clone());
    assert_eq!(
        (&added["name"], &added["agent"]),
        (&json!("work"), &json!("claude"))
    );
    let sign_in = format!("CLAUDE_CONFIG_DIR={} claude", dir.display());
    assert_eq!(added["sign_in"], json!(sign_in));
    assert_eq!(app.ok("accounts", json!({})), json!([added]));

    // Refused, each in words the window shows: a name taken, the main account's name, a
    // directory not given in full, an agent with no accounts.
    let refused = |args: Value| app.invoke("account_add", args).expect_err("refused");
    assert!(refused(work).to_string().contains("already"));
    let main = json!({ "name": "main", "agent": "claude", "dir": "/tmp/swarmed-main" });
    assert!(refused(main).to_string().contains("own sign-in"));
    let relative = json!({ "name": "side", "agent": "claude", "dir": "claude-side" });
    assert!(refused(relative).to_string().contains("in full"));
    let codex = json!({ "name": "side", "agent": "codex", "dir": "/tmp/swarmed-side" });
    assert!(refused(codex).to_string().contains("Claude Code only"));

    // Not while a task runs on it; once the task is gone, it can go too.
    let task = json!({
        "project": "demo", "name": "one", "branch": null, "environment": null,
        "account": { "named": "work" },
    });
    app.ok("task_new", task);
    let remove = json!({ "name": "work" });
    let in_use = app
        .invoke("account_remove", remove.clone())
        .expect_err("refused while the task uses it");
    assert!(in_use.to_string().contains("demo/one"), "{in_use}");
    let task = json!({ "project": "demo", "name": "one", "force": true, "deleteBranch": false });
    assert_eq!(app.ok("task_remove", task), json!([]));
    assert_eq!(app.ok("account_remove", remove.clone()), json!(null));
    assert_eq!(app.ok("accounts", json!({})), json!([]));
    app.invoke("account_remove", remove)
        .expect_err("no such account");
}

#[test]
fn the_ui_cannot_remove_an_account_a_schedule_is_to_start_a_new_task_on() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let project_id = app.ok("overview", json!({}))[0]["id"].clone();
    let dir = app.data_dir().join("claude-work");
    app.ok(
        "account_add",
        json!({ "name": "work", "agent": "claude", "dir": dir }),
    );
    let later = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after 1970")
        .as_secs()
        + 3600;
    let start = json!({
        "agent": null, "model": null, "supervision": "auto", "effort": null, "fast": false,
    });
    // As Send later in New task sends it, with the account picked there.
    let task = json!({ "environment": "default", "account": { "named": "work" } });
    let schedule = json!({
        "prompt": "Fix the login",
        "rule": { "kind": "once", "at": later },
        "target": { "kind": "new_task", "project_id": project_id, "start": start, "task": task },
    });
    let kept = app.ok("schedule_add", json!({ "schedule": schedule }));
    let id = kept[0]["id"].clone();
    assert_eq!(
        kept[0]["target"]["task"]["account"],
        json!({ "named": "work" })
    );
    let remove = json!({ "name": "work" });
    let refused = app
        .invoke("account_remove", remove.clone())
        .expect_err("refused while the schedule names it");
    assert_eq!(
        refused,
        json!(format!(
            "account `work` is used by schedule {id}: remove those first"
        ))
    );
    assert_eq!(app.ok("schedule_remove", json!({ "id": id })), json!([]));
    assert_eq!(app.ok("account_remove", remove), json!(null));
}

#[test]
fn the_ui_can_make_an_account_the_default_that_tasks_choosing_none_run_on() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let project = json!({ "project": "demo" });
    assert_eq!(app.ok("account_default", project.clone()), json!(null));
    for name in ["work", "side"] {
        let dir = app.data_dir().join(format!("claude-{name}"));
        app.ok(
            "account_add",
            json!({ "name": name, "agent": "claude", "dir": dir }),
        );
    }
    app.invoke(
        "account_set_default",
        json!({ "project": "demo", "name": "nope" }),
    )
    .expect_err("no such account");
    let set = json!({ "project": "demo", "name": "work" });
    assert_eq!(app.ok("account_set_default", set), json!(null));
    assert_eq!(app.ok("account_default", project.clone()), json!("work"));

    // The window sends what the menu says: the default, the main account, or a name.
    let new = |name: &str, account: Value| {
        let start = json!({
            "project": "demo", "name": name, "branch": null, "environment": null,
            "account": account,
        });
        app.ok("task_new", start)["account"].clone()
    };
    assert_eq!(new("one", json!("default")), json!("work"));
    assert_eq!(new("two", json!("main")), json!(null));
    assert_eq!(new("three", json!({ "named": "side" })), json!("side"));
    assert_eq!(new("four", json!(null)), json!("work"));

    // Tasks already made keep theirs.
    let none = json!({ "project": "demo", "name": null });
    assert_eq!(app.ok("account_set_default", none), json!(null));
    assert_eq!(app.ok("account_default", project), json!(null));
    assert_eq!(new("six", json!("default")), json!(null));
    let tree = app.ok("overview", json!({}));
    let one = tree[0]["tasks"]
        .as_array()
        .and_then(|tasks| tasks.iter().find(|task| task["name"] == "one"));
    assert_eq!(one.map(|task| task["account"].clone()), Some(json!("work")));
}

#[test]
fn the_ui_can_start_and_name_a_task_on_the_account_chosen() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let dir = app.data_dir().join("claude-side");
    app.ok(
        "account_add",
        json!({ "name": "side", "agent": "claude", "dir": dir }),
    );
    let start = json!({
        "branch": null, "environment": null, "account": { "named": "side" }, "agent": null,
        "how": { "model": null, "supervision": "ask", "effort": null, "fast": false },
        "title": null, "prompt": "Shape the export", "files": [], "images": [],
    });
    let started = app.ok(
        "task_start",
        json!({ "project": "demo", "name": "export", "start": start }),
    );
    assert_eq!(started["task"]["account"], json!("side"));
    assert_eq!(started["session"]["account"], json!("side"));
    // The scripted agent names nothing, on any account; one not there is refused.
    let asked = json!({
        "project": "demo", "prompt": "fix the login", "agent": "claude", "account": "main",
    });
    assert_eq!(app.ok("task_name_for", asked), json!(null));
    let gone = json!({
        "project": "demo", "prompt": "x", "agent": "claude", "account": { "named": "nope" },
    });
    app.invoke("task_name_for", gone)
        .expect_err("no such account");
}

/// `stack_start` is not `async`, so Tauri runs it on a thread that has no Tokio runtime, as
/// this test's thread has none. Were the stack ever spawned with Tokio, the call would panic
/// here, where in the app it would end the app.
#[test]
fn the_ui_can_start_what_a_task_keeps_running_read_what_it_prints_and_stop_it() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);
    let target = json!({ "project": "demo", "task": "one" });
    // A project with no `start` command has no stack, which is an answer and not an error.
    assert_eq!(app.ok("stack_start", target.clone()), json!(false));
    assert_eq!(app.ok("stack_log", target.clone()), json!(""));

    // Short enough to be gone soon if this test fails before stopping it.
    let config = "[hooks]\nstart = \"echo serving {{task}}; sleep 30\"\n";
    let projects = app.data_dir().join("projects");
    std::fs::create_dir_all(&projects).expect("config dir");
    std::fs::write(projects.join("demo.toml"), config).expect("config");
    let stack = |app: &App| app.ok("overview", json!({}))[0]["tasks"][0]["stack"].clone();
    assert_eq!(stack(&app), "stopped");
    assert_eq!(app.ok("stack_start", target.clone()), json!(true));
    assert_eq!(stack(&app), "starting");
    for _ in 0..200 {
        if app.ok("stack_log", target.clone()) != "" {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(app.ok("stack_log", target.clone()), "serving one\n");
    // Starting what runs already starts nothing more.
    assert_eq!(app.ok("stack_start", target.clone()), json!(true));

    assert_eq!(app.ok("stack_stop", target.clone()), json!(null));
    assert_eq!(stack(&app), "stopped");
    let nowhere = json!({ "project": "demo", "task": "nope" });
    app.invoke("stack_start", nowhere)
        .expect_err("no such task");
}

/// A page from the web, were one ever shown in the window, can call nothing: Tauri refuses a
/// call from an address that is not the app's own unless a capability names that address,
/// and no capability of Swarmed's does (see the last test here).
#[test]
fn a_page_from_the_web_cannot_call_a_command() {
    let app = app();
    for address in ["https://example.com/", "http://localhost:3000/"] {
        let url: Url = address.parse().expect("url parses");
        let refused = app.invoke_from(&url, "overview", json!({}));
        let message = refused.expect_err("refused");
        let said = |m: &str| m.contains("overview not allowed");
        assert!(message.as_str().is_some_and(said), "{address}: {message}");
        let opening = json!({ "url": "https://example.com/" });
        app.invoke_from(&url, "open_link", opening)
            .expect_err("refused");
    }
}

/// What keeps an agent's view from calling a command is this key, and not the address the
/// view is served from: Tauri counts every scheme the app registers, `swarmed-view` among
/// them, as the app's own, and it checks the app's own commands against no capability. The
/// key is handed to the window's main frame only, never to a frame inside it, and a view's
/// own policy lets it send no request. A call without the key gets no answer at all.
#[test]
fn a_call_without_the_windows_key_is_not_answered() {
    let app = app();
    assert!(app.answers("overview", INVOKE_KEY));
    assert!(!app.answers("overview", ""));
    assert!(!app.answers("overview", "a-key-a-view-made-up"));
}

/// The capability file is read when the app is built, and the mock runtime these tests run
/// on does not load it: so it is read here as text. Only the main window and the sessions' own
/// windows may be named, no page from elsewhere, and nothing beyond what the description says.
#[test]
fn the_one_capability_is_the_app_windows_and_names_no_page_from_elsewhere() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("capabilities");
    let files: Vec<_> = std::fs::read_dir(&folder)
        .expect("capabilities folder")
        .map(|entry| entry.expect("entry").file_name())
        .collect();
    assert_eq!(files, ["default.json"]);
    let text = std::fs::read_to_string(folder.join("default.json")).expect("capability file");
    let capability: Value = serde_json::from_str(&text).expect("json");
    assert_eq!(capability["windows"], json!(["main", "session-*"]));
    assert_eq!(
        capability["permissions"],
        json!([
            "core:default",
            "core:window:allow-start-dragging",
            "dialog:allow-open",
            "dialog:allow-save"
        ])
    );
    // No address beyond the app's own, no other webview, no other platform's rules.
    let keys: Vec<&String> = capability.as_object().expect("object").keys().collect();
    let known = [
        "$schema",
        "description",
        "identifier",
        "permissions",
        "windows",
    ];
    assert_eq!(keys, known);
}

/// The stand-in Chrome of the core's tests, installed beside the repository.
fn stand_in_chrome(app: &App) -> std::path::PathBuf {
    let program = app.repo.with_file_name("fake-chrome");
    let source = app.repo.with_file_name("fake-chrome.py");
    std::fs::write(
        &source,
        include_str!("../../core/tests/fixtures/fake_chrome.py"),
    )
    .expect("writes");
    // Installed by a child process: a file this one held open for writing could be inherited
    // by a process another test starts, and running it would fail with "Text file busy".
    let status = Command::new("install")
        .args(["-m", "755"])
        .arg(&source)
        .arg(&program)
        .status()
        .expect("install runs");
    assert!(status.success());
    program
}

/// What the tab shown logged, once it has logged anything.
fn logged(app: &App, which: &Value) -> Value {
    let deadline = Instant::now() + WAIT_LIMIT;
    while Instant::now() < deadline {
        let lines = app.ok("browser_console", which.clone());
        if lines.as_array().is_some_and(|lines| !lines.is_empty()) {
            return lines;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("the tab logged nothing");
}

/// Waits until the stand-in Chrome of `task_id` has been put into inspect mode `times` times.
fn inspecting(app: &App, task_id: &Value, times: usize) {
    let profile = app.ok("browser_state", json!({ "taskId": task_id }))["downloads"]
        .as_str()
        .map(|downloads| Path::new(downloads).with_file_name("profile"))
        .expect("a profile");
    let deadline = Instant::now() + WAIT_LIMIT;
    while Instant::now() < deadline {
        let modes = std::fs::read_to_string(profile.join("fake-inspect")).unwrap_or_default();
        if modes.lines().count() >= times {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("the page was not put into inspect mode");
}

/// Picks an element of the tab shown for a session of the task, as the pane does, and sends
/// it in a message; then starts a pick and ends it without one.
fn picked_and_sent(app: &App, task_id: &Value) {
    let session = app.ok(
        "session_new",
        json!({ "project": "demo", "task": "one", "agent": null, "how": { "model": null, "supervision": "ask", "effort": null } }),
    );
    let id = &session["id"];
    let asked = json!({ "taskId": task_id, "sessionId": id });
    let picking = app.invoke_waiting("browser_pick", asked.clone());
    inspecting(app, task_id, 1);
    let held = json!({ "alt": false, "ctrl": false, "meta": false, "shift": false });
    let click = json!({ "kind": "down", "x": 60.0, "y": 110.0, "button": "left", "buttons": 1,
        "click_count": 1, "delta_x": 0.0, "delta_y": 0.0, "modifiers": held });
    app.ok(
        "browser_mouse",
        json!({ "taskId": task_id, "input": click }),
    );
    let element = picking
        .recv_timeout(WAIT_LIMIT)
        .expect("answered")
        .expect("picked");
    assert_eq!(element["number"], 1);
    assert_eq!(element["selector"], "#save");
    assert!(
        element["picture"]
            .as_str()
            .is_some_and(|path| path.ends_with("element-1.png"))
    );
    let kept = app.ok("session_elements", json!({ "id": id, "numbers": [1] }));
    assert_eq!(kept[0]["label"], element["label"]);

    let queued = app.ok(
        "session_enqueue",
        json!({ "id": id, "text": "make it blue", "files": [], "sessions": [], "github": [],
            "elements": [1] }),
    );
    let text = queued[0]["text"].as_str().unwrap_or_default();
    assert!(text.contains("\n- element 1: button \"Save\""), "{text}");
    // Every way a message goes takes the elements it names, as `tauri.ts` sends them.
    let listed = |text: &str| text.contains("\n- element 1: button \"Save\"");
    let edited = app.ok(
        "session_queue_edit",
        json!({ "id": id, "message": queued[0]["id"], "text": "make it green", "files": [],
            "sessions": [], "github": [], "elements": [1] }),
    );
    let text = edited[0]["text"].as_str().unwrap_or_default();
    assert!(text.starts_with("make it green") && listed(text), "{text}");
    for (command, words) in [
        ("session_send", "look at it"),
        ("session_message_now", "now"),
    ] {
        let refused = app.invoke(
            command,
            json!({ "id": id, "text": words, "files": [], "sessions": [], "github": [],
                "elements": [404] }),
        );
        let why = refused.expect_err("no such element");
        assert!(why.to_string().contains("404"), "{command}: {why}");
    }

    let ended = app.invoke_waiting("browser_pick", asked);
    inspecting(app, task_id, 3);
    app.ok("browser_pick_end", json!({ "taskId": task_id }));
    let nothing = ended.recv_timeout(WAIT_LIMIT).expect("answered");
    assert_eq!(nothing, Ok(Value::Null));
}

#[test]
fn the_ui_can_open_a_tasks_browser_show_and_drive_a_tab_and_stop_it() {
    // Without Homebrew, nothing could install a browser: no test installs one for real.
    let app = app_built("https://127.0.0.1:9/latest.json", |core| {
        core.set_tool_dirs(vec![]);
    });
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);
    let chrome = stand_in_chrome(&app);
    app.ok(
        "set_settings",
        json!({ "settings": { "browser_program": chrome } }),
    );
    let setup = app.ok("browser_setup", json!({}));
    assert_eq!(
        (&setup["name"], &setup["chosen"]),
        (&json!("fake-chrome"), &json!(true))
    );
    assert_eq!(setup["install_command"], json!(null));
    let refused = app.invoke("browser_install", json!({}));
    let said = refused.expect_err("nothing installs it");
    assert!(
        said.as_str().is_some_and(|said| said.contains("Homebrew")),
        "{said}"
    );

    let task_id = app.ok("overview", json!({}))[0]["tasks"][0]["id"].clone();
    let which = json!({ "taskId": task_id });
    assert_eq!(app.ok("browser_state", which.clone())["running"], false);
    let opened = app.ok("browser_open", which.clone());
    assert_eq!(opened["running"], true);
    assert_eq!(
        app.ok("overview", json!({}))[0]["tasks"][0]["browser"],
        true
    );
    let view = json!({ "width": 640, "height": 480, "scale": 2.0 });
    let shown = app.ok(
        "browser_show",
        json!({ "taskId": task_id, "tab": null, "viewport": view }),
    );
    let tab = shown["shown"].clone();
    assert_eq!(tab, opened["tabs"][0]["id"]);

    let held = json!({ "alt": false, "ctrl": false, "meta": false, "shift": false });
    let click = json!({ "kind": "down", "x": 1.5, "y": 2.0, "button": "left", "buttons": 1,
        "click_count": 1, "delta_x": 0.0, "delta_y": 0.0, "modifiers": held });
    app.ok(
        "browser_mouse",
        json!({ "taskId": task_id, "input": click }),
    );
    let key = json!({ "kind": "down", "key": "a", "code": "KeyA", "key_code": 65,
        "modifiers": held, "repeat": false });
    app.ok("browser_key", json!({ "taskId": task_id, "input": key }));
    app.ok(
        "browser_text",
        json!({ "taskId": task_id, "text": "pasted" }),
    );

    let address = json!({ "address": "localhost:3000/console" });
    app.ok(
        "browser_go",
        json!({ "taskId": task_id, "tab": tab, "go": address }),
    );
    app.ok(
        "browser_go",
        json!({ "taskId": task_id, "tab": tab, "go": "back" }),
    );
    let lines = logged(&app, &json!({ "taskId": task_id, "tab": tab }));
    assert_eq!(lines[0]["text"], "hello from http://localhost:3000/console");
    assert_eq!(lines[0]["level"], "info");

    let opened = app.ok(
        "browser_tab_new",
        json!({ "taskId": task_id, "url": "example.com" }),
    );
    app.ok(
        "browser_tab_close",
        json!({ "taskId": task_id, "tab": opened }),
    );
    let answer = json!({ "taskId": task_id, "tab": tab, "accept": true, "text": null });
    app.ok("browser_dialog", answer);
    picked_and_sent(&app, &task_id);
    // Without a window of its own there is none to raise, and asking does no harm.
    app.ok("browser_raise", json!({ "taskId": task_id, "tab": tab }));
    app.ok("browser_hide", which.clone());
    app.ok("browser_stop", which.clone());
    assert_eq!(app.ok("browser_state", which.clone())["running"], false);
    let gone = app.invoke("browser_text", json!({ "taskId": task_id, "text": "late" }));
    assert!(gone.is_err(), "nothing runs to type into");
}

/// The stand-ins of the core's device tests, beside each other in a folder of their own.
struct DeviceKit {
    /// `xcrun` and `open`, and what they keep and write.
    tools: std::path::PathBuf,
    /// The Android SDK, with the emulator and `adb`.
    sdk: std::path::PathBuf,
    /// The user's own Android virtual devices: `Pixel_9`.
    avds: std::path::PathBuf,
}

/// Installs the stand-ins for `xcrun simctl`, `open`, the Android emulator and `adb` in `root`,
/// with one AVD of the user's own, `Pixel_9`, to copy a task's from.
fn stand_in_devices(root: &Path) -> DeviceKit {
    let kit = DeviceKit {
        tools: root.join("tools"),
        sdk: root.join("sdk"),
        avds: root.join("avd"),
    };
    let avd = kit.avds.join("Pixel_9.avd");
    let emulators = kit.sdk.join("emulator");
    let platform_tools = kit.sdk.join("platform-tools");
    for folder in [&kit.tools, &emulators, &platform_tools, &avd] {
        std::fs::create_dir_all(folder).expect("test setup");
    }
    let xcrun = include_str!("../../core/tests/fixtures/fake_xcrun.py");
    executable(&kit.tools.join("xcrun"), xcrun);
    let open = include_str!("../../core/tests/fixtures/fake_open.py");
    executable(&kit.tools.join("open"), open);
    let emulator = include_str!("../../core/tests/fixtures/fake_emulator.py");
    executable(&emulators.join("emulator"), emulator);
    let adb = include_str!("../../core/tests/fixtures/fake_adb.py");
    executable(&platform_tools.join("adb"), adb);
    let ini = format!(
        "avd.ini.encoding=UTF-8\npath={}\npath.rel=avd/Pixel_9.avd\ntarget=android-36\n",
        avd.display()
    );
    std::fs::write(kit.avds.join("Pixel_9.ini"), ini).expect("test setup");
    let config = "AvdId=Pixel_9\navd.ini.displayname=Pixel 9\nhw.ramSize=4096\n\
                  image.sysdir.1=system-images/android-36/google_apis/arm64-v8a/\n";
    std::fs::write(avd.join("config.ini"), config).expect("test setup");
    kit
}

/// The iPhone the stand-in `simctl` offers, picked for the tasks.
const IPHONE: &str = "com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro";

/// What the settings can pick from, as the stand-ins list it.
fn device_choices_listed(app: &App, kit: &DeviceKit) {
    let choices = app.ok("device_choices", json!({}));
    let types = choices["ios"]["device_types"].as_array().expect("a list");
    assert!(types.iter().any(|kind| kind["id"] == IPHONE), "{choices}");
    assert_eq!(choices["android"]["avds"], json!(["Pixel_9"]), "{choices}");
    assert_eq!(choices["android"]["sdk"], json!(kit.sdk));
    let missing = (&choices["ios_missing"], &choices["android_missing"]);
    assert_eq!(missing, (&Value::Null, &Value::Null), "{choices}");
}

#[test]
fn the_ui_can_open_a_tasks_devices_see_them_marked_and_stop_them() {
    let stand = TempDir::new().expect("temp dir");
    let kit = stand_in_devices(&stand.path().canonicalize().expect("temp dir resolves"));
    let app = app_built("https://127.0.0.1:9/latest.json", |core| {
        core.set_tool_dirs(vec![kit.tools.clone()]);
        core.set_android_avd_home(kit.avds.clone());
        core.set_android_discovery_dir(kit.sdk.join("fake-state/running"));
    });
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);
    let task_id = app.ok("overview", json!({}))[0]["tasks"][0]["id"].clone();
    let ios = json!({ "taskId": task_id, "platform": "ios" });
    let android = json!({ "taskId": task_id, "platform": "android" });
    // Nothing picked yet: no device, and why.
    let refused = app.invoke("device_open", ios.clone());
    assert!(says(
        &refused.expect_err("none picked"),
        "pick one in Settings"
    ));
    let picked = json!({ "settings": {
        "ios_device_type": IPHONE, "android_avd": "Pixel_9", "android_sdk": kit.sdk,
    } });
    app.ok("set_settings", picked);
    device_choices_listed(&app, &kit);

    let before = app.ok("device_state", ios.clone());
    let said = (&before["made"], &before["running"], &before["id"]);
    assert_eq!(
        said,
        (&json!(false), &json!(false), &Value::Null),
        "{before}"
    );
    let opened = app.ok("device_open", ios.clone());
    let said = (&opened["platform"], &opened["running"], &opened["ready"]);
    assert_eq!(
        said,
        (&json!("ios"), &json!(true), &json!(true)),
        "{opened}"
    );
    assert_eq!(opened["name"], "demo/one (Swarmed)");
    assert!(opened["id"].as_str().is_some_and(|udid| !udid.is_empty()));
    assert_eq!(app.ok("device_state", ios.clone()), opened);
    let marks = || app.ok("overview", json!({}))[0]["tasks"][0]["devices"].clone();
    // A simulator always has a window of its own; the emulator runs in the pane, as set.
    let ios_mark = json!({ "platform": "ios", "ready": true, "windowed": true });
    assert_eq!(marks(), json!([ios_mark]));

    // One start at a time on this computer: the core's tests start emulators on the same ports.
    let one_at_a_time = emulator_ports::lock_file();
    one_at_a_time.lock().expect("locks");
    let opened = app.ok("device_open", android.clone());
    drop(one_at_a_time);
    let serial = opened["id"].as_str().unwrap_or_default();
    assert!(serial.starts_with("emulator-"), "{opened}");
    let both = json!([
        ios_mark,
        { "platform": "android", "ready": true, "windowed": false },
    ]);
    assert_eq!(marks(), both);

    for platform in [&ios, &android] {
        assert_eq!(app.ok("device_stop", platform.clone()), Value::Null);
        let stopped = app.ok("device_state", platform.clone());
        let said = (&stopped["made"], &stopped["running"]);
        assert_eq!(said, (&json!(true), &json!(false)), "{stopped}");
    }
    assert_eq!(marks(), json!([]));
    let unknown = json!({ "taskId": task_id, "platform": "windows" });
    assert!(
        app.invoke("device_state", unknown).is_err(),
        "no such platform"
    );
}

#[test]
fn the_ui_can_ask_for_a_tasks_emulator_in_the_device_pane_and_drive_it() {
    let app = app();
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let task = json!({ "project": "demo", "name": "one", "branch": null });
    app.ok("task_new", task);
    let task_id = app.ok("overview", json!({}))[0]["tasks"][0]["id"].clone();
    let viewport = json!({ "width": 412, "height": 915, "scale": 2.0 });
    let finger = json!({ "id": 0, "x": 0.5, "y": 0.5, "down": true });
    let key = json!({ "key": "GoHome", "down": true });
    let wheel = json!({ "x": 0.5, "y": 0.5, "dx": 0.0, "dy": 0.1 });
    // Each as `tauri.ts` sends it: refused for what it says, not for its arguments.
    let calls = [
        (
            "device_show",
            json!({ "taskId": task_id, "viewport": viewport }),
        ),
        (
            "device_touch",
            json!({ "taskId": task_id, "input": finger }),
        ),
        ("device_key", json!({ "taskId": task_id, "input": key })),
        ("device_text", json!({ "taskId": task_id, "text": "hi" })),
        ("device_wheel", json!({ "taskId": task_id, "input": wheel })),
    ];
    for (command, arguments) in calls {
        let refused = app.invoke(command, arguments).expect_err("it does not run");
        assert!(says(&refused, "it does not run"), "{command}: {refused}");
    }
    let hidden = app.ok("device_hide", json!({ "taskId": task_id }));
    assert_eq!(hidden, Value::Null);
}

#[test]
fn sites_are_listed_kept_and_removed_and_an_answer_to_no_question_is_refused() {
    let app = app();
    assert_eq!(app.ok("browser_sites", json!({})), json!([]));
    app.ok("project_add", json!({ "path": app.repo, "name": "demo" }));
    let project = app.ok("overview", json!({}))[0]["id"].clone();
    let site = |host: &str, allowed: bool, project: &Value| json!({ "host": host, "allowed": allowed, "projectId": project, "taskId": null });
    let kept = app.ok("browser_site_add", site("Docs.rs", true, &Value::Null));
    assert_eq!(kept["host"], "docs.rs");
    let in_repository = app.ok("browser_site_add", site("*.evil.example", false, &project));
    assert_eq!(
        (&in_repository["project_id"], &in_repository["allowed"]),
        (&project, &json!(false))
    );
    let listed = app.ok("browser_sites", json!({}));
    assert_eq!(listed.as_array().map(Vec::len), Some(2), "{listed}");
    let refused = app.invoke("browser_site_add", site("bücher.de", true, &Value::Null));
    let said = refused.expect_err("not as Chrome sends it");
    assert!(
        said.as_str().is_some_and(|said| said.contains("punycode")),
        "{said}"
    );
    app.ok("browser_site_remove", json!({ "id": kept["id"] }));
    let again = app.invoke("browser_site_remove", json!({ "id": kept["id"] }));
    assert!(again.is_err(), "removed already");
    // No browser holds that question: the card is told it no longer waits.
    let answer = json!({ "sessionId": 999, "requestId": "site-1-2-3-1", "choice": "once" });
    let said = app
        .invoke("browser_site_answer", answer)
        .expect_err("no such question");
    assert!(
        said.as_str()
            .is_some_and(|said| said.contains("no longer waits")),
        "{said}"
    );
}

/// What `window` hears as `dictation` events, each as the JSON the window is sent.
fn dictation_heard(window: &WebviewWindow<MockRuntime>) -> std::sync::mpsc::Receiver<Value> {
    let (sender, heard) = std::sync::mpsc::channel();
    window.listen("dictation", move |event| {
        let payload = serde_json::from_str(event.payload()).unwrap_or(Value::Null);
        sender.send(payload).ok();
    });
    heard
}

/// Every `dictation` event `heard` hears up to `ended`, which must come.
fn dictation_until_ended(heard: &std::sync::mpsc::Receiver<Value>) -> Vec<Value> {
    let mut events: Vec<Value> = Vec::new();
    while events.last() != Some(&json!({ "kind": "ended" })) {
        let event = heard.recv_timeout(Duration::from_secs(10));
        events.push(event.expect("ended comes"));
    }
    events
}

#[test]
fn without_a_program_to_listen_through_dictation_is_unavailable() {
    let app = app();
    assert_eq!(app.ok("dictation_available", json!({})), json!(false));
    assert_eq!(app.ok("dictation_languages", json!({})), json!([]));
    let heard = dictation_heard(&app.window);
    assert_eq!(app.ok("dictation_start", json!({})), json!(null));
    assert_eq!(
        dictation_until_ended(&heard),
        [json!({ "kind": "unavailable" }), json!({ "kind": "ended" })]
    );
    assert_eq!(app.ok("dictation_stop", json!({})), json!(null));
}

/// A stand-in for the recogniser's program in `scripts`: it lists one language, or says it
/// listens until its stdin closes, then leaves a mark beside itself and says what it heard.
fn listener_in(scripts: &Path) -> std::path::PathBuf {
    let (source, program) = (scripts.join("source"), scripts.join("listener"));
    let script = [
        "#!/bin/sh",
        r#"[ "$*" = "--languages" ] && echo '["en-US"]' && exit 0"#,
        r#"printf '%s\n' '{"kind":"listening"}'"#,
        "cat > /dev/null",
        r#"touch "$0.stopped""#,
        r#"printf '%s\n' '{"kind":"text","text":"Hello there"}'"#,
    ];
    std::fs::write(&source, script.join("\n")).expect("written");
    // Copied by a child process: a file this process held open would be "Text file busy" to
    // a test starting it on Linux.
    let installed = Command::new("install")
        .args(["-m", "755"])
        .arg(&source)
        .arg(&program)
        .status()
        .expect("installs");
    assert!(installed.success());
    program
}

#[test]
fn what_is_dictated_goes_to_the_window_that_asked_alone() {
    let scripts = TempDir::new().expect("temp dir");
    let program = listener_in(scripts.path());
    let app = app_built("https://127.0.0.1:9/latest.json", |core| {
        core.set_dictation_program(program);
    });
    // Offered wherever the program to listen through is there: the app names it only on a Mac
    // that runs it.
    let available = app.ok("dictation_available", json!({}));
    assert_eq!(available, json!(true));
    assert_eq!(app.ok("dictation_languages", json!({})), json!(["en-US"]));

    let other = WebviewWindowBuilder::new(&app.window, "session-7", WebviewUrl::default())
        .build()
        .expect("window builds");
    let (heard, overheard) = (dictation_heard(&app.window), dictation_heard(&other));
    app.ok("dictation_start", json!({}));
    let listening = heard.recv_timeout(Duration::from_secs(10));
    assert_eq!(listening.expect("listens"), json!({ "kind": "listening" }));
    // Another window stops nothing of it.
    let stop = App::request("dictation_stop", json!({}), app.origin.clone(), INVOKE_KEY);
    get_ipc_response(&other, stop).expect("answers");
    let untouched = heard.recv_timeout(Duration::from_millis(300));
    assert!(untouched.is_err(), "{untouched:?}");
    app.ok("dictation_stop", json!({}));
    let said = json!({ "kind": "text", "text": "Hello there" });
    assert_eq!(
        dictation_until_ended(&heard),
        [said, json!({ "kind": "ended" })]
    );
    assert!(
        overheard.try_recv().is_err(),
        "another window hears nothing"
    );
}

#[test]
fn a_window_that_goes_takes_its_dictation_with_it() {
    let scripts = TempDir::new().expect("temp dir");
    let program = listener_in(scripts.path());
    let stopped = scripts.path().join("listener.stopped");
    let app = app_built("https://127.0.0.1:9/latest.json", |core| {
        core.set_dictation_program(program);
    });
    let other = WebviewWindowBuilder::new(&app.window, "session-7", WebviewUrl::default())
        .build()
        .expect("window builds");
    let heard = dictation_heard(&other);
    let start = App::request("dictation_start", json!({}), app.origin.clone(), INVOKE_KEY);
    get_ipc_response(&other, start).expect("starts");
    let listening = heard.recv_timeout(Duration::from_secs(10));
    assert_eq!(listening.expect("listens"), json!({ "kind": "listening" }));
    assert!(!stopped.exists());

    // Tauri's mock runtime says no window event, so the app is told as the real one tells it.
    crate::windows::window_event(&other.as_ref().window(), &tauri::WindowEvent::Destroyed);
    let until = Instant::now() + Duration::from_secs(10);
    while !stopped.exists() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(stopped.exists(), "the run stopped with its window");
}

#[test]
fn the_ui_can_say_where_swarmed_is_reached_and_pair_list_and_revoke_a_device() {
    let app = app();
    // Off by default, on loopback first, whatever Tailscale says on this machine.
    let status = app.ok("remote_status", json!({}));
    assert_eq!(
        (&status["on"], &status["port"], &status["elsewhere"]),
        (&json!(false), &json!(24287), &json!(false))
    );
    assert_eq!(status["addresses"][0], "http://127.0.0.1:24287");
    // Agents' views and MCP apps at the next port, an origin of their own.
    assert_eq!(status["views_port"], 24288);

    let started = app.ok("pairing_start", json!({}));
    let code = started["code"].as_str().expect("a code");
    assert_eq!(code.len(), 8);
    assert!(started["expires_at"].is_i64(), "{started}");
    assert_eq!(app.ok("pairing_devices", json!({})), json!([]));
    // Redeemed as a browser elsewhere redeems it, through the server.
    let redeemed = app
        .window
        .state::<Arc<Core>>()
        .pairing_redeem(code, "Phone");
    let (_token, device) = redeemed.expect("pairs");
    let listed = app.ok("pairing_devices", json!({}));
    assert_eq!(listed[0]["name"], "Phone");
    assert_eq!(listed[0]["id"], device.id);

    let revoke = json!({ "id": device.id });
    assert_eq!(app.ok("pairing_revoke", revoke.clone()), json!([]));
    let again = app
        .invoke("pairing_revoke", revoke)
        .expect_err("revoked already");
    assert!(
        again
            .as_str()
            .is_some_and(|said| said.contains("is not paired")),
        "{again}"
    );
}

/// What `window` hears of the pairings of a phone app, each as the JSON the window is sent.
///
/// Called before anything is started, as whatever listens in these tests: Tauri puts a listener
/// aside that comes while it emits something, and takes it up only once another heard an event.
fn phone_pairing_heard(window: &WebviewWindow<MockRuntime>) -> std::sync::mpsc::Receiver<Value> {
    let (sender, heard) = std::sync::mpsc::channel();
    window.listen("phone-pairing", move |event| {
        let payload = serde_json::from_str(event.payload()).unwrap_or(Value::Null);
        sender.send(payload).ok();
    });
    heard
}

/// What comes next of a pairing, which has to be of `id` and at `stage`, in words.
fn phone_pairing_at(heard: &std::sync::mpsc::Receiver<Value>, id: &Value, stage: &str) -> String {
    let seen = heard.recv_timeout(WAIT_LIMIT).expect("is told");
    assert_eq!((&seen["id"], &seen["stage"]), (id, &json!(stage)), "{seen}");
    seen["said"].as_str().expect("says it").to_string()
}

/// A second window of `app`, as a session's own is.
fn session_window(app: &App) -> WebviewWindow<MockRuntime> {
    WebviewWindowBuilder::new(&app.window, "session-7", WebviewUrl::default())
        .build()
        .expect("window builds")
}

/// Whether pairing `id` is over, so that its code pairs nobody.
fn phone_pairing_is_void(app: &App, id: &Value) -> bool {
    let id = id.as_i64().expect("an id");
    let stage = app.window.state::<Arc<Core>>().phone_pairing_look(id);
    stage.expect("looks") == swarmed_core::PhonePairingStage::Ended
}

/// Waits until `there`, which has to be so soon.
fn soon(what: &str, there: impl Fn() -> bool) {
    let deadline = Instant::now() + WAIT_LIMIT;
    while !there() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Starts a pairing in `window`, as its page does.
fn phone_pairing_started(window: &WebviewWindow<MockRuntime>, origin: Url) -> Value {
    let start = App::request("phone_pairing_start", json!({}), origin, INVOKE_KEY);
    let started = get_ipc_response(window, start).expect("starts");
    started.deserialize::<Value>().expect("reads")
}

/// Has `window` take until the sender given back goes to hear that a pairing is over, and says when
/// it does.
fn phone_pairing_end_held_up(
    window: &WebviewWindow<MockRuntime>,
) -> (std::sync::mpsc::Receiver<()>, std::sync::mpsc::Sender<()>) {
    let (begins, begun) = std::sync::mpsc::channel();
    let (goes_on, held_up) = std::sync::mpsc::channel::<()>();
    window.listen("phone-pairing", move |event| {
        if !event.payload().contains("\"over\"") {
            return;
        }
        begins.send(()).ok();
        held_up.recv().ok();
    });
    (begun, goes_on)
}

#[test]
fn the_ui_can_say_how_the_phone_app_stands_and_shows_nothing_of_it_by_default() {
    let app = app();
    let status = app.ok("phone_status", json!({}));
    assert_eq!(
        (&status["shown"], &status["connection"]),
        (&json!(false), &json!("off"))
    );
    let said = status["said"].as_str().expect("says it");
    assert!(said.starts_with("Remote access is off"), "{said}");
}

#[test]
fn a_pairing_is_told_answered_and_ended_in_the_window_that_started_it_alone() {
    let app = app();
    let other = session_window(&app);
    let (heard, overheard) = (
        phone_pairing_heard(&app.window),
        phone_pairing_heard(&other),
    );
    let from_other = |command: &str, arguments: Value| {
        let request = App::request(command, arguments, app.origin.clone(), INVOKE_KEY);
        let body = get_ipc_response(&other, request).expect("answers");
        body.deserialize::<Value>().expect("reads")
    };
    // As the page does when it loads: there is nothing to end.
    let ended = app.ok("phone_pairing_end", json!({ "id": null }));
    assert_eq!(ended, json!(null));

    let started = app.ok("phone_pairing_start", json!({}));
    let (id, code) = (&started["id"], started["code"].as_str().expect("a code"));
    assert!(code.starts_with("SWARMED1-"), "{started}");
    assert!(started["qr"][0].is_string(), "{started}");
    // Everything is off in a new Swarmed, which is said and not decided.
    let said = phone_pairing_at(&heard, id, "no_way_in");
    assert!(said.starts_with("Remote access is off"), "{said}");

    // Another window neither answers it nor ends it, and is told so.
    let refused = from_other("phone_pairing_answer", json!({ "id": id, "yes": false }));
    assert!(refused.is_string(), "{refused}");
    from_other("phone_pairing_end", json!({ "id": id }));
    from_other("phone_pairing_end", json!({ "id": null }));
    assert!(!phone_pairing_is_void(&app, id));

    // A yes before a phone asks pairs nobody, and says why.
    let early = app.ok("phone_pairing_answer", json!({ "id": id, "yes": true }));
    let early = early.as_str().expect("says why");
    assert!(early.contains("Your yes did not count"), "{early}");
    // A no counts always.
    let no = app.ok("phone_pairing_answer", json!({ "id": id, "yes": false }));
    assert_eq!(no, json!(null));
    let said = phone_pairing_at(&heard, id, "over");
    assert!(said.contains("you said no"), "{said}");

    // One ended by its id, and an earlier one's id ends nothing.
    let newer = app.ok("phone_pairing_start", json!({}))["id"].clone();
    phone_pairing_at(&heard, &newer, "no_way_in");
    app.ok("phone_pairing_end", json!({ "id": id }));
    assert!(!phone_pairing_is_void(&app, &newer));
    app.ok("phone_pairing_end", json!({ "id": newer }));
    phone_pairing_at(&heard, &newer, "over");
    assert!(phone_pairing_is_void(&app, &newer));

    assert_eq!(app.ok("pairing_devices", json!({})), json!([]));
    assert!(heard.try_recv().is_err(), "nothing comes after the end");
    assert!(
        overheard.try_recv().is_err(),
        "another window hears nothing"
    );
}

#[test]
fn a_window_that_goes_or_is_put_away_voids_the_code_it_shows() {
    let app = app();
    let other = session_window(&app);
    let heard = phone_pairing_heard(&app.window);
    let started = phone_pairing_started(&other, app.origin.clone());
    // Putting the main window away ends nothing of another's.
    crate::put_away(app.window.app_handle());
    std::thread::sleep(Duration::from_millis(300));
    assert!(!phone_pairing_is_void(&app, &started["id"]));
    // Tauri's mock runtime says no window event, so the app is told as the real one tells it.
    crate::windows::window_event(&other.as_ref().window(), &tauri::WindowEvent::Destroyed);
    soon("the code of a window that went is void", || {
        phone_pairing_is_void(&app, &started["id"])
    });

    let started = app.ok("phone_pairing_start", json!({}));
    phone_pairing_at(&heard, &started["id"], "no_way_in");
    crate::put_away(app.window.app_handle());
    // The dialog is still there when the window comes back, so it hears of it.
    let said = phone_pairing_at(&heard, &started["id"], "over");
    assert!(said.contains("pairs nobody any more"), "{said}");
    assert!(phone_pairing_is_void(&app, &started["id"]));
}

/// Both happen on the app's main thread, which a start could hold up for as long as the system
/// takes to say the computer's name.
#[test]
fn neither_a_window_that_goes_nor_one_put_away_waits_for_a_start_under_way() {
    let app = app();
    let other = session_window(&app);
    let (begun, goes_on) = phone_pairing_end_held_up(&app.window);
    phone_pairing_started(&app.window, app.origin.clone());
    let (window, origin) = (other.clone(), app.origin.clone());
    let start = std::thread::spawn(move || phone_pairing_started(&window, origin));
    begun.recv_timeout(WAIT_LIMIT).expect("is under way");

    let (handle, window) = (app.window.app_handle().clone(), other.as_ref().window());
    let main_thread = std::thread::spawn(move || {
        crate::put_away(&handle);
        crate::windows::window_event(&window, &tauri::WindowEvent::Destroyed);
    });
    soon("neither waits for the start", || main_thread.is_finished());
    assert!(!start.is_finished(), "the start is under way");

    drop(goes_on);
    let started = start.join().expect("starts");
    soon("what was starting is void", || {
        phone_pairing_is_void(&app, &started["id"])
    });
}
