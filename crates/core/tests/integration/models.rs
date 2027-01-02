//! What a session runs on: the model and effort an agent chooses for a session it starts, and
//! a role's defaults from the user's settings, the supervision it starts in included, whoever
//! starts the session; and the models Claude Code offers each account, which those are checked
//! against. Against the scripted agent.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use swarmed_core::agent::{
    AgentBackend, AgentEvent, AgentHandle, Auth, Effort, FakeBackend, ModelsAsking, ModelsOffered,
    SessionSpec, Supervision,
};
use swarmed_core::{
    AccountChoice, AgentInfo, Attached, CLAUDE, Core, Error, ModelInfo, ModelList, NewTaskOptions,
    PeerSpawn, RoleDefault, Session, SessionEvent, SessionOptions, Settings, UpkeepOutcome, hooks,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::broadcast::Receiver;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

use crate::common::{self, core_with_project, fixture, turn};

/// A core with one task, in a process that stays after a turn as the window does, so that its
/// sessions can start tasks.
async fn core_with_task(fx: &common::Fixture) -> Arc<Core> {
    let mut core = core_with_project(fx).await;
    core.set_stays();
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    Arc::new(core)
}

fn new_session(core: &Core, options: &SessionOptions) -> Session {
    core.session_new("demo", "one", options).expect("creates")
}

/// A session the user started on `model` at `effort`.
fn starter_on(core: &Core, model: &str, effort: Effort) -> Session {
    let options = SessionOptions {
        model: Some(model.to_string()),
        effort: Some(effort),
        ..SessionOptions::default()
    };
    new_session(core, &options)
}

/// A session the user started with `role`, choosing `model` or none.
fn user_session_with(core: &Core, role: &str, model: Option<&str>) -> Session {
    let options = SessionOptions {
        role: Some(role.to_string()),
        model: model.map(String::from),
        ..SessionOptions::default()
    };
    new_session(core, &options)
}

/// The settings' role defaults with only the reviewer's.
fn reviewer_on(model: Option<&str>, effort: Option<Effort>) -> BTreeMap<String, RoleDefault> {
    let chosen = RoleDefault {
        model: model.map(String::from),
        effort,
        supervision: None,
    };
    BTreeMap::from([("reviewer".to_string(), chosen)])
}

/// Keeps `roles` as the role defaults in the user's settings.
fn defaults_kept(core: &Core, roles: BTreeMap<String, RoleDefault>) {
    let mut settings = core.settings().expect("reads");
    settings.role_defaults = roles;
    core.set_settings(&settings).expect("saves");
}

/// Session `from`'s call of `tool` with `arguments`: whether it worked, and what it said.
async fn call(socket: &Path, from: i64, tool: &str, arguments: Value) -> (bool, String) {
    let request = json!({ "session": from, "tool": tool, "arguments": arguments });
    let mut stream = UnixStream::connect(socket).await.expect("connects");
    stream
        .write_all(format!("{request}\n").as_bytes())
        .await
        .expect("writes");
    let mut line = String::new();
    BufReader::new(stream)
        .read_line(&mut line)
        .await
        .expect("reads");
    let reply: Value = serde_json::from_str(&line).expect("json");
    let text = reply["text"].as_str().unwrap_or_default().to_string();
    (reply["ok"] == true, text)
}

/// What session `id`'s agent says it runs on, asked between turns.
async fn runs_on(core: &Core, id: i64) -> String {
    let mut bus = core.subscribe();
    let nothing = Attached::default();
    core.session_message(id, "settings", &nothing, Auth::Subscription)
        .expect("sends");
    let events = turn(&mut bus, id).await;
    let said = events.iter().find_map(|event| match event {
        AgentEvent::Text { text } => Some(text.clone()),
        _ => None,
    });
    said.expect("it answers")
}

/// The one session of task `one` that is not `but`.
fn the_other(core: &Core, but: i64) -> Session {
    let sessions = core.sessions("demo", "one").expect("lists");
    let mut others = sessions.into_iter().filter(|session| session.id != but);
    let other = others.next().expect("there is one");
    assert!(others.next().is_none(), "only one other");
    other
}

#[tokio::test]
async fn an_agent_starts_a_session_on_a_model_and_effort_its_agent_offers() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let parent = starter_on(&core, "opus", Effort::Xhigh);
    let socket = core.serve_session_tools().expect("serves");
    let mut bus = core.subscribe();

    let asked = json!({ "prompt": "Review it.", "model": "fable", "effort": "medium" });
    let (ok, said) = call(&socket, parent.id, "spawn_session", asked).await;
    assert!(ok, "{said}");
    // The starter is told what it runs on, so a mistake shows where it was made.
    assert!(said.contains("on `fable` at medium effort"), "{said}");
    let child = the_other(&core, parent.id);
    assert!(
        said.contains(&format!("Started session {}", child.id)),
        "{said}"
    );
    // Written with the session, before its first message went.
    assert_eq!(
        (child.model.as_deref(), child.effort),
        (Some("fable"), Some(Effort::Medium))
    );
    turn(&mut bus, child.id).await;
    let answer = runs_on(&core, child.id).await;
    assert!(answer.starts_with("model fable, effort medium"), "{answer}");

    // The others see it, beside what the starter runs on.
    let listed = core.peer_sessions(parent.id).expect("lists");
    assert!(
        listed.starts_with("id\tstate\ttask\tworks for\trole\tmodel\teffort\ttitle"),
        "{listed}"
    );
    assert!(listed.contains("\tyou\t-\tfable\tmedium\t"), "{listed}");
    let own = format!("{} (you)\tidle\ttask one\t-\t-\topus\txhigh\t", parent.id);
    assert!(listed.contains(&own), "{listed}");
}

