//! Accounts (`accounts.rs`): added, listed and removed, chosen for a task by name or by its
//! repository's default, taken by a session from its task when it is for the session's agent,
//! and kept once the session has begun. The scripted agent says which account it was started on
//! (`account`): the account's directory, or `main`. Each account's usage is its own, holds back
//! only its own sessions' continuations, and Claude Code's files are read from its directory.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::json;
use swarmed_core::agent::{
    AgentBackend, AgentEvent, AgentHandle, Auth, FakeBackend, SessionSpec, TextKind,
};
use swarmed_core::{
    AccountChoice, AccountUsage, AgentInfo, Attached, CLAUDE, CONTINUE_MESSAGE, Capabilities,
    Changes, CloudOrigin, CloudProvider, Core, Error, NewTaskOptions, RemoveOptions, SESSION_ENV,
    Session, SessionEvent, SessionOptions, hooks,
};
use tokio::sync::broadcast::Receiver;

use crate::common::{self, core_with_project, fixture, next, turn};
use crate::outside::{listed_fixture, tiny_transcript};

/// Where account `name` keeps Claude Code's files in the fixture: nothing is ever written there.
fn dir_of(fx: &common::Fixture, name: &str) -> PathBuf {
    let root = fx.paths.data_dir.parent().expect("has a folder");
    root.join(format!("claude-{name}"))
}

/// A core with the repository, and the accounts `names`.
async fn core_with_accounts(fx: &common::Fixture, names: &[&str]) -> Core {
    let core = core_with_project(fx).await;
    for name in names {
        core.account_add(name, CLAUDE, &dir_of(fx, name))
            .expect("adds");
    }
    core
}

/// Makes task `name` of the repository on the account `choice` comes to.
async fn task(core: &Core, name: &str, account: AccountChoice) -> swarmed_core::Task {
    let options = NewTaskOptions {
        account,
        ..NewTaskOptions::default()
    };
    core.task_new("demo", name, options, &hooks::discard)
        .await
        .expect("makes the task")
}

/// A new session in task `task`, on the agent and account given.
fn session(core: &Core, task: &str, agent: Option<&str>, account: AccountChoice) -> Session {
    let options = SessionOptions {
        agent: agent.map(String::from),
        account,
        ..SessionOptions::default()
    };
    core.session_new("demo", task, &options)
        .expect("makes the session")
}

/// What the agent of session `id` says it runs on: an account's directory, or `main`.
async fn runs_on(core: &Core, id: i64) -> String {
    said(core, id, "account").await
}

/// What the agent of session `id`, started if it is not running, replies to `text`.
async fn said(core: &Core, id: i64, text: &str) -> String {
    let mut bus = core.subscribe();
    core.session_message(id, text, &Attached::default(), Auth::Subscription)
        .expect("sends");
    let words = turn(&mut bus, id)
        .await
        .into_iter()
        .filter_map(|event| match event {
            AgentEvent::Text { text } => Some(text),
            _ => None,
        });
    words.collect()
}

fn other_agent(core: &mut Core) {
    let other = AgentInfo {
        id: "other".into(),
        name: "Other".into(),
        models: vec![],
        model_default: None,
        account_models: std::collections::BTreeMap::new(),
        default_model: None,
        capabilities: Capabilities::default(),
        usage: None,
    };
    core.add_agent(other, Arc::new(FakeBackend::default()));
}

