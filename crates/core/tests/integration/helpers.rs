//! Interactive helpers, against a stand-in for Claude Code with its own screen: a shell script
//! in the helper's terminal, and its hooks called over the core's socket as the tool server
//! calls them.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use swarmed_core::agent::{
    AgentBackend, AgentEvent, AgentHandle, ClaudeBackend, FakeBackend, HelperHeard, HelperLaunch,
    SessionSpec,
};
use swarmed_core::{Core, NewTaskOptions, PeerTask, Session, SessionOptions, SessionStatus, hooks};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::broadcast::Receiver;

use crate::common::{self, fixture, next};

/// What a helper printed, which no agent may ever be shown.
const ON_SCREEN: &str = "card ending 4242";

/// What the helper's agent was started with: its first message, the command its hooks run,
/// and its guidance.
#[derive(Debug, Clone)]
struct Started {
    prompt: String,
    hook: String,
    guidance: String,
    /// The id it was to give its conversation.
    conversation: Option<String>,
}

/// The scripted agent, with a screen: a helper runs `script` in `sh`.
#[derive(Debug)]
struct WithScreen {
    agent: FakeBackend,
    script: &'static str,
    started: Mutex<Vec<Started>>,
    /// The guidance each headless start was given.
    guided: Mutex<Vec<String>>,
}

impl WithScreen {
    fn running(script: &'static str) -> Self {
        Self {
            agent: FakeBackend::default(),
            script,
            started: Mutex::default(),
            guided: Mutex::default(),
        }
    }
}

impl AgentBackend for WithScreen {
    fn start(&self, spec: SessionSpec) -> swarmed_core::Result<AgentHandle> {
        let guidance = spec.append_system_prompt.clone().unwrap_or_default();
        if let Ok(mut guided) = self.guided.lock() {
            guided.push(guidance);
        }
        self.agent.start(spec)
    }

    fn interactive(&self) -> Option<PathBuf> {
        Some(PathBuf::from("/bin/sh"))
    }

    fn offers_helpers(&self) -> bool {
        true
    }

    // Its hooks and its artifact tools are Claude Code's, as the stand-in's screen is.
    fn helper_heard(&self, said: &Value) -> Option<HelperHeard> {
        ClaudeBackend::default().helper_heard(said)
    }

    fn artifact_guidance(&self, wanted: bool) -> Option<&'static str> {
        ClaudeBackend::default().artifact_guidance(wanted)
    }

    fn helper(
        &self,
        spec: &SessionSpec,
        prompt: &str,
        hook: &str,
    ) -> Option<swarmed_core::Result<HelperLaunch>> {
        let started = Started {
            prompt: prompt.to_string(),
            hook: hook.to_string(),
            guidance: spec.append_system_prompt.clone().unwrap_or_default(),
            conversation: spec.new_conversation.clone(),
        };
        if let Ok(mut seen) = self.started.lock() {
            seen.push(started);
        }
        Some(Ok(HelperLaunch {
            program: PathBuf::from("/bin/sh"),
            args: vec!["-c".to_string(), self.script.to_string()],
            env: vec![],
            held: Box::new(()),
        }))
    }
}

/// A core in the window, with a task, Swarmed's tool server and its socket, whose agent runs
/// helpers as `script`.
async fn helping(fx: &common::Fixture, script: &'static str) -> (Arc<Core>, Arc<WithScreen>) {
    let backend = Arc::new(WithScreen::running(script));
    let agent: Arc<dyn AgentBackend> = Arc::<WithScreen>::clone(&backend);
    let mut core = Core::with_backend(fx.paths.clone(), agent).expect("opens");
    core.set_tool_server(PathBuf::from("/usr/local/bin/swarmed"));
    core.set_stays();
    let core = Arc::new(core);
    // The window, which shows a helper's terminal.
    core.arrive().expect("arrives");
    core.project_add(&fx.repo, None).await.expect("test setup");
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    core.serve_session_tools().expect("serves");
    (core, backend)
}

/// Asks the core over its socket, as session `session`'s tool server or hook does.
async fn ask(core: &Arc<Core>, session: i64, tool: &str, arguments: Value) -> Value {
    // Serving already, it says where.
    let socket = core.serve_session_tools().expect("serves");
    let mut stream = UnixStream::connect(&socket).await.expect("connects");
    let request = json!({ "session": session, "tool": tool, "arguments": arguments });
    stream
        .write_all(format!("{request}\n").as_bytes())
        .await
        .expect("writes");
    let mut line = String::new();
    BufReader::new(stream)
        .read_line(&mut line)
        .await
        .expect("reads");
    serde_json::from_str(&line).expect("json")
}

