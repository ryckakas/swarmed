//! How an agent is asked for a short text: a title, a commit message, a pull request's text, a
//! guided reading, a side question. Claude Code, for which a stand-in answers here, is given what
//! the text is about and nothing round it, on the account it is for. Any other agent is asked in
//! a conversation of its own, whose every word is written out here, with the user's keys in its
//! environment and nowhere else. Where no text comes of it, each kind says why in its own words.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use swarmed_core::agent::{
    AgentBackend, AgentCommand, AgentEvent, AgentHandle, Answering, Auth, Effort, FakeBackend,
    SessionSpec, Supervision, TextKind,
};
use swarmed_core::secrets::SecretEnv;
use swarmed_core::{
    AccountChoice, AgentInfo, CLAUDE, Capabilities, Core, Error, NewTaskOptions, SessionOptions,
    Settings, hooks,
};
use tokio::sync::mpsc;

use crate::common;
use crate::reviews::{self, Gh};

/// A kind of text an agent is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Title,
    CommitMessage,
    PullRequest,
    Guide,
    SideQuestion,
}

const KINDS: [Kind; 5] = [
    Kind::Title,
    Kind::CommitMessage,
    Kind::PullRequest,
    Kind::Guide,
    Kind::SideQuestion,
];

/// The id of the agent that is not Claude Code.
const OTHER: &str = "other";

/// What everybody answers, whatever the kind: a guide has it as the title of its one stop.
const ANSWER: &str = "Words that came back";
const GUIDE_ANSWER: &str =
    r#"{"stops": [{"title": "Words that came back", "places": [{"path": "src/a.rs"}]}]}"#;

fn answer_for(kind: Kind) -> &'static str {
    match kind {
        Kind::Guide => GUIDE_ANSWER,
        _ => ANSWER,
    }
}

/// What a text of each kind is about, in the scene below.
fn input(kind: Kind) -> &'static str {
    match kind {
        Kind::Title => "fix the login",
        Kind::CommitMessage => {
            "git status --porcelain:\n?? todo.txt\n\ngit diff HEAD:\n\nnew file todo.txt:\ntwo\n\n"
        }
        Kind::PullRequest => {
            "The commits, oldest first:\nfeat: add notes\nSo there is somewhere to write.\n\n\
             Files changed:\nnotes.txt | 1 +\n 1 file changed, 1 insertion(+)\n\n\
             git diff:\ndiff --git a/notes.txt b/notes.txt\nnew file mode 100644\n\
             index 0000000..5626abf\n--- /dev/null\n+++ b/notes.txt\n@@ -0,0 +1 @@\n+one"
        }
        Kind::Guide => {
            "<pull_request>\nTitle: feat: export\n\nDescription:\nAdds export.\n\n\
             Commits, oldest first:\n- abc123 feat: export\n\n\
             Files changed:\nsrc/a.rs (+2 -0)\n\n\
             The diff:\ndiff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n\
             @@ -1 +1,3 @@\n one\n+two\n+three\n</pull_request>"
        }
        Kind::SideQuestion => {
            "<conversation>\nNothing has been said in it yet.\n</conversation>\n\n\
             <question>\nwhat next?\n</question>"
        }
    }
}

/// All that an agent other than Claude Code is sent for a text of `kind`.
fn question(kind: Kind) -> String {
    let input = input(kind);
    match kind {
        Kind::Title => format!(
            "{}\n<request>\n{input}\n</request>",
            include_str!("../fixtures/instructions/title.txt")
        ),
        Kind::CommitMessage => format!(
            "{}\n<changes>\n{input}\n</changes>",
            include_str!("../fixtures/instructions/commit_message.txt")
        ),
        Kind::PullRequest => format!(
            "{}\n<changes>\n{input}\n</changes>",
            include_str!("../fixtures/instructions/pull_request.txt")
        ),
        Kind::Guide => format!(
            "{}\n{input}",
            include_str!("../fixtures/instructions/guide.txt")
        ),
        Kind::SideQuestion => format!(
            "{}\n{input}",
            include_str!("../fixtures/instructions/side_question.txt")
        ),
    }
}