#[tokio::test]
async fn accounts_are_added_listed_and_removed_and_what_cannot_be_one_is_refused() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let work = dir_of(&fx, "work");
    let added = core.account_add("work", CLAUDE, &work).expect("adds");
    assert_eq!(
        (added.name.as_str(), added.agent.as_str()),
        ("work", CLAUDE)
    );
    assert_eq!(added.dir, work);
    let sign_in = format!("CLAUDE_CONFIG_DIR={} claude", work.display());
    assert_eq!(added.sign_in, sign_in);
    assert_eq!(core.accounts().expect("lists"), [added]);
    // Nothing is written into its directory: the user signs it in there.
    assert!(!work.exists());

    let invalid = |result: Result<_, Error>| matches!(result, Err(Error::AccountInvalid(_)));
    assert!(invalid(core.account_add("main", CLAUDE, &dir_of(&fx, "x"))));
    assert!(invalid(core.account_add(
        "codex",
        "codex",
        &dir_of(&fx, "y")
    )));
    assert!(invalid(core.account_add(
        "near",
        CLAUDE,
        Path::new("claude-near")
    )));
    assert!(invalid(core.account_add("twin", CLAUDE, &work)));
    // Claude Code's own folder is the main account's, which needs none.
    let main_home = fx.paths.claude_config.with_file_name(".claude");
    let own = core.account_add("own", CLAUDE, &main_home);
    assert!(
        matches!(&own, Err(Error::AccountInvalid(why)) if why.contains("the main account's own directory")),
        "{own:?}"
    );
    let spaced = core.account_add("Work stuff", CLAUDE, &dir_of(&fx, "z"));
    assert!(matches!(spaced, Err(Error::InvalidName(_))), "{spaced:?}");
    let again = core.account_add("work", CLAUDE, &dir_of(&fx, "w"));
    assert!(matches!(again, Err(Error::AccountExists(name)) if name == "work"));
    assert_eq!(core.accounts().expect("lists").len(), 1);

    // In use by a task, and by a session in a task on the main account: refused, naming them.
    core.account_set_default("demo", Some("work"))
        .expect("sets");
    task(&core, "one", AccountChoice::Default).await;
    task(&core, "two", AccountChoice::Main).await;
    let named = session(&core, "two", None, AccountChoice::Named("work".into()));
    let refused = core.account_remove("work");
    let users = format!("demo/one, session {}", named.id);
    assert!(
        matches!(&refused, Err(Error::AccountInUse { account, users: said }) if account == "work" && *said == users),
        "{refused:?}"
    );
    let forced = RemoveOptions {
        force: true,
        delete_branch: true,
    };
    core.task_remove("demo", "one", forced, &hooks::discard)
        .await
        .expect("removes");
    core.session_delete(named.id).expect("deletes");

    // Then it goes, and with it the repository's default.
    core.account_remove("work").expect("removes");
    assert_eq!(core.accounts().expect("lists"), []);
    assert_eq!(core.account_default("demo").expect("reads"), None);
    let gone = core.account_remove("work");
    assert!(matches!(gone, Err(Error::NoSuchAccount(name)) if name == "work"));
    let nowhere = core.account_set_default("demo", Some("work"));
    assert!(
        matches!(nowhere, Err(Error::NoSuchAccount(_))),
        "{nowhere:?}"
    );
}

#[tokio::test]
async fn a_task_takes_the_account_chosen_or_else_the_default_of_its_repository_and_keeps_it() {
    let fx = fixture();
    let core = core_with_accounts(&fx, &["work", "side"]).await;
    let plain = task(&core, "plain", AccountChoice::Default).await;
    assert_eq!(plain.account, None);

    core.account_set_default("demo", Some("work"))
        .expect("sets");
    assert_eq!(
        core.account_default("demo").expect("reads").as_deref(),
        Some("work")
    );
    let by_default = task(&core, "by-default", AccountChoice::Default).await;
    assert_eq!(by_default.account.as_deref(), Some("work"));
    let main = task(&core, "main-one", AccountChoice::Main).await;
    assert_eq!(main.account, None);
    let named = task(&core, "named", AccountChoice::Named("side".into())).await;
    assert_eq!(named.account.as_deref(), Some("side"));
    let options = NewTaskOptions {
        account: AccountChoice::Named("nobody".into()),
        ..NewTaskOptions::default()
    };
    let nobody = core
        .task_new("demo", "nobody", options, &hooks::discard)
        .await;
    assert!(matches!(nobody, Err(Error::NoSuchAccount(name)) if name == "nobody"));

    // A default changed later leaves the tasks already made alone.
    core.account_set_default("demo", Some("side"))
        .expect("sets");
    let (_, kept) = core.task("demo", "by-default").expect("is there");
    assert_eq!(kept.account.as_deref(), Some("work"));
    core.account_set_default("demo", None).expect("sets");
    assert_eq!(core.account_default("demo").expect("reads"), None);
    let (_, kept) = core.task("demo", "named").expect("is there");
    assert_eq!(kept.account.as_deref(), Some("side"));
}