/// Starts a helper for `parent` over the socket, and returns it.
async fn spawn_helper(core: &Arc<Core>, parent: &Session) -> Session {
    let arguments = json!({
        "prompt": "Read the artifact and save it", "title": "Artifact", "interactive": true
    });
    let started = ask(core, parent.id, "spawn_session", arguments).await;
    assert_eq!(started["ok"], true, "{started}");
    let text = started["text"].as_str().expect("words");
    assert!(text.starts_with("Started interactive helper"), "{text}");
    let sessions = core.sessions("demo", "one").expect("lists");
    let helper = sessions.into_iter().find(|session| session.interactive);
    helper.expect("a helper")
}

/// The next event of session `id` that `wanted` picks.
async fn heard_of(
    bus: &mut Receiver<swarmed_core::SessionEvent>,
    id: i64,
    wanted: impl Fn(&AgentEvent) -> bool,
) -> swarmed_core::SessionEvent {
    loop {
        let published = next(bus).await;
        if published.session_id == id && wanted(&published.event) {
            return published;
        }
    }
}

/// What session `from` left session `id`, as its messages.
fn left_by(core: &Core, id: i64, from: i64) -> Vec<String> {
    let events = core.session_events(id).expect("reads");
    let by = |event: AgentEvent| match event {
        AgentEvent::UserMessage {
            text,
            from_session: Some(sender),
            ..
        } if sender == from => Some(text),
        _ => None,
    };
    events.into_iter().filter_map(by).collect()
}