#[tokio::test]
async fn what_the_agent_does_not_offer_is_refused_with_what_it_does() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let parent = starter_on(&core, "opus", Effort::High);
    let socket = core.serve_session_tools().expect("serves");

    let wrong_model = json!({ "prompt": "Review it.", "model": "claude-fable-5-2" });
    let (ok, said) = call(&socket, parent.id, "spawn_session", wrong_model).await;
    assert!(!ok, "{said}");
    assert!(
        said.contains("`claude-fable-5-2` is not a model your agent offers"),
        "{said}"
    );
    assert!(said.contains("opus, sonnet, haiku, fable"), "{said}");

    let wrong_effort = json!({ "prompt": "Review it.", "effort": "ultra" });
    let (ok, said) = call(&socket, parent.id, "spawn_session", wrong_effort).await;
    assert!(!ok, "{said}");
    assert!(said.contains("`ultra` is not an effort"), "{said}");
    assert!(said.contains("low, medium, high, xhigh, max"), "{said}");

    // Nor a task: nothing is made for a call that is refused.
    let task = json!({ "name": "elsewhere", "prompt": "Do it.", "model": "gpt-5.5" });
    let (ok, said) = call(&socket, parent.id, "start_task", task).await;
    assert!(!ok, "{said}");
    assert!(said.contains("`gpt-5.5` is not a model"), "{said}");
    assert!(core.task("demo", "elsewhere").is_err());
    assert_eq!(core.sessions("demo", "one").expect("lists").len(), 1);
}

#[tokio::test]
async fn left_out_a_session_runs_on_its_starter_s_model_and_effort_as_before() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let parent = starter_on(&core, "opus", Effort::Xhigh);
    let child = core
        .peer_spawn(parent.id, "Help me.", None, None)
        .expect("spawns");
    assert_eq!(
        (child.model.as_deref(), child.effort),
        (Some("opus"), Some(Effort::Xhigh))
    );
    // Only one of the two asked for: the other is still the starter's.
    let asked = PeerSpawn {
        prompt: "Help me too.",
        effort: Some("low"),
        ..PeerSpawn::default()
    };
    let child = core.peer_spawn_asked(parent.id, asked).expect("spawns");
    assert_eq!(
        (child.model.as_deref(), child.effort),
        (Some("opus"), Some(Effort::Low))
    );
}

#[tokio::test]
async fn a_role_s_defaults_apply_whoever_starts_the_session_and_a_choice_wins() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    defaults_kept(&core, reviewer_on(Some("fable"), Some(Effort::Medium)));

    // The user, in the window or with `swarmed session run`, choosing nothing.
    let user = user_session_with(&core, "reviewer", None);
    assert_eq!(
        (user.model.as_deref(), user.effort),
        (Some("fable"), Some(Effort::Medium))
    );
    // Choosing a model: theirs wins, and the effort left open is still the role's.
    let chosen = user_session_with(&core, "reviewer", Some("opus"));
    assert_eq!(
        (chosen.model.as_deref(), chosen.effort),
        (Some("opus"), Some(Effort::Medium))
    );

    // An agent, asking for nothing: the role's, not its own.
    let parent = starter_on(&core, "opus", Effort::Xhigh);
    let reviewer = core
        .peer_spawn(parent.id, "Review it.", None, Some("reviewer"))
        .expect("spawns");
    assert_eq!(
        (reviewer.model.as_deref(), reviewer.effort),
        (Some("fable"), Some(Effort::Medium))
    );
    // Asking for a model: its choice wins.
    let asked = PeerSpawn {
        prompt: "Review it again.",
        role: Some("reviewer"),
        model: Some("sonnet"),
        ..PeerSpawn::default()
    };
    let reviewer = core.peer_spawn_asked(parent.id, asked).expect("spawns");
    assert_eq!(
        (reviewer.model.as_deref(), reviewer.effort),
        (Some("sonnet"), Some(Effort::Medium))
    );
    // A role with no defaults starts as before, on the starter's.
    let implementer = core
        .peer_spawn(parent.id, "Build it.", None, Some("implementer"))
        .expect("spawns");
    assert_eq!(
        (implementer.model.as_deref(), implementer.effort),
        (Some("opus"), Some(Effort::Xhigh))
    );

    // A role given later changes nothing it runs on.
    let later = new_session(&core, &SessionOptions::default());
    let later = core
        .session_set_role(later.id, Some("reviewer"))
        .expect("sets");
    assert_eq!((later.model, later.effort), (None, None));
}

#[tokio::test]
async fn a_role_s_model_the_agent_does_not_offer_is_passed_over_and_said() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    // Written by hand, or with an agent of agents.toml that is gone since.
    let file = "[role_defaults.reviewer]\nmodel = \"gpt-5.5\"\neffort = \"low\"\n";
    std::fs::write(core.paths().settings(), file).expect("writes");

    let user = user_session_with(&core, "reviewer", None);
    assert_eq!((user.model, user.effort), (None, Some(Effort::Low)));

    let parent = starter_on(&core, "opus", Effort::Xhigh);
    let socket = core.serve_session_tools().expect("serves");
    let asked = json!({ "prompt": "Review it.", "role": "reviewer" });
    let (ok, said) = call(&socket, parent.id, "spawn_session", asked).await;
    assert!(ok, "{said}");
    // As if the role had none: on the starter's model, and the role's effort.
    assert!(said.contains("on `opus` at low effort"), "{said}");
    assert!(
        said.contains("the reviewer's default model in the user's settings, `gpt-5.5`"),
        "{said}"
    );
    assert!(said.contains("passed over"), "{said}");

    // Kept as it was, it stops no other setting from being saved.
    let mut settings = core.settings().expect("reads");
    settings.editor = "zed".to_string();
    core.set_settings(&settings).expect("saves");
    let kept = core.settings().expect("reads");
    assert_eq!(
        kept.role_defaults,
        reviewer_on(Some("gpt-5.5"), Some(Effort::Low))
    );
}

#[tokio::test]
async fn a_role_default_is_checked_when_it_is_saved() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut settings = core.settings().expect("reads");

    let critic = RoleDefault {
        model: Some("opus".to_string()),
        ..RoleDefault::default()
    };
    settings.role_defaults = BTreeMap::from([("critic".to_string(), critic)]);
    let refused = core.set_settings(&settings);
    assert!(
        matches!(&refused, Err(Error::UnknownRole { name, .. }) if name == "critic"),
        "{refused:?}"
    );

    settings.role_defaults = reviewer_on(Some("gpt-x"), None);
    let refused = core.set_settings(&settings);
    let Err(Error::RoleModelNotOffered {
        role,
        model,
        offered,
    }) = &refused
    else {
        panic!("{refused:?}");
    };
    assert_eq!((role.as_str(), model.as_str()), ("reviewer", "gpt-x"));
    assert!(offered.contains("fable"), "{offered}");
    assert!(core.settings().expect("reads").role_defaults.is_empty());

    // An effort alone, and a model an agent offers, are kept.
    settings.role_defaults = reviewer_on(None, Some(Effort::High));
    core.set_settings(&settings).expect("saves");
    settings.role_defaults = reviewer_on(Some("haiku"), Some(Effort::High));
    core.set_settings(&settings).expect("saves");
    let kept = core.settings().expect("reads").role_defaults;
    assert_eq!(kept, reviewer_on(Some("haiku"), Some(Effort::High)));
}

