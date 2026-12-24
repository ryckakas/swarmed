//! Skills from every agent and from Swarmed itself, offered to the sessions that lack them.

use std::path::Path;
use std::sync::Arc;

use swarmed_core::agent::{AgentEvent, Auth};
use swarmed_core::{
    AccountChoice, CommandKind, Core, Error, NewTaskOptions, PeerSpawn, PeerTask, Session,
    SessionOptions, SlashCommand, hooks,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

use crate::common::{self, AskedNamer, core_with_project, fixture, turn};

/// Writes a skill called `name` into `folder`, the way an agent keeps one.
fn skill(folder: &Path, name: &str, description: &str) {
    let own = folder.join(name);
    std::fs::create_dir_all(&own).expect("dir");
    let text = format!("---\nname: {name}\ndescription: {description}\n---\n\nSteps for {name}.\n");
    std::fs::write(own.join("SKILL.md"), text).expect("writes");
}

/// A core whose agents have skills: Claude Code two, Codex two, one of them by the same name,
/// and one more in the folder Codex shares with other agents.
async fn core_with_skills(fx: &common::Fixture) -> Core {
    let root = fx.paths.claude_config.parent().expect("a folder");
    skill(&root.join(".claude/skills"), "review", "Review a change.");
    skill(&root.join(".claude/skills"), "both-have", "Claude's copy.");
    skill(
        &root.join("skills"),
        "deploy",
        "Ship it. Use when the user says deploy.",
    );
    skill(&root.join("skills"), "both-have", "Codex's copy.");
    skill(
        &root.join(".agents/skills"),
        "triage",
        "Sort incoming bugs.",
    );
    let mut core = core_with_project(fx).await;
    core.set_tool_server("/usr/local/bin/swarmed".into());
    core
}

/// The core's answer to a session's tool server asking for the skill `name`.
async fn asked(socket: std::path::PathBuf, session: i64, name: &str) -> serde_json::Value {
    let request = serde_json::json!({
        "session": session, "tool": "use_skill", "arguments": { "name": name },
    });
    let mut stream = UnixStream::connect(&socket).await.expect("connects");
    let line = format!("{request}\n");
    stream.write_all(line.as_bytes()).await.expect("writes");
    let mut answer = String::new();
    let mut reader = BufReader::new(stream);
    reader.read_line(&mut answer).await.expect("reads");
    serde_json::from_str(&answer).expect("json")
}

fn names(skills: &[swarmed_core::Skill]) -> Vec<&str> {
    skills.iter().map(|skill| skill.name.as_str()).collect()
}

#[tokio::test]
async fn each_agent_is_offered_the_skills_it_does_not_have_by_itself() {
    let fx = fixture();
    let core = core_with_skills(&fx).await;
    core.skill_save(
        "house-style",
        "  How we   write commit messages. ",
        "Use the imperative.",
    )
    .expect("saves");

    let all = core.skills();
    let listed: Vec<String> = all
        .iter()
        .map(|s| format!("{}/{}", s.origin, s.name))
        .collect();
    assert_eq!(
        listed,
        [
            "swarmed/house-style",
            "claude/both-have",
            "claude/review",
            "codex/both-have",
            "codex/deploy",
            "agents/triage",
        ]
    );
    assert_eq!(all[0].description, "How we write commit messages.");
    assert_eq!(
        core.skill_body("house-style").expect("reads"),
        "Use the imperative."
    );

    // Claude Code lacks Codex's and the shared folder's; what both have it has already.
    assert_eq!(
        names(&core.skills_offered("claude", None)),
        ["house-style", "deploy", "triage"]
    );
    // Codex reads the shared folder itself, and lacks Claude Code's.
    assert_eq!(
        names(&core.skills_offered("codex", None)),
        ["house-style", "review"]
    );
    // An agent with none of its own gets each name once.
    assert_eq!(
        names(&core.skills_offered("opencode", None)),
        ["house-style", "both-have", "review", "deploy"]
    );

    // A skill kept back is offered to nobody else, and still listed.
    core.skill_share("codex", "deploy", false).expect("saves");
    assert_eq!(
        names(&core.skills_offered("claude", None)),
        ["house-style", "triage"]
    );
    let deploy = core.skills().into_iter().find(|s| s.name == "deploy");
    assert!(!deploy.expect("listed").shared);
    core.skill_share("codex", "deploy", true).expect("saves");
    assert_eq!(core.skills_offered("claude", None).len(), 3);

    core.skill_remove("house-style").expect("removes");
    assert_eq!(names(&core.skills_offered("codex", None)), ["review"]);
    assert!(matches!(
        core.skill_save("Bad Name", "d", "b"),
        Err(Error::InvalidName(_))
    ));
    assert!(matches!(
        core.skill_save("empty", "d", "  "),
        Err(Error::Skill(_))
    ));
}

#[tokio::test]
async fn plugins_and_the_repository_bring_skills_for_the_agents_that_would_not_read_them() {
    let fx = fixture();
    let root = fx.paths.claude_config.parent().expect("a folder");
    // Two plugins installed in Claude Code: one for the user, one for a single project.
    let design = root.join("cache/design/1.0.0");
    let local = root.join("cache/local/1.0.0");
    skill(&design.join("skills"), "mock-up", "Draw a screen.");
    skill(&local.join("skills"), "secret", "Only for one project.");
    let installed = serde_json::json!({ "version": 2, "plugins": {
        "design@official": [{ "scope": "user", "installPath": design }],
        "local@official": [{ "scope": "project", "installPath": local }],
    }});
    let plugins = root.join(".claude/plugins");
    std::fs::create_dir_all(&plugins).expect("dir");
    std::fs::write(
        plugins.join("installed_plugins.json"),
        installed.to_string(),
    )
    .expect("writes");
    let core = core_with_project(&fx).await;

    let listed: Vec<String> = core
        .skills()
        .iter()
        .map(|s| format!("{}/{}", s.origin, s.name))
        .collect();
    assert_eq!(listed, ["plugins/design:mock-up"]);
    // Claude Code reads its plugins itself; the others are offered what they bring.
    assert_eq!(names(&core.skills_offered("claude", None)), [""; 0]);
    assert_eq!(
        names(&core.skills_offered("codex", None)),
        ["design:mock-up"]
    );

    // A repository's own skills go with the task whose worktree holds them.
    let worktree = root.join("worktree");
    skill(
        &worktree.join(".claude/skills"),
        "release",
        "Cut a release.",
    );
    skill(&worktree.join(".agents/skills"), "lint", "Run the linters.");
    assert_eq!(
        names(&core.skills_offered("codex", Some(&worktree))),
        ["design:mock-up", "release"]
    );
    assert_eq!(
        names(&core.skills_offered("claude", Some(&worktree))),
        ["lint"]
    );
    // They are not part of the list for the settings, which is about no task in particular.
    assert_eq!(core.skills().len(), 1);
}

#[tokio::test]
async fn grok_build_is_offered_none_it_reads_itself_and_its_own_go_to_the_others() {
    let fx = fixture();
    let core = core_with_skills(&fx).await;
    let root = fx.paths.claude_config.parent().expect("a folder");
    let grok = fx.paths.grok_config.parent().expect("a folder");
    skill(&grok.join("skills"), "explain", "Explain some code.");
    let design = root.join("cache/design/1.0.0");
    skill(&design.join("skills"), "mock-up", "Draw a screen.");
    let installed = serde_json::json!({ "version": 2, "plugins": {
        "design@official": [{ "scope": "user", "installPath": design }],
    }});
    let plugins = root.join(".claude/plugins");
    std::fs::create_dir_all(&plugins).expect("dir");
    std::fs::write(
        plugins.join("installed_plugins.json"),
        installed.to_string(),
    )
    .expect("writes");
    let worktree = root.join("worktree");
    skill(
        &worktree.join(".claude/skills"),
        "release",
        "Cut a release.",
    );
    skill(&worktree.join(".agents/skills"), "lint", "Run the linters.");

    let listed: Vec<String> = core
        .skills()
        .iter()
        .map(|s| format!("{}/{}", s.origin, s.name))
        .collect();
    assert!(listed.contains(&"grok/explain".to_string()), "{listed:?}");
    // It reads Claude Code's, its plugins', the shared folder's and the repository's itself:
    // only Codex's is left to offer it.
    assert_eq!(
        names(&core.skills_offered("grok", Some(&worktree))),
        ["deploy"]
    );
    // Its own are offered to the others.
    assert_eq!(
        names(&core.skills_offered("claude", None)),
        ["deploy", "explain", "triage"]
    );
    assert_eq!(
        names(&core.skills_offered("codex", None)),
        ["review", "explain", "design:mock-up"]
    );
}

#[tokio::test]
async fn cursor_is_offered_none_it_reads_itself_and_its_own_go_to_the_others() {
    let fx = fixture();
    let core = core_with_skills(&fx).await;
    let root = fx.paths.claude_config.parent().expect("a folder");
    let cursor = fx.paths.cursor_mcp.parent().expect("a folder");
    skill(&cursor.join("skills"), "explain", "Explain some code.");
    let grok = fx.paths.grok_config.parent().expect("a folder");
    skill(&grok.join("skills"), "summarize", "Sum up a change.");
    let design = root.join("cache/design/1.0.0");
    skill(&design.join("skills"), "mock-up", "Draw a screen.");
    let installed = serde_json::json!({ "version": 2, "plugins": {
        "design@official": [{ "scope": "user", "installPath": design }],
    }});
    let plugins = root.join(".claude/plugins");
    std::fs::create_dir_all(&plugins).expect("dir");
    std::fs::write(
        plugins.join("installed_plugins.json"),
        installed.to_string(),
    )
    .expect("writes");
    let worktree = root.join("worktree");
    skill(
        &worktree.join(".claude/skills"),
        "release",
        "Cut a release.",
    );
    skill(&worktree.join(".agents/skills"), "lint", "Run the linters.");

    let listed: Vec<String> = core
        .skills()
        .iter()
        .map(|s| format!("{}/{}", s.origin, s.name))
        .collect();
    assert!(listed.contains(&"cursor/explain".to_string()), "{listed:?}");
    // It reads Claude Code's, Codex's, Grok Build's, the shared folder's and the repository's
    // itself: only the plugins' are left to offer it.
    assert_eq!(
        names(&core.skills_offered("cursor", Some(&worktree))),
        ["design:mock-up"]
    );
    // Its own are offered to the others.
    assert_eq!(
        names(&core.skills_offered("claude", None)),
        ["deploy", "summarize", "explain", "triage"]
    );
    assert_eq!(
        names(&core.skills_offered("codex", None)),
        ["review", "summarize", "explain", "design:mock-up"]
    );
}

#[tokio::test]
async fn a_session_is_told_of_its_skills_and_handed_one_when_it_asks() {
    let fx = fixture();
    let core = Arc::new(core_with_skills(&fx).await);
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let mut bus = core.subscribe();
    let session = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    core.session_send(session.id, "instructions")
        .expect("sends");
    let told = turn(&mut bus, session.id).await;
    let said = told.iter().find_map(|event| match event {
        AgentEvent::Text { text } => Some(text.as_str()),
        _ => None,
    });
    let said = said.expect("the agent says what it was told");
    assert!(said.contains("# Skills from Swarmed"), "{said}");
    assert!(
        said.contains("- `deploy`: Ship it. Use when the user says deploy."),
        "{said}"
    );
    assert!(said.contains("- `triage`: Sort incoming bugs."), "{said}");
    // Its own are not named again.
    assert!(!said.contains("`review`"), "{said}");

    // Asked for over the tool server's socket, as the agent's tool call arrives.
    let socket = core.serve_session_tools().expect("serves");
    let ask = |name: &'static str| asked(socket.clone(), session.id, name);
    let handed = ask("deploy").await;
    assert_eq!(handed["ok"], true, "{handed}");
    let text = handed["text"].as_str().expect("text");
    assert!(text.starts_with("Steps for deploy."), "{text}");
    assert!(text.contains("skills/deploy"), "{text}");
    // One the agent has itself, or that does not exist, is not handed over from here.
    assert_eq!(ask("review").await["ok"], false);
    assert_eq!(ask("nope").await["ok"], false);
}

/// A core whose agents have skills, one of Claude Code's kept for the user, with a session.
async fn starting_core(fx: &common::Fixture) -> (Arc<Core>, Session) {
    let core = Arc::new(core_with_skills(fx).await);
    let root = fx.paths.claude_config.parent().expect("a folder");
    let kept = root.join(".claude/skills/wayfinder");
    std::fs::create_dir_all(&kept).expect("dir");
    let text =
        "---\nname: wayfinder\ndescription: Map it.\ndisable-model-invocation: true\n---\n\nMap.\n";
    std::fs::write(kept.join("SKILL.md"), text).expect("writes");
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let session = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    (core, session)
}

/// What a turn's message was recorded as, and what the agent answered, which is what it was
/// sent.
fn recorded_and_got(events: &[AgentEvent]) -> (String, String) {
    let recorded = events.iter().find_map(|event| match event {
        AgentEvent::UserMessage { text, .. } => Some(text.clone()),
        _ => None,
    });
    let got = events.iter().find_map(|event| match event {
        AgentEvent::Text { text } => Some(text.clone()),
        _ => None,
    });
    (recorded.expect("a message"), got.expect("an answer"))
}

/// A session asked for on `skill`.
fn on_skill(skill: &str) -> PeerSpawn<'_> {
    PeerSpawn {
        prompt: "to staging",
        skill: Some(skill),
        ..PeerSpawn::default()
    }
}