/// What the helper's terminal shows, once it shows `words`.
async fn screen_with(core: &Core, id: i64, words: &str) -> swarmed_core::TerminalOpened {
    for _ in 0..100 {
        let opened = core.helper_terminal_open(id, 80, 24).expect("shows");
        if opened.replay.contains(words) {
            return opened;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the helper's terminal never showed {words}");
}

#[tokio::test]
async fn a_helper_runs_in_its_terminal_and_its_hooks_say_how_its_work_stands() {
    let fx = fixture();
    let script = "printf 'card ending 4242'; sleep 30";
    let (core, backend) = helping(&fx, script).await;
    let mut bus = core.subscribe();
    let parent = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    let helper = spawn_helper(&core, &parent).await;
    assert_eq!(
        (helper.parent, helper.spawned, helper.status),
        (Some(parent.id), true, SessionStatus::Working)
    );
    assert_eq!((helper.title.as_str(), helper.role), ("Artifact", None));
    let started = backend.started.lock().expect("not poisoned")[0].clone();
    assert!(started.prompt.starts_with("Read the artifact and save it"));
    // Started on an id Swarmed chose, which its session holds: its transcript is never a
    // conversation started outside Swarmed.
    assert!(started.conversation.is_some());
    assert_eq!(helper.agent_session_id, started.conversation);
    assert!(
        started
            .prompt
            .contains(&format!("to session {}", parent.id))
    );
    let hook = format!(
        "SWARMED_HOOK=1 SWARMED_SESSION={} SWARMED_SOCKET='",
        helper.id
    );
    assert!(started.hook.starts_with(&hook), "{}", started.hook);
    assert!(
        started
            .hook
            .ends_with("'/usr/local/bin/swarmed' tool-server")
    );
    assert!(started.guidance.contains("# You are an interactive helper"));
    assert!(!started.guidance.contains("# claude.ai artifacts"));
    let shown = screen_with(&core, helper.id, ON_SCREEN).await;
    assert!(!shown.ended);

    // A permission prompt, the tool going ahead, and the end of its turn.
    let hooked = |event: &str| json!({ "event": event, "tool": "Bash" });
    let said = ask(&core, helper.id, "helper_hook", hooked("PermissionRequest")).await;
    assert_eq!(said["ok"], true, "{said}");
    let waits = heard_of(&mut bus, helper.id, |event| {
        matches!(event, AgentEvent::HelperState { waiting: true })
    });
    assert_eq!(waits.await.status, Some(SessionStatus::Waiting));
    ask(&core, helper.id, "helper_hook", hooked("PostToolUse")).await;
    let works = heard_of(&mut bus, helper.id, |event| {
        matches!(event, AgentEvent::HelperState { waiting: false })
    });
    assert_eq!(works.await.status, Some(SessionStatus::Working));
    ask(&core, helper.id, "helper_hook", json!({ "event": "Stop" })).await;
    let done = heard_of(&mut bus, helper.id, |event| {
        matches!(event, AgentEvent::TurnDone { .. })
    });
    assert_eq!(done.await.status, Some(SessionStatus::Idle));

    // Its parent was owed a report, and hears that none came, from Swarmed.
    heard_of(&mut bus, parent.id, |event| {
        matches!(event, AgentEvent::TurnDone { .. })
    })
    .await;
    let told = left_by(&core, parent.id, helper.id);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains("Said by Swarmed"), "{told:?}");
    assert!(told[0].contains("Its turn ended without a message to you"));

    // Nothing of its screen reaches an agent, not even the one it works for.
    let read = core
        .peer_digest(parent.id, helper.id, None, None)
        .expect("reads");
    assert!(!read.contains(ON_SCREEN), "{read}");
    assert!(told.iter().all(|text| !text.contains(ON_SCREEN)));

    // It takes no messages, and a hook of a session that is no helper is refused.
    let sent = json!({ "session_id": helper.id, "text": "and also this" });
    let refused = ask(&core, parent.id, "send_message", sent).await;
    assert_eq!(refused["ok"], false);
    let refusal = refused["text"].as_str().expect("words");
    assert!(refusal.contains("is an interactive helper"), "{refusal}");
    let stray = ask(&core, parent.id, "helper_hook", hooked("Stop")).await;
    assert_eq!(stray["ok"], false);

    // It reports, and its parent closes it: nothing more is said.
    let report = json!({ "session_id": parent.id, "text": "Saved it to artifact.html" });
    let reported = ask(&core, helper.id, "send_message", report).await;
    assert_eq!(reported["ok"], true, "{reported}");
    heard_of(&mut bus, parent.id, |event| {
        matches!(event, AgentEvent::TurnDone { .. })
    })
    .await;
    core.peer_close(parent.id, helper.id).expect("closes");
    heard_of(&mut bus, helper.id, |event| {
        matches!(event, AgentEvent::Exited { .. })
    })
    .await;
    assert_eq!(left_by(&core, parent.id, helper.id).len(), 2);
}

#[tokio::test]
async fn a_helper_that_ends_without_a_report_is_told_to_its_parent_and_keeps_its_screen() {
    let fx = fixture();
    let (core, _) = helping(&fx, "printf 'gave up'; exit 3").await;
    let mut bus = core.subscribe();
    let parent = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    let helper = spawn_helper(&core, &parent).await;
    let exited = heard_of(&mut bus, helper.id, |event| {
        matches!(event, AgentEvent::Exited { .. })
    })
    .await;
    assert_eq!(
        exited.event,
        AgentEvent::Exited {
            code: Some(3),
            stderr: String::new()
        }
    );
    heard_of(&mut bus, parent.id, |event| {
        matches!(event, AgentEvent::TurnDone { .. })
    })
    .await;
    let told = left_by(&core, parent.id, helper.id);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains("ended with exit code 3"), "{told:?}");
    // Its last screen stays for the user to read, and nothing can be typed into it.
    let shown = screen_with(&core, helper.id, "gave up").await;
    assert!(shown.ended);
    assert!(core.claude_terminal_write(helper.id, "q").is_err());
    // Nor is it started headless, by a message or otherwise, nor reopened once closed.
    let start = core.session_start(helper.id, swarmed_core::agent::Auth::Subscription);
    assert!(matches!(
        start,
        Err(swarmed_core::Error::InteractiveHelper(_))
    ));
    core.session_close(helper.id, false).expect("closes");
    let reopened = core.session_reopen(helper.id);
    assert!(matches!(
        reopened,
        Err(swarmed_core::Error::InteractiveHelper(_))
    ));
    let closed = core.sessions_closed("demo", "one").expect("lists");
    assert!(closed.iter().any(|session| session.id == helper.id));
}