#[tokio::test]
async fn a_session_runs_on_its_tasks_account_and_keeps_it_once_begun() {
    let fx = fixture();
    let mut core = core_with_accounts(&fx, &["work"]).await;
    other_agent(&mut core);
    core.account_set_default("demo", Some("work"))
        .expect("sets");
    task(&core, "one", AccountChoice::Default).await;
    let work = dir_of(&fx, "work").to_string_lossy().into_owned();

    let first = session(&core, "one", None, AccountChoice::Default);
    assert_eq!(first.account.as_deref(), Some("work"));
    assert_eq!(runs_on(&core, first.id).await, work);
    // Begun, its conversation is in that account's directory: it stays there, on its agent.
    let moved = core.session_set_agent(first.id, "other");
    assert!(matches!(moved, Err(Error::SessionBegun(id)) if id == first.id));
    core.session_stop(first.id);
    let first = core.session(first.id).expect("is there");
    assert_eq!(first.account.as_deref(), Some("work"));
    assert_eq!(runs_on(&core, first.id).await, work);

    // One made on the main account runs there, whatever its task's.
    let main = session(&core, "one", None, AccountChoice::Main);
    assert_eq!(main.account, None);
    assert_eq!(runs_on(&core, main.id).await, "main");
    // One made on an account that is not there is refused.
    let options = SessionOptions {
        account: AccountChoice::Named("nobody".into()),
        ..SessionOptions::default()
    };
    let nobody = core.session_new("demo", "one", &options);
    assert!(matches!(nobody, Err(Error::NoSuchAccount(_))), "{nobody:?}");
}

#[tokio::test]
async fn a_session_on_another_agent_takes_no_account_of_claude_codes() {
    let fx = fixture();
    let mut core = core_with_accounts(&fx, &["work"]).await;
    other_agent(&mut core);
    core.account_set_default("demo", Some("work"))
        .expect("sets");
    task(&core, "one", AccountChoice::Default).await;

    let elsewhere = session(&core, "one", Some("other"), AccountChoice::Default);
    assert_eq!(elsewhere.account, None);
    assert_eq!(runs_on(&core, elsewhere.id).await, "main");
    let options = SessionOptions {
        agent: Some("other".into()),
        account: AccountChoice::Named("work".into()),
        ..SessionOptions::default()
    };
    let refused = core.session_new("demo", "one", &options);
    assert!(
        matches!(refused, Err(Error::AccountInvalid(_))),
        "{refused:?}"
    );

    // Put on another agent before it has begun, it is chosen again for that agent.
    let open = session(&core, "one", None, AccountChoice::Default);
    let open = core.session_set_agent(open.id, "other").expect("changes");
    assert_eq!(open.account, None);
    let open = core.session_set_agent(open.id, CLAUDE).expect("changes");
    assert_eq!(open.account.as_deref(), Some("work"));
}

#[tokio::test]
async fn a_fork_on_the_same_agent_takes_its_sources_account() {
    let fx = fixture();
    let mut core = core_with_accounts(&fx, &["work"]).await;
    other_agent(&mut core);
    task(&core, "one", AccountChoice::Main).await;
    let source = session(&core, "one", None, AccountChoice::Named("work".into()));
    runs_on(&core, source.id).await;

    let fork = core.session_fork(source.id, None, None).expect("forks");
    assert_eq!(fork.account.as_deref(), Some("work"));
    // Its first message carries what was said before it.
    said(&core, fork.id, "hello").await;
    let work = dir_of(&fx, "work").to_string_lossy().into_owned();
    assert_eq!(runs_on(&core, fork.id).await, work);
    // On another agent, it is chosen as a new session's there: its task's is the main one.
    let clone = core
        .session_fork(source.id, None, Some("other"))
        .expect("forks");
    assert_eq!(clone.account, None);
}

/// Claude Code's id of the conversation taken in.
const TAKEN: &str = "3c2b1a09-8f7e-4d6c-9b5a-0f1e2d3c4b5a";

#[tokio::test]
async fn a_conversation_taken_in_runs_on_the_main_account_where_it_is_kept() {
    let fx = listed_fixture();
    let core = Arc::new(core_with_accounts(&fx, &["work"]).await);
    core.account_set_default("demo", Some("work"))
        .expect("sets");
    let one = task(&core, "one", AccountChoice::Default).await;
    assert_eq!(one.account.as_deref(), Some("work"));
    tiny_transcript(&fx, &one.worktree_path, TAKEN, 1_700_000_000);

    let taken = core
        .session_take_in(Some("demo"), CLAUDE, TAKEN, None, Changes::Copied)
        .await
        .expect("takes it in");
    assert_eq!(taken.task_id, one.id);
    assert_eq!(taken.account, None);
    assert_eq!(runs_on(&core, taken.id).await, "main");
}