/// A role default that names only the supervision `role`'s sessions start in.
fn starting_in(role: &str, supervision: &str) -> (String, RoleDefault) {
    let chosen = RoleDefault {
        supervision: Supervision::parse(supervision),
        ..RoleDefault::default()
    };
    (role.to_string(), chosen)
}

#[tokio::test]
async fn a_role_s_supervision_is_saved_read_back_and_applied_whoever_starts_the_session() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    // Without one, the role's own: a reviewer in Auto, a planner in plan mode.
    let reviewer = user_session_with(&core, "reviewer", None);
    assert_eq!(reviewer.supervision, Supervision::Auto);
    let planner = user_session_with(&core, "planner", None);
    assert_eq!(planner.supervision, Supervision::Plan);

    let roles = BTreeMap::from([
        starting_in("reviewer", "plan"),
        starting_in("planner", "auto"),
    ]);
    defaults_kept(&core, roles.clone());
    assert_eq!(core.settings().expect("reads").role_defaults, roles);
    let text = std::fs::read_to_string(core.paths().settings()).expect("reads");
    assert!(
        text.contains("[role_defaults.reviewer]\nsupervision = \"plan\""),
        "{text}"
    );

    // The user, asking for Auto or nothing: the role's default wins, as the role's own does.
    let asked = SessionOptions {
        role: Some("reviewer".to_string()),
        supervision: Supervision::Auto,
        ..SessionOptions::default()
    };
    assert_eq!(new_session(&core, &asked).supervision, Supervision::Plan);
    let planner = user_session_with(&core, "planner", None);
    assert_eq!(planner.supervision, Supervision::Auto);
    // An agent, starting one: the same.
    let parent = starter_on(&core, "opus", Effort::Xhigh);
    let reviewer = core
        .peer_spawn(parent.id, "Review it.", None, Some("reviewer"))
        .expect("spawns");
    assert_eq!(reviewer.supervision, Supervision::Plan);
    // And a role given later.
    let later = new_session(&core, &SessionOptions::default());
    let later = core
        .session_set_role(later.id, Some("planner"))
        .expect("sets");
    assert_eq!(later.supervision, Supervision::Auto);

    // None for a role that changes files, and none other than plan mode or Auto.
    for (role, supervision) in [("implementer", "auto"), ("architect", "ask")] {
        let mut settings = core.settings().expect("reads");
        settings
            .role_defaults
            .extend([starting_in(role, supervision)]);
        let refused = core.set_settings(&settings).expect_err("refused");
        let said = format!("the {role}'s sessions cannot be set to start in `{supervision}`");
        assert!(
            matches!(refused, Error::RoleSupervisionRefused { .. }),
            "{refused:?}"
        );
        assert!(refused.to_string().starts_with(&said), "{refused}");
    }
    assert_eq!(core.settings().expect("reads").role_defaults, roles);
}

#[tokio::test]
async fn a_role_s_supervision_it_cannot_start_in_is_said_kept_and_stops_no_other_setting() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    // Written by hand: one no role starts in, and one for a role that changes files.
    let file = "[role_defaults.reviewer]\nsupervision = \"ask\"\n\
                [role_defaults.implementer]\nsupervision = \"auto\"\n";
    std::fs::write(core.paths().settings(), file).expect("writes");
    let problems = core.config_problems().expect("reads").join("\n");
    assert!(
        problems.contains("`role_defaults.reviewer.supervision` is `ask`"),
        "{problems}"
    );
    assert!(
        problems.contains("`role_defaults.implementer.supervision` is for a role that changes"),
        "{problems}"
    );

    // Not applied: each starts as it would without it.
    let reviewer = user_session_with(&core, "reviewer", None);
    assert_eq!(reviewer.supervision, Supervision::Auto);
    let asked = SessionOptions {
        role: Some("implementer".to_string()),
        supervision: Supervision::Ask,
        ..SessionOptions::default()
    };
    assert_eq!(new_session(&core, &asked).supervision, Supervision::Ask);

    // Kept as it was, it stops no other setting from being saved.
    let mut settings = core.settings().expect("reads");
    settings.editor = "zed".to_string();
    core.set_settings(&settings).expect("saves");
    let kept = core.settings().expect("reads");
    assert_eq!(kept.editor, "zed");
    assert_eq!(
        kept.role_defaults,
        BTreeMap::from([
            starting_in("implementer", "auto"),
            starting_in("reviewer", "ask"),
        ])
    );

    // Nor that role's model, which the window sends with it.
    let mut settings = kept;
    let implementer = settings.role_defaults.get_mut("implementer").expect("kept");
    implementer.model = Some("opus".to_string());
    let chosen = implementer.clone();
    core.set_settings(&settings).expect("saves");
    let kept = core.settings().expect("reads").role_defaults;
    assert_eq!(kept.get("implementer"), Some(&chosen));

    // A new one the role cannot start in is still refused.
    settings
        .role_defaults
        .extend([starting_in("reviewer", "bypass")]);
    let refused = core.set_settings(&settings).expect_err("refused");
    assert!(
        matches!(refused, Error::RoleSupervisionRefused { .. }),
        "{refused:?}"
    );
    let kept = core.settings().expect("reads").role_defaults;
    assert_eq!(
        kept.get("reviewer"),
        Some(&starting_in("reviewer", "ask").1)
    );
}

#[tokio::test]
async fn a_task_an_agent_starts_runs_on_what_it_chose_from_its_first_turn() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let parent = starter_on(&core, "opus", Effort::Xhigh);
    core.session_start(parent.id, Auth::Subscription)
        .expect("starts");
    let socket = core.serve_session_tools().expect("serves");
    let mut bus = core.subscribe();

    let asked = json!({
        "name": "quick", "prompt": "Do it.", "model": "haiku", "effort": "low",
    });
    let (ok, said) = call(&socket, parent.id, "start_task", asked).await;
    assert!(ok, "{said}");
    assert!(said.contains("on `haiku` at low effort"), "{said}");
    let sessions = core.sessions("demo", "quick").expect("lists");
    let first = &sessions[0];
    // Written with the session, before its setup began: a quick setup cannot outrun them.
    assert_eq!(
        (first.model.as_deref(), first.effort),
        (Some("haiku"), Some(Effort::Low))
    );
    turn(&mut bus, first.id).await;
    let answer = runs_on(&core, first.id).await;
    assert!(answer.starts_with("model haiku, effort low"), "{answer}");
}