/// Adds `item` to what is kept in `list`.
fn note<T>(list: &Mutex<Vec<T>>, item: T) {
    list.lock().expect("not poisoned").push(item);
}

/// What was kept in `list` since this was last asked.
fn noted<T>(list: &Mutex<Vec<T>>) -> Vec<T> {
    std::mem::take(&mut *list.lock().expect("not poisoned"))
}

/// What a stand-in for Claude Code was asked: for which kind, about what, and on the account of
/// which directory.
type Asked = (Kind, String, Option<PathBuf>);

/// Stands in for Claude Code's one call for a short text, and keeps what it was asked.
#[derive(Debug, Clone)]
struct StandIn {
    answers: bool,
    asked: Arc<Mutex<Vec<Asked>>>,
}

impl StandIn {
    /// Has a stand-in asked in place of Claude Code from now on, which `answers` or gives none.
    fn put_in(core: &mut Core, answers: bool) -> Self {
        let stand_in = Self {
            answers,
            asked: Arc::default(),
        };
        let asked = stand_in.clone();
        common::writes(core, move |text, account| {
            let kind = match text.kind {
                TextKind::Title => Kind::Title,
                TextKind::CommitMessage => Kind::CommitMessage,
                TextKind::PullRequest => Kind::PullRequest,
                TextKind::Guide => Kind::Guide,
                TextKind::SideQuestion => Kind::SideQuestion,
            };
            asked.answer(kind, text.input, account)
        });
        stand_in
    }

    fn answer(&self, kind: Kind, input: String, account: Option<PathBuf>) -> Answering {
        note(&self.asked, (kind, input, account));
        let answer = self.answers.then(|| answer_for(kind).to_string());
        Box::pin(async move { answer })
    }

    /// What it was asked since the last time.
    fn asked(&self) -> Vec<Asked> {
        noted(&self.asked)
    }
}

/// An agent that is not Claude Code. It answers each message, or fails the turn, and keeps how it
/// was started each time and what it was sent.
#[derive(Debug, Clone)]
struct Other {
    answers: bool,
    started: Arc<Mutex<Vec<SessionSpec>>>,
    sent: Arc<Mutex<Vec<String>>>,
}

impl Other {
    /// How it was started, each time since the last.
    fn started(&self) -> Vec<SessionSpec> {
        noted(&self.started)
    }

    /// The messages it was sent since the last time.
    fn sent(&self) -> Vec<String> {
        noted(&self.sent)
    }
}

/// Answers as `other` each message that comes by `commands`.
async fn answering(
    other: Other,
    mut commands: mpsc::UnboundedReceiver<AgentCommand>,
    events: mpsc::UnboundedSender<AgentEvent>,
) {
    while let Some(command) = commands.recv().await {
        let AgentCommand::UserMessage(message) = command else {
            continue;
        };
        let guide = message.starts_with("You write a guided reading");
        let text = if guide { GUIDE_ANSWER } else { ANSWER }.to_string();
        note(&other.sent, message);
        events.send(AgentEvent::Text { text }).ok();
        let done = AgentEvent::TurnDone {
            is_error: !other.answers,
            result: None,
            cost_usd: None,
            duration_ms: None,
            tokens: None,
        };
        events.send(done).ok();
    }
}

impl AgentBackend for Other {
    fn start(&self, spec: SessionSpec) -> swarmed_core::Result<AgentHandle> {
        note(&self.started, spec);
        let (said, events) = mpsc::unbounded_channel();
        let (commands, heard) = mpsc::unbounded_channel();
        let turns = tokio::spawn(answering(self.clone(), heard, said));
        Ok(AgentHandle {
            events,
            commands,
            pid: None,
            tasks: vec![turns.abort_handle()],
        })
    }
}

/// A task with a commit, a new file and a pull request, number 12, on the account `work`, which is
/// its repository's default, with a session on Claude Code and one on the other agent.
struct Scene {
    fx: common::Fixture,
    gh: Gh,
    core: Core,
    claude: StandIn,
    other: Other,
    on_claude: i64,
    on_other: i64,
}