#[tokio::test]
async fn a_session_whose_account_was_removed_is_refused_and_never_put_on_the_main_one() {
    let fx = fixture();
    let mut core = core_with_accounts(&fx, &["work"]).await;
    let recorder = Recorder::put_in(&mut core);
    task(&core, "one", AccountChoice::Main).await;
    let orphan = session(&core, "one", None, AccountChoice::Named("work".into()));
    // As an older Swarmed, or a hand in the database, might leave it.
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    db.execute("DELETE FROM accounts WHERE name = 'work'", [])
        .expect("deletes");

    let started = core.session_start(orphan.id, Auth::Subscription);
    assert!(
        matches!(&started, Err(Error::NoSuchAccount(name)) if name == "work"),
        "{started:?}"
    );
    assert_eq!(core.running_sessions(), Vec::<i64>::new());
    let side = core
        .session_side_question(orphan.id, &[], "what now?")
        .await;
    assert!(matches!(side, Err(Error::NoSuchAccount(_))), "{side:?}");
    assert_eq!(recorder.on("side"), Vec::<Option<PathBuf>>::new());
}

/// Answers whatever Claude Code is asked by itself, and keeps on which account each was asked:
/// a configuration directory, or `None` for Claude Code's own sign-in.
#[derive(Debug, Clone, Default)]
struct Recorder {
    asked: Arc<Mutex<Vec<Asked>>>,
}