/// One of Claude Code's models, by its value and name.
fn model(value: &str, name: &str, pinned: bool) -> ModelInfo {
    ModelInfo {
        name: name.to_string(),
        pinned,
        ..ModelInfo::plain(value)
    }
}

/// What Claude Code lists: two aliases, then a pinned version, `claude-fable-5-1` on the main
/// account and `claude-opus-4-8` on any other.
fn listed(on_account: bool) -> ModelList {
    let pinned = if on_account {
        model("claude-opus-4-8", "Opus 4.8", true)
    } else {
        model("claude-fable-5-1", "Fable 5.1", true)
    };
    let models = vec![
        model("opus", "Opus 5.5", false),
        model("fable", "Fable 5.2", false),
        pinned,
    ];
    ModelList {
        default: Some(model("default", "Default (recommended)", false)),
        models,
    }
}

/// Answers which models Claude Code offers, as [`listed`] says, as the Claude Code version
/// `version` holds, unless it is `failing`; and keeps on which account each was asked: a
/// configuration directory, or `None` for Claude Code's own sign-in.
#[derive(Debug, Clone, Default)]
struct Lister {
    asked: Arc<Mutex<Vec<Option<PathBuf>>>>,
    version: Arc<Mutex<String>>,
    failing: Arc<AtomicBool>,
}

impl Lister {
    fn asked(&self) -> Vec<Option<PathBuf>> {
        self.asked.lock().expect("not poisoned").clone()
    }

    /// The accounts it was asked on, once it has been asked `count` times.
    async fn asked_by(&self, count: usize) -> Vec<Option<PathBuf>> {
        until(|| self.asked().len() >= count).await;
        self.asked()
    }

    /// What the scripted agent is given to answer as this does.
    fn answers(&self) -> impl Fn(Option<PathBuf>) -> ModelsAsking + Send + Sync + 'static {
        let lister = self.clone();
        move |account| lister.answer(account)
    }

    fn answer(&self, account: Option<PathBuf>) -> ModelsAsking {
        let list = listed(account.is_some());
        self.asked.lock().expect("not poisoned").push(account);
        let version = self.version.lock().expect("not poisoned").clone();
        let answer = if self.failing.load(Ordering::SeqCst) {
            Err("it did not answer in time".to_string())
        } else {
            Ok(ModelsOffered {
                list,
                version: Some(version),
            })
        };
        Box::pin(async move { answer })
    }
}

/// Waits until `done`, for a few seconds at most.
async fn until(done: impl Fn() -> bool) {
    let mut waited = 0;
    while !done() && waited < 300 {
        tokio::time::sleep(Duration::from_millis(10)).await;
        waited += 1;
    }
}

/// The values of `list`'s models.
fn values(list: &ModelList) -> Vec<&str> {
    list.models
        .iter()
        .map(|model| model.value.as_str())
        .collect()
}

/// Where account `name` keeps its sign-in.
fn dir_of(fx: &common::Fixture, name: &str) -> PathBuf {
    let root = fx.paths.data_dir.parent().expect("has a folder");
    root.join(format!("claude-{name}"))
}

/// A core with the repository, the account `work`, task `one` on the main account and task
/// `w` on `work`, whose Claude Code is asked by `lister`, in a process that stays.
async fn core_with_accounts(fx: &common::Fixture, lister: &Lister) -> Core {
    let mut core = core_with_project(fx).await;
    core.set_stays();
    common::lists(&mut core, lister.answers());
    core.account_add("work", CLAUDE, &dir_of(fx, "work"))
        .expect("adds");
    for (name, account) in [("one", AccountChoice::Main), ("w", AccountChoice::Default)] {
        let account = match account {
            AccountChoice::Default => AccountChoice::Named("work".to_string()),
            other => other,
        };
        let options = NewTaskOptions {
            account,
            ..NewTaskOptions::default()
        };
        core.task_new("demo", name, options, &hooks::discard)
            .await
            .expect("test setup");
    }
    core
}

#[tokio::test]
async fn claude_code_offers_its_four_aliases_until_a_list_is_read_and_when_asking_fails() {
    let fx = fixture();
    let mut core = core_with_project(&fx).await;
    let aliases = ["opus", "sonnet", "haiku", "fable"];
    assert_eq!(values(&core.models_offered(CLAUDE, None)), aliases);
    // Nothing here can ask: it says so, and the aliases stay.
    let refused = core.models_refresh(CLAUDE, None).await;
    assert!(
        matches!(&refused, Err(Error::ModelsUnread(why)) if why.contains("nothing here")),
        "{refused:?}"
    );

    let lister = Lister::default();
    *lister.version.lock().expect("not poisoned") = "2.1.348".to_string();
    common::lists(&mut core, lister.answers());
    let read = core.models_refresh(CLAUDE, None).await.expect("reads");
    assert_eq!(values(&read), ["opus", "fable", "claude-fable-5-1"]);
    let claude = core.agents().into_iter().find(|agent| agent.id == CLAUDE);
    let claude = claude.expect("listed");
    assert_eq!(claude.models, read.models);
    assert_eq!(claude.model_default, read.default);

    // Asking again fails: what was read before stays, and the refusal says why.
    lister.failing.store(true, Ordering::SeqCst);
    let failed = core.models_refresh(CLAUDE, None).await;
    let Err(Error::ModelsUnread(why)) = &failed else {
        panic!("{failed:?}");
    };
    assert_eq!(why, "it did not answer in time");
    assert_eq!(core.models_offered(CLAUDE, None), read);
    // An account that is not there is refused before anything is asked.
    let missing = core.models_refresh(CLAUDE, Some("nope")).await;
    assert!(
        matches!(missing, Err(Error::NoSuchAccount(_))),
        "{missing:?}"
    );
    assert_eq!(lister.asked(), [None, None]);
}