/// The scene, where everybody who is asked `answers`, or nobody does.
async fn scene(answers: bool) -> Scene {
    let (gh, mut core, fx) = reviews::scene().await;
    let claude = StandIn::put_in(&mut core, answers);
    let other = Other {
        answers,
        started: Arc::default(),
        sent: Arc::default(),
    };
    let info = AgentInfo {
        id: OTHER.into(),
        name: "Other".into(),
        models: vec![],
        model_default: None,
        account_models: std::collections::BTreeMap::new(),
        default_model: None,
        capabilities: Capabilities::default(),
        usage: None,
    };
    core.add_agent(info, Arc::new(other.clone()));
    core.account_add("work", CLAUDE, &work_dir(&fx))
        .expect("adds");
    core.account_set_default("demo", Some("work"))
        .expect("sets");
    let task = core
        .task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("makes the task");
    std::fs::write(task.worktree_path.join("notes.txt"), "one\n").expect("writes");
    let message = "feat: add notes\n\nSo there is somewhere to write.";
    core.task_commit("demo", "one", message, false, &hooks::discard)
        .await
        .expect("commits");
    std::fs::write(task.worktree_path.join("todo.txt"), "two\n").expect("writes");
    let pull = r#"{"pull": {"number": 12, "title": "feat: export", "url": "u", "state": "open",
        "draft": false, "review": null, "checks": []}}"#;
    database(&fx)
        .execute("UPDATE tasks SET pull = ?2 WHERE id = ?1", (task.id, pull))
        .expect("keeps the pull request");
    let on_claude = session(&core, CLAUDE);
    let on_other = session(&core, OTHER);
    Scene {
        fx,
        gh,
        core,
        claude,
        other,
        on_claude,
        on_other,
    }
}

/// Where the account `work` has Claude Code's files. Nothing is ever there.
fn work_dir(fx: &common::Fixture) -> PathBuf {
    fx.repo.with_file_name("claude-work")
}

fn database(fx: &common::Fixture) -> rusqlite::Connection {
    rusqlite::Connection::open(fx.paths.db_file()).expect("opens")
}

/// Takes the account away under the task and the session that are on it, as an older Swarmed or a
/// hand in the database might.
fn without_the_account(fx: &common::Fixture) {
    database(fx)
        .execute("DELETE FROM accounts WHERE name = 'work'", [])
        .expect("deletes");
}

/// A new session in the task on `agent`, on a model of its own.
fn session(core: &Core, agent: &str) -> i64 {
    let options = SessionOptions {
        agent: Some(agent.to_string()),
        model: Some("large".to_string()),
        ..SessionOptions::default()
    };
    core.session_new("demo", "one", &options)
        .expect("creates")
        .id
}

/// Has a text of `kind` asked of the agent of session `id`, and says what came of it: the title for
/// a pull request, the first stop's for a guide, and `None` where nothing was named.
async fn ask(core: &Core, kind: Kind, id: i64) -> Result<Option<String>, Error> {
    let agent = core.session(id).expect("exists").agent;
    match kind {
        Kind::Title => {
            let asked = input(Kind::Title);
            let account = AccountChoice::Default;
            let named = core.task_name_for("demo", asked, Some(&agent), &account);
            Ok(named.await?.map(|naming| naming.title))
        }
        Kind::CommitMessage => core
            .task_commit_message("demo", "one", Some(id))
            .await
            .map(Some),
        Kind::PullRequest => {
            let draft = core.task_pull_message("demo", "one", Some(id)).await?;
            Ok(Some(draft.title))
        }
        Kind::Guide => {
            let chosen = Settings {
                guide_agent: agent,
                ..core.settings().expect("reads")
            };
            core.set_settings(&chosen).expect("saves");
            let guide = core.project_review_guide_write("demo", 12).await?;
            Ok(guide.stops.into_iter().next().map(|stop| stop.title))
        }
        Kind::SideQuestion => {
            let answer = core.session_side_question(id, &[], "what next?").await?;
            Ok(Some(answer.answer))
        }
    }
}