#[tokio::test]
async fn an_agent_starts_a_session_or_a_task_on_a_skill() {
    let fx = fixture();
    let (core, from) = starting_core(&fx).await;
    let mut bus = core.subscribe();

    // The call leads the message, which is what makes it one.
    let child = core
        .peer_spawn_asked(from.id, on_skill("deploy"))
        .expect("spawns");
    let (recorded, got) = recorded_and_got(&turn(&mut bus, child.id).await);
    assert!(
        recorded.starts_with("/deploy to staging\n\n(You were started by session"),
        "{recorded}"
    );
    assert!(got.contains("The user calls the skill `deploy`"), "{got}");
    assert!(got.contains("Steps for deploy."), "{got}");
    // One of Claude Code's own goes as it is, for Claude Code to start; a slash is no matter.
    let child = core
        .peer_spawn_asked(from.id, on_skill(" /review "))
        .expect("spawns");
    let (recorded, got) = recorded_and_got(&turn(&mut bus, child.id).await);
    assert!(recorded.starts_with("/review to staging\n\n"), "{recorded}");
    assert!(got.contains("/review to staging"), "{got}");
    assert!(!got.contains("The user calls the skill"), "{got}");

    // A task's message says first who wrote it, and its agent is told the call alone.
    let asked = PeerTask {
        name: "ship",
        prompt: "to staging",
        skill: Some("deploy"),
        ..PeerTask::default()
    };
    let started = core.peer_start_task(from.id, asked).await.expect("starts");
    assert_eq!(started.session.title, "/deploy to staging");
    let (recorded, got) = recorded_and_got(&turn(&mut bus, started.session.id).await);
    let mark = format!("Message from session {} (\"", from.id);
    assert!(recorded.starts_with(&mark), "{recorded}");
    assert!(
        recorded.contains("\n\n/deploy to staging\n\n"),
        "{recorded}"
    );
    assert!(got.contains("The user calls the skill `deploy`"), "{got}");
    assert!(got.contains("started this task for that work"), "{got}");
}