#[tokio::test]
async fn each_account_s_models_are_what_its_sessions_may_be_started_on() {
    let fx = fixture();
    let lister = Lister::default();
    let core = core_with_accounts(&fx, &lister).await;
    core.models_refresh(CLAUDE, None).await.expect("reads");
    core.models_refresh(CLAUDE, Some("work"))
        .await
        .expect("reads");
    assert_eq!(lister.asked(), [None, Some(dir_of(&fx, "work"))]);
    // Every named account's list goes with the agent, for the menus.
    let claude = core.agents().into_iter().find(|agent| agent.id == CLAUDE);
    let work = &claude.expect("listed").account_models["work"];
    assert_eq!(values(work), ["opus", "fable", "claude-opus-4-8"]);

    let core = Arc::new(core);
    let socket = core.serve_session_tools().expect("serves");
    let on_main = starter_on(&core, "opus", Effort::High);
    let options = SessionOptions {
        model: Some("opus".to_string()),
        ..SessionOptions::default()
    };
    let on_work = core.session_new("demo", "w", &options).expect("creates");
    assert_eq!(on_work.account.as_deref(), Some("work"));

    // A pinned version the main account offers, beside a session on it.
    let asked = json!({ "prompt": "Review it.", "model": "claude-fable-5-1" });
    let (ok, said) = call(&socket, on_main.id, "spawn_session", asked.clone()).await;
    assert!(ok, "{said}");
    assert!(said.contains("on `claude-fable-5-1`"), "{said}");
    // Not on the account that does not offer it, which is told what it offers.
    let (ok, said) = call(&socket, on_work.id, "spawn_session", asked).await;
    assert!(!ok, "{said}");
    assert!(
        said.contains("`claude-fable-5-1` is not a model your agent offers"),
        "{said}"
    );
    assert!(said.contains("opus, fable, claude-opus-4-8"), "{said}");
    let asked = json!({ "prompt": "Review it.", "model": "claude-opus-4-8" });
    let (ok, said) = call(&socket, on_work.id, "spawn_session", asked).await;
    assert!(ok, "{said}");

    // A task is checked against the repository's default account, which pays for it.
    core.account_set_default("demo", Some("work"))
        .expect("sets");
    let task = json!({ "name": "elsewhere", "prompt": "Do it.", "model": "claude-fable-5-1" });
    let (ok, said) = call(&socket, on_main.id, "start_task", task).await;
    assert!(!ok, "{said}");
    assert!(said.contains("opus, fable, claude-opus-4-8"), "{said}");
    assert!(core.task("demo", "elsewhere").is_err());
}

#[tokio::test]
async fn a_role_s_default_model_is_passed_over_on_an_account_that_does_not_offer_it() {
    let fx = fixture();
    let lister = Lister::default();
    let core = core_with_accounts(&fx, &lister).await;
    core.models_refresh(CLAUDE, None).await.expect("reads");
    core.models_refresh(CLAUDE, Some("work"))
        .await
        .expect("reads");
    // Saved, since an account offers it.
    defaults_kept(
        &core,
        reviewer_on(Some("claude-fable-5-1"), Some(Effort::Low)),
    );
    let on_main = user_session_with(&core, "reviewer", None);
    assert_eq!(on_main.model.as_deref(), Some("claude-fable-5-1"));
    let options = SessionOptions {
        role: Some("reviewer".to_string()),
        ..SessionOptions::default()
    };
    let on_work = core.session_new("demo", "w", &options).expect("creates");
    assert_eq!((on_work.model, on_work.effort), (None, Some(Effort::Low)));

    // One no account offers is refused, with what they offer.
    let mut settings = core.settings().expect("reads");
    settings.role_defaults = reviewer_on(Some("claude-fable-4"), None);
    let refused = core.set_settings(&settings);
    let Err(Error::RoleModelNotOffered { offered, .. }) = &refused else {
        panic!("{refused:?}");
    };
    assert!(
        offered.starts_with("opus, fable, claude-fable-5-1, claude-opus-4-8"),
        "{offered}"
    );
}

/// The scripted agent, saying it is the Claude Code version `version` held as it started. It is
/// asked for its models as the scripted agent is.
#[derive(Debug, Default)]
struct Versioned {
    agent: FakeBackend,
    version: Arc<Mutex<String>>,
}

impl AgentBackend for Versioned {
    fn start(&self, spec: SessionSpec) -> swarmed_core::Result<AgentHandle> {
        let mut handle = self.agent.start(spec)?;
        let (events, passed) = tokio::sync::mpsc::unbounded_channel();
        let agent = std::mem::replace(&mut handle.events, passed);
        let version = self.version.lock();
        let version = version
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let passing = tokio::spawn(with_version(agent, events, version));
        handle.tasks.push(passing.abort_handle());
        Ok(handle)
    }

    fn models(&self, account: Option<PathBuf>) -> Option<ModelsAsking> {
        self.agent.models(account)
    }
}

/// Passes `agent`'s events on to `events`, its start as Claude Code `version`'s.
async fn with_version(
    mut agent: UnboundedReceiver<AgentEvent>,
    events: UnboundedSender<AgentEvent>,
    version: String,
) {
    while let Some(mut event) = agent.recv().await {
        if let AgentEvent::Init { agent_version, .. } = &mut event {
            *agent_version = Some(version.clone());
        }
        if events.send(event).is_err() {
            return;
        }
    }
}

/// A turn of a new session in task `task`, on the account `choice` comes to, signed in as
/// `auth`, its Claude Code `version`, which its agent says as `said` holds it.
async fn turn_on(
    core: &Core,
    (task, choice): (&str, AccountChoice),
    auth: Auth,
    (said, version): (&Mutex<String>, &str),
) {
    *said.lock().expect("not poisoned") = version.to_string();
    let options = SessionOptions {
        account: choice,
        ..SessionOptions::default()
    };
    let session = core.session_new("demo", task, &options).expect("creates");
    let mut bus = core.subscribe();
    core.session_message(session.id, "hello", &Attached::default(), auth)
        .expect("sends");
    turn(&mut bus, session.id).await;
}