#[tokio::test]
async fn an_agent_without_a_screen_or_a_command_that_ends_starts_no_helper() {
    let fx = fixture();
    let core = Arc::new(common::core_with_project(&fx).await);
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    core.serve_session_tools().expect("serves");
    let parent = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    let arguments = json!({ "prompt": "Read the artifact", "interactive": true });
    let refused = ask(&core, parent.id, "spawn_session", arguments.clone()).await;
    assert_eq!(refused["ok"], false);
    let refusal = refused["text"].as_str().expect("words");
    assert!(refusal.contains("no interactive mode"), "{refusal}");

    // One that has a screen, in a Swarmed that ends with its command, starts none either.
    let fx = fixture();
    let backend = Arc::new(WithScreen::running("sleep 30"));
    let agent: Arc<dyn AgentBackend> = Arc::<WithScreen>::clone(&backend);
    let mut command = Core::with_backend(fx.paths.clone(), agent).expect("opens");
    command.set_tool_server(PathBuf::from("/usr/local/bin/swarmed"));
    let command = Arc::new(command);
    command
        .project_add(&fx.repo, None)
        .await
        .expect("test setup");
    command
        .task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    command.serve_session_tools().expect("serves");
    let parent = command
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    let refused = ask(&command, parent.id, "spawn_session", arguments).await;
    let refusal = refused["text"].as_str().expect("words");
    assert!(refusal.contains("only by Swarmed's window"), "{refusal}");
    // Neither left a session behind.
    let sessions = command.sessions("demo", "one").expect("lists");
    assert!(sessions.iter().all(|session| !session.interactive));
    // A session the command runs is told to use its own Artifact tools, never of helpers it
    // cannot start.
    command
        .session_start(parent.id, swarmed_core::agent::Auth::Subscription)
        .expect("starts");
    let guided = backend.guided.lock().expect("not poisoned").clone();
    let told = guided.first().expect("started");
    assert!(
        told.contains("Swarmed turns on Claude Code's `Artifact` tools"),
        "{told}"
    );
    assert!(
        !told.contains("`spawn_session` with `interactive`"),
        "{told}"
    );
}

#[tokio::test]
async fn a_front_end_without_a_window_starts_tasks_but_no_helper() {
    let fx = fixture();
    let backend = Arc::new(WithScreen::running("sleep 30"));
    let agent: Arc<dyn AgentBackend> = Arc::<WithScreen>::clone(&backend);
    // As `swarmed serve` opens it: it stays, and arrives with no window.
    let mut serving = Core::with_backend(fx.paths.clone(), agent).expect("opens");
    serving.set_tool_server(PathBuf::from("/usr/local/bin/swarmed"));
    serving.set_stays();
    let serving = Arc::new(serving);
    serving.arrive_without_window().expect("arrives");
    serving
        .project_add(&fx.repo, None)
        .await
        .expect("test setup");
    serving
        .task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    serving.serve_session_tools().expect("serves");
    let parent = serving
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");

    let arguments = json!({ "prompt": "Read the artifact", "interactive": true });
    let refused = ask(&serving, parent.id, "spawn_session", arguments).await;
    assert_eq!(refused["ok"], false);
    let refusal = refused["text"].as_str().expect("words");
    assert!(refusal.contains("this Swarmed has no window"), "{refusal}");
    let sessions = serving.sessions("demo", "one").expect("lists");
    assert!(sessions.iter().all(|session| !session.interactive));
    // Its sessions are told of no helper either.
    serving
        .session_start(parent.id, swarmed_core::agent::Auth::Subscription)
        .expect("starts");
    let guided = backend.guided.lock().expect("not poisoned").clone();
    let told = guided.first().expect("started");
    assert!(
        !told.contains("`spawn_session` with `interactive`"),
        "{told}"
    );

    // A task it may start: its setup and its agent run on in `serve`, which stays.
    let asked = PeerTask {
        name: "fix-review",
        prompt: "Fix the review findings.",
        ..PeerTask::default()
    };
    let started = serving
        .peer_start_task(parent.id, asked)
        .await
        .expect("starts");
    assert_eq!(started.task.name, "fix-review");
}

#[tokio::test]
async fn a_session_in_the_window_is_told_to_use_artifact_and_a_helper_only_without_it() {
    let fx = fixture();
    let (core, backend) = helping(&fx, "sleep 30").await;
    let session = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    core.session_start(session.id, swarmed_core::agent::Auth::Subscription)
        .expect("starts");
    let guided = backend.guided.lock().expect("not poisoned").clone();
    let told = guided.first().expect("started");
    let artifact = told.find("Swarmed turns on Claude Code's `Artifact` tools");
    let helper = told.find("If you have no `Artifact` tool, say so");
    assert!(artifact.is_some() && helper.is_some(), "{told}");
    assert!(artifact < helper, "the tool comes first: {told}");
    assert!(
        told.contains("`spawn_session` with `interactive`"),
        "{told}"
    );
}