#[tokio::test]
async fn a_skill_nobody_has_or_the_user_keeps_starts_no_session() {
    let fx = fixture();
    let (core, from) = starting_core(&fx).await;
    let mut bus = core.subscribe();
    let refusal = |skill: &str| match core.peer_spawn_asked(from.id, on_skill(skill)) {
        Err(Error::Skill(reason)) => reason,
        other => panic!("{skill}: {other:?}"),
    };
    // Neither a slip nor a command of Claude Code's, which would do something else.
    core.session_start(from.id, Auth::Subscription)
        .expect("starts");
    core.session_send(from.id, "hello").expect("sends");
    turn(&mut bus, from.id).await;
    for none in ["nope", "context", "deploy it"] {
        assert!(refusal(none).contains("there is no skill"), "{none}");
    }

    // The user's own: not from an agent's idea, nor from a mention that is no call.
    assert!(refusal("wayfinder").contains("/wayfinder"));
    core.session_send(from.id, "what does `/wayfinder` do?")
        .expect("sends");
    turn(&mut bus, from.id).await;
    assert!(refusal("wayfinder").contains("the user's to start"));
    let asked = PeerTask {
        name: "map",
        prompt: "ticket 5",
        skill: Some("wayfinder"),
        ..PeerTask::default()
    };
    let refused = core.peer_start_task(from.id, asked).await;
    assert!(matches!(refused, Err(Error::Skill(_))), "{refused:?}");
    let sessions = core.sessions("demo", "one").expect("lists");
    assert_eq!(sessions.len(), 1, "a refusal leaves nothing behind");
    assert!(core.task("demo", "map").is_err(), "nor a task");

    // Nor by a prompt that begins with the call, which would start it all the same. What only
    // looks like a call, or mentions one further on, is the prompt it is.
    let prompted = |prompt: &str| core.peer_spawn(from.id, prompt, None, None);
    let refused = prompted("/wayfinder ticket 5");
    assert!(matches!(refused, Err(Error::Skill(_))), "{refused:?}");
    for text in ["/nope at all", "/tmp/notes.txt says it", "/review it"] {
        let child = prompted(text).expect("spawns");
        turn(&mut bus, child.id).await;
    }

    // Once they called it here, it goes on to the sessions this one starts.
    core.session_send(from.id, "/wayfinder plan the app")
        .expect("sends");
    turn(&mut bus, from.id).await;
    let child = core
        .peer_spawn_asked(from.id, on_skill("wayfinder"))
        .expect("spawns");
    let (recorded, _) = recorded_and_got(&turn(&mut bus, child.id).await);
    assert!(recorded.starts_with("/wayfinder to staging"), "{recorded}");
    let child = prompted("/wayfinder ticket 5").expect("spawns");
    turn(&mut bus, child.id).await;

    // A call taken back by a rewind no longer counts: it was the third message.
    core.session_rewind(from.id, 2, false)
        .await
        .expect("rewinds");
    assert!(refusal("wayfinder").contains("the user's to start"));
}