#[tokio::test]
async fn a_new_claude_code_has_its_account_s_models_read_again_once() {
    let fx = fixture();
    let version: Arc<Mutex<String>> = Arc::default();
    let lister = Lister {
        version: Arc::clone(&version),
        ..Lister::default()
    };
    let backend = Versioned {
        agent: FakeBackend::listing(lister.answers()),
        version: Arc::clone(&version),
    };
    let core = Core::with_backend(fx.paths.clone(), Arc::new(backend)).expect("opens");
    core.project_add(&fx.repo, None).await.expect("test setup");
    core.account_add("work", CLAUDE, &dir_of(&fx, "work"))
        .expect("adds");
    for name in ["one", "w"] {
        core.task_new("demo", name, NewTaskOptions::default(), &hooks::discard)
            .await
            .expect("test setup");
    }
    let mut heard = core.subscribe();
    let main = ("one", AccountChoice::Main);

    // No list was read yet: the first session's start asks for one, on its account.
    turn_on(
        &core,
        main.clone(),
        Auth::Subscription,
        (&version, "2.1.348"),
    )
    .await;
    assert_eq!(lister.asked_by(1).await, [None]);
    let read = listed(false);
    until(|| core.models_offered(CLAUDE, None) == read).await;
    assert_eq!(core.models_offered(CLAUDE, None), read);
    // Front ends are told, on no session's stream.
    let mut told = false;
    while let Ok(event) = heard.try_recv() {
        let changed =
            matches!(&event.event, AgentEvent::ConfigChanged { kind } if kind == "models");
        told |= changed && event.session_id == 0;
    }
    assert!(told, "the change is told");

    // The same Claude Code asks nothing again, nor does one on an API key, whatever it is.
    turn_on(
        &core,
        main.clone(),
        Auth::Subscription,
        (&version, "2.1.348"),
    )
    .await;
    let key = Auth::ApiKey("sk-test".to_string()); // gitleaks:allow
    turn_on(&core, main.clone(), key, (&version, "2.1.349")).await;
    // A newer one asks again, once; an account with no list asks on its own directory.
    turn_on(
        &core,
        main.clone(),
        Auth::Subscription,
        (&version, "2.1.349"),
    )
    .await;
    // So it does with automatic updates off: nothing newer than the aliases could be chosen else.
    let updates = |on: bool| {
        let settings = Settings {
            agent_updates: on,
            ..core.settings().expect("reads")
        };
        core.set_settings(&settings).expect("saves");
    };
    updates(false);
    let work = ("w", AccountChoice::Named("work".to_string()));
    turn_on(&core, work, Auth::Subscription, (&version, "2.1.349")).await;
    let asked = lister.asked_by(3).await;
    assert_eq!(asked, [None, None, Some(dir_of(&fx, "work"))]);

    // But a newer one then asks nothing for an account whose models are known.
    let newer = (&*version, "2.1.350");
    turn_on(&core, main.clone(), Auth::Subscription, newer).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(lister.asked().len(), 3);
    updates(true);

    // Asking that fails is not tried again for that version until the next launch.
    lister.failing.store(true, Ordering::SeqCst);
    turn_on(
        &core,
        main.clone(),
        Auth::Subscription,
        (&version, "2.1.350"),
    )
    .await;
    assert_eq!(lister.asked_by(4).await.len(), 4);
    turn_on(&core, main, Auth::Subscription, (&version, "2.1.350")).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(lister.asked().len(), 4);
    assert_eq!(core.models_offered(CLAUDE, None), read);
}

