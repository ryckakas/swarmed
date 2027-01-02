//! One question to an agent, outside every session, for the small things an agent can write for
//! the user: a title, a commit message, a guide. [`Core::asks`] is the one way to it.
//!
//! How an agent is asked is its backend's to say ([`AgentBackend::text_way`]):
//! - Unless its backend says otherwise, an agent is asked in a conversation of its own that Swarmed
//!   does not keep, held to words, with the user's keys. An agent the user added by hand needs
//!   nothing more to write.
//! - A backend with a call of its own for it, as Claude Code's has, hands that call over
//!   ([`TextWay::OwnCall`]). It is made on an account, and is given no keys.
//! - A backend may also say that there is nothing to ask ([`TextWay::Nothing`]), as the scripted
//!   one does.
//!
//! To add a kind of text:
//! - give it a [`TextKind`], and say what each way makes of it: [`question`], which tag a
//!   conversation puts round what the text is about; an agent's own call, how it is made;
//! - write its instructions, beside the others' in `agent/mod.rs`;
//! - call [`Core::asks`] once, where the text is wanted, and ask with the model and the time it
//!   is to have.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc::UnboundedReceiver;
use tokio::task::AbortHandle;

use crate::Core;
use crate::agent::{
    AgentBackend, AgentCommand, AgentEvent, Answering, Effort, SessionSpec, Supervision, TextAsked,
    TextKind, TextWay,
};
use crate::error::Result;
use crate::secrets::SecretEnv;

/// What the agent is told when it wants to use a tool: it was asked for words only.
const NO_TOOLS: &str = "Answer from what you were given, without using tools.";

/// Reads the agent's reply to the end of its turn, refusing every tool on the way. `None` if
/// the turn failed or the agent went away.
async fn reply(
    events: &mut UnboundedReceiver<AgentEvent>,
    commands: &tokio::sync::mpsc::UnboundedSender<AgentCommand>,
) -> Option<String> {
    let mut said = String::new();
    while let Some(event) = events.recv().await {
        match event {
            AgentEvent::Text { text } => said.push_str(&text),
            AgentEvent::PermissionRequest { request_id, .. } => {
                let reason = NO_TOOLS.to_string();
                commands
                    .send(AgentCommand::Deny { request_id, reason })
                    .ok();
            }
            AgentEvent::TurnDone { is_error, .. } => return (!is_error).then_some(said),
            AgentEvent::Exited { .. } => return None,
            _ => {}
        }
    }
    None
}

/// Ends the tasks that drive an agent and hold its process when it is dropped: when the answer
/// came, when the time ran out, or when whoever waited for the answer went away, as a side
/// question that is stopped does (`side.rs`).
struct Ending(Vec<AbortHandle>);

impl Drop for Ending {
    fn drop(&mut self) {
        for task in &self.0 {
            task.abort();
        }
    }
}

/// Starts `backend` as `spec` says, asks it `question` and returns what it answered, if it
/// did within `limit`. The agent is gone again when this returns, or when the future is
/// dropped before it does.
///
/// What it is asked about may be anything, a diff somebody else wrote for one, so it is held
/// to words whatever `spec` says of supervision: put into the mode of its own that plans or
/// only reads, and refused every tool it asks for. An agent with modes none of which holds it
/// back would run tools without asking; it is not started, and there is no answer.
async fn ask(
    backend: Arc<dyn AgentBackend>,
    spec: SessionSpec,
    question: String,
    limit: Duration,
) -> Option<String> {
    let spec = SessionSpec {
        supervision: Supervision::Plan,
        words_only: true,
        ..spec
    };
    let mut handle = backend.start(spec).ok()?;
    // Nobody listens to it once this ends, however it ends. An agent that took too long, or
    // was refused a tool and waits, would otherwise stay: it is ended for certain.
    let _ending = Ending(handle.tasks.clone());
    handle
        .commands
        .send(AgentCommand::UserMessage(question))
        .ok()?;
    let answer = tokio::time::timeout(limit, reply(&mut handle.events, &handle.commands)).await;
    answer.ok().flatten()
}

/// All a conversation is sent for `asked`. What the text is about is in a tag, so that it is
/// told apart from the instructions.
fn question(asked: &TextAsked) -> String {
    let TextAsked {
        instructions,
        input,
        ..
    } = asked;
    let tagged = |tag: &str| format!("{instructions}\n\n<{tag}>\n{input}\n</{tag}>");
    match asked.kind {
        TextKind::Title => tagged("request"),
        TextKind::CommitMessage | TextKind::PullRequest => tagged("changes"),
        // It comes in tags of its own, one for each of its parts.
        TextKind::Guide | TextKind::SideQuestion => format!("{instructions}\n\n{input}"),
    }
}