#[tokio::test]
async fn a_parent_told_of_one_turn_without_a_report_is_told_of_the_next_too() {
    let fx = fixture();
    let (core, _) = helping(&fx, "sleep 30").await;
    let mut bus = core.subscribe();
    let parent = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    let helper = spawn_helper(&core, &parent).await;
    let hook = |event: &str| json!({ "event": event });
    ask(&core, helper.id, "helper_hook", hook("Stop")).await;
    heard_of(&mut bus, parent.id, |event| {
        matches!(event, AgentEvent::TurnDone { .. })
    })
    .await;
    // The user asks it for more in its terminal, then closes it before it reports.
    ask(&core, helper.id, "helper_hook", hook("UserPromptSubmit")).await;
    core.session_close(helper.id, false).expect("closes");
    heard_of(&mut bus, helper.id, |event| {
        matches!(event, AgentEvent::Exited { .. })
    })
    .await;
    heard_of(&mut bus, parent.id, |event| {
        matches!(event, AgentEvent::TurnDone { .. })
    })
    .await;
    let told = left_by(&core, parent.id, helper.id);
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(told[1].contains("The user closed it"), "{told:?}");
}

#[tokio::test]
async fn putting_its_task_away_closes_a_helper_without_a_word() {
    let fx = fixture();
    let (core, backend) = helping(&fx, "sleep 30").await;
    let mut bus = core.subscribe();
    let parent = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    let helper = spawn_helper(&core, &parent).await;
    core.task_done("demo", "one", false, &hooks::discard)
        .await
        .expect("puts away");
    heard_of(&mut bus, helper.id, |event| {
        matches!(event, AgentEvent::Exited { .. })
    })
    .await;
    let closed = core.sessions_closed("demo", "one").expect("lists");
    assert!(closed.iter().any(|session| session.id == helper.id));
    // Its parent stays open, and is neither told nor started.
    assert!(
        core.sessions("demo", "one")
            .expect("lists")
            .iter()
            .any(|s| s.id == parent.id)
    );
    let guided = backend.guided.lock().expect("not poisoned").clone();
    assert_eq!(guided, Vec::<String>::new(), "the parent's agent started");
    assert_eq!(left_by(&core, parent.id, helper.id), Vec::<String>::new());
}

#[tokio::test]
async fn a_helper_gone_with_its_swarmed_is_recorded_as_ended_when_the_next_one_arrives() {
    let fx = fixture();
    let (core, _) = helping(&fx, "sleep 30").await;
    let parent = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    let helper = spawn_helper(&core, &parent).await;
    // Swarmed quits: nothing of it hears the helper end.
    drop(core);
    let agent: Arc<dyn AgentBackend> = Arc::new(WithScreen::running("sleep 30"));
    let next = Core::with_backend(fx.paths.clone(), agent).expect("opens");
    next.sessions_settle().expect("settles");
    let events = next.session_events(helper.id).expect("reads");
    let ended = |event: &AgentEvent| matches!(event, AgentEvent::Exited { code: None, .. });
    assert_eq!(events.iter().filter(|event| ended(event)).count(), 1);
    assert_eq!(
        next.session(helper.id).expect("there").status,
        SessionStatus::Idle
    );
    // Once only, and its parent is not told.
    next.sessions_settle().expect("settles");
    let events = next.session_events(helper.id).expect("reads");
    assert_eq!(events.iter().filter(|event| ended(event)).count(), 1);
    assert_eq!(left_by(&next, parent.id, helper.id), Vec::<String>::new());
}

#[tokio::test]
async fn removing_its_task_ends_a_helper_without_a_word_or_starting_its_parent() {
    let fx = fixture();
    let (core, backend) = helping(&fx, "sleep 30").await;
    let mut bus = core.subscribe();
    let parent = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    let helper = spawn_helper(&core, &parent).await;
    let force = swarmed_core::RemoveOptions {
        force: true,
        delete_branch: false,
    };
    core.task_remove("demo", "one", force, &hooks::discard)
        .await
        .expect("removes");
    // Long enough for its end to have been heard, were it heard.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let guided = backend.guided.lock().expect("not poisoned").clone();
    assert_eq!(guided, Vec::<String>::new(), "the parent's agent started");
    assert_eq!(left_by(&core, parent.id, helper.id), Vec::<String>::new());
    let heard: Vec<swarmed_core::SessionEvent> =
        std::iter::from_fn(|| bus.try_recv().ok()).collect();
    let exited = |event: &swarmed_core::SessionEvent| {
        event.session_id == helper.id && matches!(event.event, AgentEvent::Exited { .. })
    };
    assert!(!heard.iter().any(exited), "its end was recorded");
}