/// What came of asking for a text that there is none of: nothing for a title, which the caller then
/// makes of the prompt, and the refusal's words for any other kind.
async fn refused(core: &Core, kind: Kind, id: i64) -> Option<String> {
    match ask(core, kind, id).await {
        Ok(None) => None,
        Ok(Some(text)) => panic!("{kind:?} was written: {text}"),
        Err(error) => Some(error.to_string()),
    }
}

#[tokio::test]
async fn claude_code_is_given_what_a_text_is_about_and_nothing_round_it_on_its_account() {
    let scene = scene(true).await;
    for kind in KINDS {
        let text = ask(&scene.core, kind, scene.on_claude).await;
        assert_eq!(text.expect("answers").as_deref(), Some(ANSWER), "{kind:?}");
        let work = Some(work_dir(&scene.fx));
        assert_eq!(
            scene.claude.asked(),
            [(kind, input(kind).to_string(), work)]
        );
    }
    assert!(scene.other.started().is_empty(), "another agent was asked");
}

#[tokio::test]
async fn any_other_agent_is_asked_word_for_word_in_a_conversation_held_to_words() {
    let scene = scene(true).await;
    let chosen = Settings {
        naming_models: [(OTHER.to_string(), "small".to_string())].into(),
        guide_model: "wide".to_string(),
        ..scene.core.settings().expect("reads")
    };
    scene.core.set_settings(&chosen).expect("saves");
    for kind in KINDS {
        let text = ask(&scene.core, kind, scene.on_other).await;
        assert_eq!(text.expect("answers").as_deref(), Some(ANSWER), "{kind:?}");
        assert_eq!(scene.other.sent(), [question(kind)]);
        let model = match kind {
            Kind::Title => "small",
            Kind::Guide => "wide",
            Kind::CommitMessage | Kind::PullRequest | Kind::SideQuestion => "large",
        };
        // In no worktree, with none of the session's guidance, servers or rules.
        let held = SessionSpec {
            cwd: std::env::temp_dir(),
            model: Some(model.to_string()),
            effort: Some(Effort::Low),
            supervision: Supervision::Plan,
            words_only: true,
            ..SessionSpec::default()
        };
        let started: Vec<String> = scene.other.started().iter().map(shown).collect();
        assert_eq!(started, [shown(&held)], "{kind:?}");
    }
    assert_eq!(scene.claude.asked(), [], "Claude Code was asked");
}

/// All of `spec` but the values of its variables, which it never shows.
fn shown(spec: &SessionSpec) -> String {
    format!("{spec:?}")
}

#[tokio::test]
async fn a_stored_key_is_in_a_conversations_environment_and_in_nothing_that_is_asked() {
    const KEY: &str = "made-up-key-of-a-test"; // gitleaks:allow
    let scene = scene(true).await;
    scene
        .core
        .set_api_key("OPENROUTER_API_KEY", KEY)
        .expect("keeps");
    let keys = SecretEnv(vec![("OPENROUTER_API_KEY".to_string(), KEY.to_string())]);
    for kind in KINDS {
        ask(&scene.core, kind, scene.on_other)
            .await
            .expect("answers");
        let started = scene.other.started();
        let given: Vec<&SecretEnv> = started.iter().map(|spec| &spec.env).collect();
        // Not told as it fails: the values are not shown, which these here may be.
        assert!(given == [&keys], "{kind:?}: {given:?}");
        assert!(!scene.other.sent().concat().contains(KEY), "{kind:?}");

        ask(&scene.core, kind, scene.on_claude)
            .await
            .expect("answers");
        let given = |(_, input, _): Asked| input;
        let asked: Vec<String> = scene.claude.asked().into_iter().map(given).collect();
        assert_eq!(asked, [input(kind)], "{kind:?}");
    }
}