#[tokio::test]
async fn a_skill_only_the_agent_knows_of_goes_once_it_was_called() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let mut bus = core.subscribe();
    let from = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    core.session_start(from.id, Auth::Subscription)
        .expect("starts");
    core.session_send(from.id, "hello").expect("sends");
    turn(&mut bus, from.id).await;

    // The agent lists `review`, and no file says whose it is to start.
    let refused = core.peer_spawn_asked(from.id, on_skill("review"));
    assert!(
        matches!(&refused, Err(Error::Skill(reason)) if reason.contains("cannot tell")),
        "{refused:?}"
    );
    core.session_send(from.id, "/review this").expect("sends");
    turn(&mut bus, from.id).await;
    let child = core
        .peer_spawn_asked(from.id, on_skill("review"))
        .expect("spawns");
    let (recorded, _) = recorded_and_got(&turn(&mut bus, child.id).await);
    assert!(recorded.starts_with("/review to staging"), "{recorded}");
}

/// The names of the commands that are sent to the agent as messages, which skills are.
fn sent_on(commands: &[SlashCommand]) -> Vec<&str> {
    let sent = commands
        .iter()
        .filter(|command| command.kind == CommandKind::Prompt);
    sent.map(|command| command.name.as_str()).collect()
}

#[tokio::test]
async fn a_skill_called_by_name_is_listed_and_sent_with_what_it_says() {
    let fx = fixture();
    let core = core_with_skills(&fx).await;
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let mut bus = core.subscribe();
    let session = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");

    // Before its agent has said what commands it has, the menu holds the skills it is offered.
    let offered = core.slash_commands(Some(session.id)).expect("lists");
    assert_eq!(sent_on(&offered), ["deploy", "triage"]);

    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    core.session_send(session.id, "/deploy to staging")
        .expect("sends");
    let events = turn(&mut bus, session.id).await;
    // What is recorded is what was typed; what the agent got is the skill and the request.
    assert!(events.contains(&AgentEvent::UserMessage {
        text: "/deploy to staging".to_string(),
        remote: false,
        outside: false,
        at_reset: false,
        after_error: false,
        from_session: None,
        scheduled: None,
        watched: None,
        pull_fix: None,
    }));
    let got = events.iter().find_map(|event| match event {
        AgentEvent::Text { text } => Some(text.as_str()),
        _ => None,
    });
    let got = got.expect("the agent answers with what it was sent");
    assert!(got.contains("The user calls the skill `deploy`"), "{got}");
    assert!(got.contains("Steps for deploy."), "{got}");
    assert!(got.contains("to staging"), "{got}");
    assert!(!got.contains("description:"), "{got}");

    // The agent's own commands come first once it has reported them, each name once.
    let listed = core.slash_commands(Some(session.id)).expect("lists");
    assert_eq!(listed[0].name, "context");
    assert_eq!(sent_on(&listed), ["review", "deploy", "triage"]);

    // One of its own skills, an unknown name, or a slash in the middle goes as it was typed.
    for plain in ["/review this", "/nope", "see /deploy"] {
        core.session_send(session.id, plain).expect("sends");
        let events = turn(&mut bus, session.id).await;
        let got = events.iter().find_map(|event| match event {
            AgentEvent::Text { text } => Some(text.as_str()),
            _ => None,
        });
        assert!(
            !got.unwrap_or_default().contains("The user calls the skill"),
            "{plain}"
        );
    }
}