#[tokio::test]
async fn a_session_is_told_nothing_of_artifact_tools_the_user_turned_off() {
    let fx = fixture();
    let (core, backend) = helping(&fx, "sleep 30").await;
    let off = swarmed_core::Settings {
        claude_artifacts: false,
        ..core.settings().expect("reads")
    };
    core.set_settings(&off).expect("saves");
    let session = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    core.session_start(session.id, swarmed_core::agent::Auth::Subscription)
        .expect("starts");
    let guided = backend.guided.lock().expect("not poisoned").clone();
    let told = guided.first().expect("started");
    // Unless Swarmed itself was started saying otherwise, which this test cannot change.
    if std::env::var_os("CLAUDE_CODE_ARTIFACT").is_none() {
        assert!(!told.contains("# claude.ai artifacts"), "{told}");
    }
}

#[tokio::test]
async fn a_helper_has_no_role_and_starts_on_no_skill() {
    let fx = fixture();
    let (core, _) = helping(&fx, "sleep 30").await;
    let parent = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    let arguments = json!({ "prompt": "Read it", "interactive": true, "role": "implementer" });
    let refused = ask(&core, parent.id, "spawn_session", arguments).await;
    let refusal = refused["text"].as_str().expect("words");
    assert!(refusal.contains("has no role"), "{refusal}");
    let arguments = json!({ "prompt": "Read it", "interactive": true, "skill": "review" });
    let refused = ask(&core, parent.id, "spawn_session", arguments).await;
    let refusal = refused["text"].as_str().expect("words");
    assert!(refusal.contains("leave `skill` out"), "{refusal}");
    // Its prompt starts none the user keeps for themselves either.
    let root = fx.paths.claude_config.parent().expect("a folder");
    let kept = root.join(".claude/skills/wayfinder");
    std::fs::create_dir_all(&kept).expect("dir");
    let text = "---\nname: wayfinder\ndisable-model-invocation: true\n---\n\nMap.\n";
    std::fs::write(kept.join("SKILL.md"), text).expect("writes");
    let arguments = json!({ "prompt": "/wayfinder ticket 5", "interactive": true });
    let refused = ask(&core, parent.id, "spawn_session", arguments).await;
    let refusal = refused["text"].as_str().expect("words");
    assert!(refusal.contains("the user's to start"), "{refusal}");
}

#[tokio::test]
async fn a_helper_started_beside_is_shown_beside_its_parent_and_never_stored() {
    let fx = fixture();
    let (core, _) = helping(&fx, "sleep 30").await;
    let mut bus = core.subscribe();
    let parent = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    let arguments = json!({ "prompt": "Read it", "interactive": true, "beside": true });
    let started = ask(&core, parent.id, "spawn_session", arguments).await;
    assert_eq!(started["ok"], true, "{started}");
    let sessions = core.sessions("demo", "one").expect("lists");
    let helper = sessions.into_iter().find(|session| session.interactive);
    let helper = helper.expect("a helper");
    let heard = heard_of(&mut bus, parent.id, |event| {
        matches!(event, AgentEvent::Beside { .. })
    });
    let heard = heard.await;
    assert_eq!(
        heard.event,
        AgentEvent::Beside {
            session_id: helper.id
        }
    );
    for id in [parent.id, helper.id] {
        let kept = core.session_events(id).expect("reads");
        let stored = kept
            .iter()
            .any(|event| matches!(event, AgentEvent::Beside { .. }));
        assert!(!stored, "stored in {id}");
    }
}