/// What is said of a text of `kind` where Claude Code cannot be asked for any.
fn nobody_writes(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::Title => None,
        Kind::CommitMessage => Some("nothing here can write a commit message"),
        Kind::PullRequest => Some("nothing here can write a pull request"),
        Kind::Guide => Some("nothing here can write a guide"),
        Kind::SideQuestion => Some("nothing here can answer a side question"),
    }
}

#[tokio::test]
async fn where_nothing_can_write_each_kind_says_so_before_anything_else_is_looked_at() {
    let scene = scene(true).await;
    // The task's account is gone too, which would be refused next, and `gh` is there to be asked.
    without_the_account(&scene.fx);
    let fake = Arc::new(FakeBackend::default());
    let mut bare = Core::with_backend(scene.fx.paths.clone(), fake).expect("opens");
    bare.set_tool_dirs(vec![scene.gh.tools.clone()]);
    scene.gh.asked();
    for kind in KINDS {
        let said = refused(&bare, kind, scene.on_claude).await;
        assert_eq!(said.as_deref(), nobody_writes(kind), "{kind:?}");
    }
    assert_eq!(scene.gh.asked(), Vec::<String>::new());
}

/// What is said of a text of `kind` where whoever was asked gave none.
fn none_came_back(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::Title => None,
        Kind::CommitMessage => Some("no commit message came back: is the agent signed in?"),
        Kind::PullRequest => Some("no pull request text came back: is the agent signed in?"),
        Kind::Guide => Some(
            "no guide came back: the agent may not be signed in, may not be able to answer \
             without tools, or took longer than 4 minutes",
        ),
        Kind::SideQuestion => Some(
            "no answer came back: the agent may not be signed in, may not be able to answer \
             without tools, or took longer than 3 minutes",
        ),
    }
}

#[tokio::test]
async fn where_no_answer_comes_back_each_kind_says_so_whoever_was_asked() {
    let scene = scene(false).await;
    for kind in KINDS {
        let why = none_came_back(kind);
        let claude = refused(&scene.core, kind, scene.on_claude).await;
        assert_eq!(claude.as_deref(), why, "{kind:?} of Claude Code");
        let other = refused(&scene.core, kind, scene.on_other).await;
        assert_eq!(other.as_deref(), why, "{kind:?} of another agent");
        assert_eq!(scene.claude.asked().len(), 1, "{kind:?}");
        assert_eq!(scene.other.sent().len(), 1, "{kind:?}");
    }
}

/// What is said of a text of `kind` where the agent that is to write it is not set up.
fn not_set_up(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::Title => None,
        Kind::Guide => Some(
            "`other` is not an agent set up here, so it cannot write the guide: choose who \
             writes guides in Settings › Agents",
        ),
        Kind::CommitMessage | Kind::PullRequest | Kind::SideQuestion => {
            Some("agent `other` is not configured")
        }
    }
}

#[tokio::test]
async fn an_agent_that_is_no_longer_set_up_is_named_and_nobody_is_asked_in_its_place() {
    let scene = scene(true).await;
    let fake = Arc::new(FakeBackend::default());
    let mut without = Core::with_backend(scene.fx.paths.clone(), fake).expect("opens");
    without.set_tool_dirs(vec![scene.gh.tools.clone()]);
    let claude = StandIn::put_in(&mut without, true);
    for kind in KINDS {
        let said = refused(&without, kind, scene.on_other).await;
        assert_eq!(said.as_deref(), not_set_up(kind), "{kind:?}");
    }
    assert_eq!(claude.asked(), []);
}

/// The kinds that are asked for something on an account: a task's name is asked for on an account
/// that is there, whichever that comes to.
const ON_AN_ACCOUNT: [Kind; 4] = [
    Kind::CommitMessage,
    Kind::PullRequest,
    Kind::Guide,
    Kind::SideQuestion,
];