#[tokio::test]
async fn a_skill_call_is_named_with_its_description_only_when_one_skill_answers_to_it() {
    let fx = fixture();
    let mut core = core_with_skills(&fx).await;
    let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
    let last_asked = || asked.lock().expect("not poisoned").pop().expect("asked");
    core.set_namer(Arc::new(AskedNamer {
        answer: "A title",
        asked: Arc::clone(&asked),
    }));
    let task_named =
        |prompt: &'static str| core.task_name_for("demo", prompt, None, &AccountChoice::Default);

    // A new task's agent is known, here Claude Code: it takes its own `both-have`, not
    // Codex's, which says something else.
    task_named("/both-have 1").await.expect("asks");
    assert!(last_asked().contains("skill `both-have`, which is for: Claude's copy."));
    // One skill of that name anywhere: it is the one.
    task_named("/triage 2").await.expect("asks");
    assert!(last_asked().contains("skill `triage`, which is for: Sort incoming bugs."));
    // A name Claude Code has a command of its own by may run that instead.
    task_named("/review 3").await.expect("asks");
    assert!(last_asked().starts_with("The user calls the command `review`."));

    // A session's agent is known: Claude Code takes its own `both-have`.
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("creates");
    let mut bus = core.subscribe();
    let session = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    core.session_send(session.id, "/both-have 4")
        .expect("sends");
    turn(&mut bus, session.id).await;
    let named = |asked: &std::sync::Mutex<Vec<String>>| {
        asked
            .lock()
            .expect("not poisoned")
            .iter()
            .any(|request| request.contains("skill `both-have`, which is for: Claude's copy."))
    };
    // Named off the turn, so asked by now or very soon after.
    let mut waited = 0;
    while !named(&asked) && waited < 100 {
        waited += 1;
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(named(&asked), "{:?}", asked.lock().expect("not poisoned"));
}