#[tokio::test]
async fn removing_an_account_forgets_its_models_and_only_models_are_kept() {
    let fx = fixture();
    let lister = Lister::default();
    *lister.version.lock().expect("not poisoned") = "2.1.348".to_string();
    let mut core = core_with_project(&fx).await;
    common::lists(&mut core, lister.answers());
    core.account_add("work", CLAUDE, &dir_of(&fx, "work"))
        .expect("adds");
    core.models_refresh(CLAUDE, None).await.expect("reads");
    core.models_refresh(CLAUDE, Some("work"))
        .await
        .expect("reads");

    // What is kept is the list and the version: nothing of the account.
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    let (models, version): (String, String) = db
        .query_row(
            "SELECT models, version FROM claude_models WHERE account = ''",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("kept");
    assert_eq!(version, "2.1.348");
    let models: Value = serde_json::from_str(&models).expect("JSON");
    let keys = |value: &Value| -> Vec<String> {
        let object = value.as_object().expect("an object");
        object.keys().cloned().collect()
    };
    assert_eq!(keys(&models), ["default", "models"]);
    let fields = [
        "description",
        "efforts",
        "name",
        "pinned",
        "resolved",
        "value",
    ];
    assert_eq!(keys(&models["models"][0]), fields);

    core.account_remove("work").expect("removes");
    let left: i64 = db
        .query_row("SELECT COUNT(*) FROM claude_models", [], |row| row.get(0))
        .expect("counts");
    assert_eq!(left, 1);
    // Added again under its name, it starts from the four aliases.
    core.account_add("work", CLAUDE, &dir_of(&fx, "work"))
        .expect("adds");
    let claude = core.agents().into_iter().find(|agent| agent.id == CLAUDE);
    let work = &claude.expect("listed").account_models["work"];
    assert_eq!(values(work), ["opus", "sonnet", "haiku", "fable"]);
}

/// The database of `fx`, to see what is kept and to write what another Swarmed may have.
fn db(fx: &common::Fixture) -> rusqlite::Connection {
    rusqlite::Connection::open(fx.paths.db_file()).expect("opens")
}

/// Puts `models` in place of the text that is kept as the main account's list.
fn rewritten(fx: &common::Fixture, models: &str) {
    let write = "UPDATE claude_models SET models = ?1 WHERE account = ''";
    let changed = db(fx).execute(write, [models]).expect("writes");
    assert_eq!(changed, 1, "there is one to put it in place of");
}

/// What is offered until a list is read.
fn aliases() -> ModelList {
    let aliases = [
        ("opus", "Opus"),
        ("sonnet", "Sonnet"),
        ("haiku", "Haiku"),
        ("fable", "Fable"),
    ];
    ModelList {
        default: None,
        models: aliases
            .map(|(value, name)| model(value, name, false))
            .to_vec(),
    }
}

/// Claude Code, as the agents' menu lists it.
fn claude_in(core: &Core) -> AgentInfo {
    let claude = core.agents().into_iter().find(|agent| agent.id == CLAUDE);
    claude.expect("listed")
}

#[tokio::test]
async fn a_kept_list_that_cannot_be_read_is_none_and_one_with_more_in_it_is_read() {
    let fx = fixture();
    let mut core = core_with_project(&fx).await;
    common::lists(&mut core, Lister::default().answers());
    core.models_refresh(CLAUDE, None).await.expect("reads");
    for unread in [
        "",
        "not json",
        r#"{"models":"opus"}"#,
        r#"{"models":[{"value":"opus"}]}"#,
    ] {
        rewritten(&fx, unread);
        assert_eq!(core.models_offered(CLAUDE, None), aliases(), "{unread}");
        assert_eq!(claude_in(&core).models, aliases().models, "{unread}");
    }
    // As a newer Swarmed may keep it, with what this one knows nothing of.
    let newer = json!({
        "default": { "value": "default", "name": "Default (recommended)", "speed": "fast" },
        "models": [{ "value": "opus", "name": "Opus 6", "speed": "fast" }],
        "regions": ["eu"],
    });
    rewritten(&fx, &newer.to_string());
    let read = ModelList {
        default: Some(model("default", "Default (recommended)", false)),
        models: vec![model("opus", "Opus 6", false)],
    };
    assert_eq!(core.models_offered(CLAUDE, None), read);
}

#[tokio::test]
async fn why_claude_code_s_models_could_not_be_read_is_said_whether_it_is_found_or_not() {
    let fx = fixture();
    let mut core = core_with_project(&fx).await;
    // It is asked without being looked for first, unlike any other agent.
    core.set_tool_dirs(Vec::new());
    let refused = core
        .models_refresh(CLAUDE, None)
        .await
        .expect_err("refused");
    assert_eq!(
        refused.to_string(),
        "Claude Code's models could not be read: nothing here can ask Claude Code"
    );
    assert_eq!(core.models_offered(CLAUDE, None), aliases());

    let lister = Lister::default();
    common::lists(&mut core, lister.answers());
    let read = core.models_refresh(CLAUDE, None).await.expect("reads");
    assert_eq!(read, listed(false));
    lister.failing.store(true, Ordering::SeqCst);
    let refused = core
        .models_refresh(CLAUDE, None)
        .await
        .expect_err("refused");
    assert_eq!(
        refused.to_string(),
        "Claude Code's models could not be read: it did not answer in time"
    );
}

#[tokio::test]
async fn an_account_of_another_agent_has_none_of_claude_code_s_models() {
    let fx = fixture();
    let lister = Lister::default();
    let core = core_with_accounts(&fx, &lister).await;
    // No Swarmed can add one yet, but a newer one on the same data may have.
    let dir = dir_of(&fx, "theirs").display().to_string();
    let theirs = "INSERT INTO accounts (name, agent, dir) VALUES ('theirs', 'codex', ?1)";
    db(&fx).execute(theirs, [dir]).expect("writes");
    let refused = core.models_refresh(CLAUDE, Some("theirs")).await;
    assert_eq!(
        refused.expect_err("refused").to_string(),
        "account `theirs` is for `codex`, not Claude Code"
    );
    assert_eq!(lister.asked(), []);
    let accounts = claude_in(&core).account_models;
    assert_eq!(accounts, BTreeMap::from([("work".to_string(), aliases())]));
}

/// How often front ends were told that the models changed, on no session's stream, since this was
/// last asked of `heard`.
fn told_of_models(heard: &mut Receiver<SessionEvent>) -> usize {
    let told = std::iter::from_fn(|| heard.try_recv().ok());
    let of_models = |event: &SessionEvent| {
        event.session_id == 0
            && matches!(&event.event, AgentEvent::ConfigChanged { kind } if kind == "models")
    };
    told.filter(of_models).count()
}

#[tokio::test]
async fn front_ends_are_told_of_models_read_only_where_they_differ_from_those_kept() {
    let fx = fixture();
    let lister = Lister::default();
    let core = core_with_accounts(&fx, &lister).await;
    let read = async |account, version: &str| {
        *lister.version.lock().expect("not poisoned") = version.to_string();
        let read = core.models_refresh(CLAUDE, account).await;
        read.expect("reads");
    };
    let mut heard = core.subscribe();
    read(None, "2.1.348").await;
    assert_eq!(told_of_models(&mut heard), 1);
    let long_ago = "UPDATE claude_models SET read_at = 7";
    db(&fx).execute(long_ago, []).expect("writes");

    // The same ones from a newer Claude Code: that is kept, so that it is not asked again.
    read(None, "2.1.349").await;
    assert_eq!(told_of_models(&mut heard), 0);
    let kept = "SELECT version, read_at > 7 FROM claude_models WHERE account = ''";
    let kept: (String, bool) = db(&fx)
        .query_row(kept, [], |row| Ok((row.get(0)?, row.get(1)?)))
        .expect("kept");
    assert_eq!(kept, ("2.1.349".to_string(), true));

    // Other ones, and another account's first.
    rewritten(&fx, r#"{"models":[]}"#);
    read(None, "2.1.349").await;
    assert_eq!(told_of_models(&mut heard), 1);
    read(Some("work"), "2.1.349").await;
    assert_eq!(told_of_models(&mut heard), 1);
}

/// A core with the repository and task `one`, whose Claude Code says as it starts that it is the
/// version `version` holds.
async fn core_with_version(fx: &common::Fixture, version: &Arc<Mutex<String>>) -> Core {
    let backend = Versioned {
        version: Arc::clone(version),
        ..Versioned::default()
    };
    let core = Core::with_backend(fx.paths.clone(), Arc::new(backend)).expect("opens");
    core.project_add(&fx.repo, None).await.expect("test setup");
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    core
}

#[tokio::test]
async fn a_session_on_the_inherited_environment_has_no_models_read() {
    let fx = fixture();
    let version: Arc<Mutex<String>> = Arc::default();
    let mut core = core_with_version(&fx, &version).await;
    let lister = Lister::default();
    let backend = Versioned {
        agent: FakeBackend::listing(lister.answers()),
        version: Arc::clone(&version),
    };
    core.add_agent(claude_in(&core), Arc::new(backend));
    // What it is offered is not an account's: nobody knows which sign-in it runs on.
    let main = ("one", AccountChoice::Main);
    let newer = (&*version, "2.1.348");
    turn_on(&core, main.clone(), Auth::Inherit, newer).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(lister.asked(), []);
    // The same start on the subscription has them read.
    turn_on(&core, main, Auth::Subscription, newer).await;
    assert_eq!(lister.asked_by(1).await, [None]);
}

/// What the agents offer on every account, as it is said of a role's model that none of them does.
fn every_model(core: &Core) -> String {
    let mut settings = core.settings().expect("reads");
    settings.role_defaults = reviewer_on(Some("nobody-s"), None);
    match core.set_settings(&settings) {
        Err(Error::RoleModelNotOffered { offered, .. }) => offered,
        other => panic!("{other:?}"),
    }
}

/// Has the agent `goose`, which the user added by hand, offer `models`, and sets Codex up to offer
/// `codex`.
fn beside_claude_code(core: &Core, models: &[&str], codex: &[&str]) {
    let entry = format!("[goose]\ncommand = \"goose\"\nmodels = {models:?}\n");
    std::fs::write(core.paths().agents_config(), entry).expect("writes");
    let codex = codex.iter().copied().map(String::from).collect();
    core.agent_configure("codex", Some(codex)).expect("sets up");
}

#[tokio::test]
async fn every_model_offered_is_said_once_claude_code_s_first_account_by_account() {
    let fx = fixture();
    let lister = Lister::default();
    let mut core = core_with_accounts(&fx, &lister).await;
    // Whether their programs are here or not.
    core.set_tool_dirs(Vec::new());
    core.account_add("home", CLAUDE, &dir_of(&fx, "home"))
        .expect("adds");
    beside_claude_code(&core, &["own", "gpt-b", "opus"], &["gpt-a", "gpt-b"]);
    assert_eq!(
        every_model(&core),
        "opus, sonnet, haiku, fable, gpt-a, gpt-b, own"
    );
    core.models_refresh(CLAUDE, None).await.expect("reads");
    core.models_refresh(CLAUDE, Some("work"))
        .await
        .expect("reads");
    // The main account's, then each other's by its name, the aliases where none were read; then the
    // other agents' by their ids.
    assert_eq!(
        every_model(&core),
        "opus, fable, claude-fable-5-1, sonnet, haiku, claude-opus-4-8, gpt-a, gpt-b, own"
    );
}

#[tokio::test]
async fn an_agent_is_listed_with_its_models_its_default_and_those_of_its_accounts() {
    let fx = fixture();
    let lister = Lister::default();
    let mut core = core_with_accounts(&fx, &lister).await;
    let tools = fx.paths.data_dir.join("tools");
    std::fs::create_dir_all(&tools).expect("test setup");
    for program in ["codex-acp", "cursor-agent", "goose"] {
        common::executable(&tools.join(program), "#!/bin/sh\nexit 1\n");
    }
    core.set_tool_dirs(vec![tools]);
    beside_claude_code(&core, &["own", "gpt-b"], &["gpt-a", "gpt-b"]);
    let cursor = ["auto", "gpt-b"].map(String::from).to_vec();
    core.agent_configure("cursor", Some(cursor))
        .expect("sets up");
    core.models_refresh(CLAUDE, None).await.expect("reads");

    let plain = |names: &[&str]| -> Vec<ModelInfo> {
        names.iter().copied().map(ModelInfo::plain).collect()
    };
    let of_work = |list| BTreeMap::from([("work".to_string(), list)]);
    let ModelList { default, models } = listed(false);
    let none = BTreeMap::new;
    let expected = [
        (
            CLAUDE,
            models.clone(),
            default.clone(),
            of_work(aliases()),
            None,
        ),
        ("codex", plain(&["gpt-a", "gpt-b"]), None, none(), None),
        (
            "cursor",
            plain(&["auto", "gpt-b"]),
            None,
            none(),
            Some("auto"),
        ),
        ("goose", plain(&["own", "gpt-b"]), None, none(), None),
    ];
    let agents = core.agents();
    let listed_as = agents.iter().map(|agent| {
        (
            agent.id.as_str(),
            agent.models.clone(),
            agent.model_default.clone(),
            agent.account_models.clone(),
            agent.default_model.as_deref(),
        )
    });
    assert_eq!(listed_as.collect::<Vec<_>>(), expected);

    // The account's own, with its default, once they are read; the main account's stay.
    core.models_refresh(CLAUDE, Some("work"))
        .await
        .expect("reads");
    let claude = claude_in(&core);
    assert_eq!(claude.account_models, of_work(listed(true)));
    assert_eq!((claude.models, claude.model_default), (models, default));
}

/// Nothing asks the Claude Code of the machine the tests run on, where the scripted agent runs in
/// its place without saying what it offers. What shows it is the reason the look failed for, that
/// nobody here can be asked, and that no list is kept. `started` shows less: nothing ran the
/// program in the folder the core looks in. The real backend looks on the shell's `PATH` and in
/// the usual folders instead, and would not come by it.
#[tokio::test]
async fn nothing_starts_claude_code_where_the_scripted_agent_stands_in_for_it() {
    let fx = fixture();
    let tools = fx.paths.data_dir.join("tools");
    std::fs::create_dir_all(&tools).expect("test setup");
    let started = tools.join("started");
    let logs = format!("#!/bin/sh\necho \"$*\" >>'{}'\n", started.display());
    common::executable(&tools.join("claude"), &logs);
    let nothing_ran = |fx: &common::Fixture| {
        let kept = "SELECT COUNT(*) FROM claude_models";
        let kept: i64 = db(fx)
            .query_row(kept, [], |row| row.get(0))
            .expect("counts");
        assert!(!started.exists());
        assert_eq!(kept, 0);
    };
    let only_there = |core: &mut Core| {
        core.set_tool_dirs(vec![tools.clone()]);
        core.set_updates_variables(|_| None);
    };

    let mut core = core_with_project(&fx).await;
    only_there(&mut core);
    core.arrive().expect("keeps house");
    let by_hand = core.models_refresh(CLAUDE, None).await;
    assert!(by_hand.is_err(), "{by_hand:?}");
    nothing_ran(&fx);
    core.agents_upkeep_due().await.expect("looks");
    let setups = core.agent_setups().expect("reads");
    let claude = setups.into_iter().find(|setup| setup.id == CLAUDE);
    let claude = claude.expect("a known agent");
    assert_eq!(claude.installed, Some(tools.join("claude")));
    let outcome = claude.upkeep.models.expect("looked at").outcome;
    assert!(
        matches!(&outcome, UpkeepOutcome::Failed { reason, .. }
            if reason == "Claude Code's models could not be read: nothing here can ask Claude Code"),
        "{outcome:?}"
    );
    nothing_ran(&fx);
    drop(core);

    // Nor does a session on the subscription, whose start says a version that no list is kept of.
    let version: Arc<Mutex<String>> = Arc::default();
    let other = fixture();
    let mut core = core_with_version(&other, &version).await;
    only_there(&mut core);
    let main = ("one", AccountChoice::Main);
    turn_on(&core, main, Auth::Subscription, (&version, "2.1.348")).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    nothing_ran(&other);
}