/// What Claude Code was asked for, and on which account's directory.
type Asked = (&'static str, Option<PathBuf>);

impl Recorder {
    /// Has a recorder asked in place of Claude Code from now on.
    fn put_in(core: &mut Core) -> Self {
        let recorder = Self::default();
        let asked = recorder.clone();
        common::writes(core, move |text, account| {
            let (what, answer) = match text.kind {
                TextKind::Title => ("name", "Named"),
                TextKind::CommitMessage => ("commit", "feat: written"),
                TextKind::PullRequest => ("pull", "feat: written"),
                TextKind::Guide => ("guide", "{}"),
                TextKind::SideQuestion => ("side", "An answer."),
            };
            asked.note(what, account);
            common::answered(Some(answer.to_string()))
        });
        recorder
    }

    fn note(&self, what: &'static str, account: Option<PathBuf>) {
        self.asked
            .lock()
            .expect("not poisoned")
            .push((what, account));
    }

    /// The accounts `what` was asked on, in order.
    fn on(&self, what: &str) -> Vec<Option<PathBuf>> {
        let asked = self.asked.lock().expect("not poisoned");
        let of = asked.iter().filter(|(asked, _)| *asked == what);
        of.map(|(_, account)| account.clone()).collect()
    }
}

/// The accounts `recorder` was asked to name on, once it has been asked `count` times.
async fn named_on(recorder: &Recorder, count: usize) -> Vec<Option<PathBuf>> {
    for _ in 0..200 {
        if recorder.on("name").len() >= count {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    recorder.on("name")
}

#[tokio::test]
async fn what_claude_code_is_asked_by_itself_runs_on_the_account_it_is_for() {
    let fx = fixture();
    let mut core = core_with_accounts(&fx, &["work"]).await;
    let recorder = Recorder::put_in(&mut core);
    core.account_set_default("demo", Some("work"))
        .expect("sets");
    let one = task(&core, "one", AccountChoice::Default).await;
    let plain = task(&core, "plain", AccountChoice::Main).await;
    let work = Some(dir_of(&fx, "work"));

    // A new task is named on its repository's default; a session on its own account.
    core.task_name_for("demo", "fix the login", None, &AccountChoice::Default)
        .await
        .expect("asks");
    let titled = session(&core, "one", None, AccountChoice::Default);
    runs_on(&core, titled.id).await;
    let on_main = session(&core, "one", None, AccountChoice::Main);
    runs_on(&core, on_main.id).await;
    assert_eq!(
        named_on(&recorder, 3).await,
        [work.clone(), work.clone(), None]
    );

    // A side question on the session's; a commit message on the task's.
    core.session_side_question(titled.id, &[], "why?")
        .await
        .expect("answers");
    core.session_side_question(on_main.id, &[], "why?")
        .await
        .expect("answers");
    assert_eq!(recorder.on("side"), [work.clone(), None]);
    for worktree in [&one.worktree_path, &plain.worktree_path] {
        std::fs::write(worktree.join("notes.md"), "notes\n").expect("writes");
    }
    core.task_commit_message("demo", "one", None)
        .await
        .expect("writes");
    core.task_commit_message("demo", "plain", None)
        .await
        .expect("writes");
    assert_eq!(recorder.on("commit"), [work, None]);
}

/// The next change of an account's usage, which belongs to no session: its figures, and the
/// account they are of.
async fn usage_told(bus: &mut Receiver<SessionEvent>) -> (AccountUsage, Option<String>) {
    loop {
        let heard = next(bus).await;
        if let AgentEvent::AccountUsage { usage, account } = heard.event {
            assert_eq!(heard.session_id, 0, "published apart");
            return (usage, account);
        }
    }
}

/// How full the 5-hour window of `usage` is, in percent.
fn five_hour(usage: &AccountUsage) -> Option<String> {
    let window = usage
        .windows
        .iter()
        .find(|window| window.kind == "five_hour");
    window.map(|window| format!("{:.0}", window.used * 100.0))
}

#[tokio::test]
async fn each_account_hears_its_own_usage_and_every_account_is_listed() {
    let fx = fixture();
    let core = core_with_accounts(&fx, &["work"]).await;
    task(&core, "one", AccountChoice::Main).await;
    let main = session(&core, "one", None, AccountChoice::Main);
    let work = session(&core, "one", None, AccountChoice::Named("work".into()));
    let mut bus = core.subscribe();

    said(&core, main.id, "limit 50").await;
    let (heard, account) = usage_told(&mut bus).await;
    assert_eq!((five_hour(&heard).as_deref(), account), (Some("50"), None));
    said(&core, work.id, "limit 80").await;
    let (heard, account) = usage_told(&mut bus).await;
    assert_eq!(five_hour(&heard).as_deref(), Some("80"));
    assert_eq!(account.as_deref(), Some("work"));

    // Each shows its own: one account's report is not the other's.
    let main_usage = core.account_usage().expect("reads");
    assert_eq!(five_hour(&main_usage).as_deref(), Some("50"));
    let work_usage = core.usage_of(CLAUDE, Some("work")).expect("reads");
    assert_eq!(five_hour(&work_usage).as_deref(), Some("80"));
    let nobody = core.usage_of(CLAUDE, Some("nobody"));
    assert!(matches!(nobody, Err(Error::NoSuchAccount(_))), "{nobody:?}");

    // Every account of every agent with a reader is listed, the main one first.
    let listed: Vec<(String, Option<String>, Option<String>)> = core
        .account_usages()
        .expect("lists")
        .into_iter()
        .map(|entry| (entry.agent, entry.account, five_hour(&entry.usage)))
        .collect();
    let entry = |agent: &str, account: Option<&str>, used: Option<&str>| {
        (
            agent.into(),
            account.map(String::from),
            used.map(String::from),
        )
    };
    assert_eq!(
        listed,
        [
            entry(CLAUDE, None, Some("50")),
            entry(CLAUDE, Some("work"), Some("80")),
            entry("codex", None, None),
        ]
    );

    // A Swarmed started again reads each back from what its own sessions recorded.
    let again =
        Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens");
    let reread = again.usage_of(CLAUDE, Some("work")).expect("reads");
    assert_eq!(five_hour(&reread).as_deref(), Some("80"));
    let reread = again.account_usage().expect("reads");
    assert_eq!(five_hour(&reread).as_deref(), Some("50"));
}

fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    i64::try_from(since.expect("after 1970").as_secs()).expect("fits")
}

/// Calls [`Core::continue_due`] until it continues a session, for at most ten seconds.
async fn continued(core: &Core) -> Option<i64> {
    for _ in 0..100 {
        if let Some(id) = core.continue_due().expect("looks") {
            return Some(id);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    None
}

#[tokio::test]
async fn a_limit_holds_back_only_the_continuations_of_its_own_account() {
    let fx = fixture();
    let core = core_with_accounts(&fx, &["work"]).await;
    core.arrive().expect("arrives");
    task(&core, "one", AccountChoice::Main).await;
    let work = session(&core, "one", None, AccountChoice::Named("work".into()));
    let main = session(&core, "one", None, AccountChoice::Main);
    let refused = session(&core, "one", None, AccountChoice::Main);
    // Two sessions, one on each account, stopped by a limit that resets in a few seconds.
    for id in [work.id, main.id] {
        said(&core, id, "refuse 3").await;
        core.session_continue_at_reset(id)
            .expect("a limit stopped it");
    }
    // Then the main account's limit is heard to hold for ten minutes more.
    said(&core, refused.id, "refuse 600").await;
    let main_reset = now() + 600;

    let mut bus = core.subscribe();
    assert_eq!(continued(&core).await, Some(work.id));
    let events = turn(&mut bus, work.id).await;
    let at_reset = |event: &AgentEvent| matches!(event, AgentEvent::UserMessage { text, at_reset: true, .. } if text == CONTINUE_MESSAGE);
    assert!(events.iter().any(at_reset), "{events:?}");
    // Once its own continuation is due, which may be a second later, the main account's
    // session does not go on, and waits for its own account's reset instead.
    let waits = put_off(&core, main.id)
        .await
        .expect("waits for its account's reset");
    assert!((main_reset - 30..=main_reset).contains(&waits), "{waits}");
}

/// Calls [`Core::continue_due`], which is to continue nothing, until session `id` waits more
/// than a minute and a half, for at most ten seconds, and says until when it waits then.
async fn put_off(core: &Core, id: i64) -> Option<i64> {
    for _ in 0..100 {
        assert_eq!(core.continue_due().expect("looks"), None);
        let at = core.session(id).expect("exists").continue_at;
        if let Some(at) = at.filter(|at| *at > now() + 90) {
            return Some(at);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    None
}

/// What a start of each session was given, by the session's id: how many skills it has, and
/// its guidance.
type Given = Vec<(String, usize, String)>;

/// The scripted agent, keeping what each start was given.
#[derive(Debug, Default)]
struct Recording {
    agent: FakeBackend,
    given: Mutex<Given>,
}

impl AgentBackend for Recording {
    fn start(&self, spec: SessionSpec) -> swarmed_core::Result<AgentHandle> {
        let session = spec.env.0.iter().find(|(name, _)| name == SESSION_ENV);
        let session = session.map_or_default(|(_, id)| id.clone());
        let guidance = spec.append_system_prompt.clone().unwrap_or_default();
        if let Ok(mut given) = self.given.lock() {
            given.push((session, spec.skills, guidance));
        }
        self.agent.start(spec)
    }
}

impl Recording {
    /// The skills and guidance session `id` was started with.
    fn of(&self, id: i64) -> (usize, String) {
        let given = self.given.lock().expect("not poisoned");
        let start = given
            .iter()
            .find(|(session, ..)| *session == id.to_string());
        let (_, skills, guidance) = start.expect("started");
        (*skills, guidance.clone())
    }
}

/// Puts a skill called `name` in `folder`, as Claude Code keeps one.
fn skill_in(folder: &Path, name: &str) {
    let skill = folder.join(name);
    std::fs::create_dir_all(&skill).expect("makes the folder");
    let text =
        format!("---\nname: {name}\ndescription: Claude Code's own {name}.\n---\n\nDo it.\n");
    std::fs::write(skill.join("SKILL.md"), text).expect("writes the skill");
}

#[tokio::test]
async fn a_session_is_offered_skills_by_what_its_own_accounts_claude_code_has() {
    let fx = fixture();
    let recording = Arc::new(Recording::default());
    let held = Arc::clone(&recording);
    let backend: Arc<dyn AgentBackend> = held;
    let mut core = Core::with_backend(fx.paths.clone(), backend).expect("opens");
    core.set_tool_server(PathBuf::from("/usr/local/bin/swarmed"));
    core.project_add(&fx.repo, None).await.expect("adds");
    let work = dir_of(&fx, "work");
    core.account_add("work", CLAUDE, &work).expect("adds");
    task(&core, "one", AccountChoice::Main).await;
    // Swarmed's own `deploy` and `review`. The main account's Claude Code has a `review` of
    // its own, the account's a `deploy`: each is offered only the one it lacks.
    core.skill_save("deploy", "Ships the branch.", "Deploy it.")
        .expect("saves");
    core.skill_save("review", "Reads the diff.", "Review it.")
        .expect("saves");
    let main_home = fx.paths.claude_config.with_file_name(".claude");
    skill_in(&main_home.join("skills"), "review");
    skill_in(&work.join("skills"), "deploy");

    let on_main = session(&core, "one", None, AccountChoice::Main);
    let on_work = session(&core, "one", None, AccountChoice::Named("work".into()));
    for id in [on_main.id, on_work.id] {
        core.session_start(id, Auth::Subscription).expect("starts");
    }
    let offered = |guidance: &str, name: &str| guidance.contains(&format!("- `{name}`:"));
    let (skills, guidance) = recording.of(on_main.id);
    assert_eq!(skills, 1);
    assert!(
        offered(&guidance, "deploy") && !offered(&guidance, "review"),
        "{guidance}"
    );
    let (skills, guidance) = recording.of(on_work.id);
    assert_eq!(skills, 1);
    assert!(
        offered(&guidance, "review") && !offered(&guidance, "deploy"),
        "{guidance}"
    );

    // Started on the inherited environment, the account's directory is not set: its Claude
    // Code reads `~/.claude`, and so does what it is offered.
    let inherited = session(&core, "one", None, AccountChoice::Named("work".into()));
    core.session_start(inherited.id, Auth::Inherit)
        .expect("starts");
    let (_, guidance) = recording.of(inherited.id);
    assert!(
        offered(&guidance, "deploy") && !offered(&guidance, "review"),
        "{guidance}"
    );
}

/// Gives the Claude Code whose config file is `config` and whose folder is `home` three servers:
/// `<whose>-own`, a plugin's `<whose>-plugged` and, for the browser, `<whose>-browser`.
fn claude_servers(config: &Path, home: &Path, whose: &str) {
    std::fs::create_dir_all(home).expect("makes the folder");
    let command = format!("claude-{whose}");
    let servers = json!({ "mcpServers": {
        format!("{whose}-own"): { "command": command },
        format!("{whose}-browser"): { "command": "npx", "args": ["@playwright/mcp"] },
    }});
    std::fs::write(config, servers.to_string()).expect("writes");
    let plugin = json!({ format!("{whose}-plugged"): { "command": command } });
    common::claude_plugin(home, "tools", &plugin);
}

/// What the session `id` has of Claude Code's servers `names`, and of Codex's that go by them.
async fn servers_of(core: &Core, id: i64, names: [&str; 6]) -> Vec<String> {
    let mut runs = vec![];
    for name in names {
        runs.push(said(core, id, &format!("mcp: {name}")).await);
    }
    runs
}

#[tokio::test]
async fn a_session_is_given_servers_by_what_its_own_accounts_claude_code_has() {
    let fx = fixture();
    let mut core = core_with_accounts(&fx, &["work"]).await;
    other_agent(&mut core);
    let core = Arc::new(core);
    core.serve_session_tools().expect("serves");
    claude_servers(&fx.paths.claude_config, &common::claude_home(&fx), "main");
    let work = dir_of(&fx, "work");
    claude_servers(&work.join(".claude.json"), &work, "work");
    // Codex has one by each name but the browser's: what a session gets of these is not its own.
    let names = ["main-own", "main-plugged", "work-own", "work-plugged"];
    let table = |name: &&str| format!("[mcp_servers.{name}]\ncommand = \"codex\"\n");
    let codex: String = names.iter().map(table).collect();
    std::fs::write(&fx.paths.codex_config, codex).expect("writes");
    task(&core, "one", AccountChoice::Named("work".into())).await;
    let asked = [
        "main-own",
        "main-plugged",
        "main-browser",
        "work-own",
        "work-plugged",
        "work-browser",
    ];
    let pointed = |address: &str| format!("npx @playwright/mcp --cdp-endpoint {address}");

    // On the account: nothing by a name it has there, and its own browser server handed back.
    let on_work = session(&core, "one", None, AccountChoice::Default);
    let address = said(&core, on_work.id, "env: SWARMED_BROWSER").await;
    let given = servers_of(&core, on_work.id, asked).await;
    let own = pointed(&address);
    assert_eq!(given, ["codex", "codex", "none", "none", "none", &own]);

    // With an API key the account's directory is not set: that Claude Code reads the main
    // account's files, and so does what it is given.
    let with_key = session(&core, "one", None, AccountChoice::Default);
    core.session_start(with_key.id, Auth::ApiKey("made-up".into()))
        .expect("starts");
    let address = said(&core, with_key.id, "env: SWARMED_BROWSER").await;
    let given = servers_of(&core, with_key.id, asked).await;
    let own = pointed(&address);
    assert_eq!(given, ["none", "none", &own, "codex", "codex", "none"]);

    // Another agent's session is on no account of Claude Code's, whatever its task is on: what it
    // gets of Claude Code's is the main account's.
    let other = session(&core, "one", Some("other"), AccountChoice::Default);
    let address = said(&core, other.id, "env: SWARMED_BROWSER").await;
    let given = servers_of(&core, other.id, asked).await;
    let (main, shared) = ("claude-main", pointed(&address));
    assert_eq!(given, [main, main, &shared, "codex", "codex", "none"]);
}

/// A core whose `claude` is a stand-in that notes the configuration directory it was started
/// with and says it created a cloud session, for a repository on GitHub.
async fn core_with_cloud(fx: &common::Fixture, accounts: &[&str]) -> Core {
    let tools = fx.paths.data_dir.join("tools");
    std::fs::create_dir_all(&tools).expect("makes the folder");
    let script = r#"#!/bin/sh
printf '%s' "${CLAUDE_CONFIG_DIR-main}" > "$(dirname "$0")/account"
printf 'Created cloud session: Tidy up\r\nView: https://claude.ai/code/session_01ABC\r\n'
"#;
    common::executable(&tools.join("claude"), script);
    common::git(
        &fx.repo,
        &["remote", "add", "origin", "git@github.com:acme/tool.git"],
    );
    let mut core = core_with_accounts(fx, accounts).await;
    core.set_tool_dirs(vec![tools]);
    core
}

/// The configuration directory the stand-in `claude` was last started with, or `main`.
fn cloud_account(fx: &common::Fixture) -> String {
    let noted = fx.paths.data_dir.join("tools").join("account");
    std::fs::read_to_string(noted).expect("claude was started")
}

#[tokio::test]
async fn a_cloud_session_is_started_on_the_account_the_work_is_for() {
    let fx = fixture();
    let core = core_with_cloud(&fx, &["work"]).await;
    let work = dir_of(&fx, "work").to_string_lossy().into_owned();
    task(&core, "plain", AccountChoice::Main).await;
    let on_work = session(&core, "plain", None, AccountChoice::Named("work".into()));
    let to_claude = |task, session| CloudOrigin {
        task,
        session,
        provider: CloudProvider::Claude,
    };

    // A session delegates on its own account, whatever its task's.
    let from_session = to_claude(Some("plain"), Some(on_work.id));
    core.cloud_delegate("demo", "tidy up", from_session)
        .await
        .expect("delegates");
    assert_eq!(cloud_account(&fx), work);
    // With no session, the task's; with no task either, the repository's default.
    let from_task = to_claude(Some("plain"), None);
    core.cloud_delegate("demo", "tidy up", from_task)
        .await
        .expect("delegates");
    assert_eq!(cloud_account(&fx), "main");
    core.account_set_default("demo", Some("work"))
        .expect("sets");
    core.cloud_delegate("demo", "tidy up", to_claude(None, None))
        .await
        .expect("delegates");
    assert_eq!(cloud_account(&fx), work);
}

#[tokio::test]
async fn two_swarmeds_on_one_data_directory_add_and_remove_an_account_one_at_a_time() {
    let fx = fixture();
    let first = core_with_accounts(&fx, &["work"]).await;
    let second =
        Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens");
    let taken = second.account_add("work", CLAUDE, &dir_of(&fx, "elsewhere"));
    assert!(matches!(taken, Err(Error::AccountExists(name)) if name == "work"));
    task(&first, "one", AccountChoice::Named("work".into())).await;
    let in_use = second.account_remove("work");
    assert!(
        matches!(in_use, Err(Error::AccountInUse { .. })),
        "{in_use:?}"
    );

    // Both add the same name at once: one does, and the other is told it is taken.
    let (side, also) = (dir_of(&fx, "side"), dir_of(&fx, "side-too"));
    let (one, other) = std::thread::scope(|scope| {
        let one = scope.spawn(|| first.account_add("side", CLAUDE, &side));
        let other = scope.spawn(|| second.account_add("side", CLAUDE, &also));
        (one.join().expect("adds"), other.join().expect("adds"))
    });
    let taken = |added: &swarmed_core::Result<swarmed_core::Account>| matches!(added, Err(Error::AccountExists(name)) if name == "side");
    assert!(
        (one.is_ok() && taken(&other)) || (taken(&one) && other.is_ok()),
        "{one:?} {other:?}"
    );
    let named = first.accounts().expect("lists").into_iter().map(|a| a.name);
    assert_eq!(named.collect::<Vec<_>>(), ["side", "work"]);
}

#[tokio::test]
async fn an_account_added_again_under_a_removed_name_starts_from_its_own_figures() {
    let fx = fixture();
    let core = core_with_accounts(&fx, &["work"]).await;
    task(&core, "one", AccountChoice::Main).await;
    let on_work = session(&core, "one", None, AccountChoice::Named("work".into()));
    said(&core, on_work.id, "limit 80").await;
    let heard = core.usage_of(CLAUDE, Some("work")).expect("reads");
    assert_eq!(five_hour(&heard).as_deref(), Some("80"));

    core.session_delete(on_work.id).expect("deletes");
    core.account_remove("work").expect("removes");
    core.account_add("work", CLAUDE, &dir_of(&fx, "work-again"))
        .expect("adds");
    let fresh = core.usage_of(CLAUDE, Some("work")).expect("reads");
    assert_eq!(fresh, AccountUsage::default());
}