/// What `backend` answers to `asked` in a conversation of its own, with `keys` in its
/// environment and in no worktree.
fn in_conversation(backend: Arc<dyn AgentBackend>, keys: SecretEnv, asked: TextAsked) -> Answering {
    let question = question(&asked);
    let spec = SessionSpec {
        cwd: std::env::temp_dir(),
        model: asked.model,
        effort: Some(Effort::Low),
        env: keys,
        ..SessionSpec::default()
    };
    Box::pin(ask(backend, spec, question, asked.limit))
}

/// Whoever is asked for a short text, settled: what is left is to ask. It borrows nothing, so
/// that it can be awaited after the caller has gone on.
pub(crate) type Ask = Box<dyn FnOnce(TextAsked) -> Answering + Send>;

impl Core {
    /// Settles how `agent` is asked for a short text, before anything is read for it. `None` if
    /// there is nothing to ask, which each caller says in its own words. Refused for an agent that
    /// is not set up here.
    ///
    /// `account` looks up the configuration directory of the account it is for. Only an agent with
    /// a call of its own is asked on one, so only then is it looked up, and one that was removed
    /// refused; the keys are read for a conversation alone.
    pub(crate) fn asks(
        &self,
        agent: &str,
        account: impl FnOnce() -> Result<Option<PathBuf>>,
    ) -> Result<Option<Ask>> {
        // A statement of its own, which lets go of the agents: the account and the keys take other
        // locks, and the keychain may wait for the user.
        let backend = self.agents_now().backend(agent)?;
        let ask: Ask = match backend.text_way() {
            TextWay::Nothing => return Ok(None),
            TextWay::OwnCall(call) => {
                let account = account()?;
                Box::new(move |asked| call(asked, account))
            }
            TextWay::InConversation => {
                let keys = self.key_env()?;
                Box::new(move |asked| in_conversation(backend, keys, asked))
            }
        };
        Ok(Some(ask))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::process::Command;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    use serde_json::json;
    use tokio::sync::mpsc;

    use super::*;
    use crate::accounts::AccountChoice;
    use crate::agent::{AgentHandle, FakeBackend};
    use crate::agents::{AgentInfo, CLAUDE, Capabilities};
    use crate::error::Error;
    use crate::lock;
    use crate::secrets::SecretStore;
    use crate::sessions::SessionOptions;

    /// Says so when it is dropped: when the task that holds it has ended.
    struct Ended(Arc<AtomicBool>);

    impl Drop for Ended {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    /// An agent that takes a message and never answers, as one that hangs does.
    #[derive(Debug, Default)]
    struct Silent {
        ended: Arc<AtomicBool>,
    }

    impl AgentBackend for Silent {
        fn start(&self, _spec: SessionSpec) -> Result<AgentHandle> {
            let (said, events) = mpsc::unbounded_channel::<AgentEvent>();
            let (commands, heard) = mpsc::unbounded_channel();
            let ended = Ended(Arc::clone(&self.ended));
            let hangs = tokio::spawn(hang((said, heard, ended)));
            Ok(AgentHandle {
                events,
                commands,
                pid: None,
                tasks: vec![hangs.abort_handle()],
            })
        }
    }

    /// Keeps `held` and never ends by itself.
    async fn hang<T>(held: T) {
        std::future::pending::<()>().await;
        drop(held);
    }

    #[tokio::test]
    async fn an_agent_that_does_not_answer_in_time_gives_none_and_is_ended() {
        let silent = Silent::default();
        let ended = Arc::clone(&silent.ended);
        let limit = Duration::from_millis(20);
        let spec = SessionSpec::default();
        let answer = ask(Arc::new(silent), spec, "name this".into(), limit).await;
        assert_eq!(answer, None);
        // Aborted, which takes effect once the task is next looked at.
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(ended.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn an_agent_whose_answer_nobody_waits_for_any_more_is_ended() {
        let silent = Silent::default();
        let ended = Arc::clone(&silent.ended);
        let limit = Duration::from_secs(600);
        let spec = SessionSpec::default();
        let asking = ask(Arc::new(silent), spec, "name this".into(), limit);
        // Whoever waited went away long before the limit: the future is dropped mid-wait.
        let gone = tokio::time::timeout(Duration::from_millis(20), asking).await;
        assert!(gone.is_err(), "the silent agent answered");
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(ended.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn a_conversation_for_a_text_gets_the_time_that_is_asked_and_no_more() {
        let silent = Silent::default();
        let ended = Arc::clone(&silent.ended);
        let asked = TextAsked {
            kind: TextKind::Title,
            instructions: "Name this.",
            input: "fix the login".to_string(),
            model: None,
            limit: Duration::from_millis(50),
        };
        let answer = in_conversation(Arc::new(silent), SecretEnv::default(), asked);
        let answer = tokio::time::timeout(Duration::from_secs(10), answer).await;
        assert_eq!(answer.expect("gives up by itself"), None);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(ended.load(Ordering::SeqCst), "the agent is still there");
    }

    /// An agent that asks to use a tool before it answers, and keeps all it is told.
    #[derive(Debug, Clone, Default)]
    struct Reaching {
        started: Arc<AtomicBool>,
        told: Arc<Mutex<Vec<AgentCommand>>>,
    }

    /// Answers as `reaching` all that comes by `commands`.
    async fn reaches(
        reaching: Reaching,
        mut commands: UnboundedReceiver<AgentCommand>,
        events: mpsc::UnboundedSender<AgentEvent>,
    ) {
        while let Some(command) = commands.recv().await {
            lock(&reaching.told).push(command.clone());
            let send = |event| drop(events.send(event));
            after(&command).into_iter().for_each(send);
        }
    }

    /// What [`Reaching`] says to `command`: that it wants to read a file to the message, and its
    /// answer to whatever is decided of that.
    fn after(command: &AgentCommand) -> Vec<AgentEvent> {
        if matches!(command, AgentCommand::UserMessage(_)) {
            return vec![AgentEvent::PermissionRequest {
                request_id: "r1".to_string(),
                tool_name: "Read".to_string(),
                input: json!({ "file_path": "/etc/hosts" }),
                description: None,
                mcp_call: None,
            }];
        }
        let text = "Said without it.".to_string();
        let done = AgentEvent::TurnDone {
            is_error: false,
            result: None,
            cost_usd: None,
            duration_ms: None,
            tokens: None,
        };
        vec![AgentEvent::Text { text }, done]
    }

    impl AgentBackend for Reaching {
        fn start(&self, _spec: SessionSpec) -> Result<AgentHandle> {
            self.started.store(true, Ordering::SeqCst);
            let (said, events) = mpsc::unbounded_channel();
            let (commands, heard) = mpsc::unbounded_channel();
            let turns = tokio::spawn(reaches(self.clone(), heard, said));
            Ok(AgentHandle {
                events,
                commands,
                pid: None,
                tasks: vec![turns.abort_handle()],
            })
        }
    }

    #[tokio::test]
    async fn a_tool_the_agent_asks_for_is_refused_and_it_is_told_to_answer_without() {
        let reaching = Reaching::default();
        let told = Arc::clone(&reaching.told);
        let limit = Duration::from_secs(10);
        let spec = SessionSpec::default();
        let answer = ask(Arc::new(reaching), spec, "name this".into(), limit).await;
        assert_eq!(answer.as_deref(), Some("Said without it."));
        let refused = AgentCommand::Deny {
            request_id: "r1".to_string(),
            reason: "Answer from what you were given, without using tools.".to_string(),
        };
        let asked = AgentCommand::UserMessage("name this".to_string());
        assert_eq!(*lock(&told), [asked, refused]);
    }

    /// A place for keys that cannot be read, such as a keychain the user does not open.
    #[derive(Debug)]
    struct Locked;

    impl Locked {
        fn refused<T>() -> Result<T> {
            Err(Error::Secrets("it is locked".to_string()))
        }
    }

    impl SecretStore for Locked {
        fn get(&self, _name: &str) -> Result<Option<String>> {
            Self::refused()
        }

        fn set(&self, _name: &str, _value: &str) -> Result<()> {
            Self::refused()
        }

        fn delete(&self, _name: &str) -> Result<()> {
            Self::refused()
        }
    }

    /// Stands in for Claude Code's one call for a short text.
    #[derive(Debug)]
    struct StandIn;

    impl StandIn {
        /// Has one asked in place of Claude Code from now on, which answers all it is asked.
        fn put_in(core: &mut Core) {
            let claude = core.agents().into_iter().find(|agent| agent.id == CLAUDE);
            let writes = Arc::new(FakeBackend::writing(Self::answer));
            core.add_agent(claude.expect("is there"), writes);
            core.set_names_sessions();
        }

        fn answer(_: TextAsked, _: Option<PathBuf>) -> Answering {
            Box::pin(std::future::ready(Some("Written".to_string())))
        }
    }

    fn git(dir: &Path, args: &[&str]) {
        let identity = ["-c", "user.name=Test", "-c", "user.email=test@example.com"];
        let git = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(identity)
            .args(args)
            .status();
        assert!(git.expect("runs git").success(), "git {args:?}");
    }

    /// A core in `dir` whose keys cannot be read, with a stand-in for Claude Code, `other` beside
    /// it, no `gh`, and a task that has a commit and a new file.
    fn with_locked_keys(dir: &Path, other: Reaching) -> Core {
        let repo = dir.join("demo");
        std::fs::create_dir(&repo).expect("makes");
        git(&repo, &["init", "--quiet", "-b", "main"]);
        git(&repo, &["commit", "--quiet", "--allow-empty", "-m", "init"]);
        git(&repo, &["switch", "--quiet", "-c", "one"]);
        git(
            &repo,
            &["commit", "--quiet", "--allow-empty", "-m", "feat: one"],
        );
        std::fs::write(repo.join("notes.txt"), "one\n").expect("writes");

        let paths = crate::own_config::tests::paths_in(&dir.join("data"));
        let mut core = Core::with_backend(paths, Arc::new(FakeBackend::default())).expect("opens");
        StandIn::put_in(&mut core);
        let info = AgentInfo {
            id: "other".into(),
            name: "Other".into(),
            models: vec![],
            model_default: None,
            account_models: std::collections::BTreeMap::new(),
            default_model: None,
            capabilities: Capabilities::default(),
            usage: None,
        };
        core.add_agent(info, Arc::new(other));
        core.set_tool_dirs(vec![]);
        core.secrets = Box::new(Locked);
        let store = core.store();
        let project = store.project_insert("demo", &repo).expect("inserts");
        let task = crate::store::NewTask {
            project_id: project.id,
            name: "one",
            branch: "one",
            base_ref: "main",
            worktree_path: &repo,
            slot: 1,
            environment: None,
            branch_made: true,
            issue: None,
            tracker_issue: None,
            fetched_head: None,
            account: None,
            group_task: None,
        };
        store.task_insert(&task).expect("inserts");
        drop(store);
        core
    }

    /// What comes of asking `agent` for a title, a commit message, a pull request's text, a guide
    /// and a side question, in this order: each text, or why there is none.
    async fn each_asked(core: &Core, agent: &str) -> [String; 5] {
        let options = SessionOptions {
            agent: Some(agent.to_string()),
            ..SessionOptions::default()
        };
        let id = core.session_new("demo", "one", &options).expect("new").id;
        let mut settings = core.settings().expect("reads");
        settings.guide_agent = agent.to_string();
        core.set_settings(&settings).expect("saves");

        let account = AccountChoice::Default;
        let named = core.task_name_for("demo", "fix it", Some(agent), &account);
        let title = named.await.map(|naming| {
            let none = || "no name".to_string();
            naming.map_or_else(none, |naming| naming.title)
        });
        let commit = core.task_commit_message("demo", "one", Some(id)).await;
        let pull = core.task_pull_message("demo", "one", Some(id)).await;
        let guide = core.project_review_guide_write("demo", 12).await;
        let side = core.session_side_question(id, &[], "what?").await;
        let texts = [
            title,
            commit,
            pull.map(|draft| draft.title),
            guide.map(|guide| guide.head),
            side.map(|answer| answer.answer),
        ];
        let told = |text: Result<String>| text.unwrap_or_else(|error| error.to_string());
        texts.map(told)
    }

    #[tokio::test]
    async fn the_keys_are_read_for_a_conversation_and_never_for_claude_codes_own_call() {
        let dir = tempfile::tempdir().expect("temp dir");
        let other = Reaching::default();
        let core = with_locked_keys(dir.path(), other.clone());

        let [title, commit, pull, guide, side] = each_asked(&core, CLAUDE).await;
        assert_eq!([title, commit, pull, side], ["Written"; 4]);
        // Who writes the guide was settled: what is missing is the pull request.
        assert!(guide.contains("`gh` is not installed"), "{guide}");

        let refused = "the key store failed: it is locked";
        let others = each_asked(&core, "other").await;
        assert_eq!(others, ["no name", refused, refused, refused, refused]);
        assert!(!other.started.load(Ordering::SeqCst), "it was asked");
    }
}