#[tokio::test]
async fn a_removed_account_refuses_claude_code_before_it_or_gh_is_asked_and_no_other_agent() {
    let scene = scene(true).await;
    without_the_account(&scene.fx);
    scene.gh.asked();
    for kind in ON_AN_ACCOUNT {
        let gone = ask(&scene.core, kind, scene.on_claude).await;
        assert!(
            matches!(&gone, Err(Error::NoSuchAccount(name)) if name == "work"),
            "{kind:?}: {gone:?}"
        );
    }
    // Without a session it is Claude Code that writes, on the task's account.
    let commit = scene.core.task_commit_message("demo", "one", None).await;
    assert!(matches!(commit, Err(Error::NoSuchAccount(_))), "{commit:?}");
    let pull = scene.core.task_pull_message("demo", "one", None).await;
    assert!(matches!(pull, Err(Error::NoSuchAccount(_))), "{pull:?}");
    assert_eq!(scene.claude.asked(), []);
    assert_eq!(scene.gh.asked(), Vec::<String>::new());

    // The accounts are Claude Code's: what the same task asks of another agent needs none.
    for kind in ON_AN_ACCOUNT {
        let text = ask(&scene.core, kind, scene.on_other).await;
        assert_eq!(text.expect("answers").as_deref(), Some(ANSWER), "{kind:?}");
    }
    assert_eq!(scene.claude.asked(), []);
}

#[tokio::test]
async fn a_new_tasks_name_on_an_account_that_is_not_there_is_refused_whichever_agent_it_is_on() {
    let scene = scene(true).await;
    let account = AccountChoice::Named("gone".to_string());
    for agent in [CLAUDE, OTHER] {
        let asked = input(Kind::Title);
        let named = scene
            .core
            .task_name_for("demo", asked, Some(agent), &account);
        let named = named.await;
        assert!(
            matches!(&named, Err(Error::NoSuchAccount(name)) if name == "gone"),
            "{agent}: {named:?}"
        );
    }
    assert_eq!(scene.claude.asked(), []);
    assert!(scene.other.started().is_empty(), "another agent was asked");
}

/// A text Claude Code's own call was asked for: its kind, the model and how long it may take.
type Handed = (TextKind, Option<String>, Duration);

/// Has Claude Code's own call answer from now on, and what it is handed over kept in what comes
/// back.
fn keeps_what_is_handed_over(core: &mut Core) -> Arc<Mutex<Vec<Handed>>> {
    let handed = Arc::default();
    let keeps = Arc::clone(&handed);
    common::writes(core, move |text, _account| {
        note(&keeps, (text.kind, text.model, text.limit));
        let answer = match text.kind {
            TextKind::Guide => GUIDE_ANSWER,
            _ => ANSWER,
        };
        common::answered(Some(answer.to_string()))
    });
    handed
}

/// What is kept in `list` once there is something, or nothing if that takes too long.
async fn soon<T>(list: &Mutex<Vec<T>>) -> Vec<T> {
    let mut there = noted(list);
    for _ in 0..200 {
        if !there.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
        there = noted(list);
    }
    there
}

#[tokio::test]
async fn each_kind_is_handed_over_with_its_model_and_the_time_it_may_take() {
    let mut scene = scene(true).await;
    let handed = keeps_what_is_handed_over(&mut scene.core);
    let chosen = Settings {
        naming_models: [(CLAUDE.to_string(), "small".to_string())].into(),
        guide_model: "wide".to_string(),
        ..scene.core.settings().expect("reads")
    };
    scene.core.set_settings(&chosen).expect("saves");

    let expected = |kind| match kind {
        Kind::Title => (TextKind::Title, "small", 12),
        Kind::CommitMessage => (TextKind::CommitMessage, "large", 90),
        Kind::PullRequest => (TextKind::PullRequest, "large", 90),
        Kind::Guide => (TextKind::Guide, "wide", 240),
        Kind::SideQuestion => (TextKind::SideQuestion, "large", 180),
    };
    let on = |(kind, model, limit): (TextKind, &str, u64)| {
        (kind, Some(model.to_string()), Duration::from_secs(limit))
    };
    for kind in KINDS {
        ask(&scene.core, kind, scene.on_claude)
            .await
            .expect("answers");
        assert_eq!(noted(&handed), [on(expected(kind))]);
    }

    // Nobody waits for a session's title, so it may take longer than a new task's.
    let core = &scene.core;
    core.session_start(scene.on_claude, Auth::Subscription)
        .expect("starts");
    core.session_send(scene.on_claude, "tidy the parser")
        .expect("sends");
    assert_eq!(soon(&handed).await, [on((TextKind::Title, "small", 30))]);

    // Without a session no model is chosen.
    core.task_commit_message("demo", "one", None)
        .await
        .expect("writes");
    let open = (TextKind::CommitMessage, None, Duration::from_secs(90));
    assert_eq!(noted(&handed), [open]);
}