/// Whether `done` comes true within `limit`, looked at five times a second.
async fn until(limit: Duration, done: impl Fn() -> bool) -> bool {
    let end = tokio::time::Instant::now() + limit;
    while !done() {
        if tokio::time::Instant::now() >= end {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    true
}

/// The scripted agent for headless sessions, and the installed Claude Code for helpers: a
/// live check of a helper costs only the helper's own turn.
#[derive(Debug, Default)]
struct LiveHelpers {
    headless: FakeBackend,
    claude: ClaudeBackend,
}

impl AgentBackend for LiveHelpers {
    fn start(&self, spec: SessionSpec) -> swarmed_core::Result<AgentHandle> {
        self.headless.start(spec)
    }

    fn interactive(&self) -> Option<PathBuf> {
        self.claude.interactive()
    }

    fn offers_helpers(&self) -> bool {
        true
    }

    fn helper_heard(&self, said: &Value) -> Option<HelperHeard> {
        self.claude.helper_heard(said)
    }

    fn artifact_guidance(&self, wanted: bool) -> Option<&'static str> {
        self.claude.artifact_guidance(wanted)
    }

    fn helper(
        &self,
        spec: &SessionSpec,
        prompt: &str,
        hook: &str,
    ) -> Option<swarmed_core::Result<HelperLaunch>> {
        self.claude.helper(spec, prompt, hook)
    }
}

/// Answers what the helper's Claude Code asks before it starts, the folder's trust, whose
/// first choice is No, once it asks. Its screen draws spaces as cursor moves, so single words
/// are looked for.
async fn trusted(core: &Core, id: i64) {
    for _ in 0..600 {
        // At the size it started at: a new size redraws the question with its first choice.
        let shown = core
            .helper_terminal_open(id, 120, 40)
            .expect("shows")
            .replay;
        if shown.contains("trust") && shown.contains("confirm") {
            tokio::time::sleep(Duration::from_secs(1)).await;
            core.claude_terminal_write(id, "\u{1b}[B").expect("types");
            tokio::time::sleep(Duration::from_secs(1)).await;
            core.claude_terminal_write(id, "\r").expect("types");
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test]
#[ignore = "needs Claude Code signed in and spends a little of its usage; SWARMED_TOOL_SERVER \
            names a built `swarmed`, which answers the helper's hooks and tools"]
async fn a_real_claude_code_helper_reports_through_swarmeds_tools_and_hooks() {
    let fx = fixture();
    let tool_server = std::env::var_os("SWARMED_TOOL_SERVER").expect("a built swarmed");
    let mut core =
        Core::with_backend(fx.paths.clone(), Arc::new(LiveHelpers::default())).expect("opens");
    core.set_tool_server(PathBuf::from(tool_server));
    core.set_stays();
    let core = Arc::new(core);
    core.arrive().expect("arrives");
    core.project_add(&fx.repo, None).await.expect("test setup");
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let mut bus = core.subscribe();
    // In auto mode its one call goes ahead without a question.
    let options = SessionOptions {
        supervision: swarmed_core::agent::Supervision::Auto,
        ..SessionOptions::default()
    };
    let parent = core.session_new("demo", "one", &options).expect("creates");
    let prompt = format!(
        "This is a test. Do only this: call the send_message tool of the swarmed MCP server \
         once, with session_id {} and the text 'helper says hi'. Then stop.",
        parent.id
    );
    let arguments = json!({ "prompt": prompt, "interactive": true, "model": "haiku" });
    let started = ask(&core, parent.id, "spawn_session", arguments).await;
    assert_eq!(started["ok"], true, "{started}");
    let sessions = core.sessions("demo", "one").expect("lists");
    let helper = sessions.into_iter().find(|session| session.interactive);
    let helper = helper.expect("a helper");
    trusted(&core, helper.id).await;
    let reported = || {
        let left = left_by(&core, parent.id, helper.id);
        left.iter().any(|text| text.contains("helper says hi"))
    };
    let shown = || {
        core.helper_terminal_open(helper.id, 120, 40)
            .expect("shows")
    };
    assert!(
        until(Duration::from_secs(180), reported).await,
        "no report came; its screen:\n{}",
        shown().replay
    );
    // Its hooks say its turn ended, and it is not told as a turn without a report.
    let idle = || core.session(helper.id).expect("there").status == SessionStatus::Idle;
    assert!(until(Duration::from_secs(60), idle).await, "its turn ended");
    let told = left_by(&core, parent.id, helper.id);
    assert!(
        told.iter().all(|text| !text.contains("Said by Swarmed")),
        "{told:?}"
    );
    core.peer_close(parent.id, helper.id).expect("closes");
    heard_of(&mut bus, helper.id, |event| {
        matches!(event, AgentEvent::Exited { .. })
    })
    .await;
}