/// The title of session `id` after its first message, `message`, and long enough for another to
/// have come, were one asked for.
async fn title_after(core: &Core, id: i64, message: &str) -> String {
    core.session_start(id, Auth::Subscription).expect("starts");
    core.session_send(id, message).expect("sends");
    tokio::time::sleep(Duration::from_millis(150)).await;
    core.session(id).expect("exists").title
}

#[tokio::test]
async fn a_core_that_was_not_told_to_name_names_nothing_and_still_writes_what_is_asked_for() {
    let scene = scene(true).await;
    let asked: Arc<Mutex<Vec<TextKind>>> = Arc::default();
    let keeps = Arc::clone(&asked);
    let claude = FakeBackend::writing(move |text, _account| {
        note(&keeps, text.kind);
        common::answered(Some(ANSWER.to_string()))
    });
    let mut core = Core::with_backend(scene.fx.paths.clone(), Arc::new(claude)).expect("opens");
    let mut infos = scene.core.agents().into_iter();
    let info = infos.find(|info| info.id == OTHER).expect("is there");
    core.add_agent(info, Arc::new(scene.other.clone()));
    assert!(core.settings().expect("reads").auto_title);

    for id in [scene.on_claude, scene.on_other] {
        assert_eq!(ask(&core, Kind::Title, id).await.expect("asks"), None);
        assert_eq!(
            title_after(&core, id, "tidy the lexer").await,
            "tidy the lexer"
        );
    }
    assert_eq!(noted(&asked), []);
    assert_eq!(scene.other.started().len(), 1, "its own run and no other");

    for id in [scene.on_claude, scene.on_other] {
        let text = ask(&core, Kind::CommitMessage, id).await;
        assert_eq!(text.expect("writes").as_deref(), Some(ANSWER));
    }
    assert_eq!(noted(&asked), [TextKind::CommitMessage]);
    assert_eq!(scene.other.started().len(), 1);
}

/// Waits until `other` was started `count` times since it was last asked, or gives up.
async fn starts(other: &Other, count: usize) -> usize {
    let mut started = 0;
    for _ in 0..200 {
        started += other.started().len();
        if started >= count {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    started
}

#[tokio::test]
async fn with_naming_off_no_conversation_is_started_on_another_agent_for_a_title() {
    let scene = scene(true).await;
    let core = &scene.core;
    // On, each first message has the session's agent started a second time, for the title.
    core.session_start(scene.on_other, Auth::Subscription)
        .expect("starts");
    core.session_send(scene.on_other, "tidy the parser")
        .expect("sends");
    assert_eq!(starts(&scene.other, 2).await, 2);

    let off = Settings {
        auto_title: false,
        ..core.settings().expect("reads")
    };
    core.set_settings(&off).expect("saves");
    assert_eq!(
        ask(core, Kind::Title, scene.on_other).await.ok(),
        Some(None)
    );
    assert_eq!(scene.other.started().len(), 0);
    let quiet = session(core, OTHER);
    core.session_start(quiet, Auth::Subscription)
        .expect("starts");
    core.session_send(quiet, "tidy the lexer").expect("sends");
    // Asked off the turn: long enough for it to have been started again, were it asked.
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(scene.other.started().len(), 1, "its own run and no other");
    let title = core.session(quiet).expect("exists").title;
    assert_eq!(title, "tidy the lexer");
}
