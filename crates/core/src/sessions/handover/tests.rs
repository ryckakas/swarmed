//! A message on its way to an agent while that ends, is stopped or is started again, each brought
//! about at the moment it matters: the message is held where its worktree is looked at, between
//! being recorded and being handed over. The agent says only what the test has it say.

use std::fs::File;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc as blocking;
use std::time::Duration;

use tokio::sync::broadcast;
use tokio::task::JoinHandle;

use super::*;
use crate::agent::{
    AgentBackend, AgentHandle, Auth, BackgroundState, Effort, SessionSpec, TokenPhase, Tokens,
};
use crate::builtin_mcp::RepoloreUse;
use crate::schedules::{RunKind, Went};
use crate::server_name::ServerName;
use crate::sessions::{
    Launched, Restart, SessionOptions, SessionSettings, SessionStatus, Shared, relaunch,
};
use crate::{Attached, CLAUDE, Core, Delivery, NewTaskOptions, SessionEvent, hooks};

/// Agents that say and do nothing by themselves, those started and not taken yet.
#[derive(Debug, Default)]
struct Quiet(Mutex<Vec<Agent>>);

/// One of them, as the test has it speak and listen.
#[derive(Debug)]
struct Agent {
    /// What it was started with.
    spec: SessionSpec,
    says: mpsc::UnboundedSender<AgentEvent>,
    commands: mpsc::UnboundedReceiver<AgentCommand>,
}

impl AgentBackend for Quiet {
    fn start(&self, spec: SessionSpec) -> Result<AgentHandle> {
        let (says, events) = mpsc::unbounded_channel();
        let (told, commands) = mpsc::unbounded_channel();
        lock(&self.0).push(Agent {
            spec,
            says,
            commands,
        });
        Ok(AgentHandle {
            events,
            commands: told,
            pid: None,
            tasks: vec![],
        })
    }
}

impl Agent {
    fn says(&self, event: AgentEvent) {
        self.says.send(event).expect("followed");
    }

    /// The next message it is sent.
    async fn is_sent(&mut self) -> String {
        let mut said = None;
        while said.is_none() {
            said = message_in(soon(self.commands.recv()).await.expect("runs"));
        }
        said.expect("looked for")
    }

    /// The messages it was sent by now and that were not asked for yet.
    fn was_sent(&mut self) -> Vec<String> {
        let commands = std::iter::from_fn(|| self.commands.try_recv().ok());
        commands.filter_map(message_in).collect()
    }
}

fn message_in(command: AgentCommand) -> Option<String> {
    match command {
        AgentCommand::UserMessage(text) => Some(text),
        _ => None,
    }
}

/// How long to wait for what is to happen before the test fails.
const LONG: Duration = Duration::from_secs(10);

const EXITED: AgentEvent = AgentEvent::Exited {
    code: Some(143),
    stderr: String::new(),
    signal: None,
};

/// The end of an agent that was stopped.
const STOPPED: AgentEvent = AgentEvent::Exited {
    code: None,
    stderr: String::new(),
    signal: None,
};

/// The end of an agent that a signal killed, whoever sent it.
const KILLED: AgentEvent = AgentEvent::Exited {
    code: None,
    stderr: String::new(),
    signal: Some(9),
};

const DONE: AgentEvent = AgentEvent::TurnDone {
    is_error: false,
    result: None,
    cost_usd: None,
    duration_ms: None,
    tokens: None,
};

/// Said of what an earlier turn left running.
fn still_running() -> AgentEvent {
    AgentEvent::Background {
        task_id: "b1".into(),
        description: "the server".into(),
        kind: "local_bash".into(),
        state: BackgroundState::Running,
        summary: None,
        tool_use_id: None,
        output_file: None,
        moved: false,
        unstoppable: false,
    }
}

fn exited(event: &AgentEvent) -> bool {
    matches!(event, AgentEvent::Exited { .. })
}

fn turn_over(event: &AgentEvent) -> bool {
    matches!(event, AgentEvent::TurnDone { .. })
}

/// Whether `event` is the message `text` as it was recorded.
fn is_message(event: &AgentEvent, text: &str) -> bool {
    matches!(event, AgentEvent::UserMessage { text: said, .. } if said == text)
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

/// A session on [`Quiet`] in a worktree of its own.
struct Bench {
    dir: tempfile::TempDir,
    core: Arc<Core>,
    quiet: Arc<Quiet>,
    id: i64,
    bus: broadcast::Receiver<SessionEvent>,
}

/// What a message waits for on its way to its agent, until this is dropped.
struct Held(#[expect(dead_code, reason = "dropped with it")] blocking::Sender<()>);

impl Bench {
    async fn new() -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let repo = dir.path().join("demo");
        std::fs::create_dir(&repo).expect("makes");
        git(&repo, &["init", "--quiet", "-b", "main"]);
        git(&repo, &["commit", "--quiet", "--allow-empty", "-m", "init"]);
        let data = dir.path().join("data");
        std::fs::create_dir(&data).expect("makes");
        let paths = crate::own_config::tests::paths_in(&data);
        let quiet = Arc::new(Quiet::default());
        let backend: Arc<Quiet> = Arc::clone(&quiet);
        let core = Core::with_backend(paths, backend).expect("opens");
        core.project_add(&repo, None).await.expect("adds");
        core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
            .await
            .expect("makes");
        let session = core.session_new("demo", "one", &SessionOptions::default());
        Self {
            dir,
            id: session.expect("creates").id,
            bus: core.subscribe(),
            core: Arc::new(core),
            quiet,
        }
    }

    /// Starts the session's agent.
    fn start(&self) -> Agent {
        let started = self.core.session_start(self.id, Auth::default());
        started.expect("starts");
        self.started().expect("an agent was started")
    }

    /// The agent started last, if the test does not have it yet.
    fn started(&self) -> Option<Agent> {
        lock(&self.quiet.0).pop()
    }

    /// Has messages wait on their way to the agent from now on.
    fn hold(&self) -> Held {
        let live = Arc::clone(&self.core.live);
        held(move |until_let_go| {
            let _known = lock(&live.branches_known);
            until_let_go();
        })
    }

    /// Has whoever sends from a queue wait before it does from now on.
    fn hold_queues(&self) -> Held {
        let live = Arc::clone(&self.core.live);
        held(move |until_let_go| {
            let _pressing = live.queues.pressing();
            until_let_go();
        })
    }

    /// Sends `text` as left by a session, and waits until it is recorded.
    async fn sends(&mut self, text: &'static str) -> JoinHandle<Result<Reached>> {
        let origin = Origin::from_session(Some(self.id));
        let sent = self.has(move |core, id| core.send_as(id, text, origin));
        self.heard(|event| is_message(event, text)).await;
        sent
    }

    /// Has the core do something for the session that may have to wait.
    fn has<T: Send + 'static>(
        &self,
        does: impl FnOnce(&Core, i64) -> T + Send + 'static,
    ) -> JoinHandle<T> {
        let (core, id) = (Arc::clone(&self.core), self.id);
        tokio::task::spawn_blocking(move || does(&core, id))
    }

    /// Has the agent end by itself, and waits until that is heard.
    async fn ends(&mut self, agent: &Agent) {
        agent.says(EXITED);
        self.heard(exited).await;
    }

    /// Waits until `holds` does, which something under way brings about.
    async fn until(&self, holds: impl Fn(&Self) -> bool) {
        soon(until(|| holds(self))).await;
    }

    /// Waits until the end of run number `run` has been dealt with.
    async fn until_over(&self, run: u64) {
        let live = &self.core.live;
        let given = |_: &Self| lock(&live.handovers.runs).contains_key(&run);
        self.until(|bench| !given(bench)).await;
        // Let go of once all is done.
        drop(lock(&live.handover(self.id)));
    }

    /// Sends `text`, which nothing holds up.
    fn send(&self, text: &str) -> Reached {
        let sent = self.core.send_as(self.id, text, Origin::default());
        sent.expect("sends")
    }

    /// Has `agent` say that its turn ended well, and waits until that is heard.
    async fn turn_ends(&mut self, agent: &Agent) {
        agent.says(DONE);
        self.heard(turn_over).await;
    }

    /// Sends `text`, and gives what `agent` is sent for it once its turn is over.
    async fn told(&mut self, agent: &mut Agent, text: &str) -> String {
        assert_eq!(self.send(text), Reached::Agent);
        let sent = agent.is_sent().await;
        self.turn_ends(agent).await;
        sent
    }

    /// Moves the task's worktree to the new branch `name`, as the user does by hand.
    fn moves_to(&self, name: &str) {
        let worktree = self.dir.path().join("data/worktrees/demo/one");
        git(&worktree, &["switch", "--quiet", "-c", name]);
    }

    /// Gives the model all there is to tell it with its next message but what a terminal printed:
    /// the worktree moves, and the session gets a role and a session it works for.
    fn changes_all(&self) {
        self.moves_to("moved");
        let options = SessionOptions::default();
        let parent = self.core.session_new("demo", "one", &options);
        let parent = parent.expect("creates").id;
        let changed = self.core.session_set_parent(self.id, Some(parent));
        changed.expect("changes");
        let changed = self.core.session_set_role(self.id, Some("implementer"));
        changed.expect("changes");
    }

    /// The id of the message that waits first in the queue.
    fn first_waiting(&self) -> u64 {
        self.core.session_queue(self.id).expect("reads")[0].id
    }

    /// Waits for an event of the session that `pick` picks.
    async fn heard(&mut self, pick: impl Fn(&AgentEvent) -> bool) -> AgentEvent {
        let mut published = soon(self.bus.recv()).await.expect("open");
        while published.session_id != self.id || !pick(&published.event) {
            published = soon(self.bus.recv()).await.expect("open");
        }
        published.event
    }

    /// What waits in the queue, and which session left it.
    fn waiting(&self) -> Vec<(String, Option<i64>)> {
        let queue = self.core.session_queue(self.id).expect("reads");
        let waiting = queue.into_iter().map(|it| (it.text, it.from_session));
        waiting.collect()
    }

    fn status(&self) -> SessionStatus {
        self.core.session(self.id).expect("reads").status
    }

    /// Has a signal kill `agent`, and gives its end as it is recorded, how the session stands then
    /// and whether it is unread.
    async fn killed(&mut self, agent: &Agent) -> (AgentEvent, SessionStatus, bool) {
        agent.says(KILLED);
        self.heard(exited).await;
        let events = self.core.session_events(self.id).expect("reads");
        let end = events.into_iter().rfind(exited).expect("recorded");
        let session = self.core.session(self.id).expect("reads");
        (end, session.status, session.unread)
    }

    fn runs(&self) -> bool {
        self.core.live.is_running(self.id)
    }

    /// The turns the session recorded as over because its agent was stopped.
    fn turns_ended_for_it(&self) -> usize {
        let events = self.core.session_events(self.id).expect("reads");
        let ended = |event: &&AgentEvent| {
            matches!(event, AgentEvent::TurnDone { is_error: true, result: Some(why), .. }
                if why == "the agent was stopped")
        };
        events.iter().filter(ended).count()
    }
}

/// Has `holds` take a lock and hold it for as long as what it is given runs, which is until the
/// result is dropped. In a thread of its own: no lock may be held where the test awaits something.
fn held(holds: impl FnOnce(&dyn Fn()) + Send + 'static) -> Held {
    let (says, has_it) = blocking::channel();
    let (let_go, waits) = blocking::channel::<()>();
    let until_let_go = move || {
        says.send(()).expect("waited for");
        waits.recv().ok();
    };
    std::thread::spawn(move || holds(&until_let_go));
    has_it.recv().expect("taken");
    Held(let_go)
}

/// What came of something the core was to do.
async fn came<T>(done: JoinHandle<T>) -> T {
    soon(done).await.expect("did not panic")
}

/// What comes of `awaited`, failing instead of waiting for ever.
async fn soon<T>(awaited: impl Future<Output = T>) -> T {
    let came = tokio::time::timeout(LONG, awaited).await;
    came.expect("came about")
}

async fn until(holds: impl Fn() -> bool) {
    while !holds() {
        tokio::task::yield_now().await;
    }
}

#[tokio::test]
async fn a_message_whose_agent_ended_before_it_had_it_waits_first_in_the_queue() {
    let mut bench = Bench::new().await;
    let agent = bench.start();
    bench
        .core
        .session_enqueue(bench.id, "later")
        .expect("queues");
    let held = bench.hold();
    let sent = bench.sends("first").await;
    bench.ends(&agent).await;
    drop(held);
    assert_eq!(came(sent).await.expect("waits"), Reached::Queue);
    let left = ("first".to_string(), Some(bench.id));
    assert_eq!(bench.waiting(), [left, ("later".to_string(), None)]);
    assert_eq!(
        (bench.runs(), bench.status()),
        (false, SessionStatus::Errored)
    );
}

#[tokio::test]
async fn a_message_whose_agent_ended_goes_after_the_turn_of_an_agent_started_since() {
    let mut bench = Bench::new().await;
    let agent = bench.start();
    let held = bench.hold();
    let first = bench.sends("first").await;
    bench.ends(&agent).await;
    let mut next = bench.start();
    let second = bench.sends("second").await;
    drop(held);
    assert_eq!(came(first).await.expect("waits"), Reached::Queue);
    assert_eq!(came(second).await.expect("goes"), Reached::Agent);
    assert_eq!(next.was_sent(), ["second"]);
    assert_eq!(bench.waiting(), [("first".to_string(), Some(bench.id))]);
    assert_eq!(bench.status(), SessionStatus::Working);

    next.says(DONE);
    assert_eq!(next.is_sent().await, "first");
    assert_eq!(bench.waiting(), []);
}

/// Has the user stop the agent of a session with a message on its way to it. The agent has gone
/// before the message gets nowhere if `gone`, else after it, and another was started before both if
/// `replaced`.
async fn stopped_meanwhile(gone: bool, replaced: bool) {
    let how = format!("gone {gone}, replaced {replaced}");
    let mut bench = Bench::new().await;
    let agent = bench.start();
    let held = bench.hold();
    let sent = bench.sends("hello").await;
    let run = bench.core.live.run_of(bench.id).expect("runs");
    bench.core.session_stop(bench.id);
    let mut next = replaced.then(|| bench.start());
    let goes = async || {
        agent.says(STOPPED);
        bench.until_over(run).await;
    };
    if gone {
        goes().await;
    }
    drop(held);
    let refused = came(sent).await;
    assert!(
        matches!(refused, Err(Error::AgentStopped(_))),
        "{refused:?}"
    );
    if !gone {
        goes().await;
    }
    assert_eq!(bench.status(), SessionStatus::Idle, "{how}");
    assert_eq!(bench.waiting(), [], "{how}");
    assert_eq!(bench.turns_ended_for_it(), usize::from(replaced), "{how}");
    let heard = next.as_mut().map_or_default(Agent::was_sent);
    assert_eq!(heard, Vec::<String>::new(), "{how}");
}

#[tokio::test]
async fn a_message_whose_agent_the_user_stopped_goes_nowhere_and_leaves_no_turn() {
    stopped_meanwhile(false, false).await;
    stopped_meanwhile(true, false).await;
    stopped_meanwhile(false, true).await;
    stopped_meanwhile(true, true).await;
}

#[tokio::test]
async fn an_agent_started_after_a_message_got_nowhere_shows_no_turn_of_the_one_before() {
    let mut bench = Bench::new().await;
    let agent = bench.start();
    let held = bench.hold();
    let sent = bench.sends("hello").await;
    bench.core.session_stop(bench.id);
    drop(held);
    assert!(came(sent).await.is_err());
    let _next = bench.start();
    agent.says(STOPPED);
    bench.heard(turn_over).await;
    assert_eq!((bench.runs(), bench.status()), (true, SessionStatus::Idle));
}

#[tokio::test]
async fn the_turn_of_an_agent_with_a_message_of_its_own_is_left_alone() {
    let mut bench = Bench::new().await;
    let agent = bench.start();
    let run = bench.core.live.run_of(bench.id).expect("runs");
    let held = bench.hold();
    let first = bench.sends("first").await;
    bench.core.session_stop(bench.id);
    let mut next = bench.start();
    let second = bench.sends("second").await;
    drop(held);
    assert!(came(first).await.is_err());
    assert_eq!(came(second).await.expect("goes"), Reached::Agent);
    agent.says(STOPPED);
    bench.until_over(run).await;
    assert_eq!(next.was_sent(), ["second"]);
    assert_eq!(bench.turns_ended_for_it(), 0);
    assert_eq!(bench.status(), SessionStatus::Working);
}

#[tokio::test]
async fn an_agent_is_not_started_again_while_a_message_is_on_its_way_to_it() {
    let mut bench = Bench::new().await;
    let mut agent = bench.start();
    let held = bench.hold();
    let sent = bench.sends("first").await;
    // As whoever changes a setting does who read the session just before the message came.
    let (live, store) = (&bench.core.live, &bench.core.store);
    live.restart_when_idle(store, bench.id, SessionStatus::Idle, Restart::Settings);
    drop(held);
    assert_eq!(came(sent).await.expect("goes"), Reached::Agent);
    assert_eq!(agent.is_sent().await, "first");

    bench
        .core
        .session_enqueue(bench.id, "second")
        .expect("queues");
    agent.says(DONE);
    bench.heard(|event| is_message(event, "second")).await;
    let mut next = bench.started().expect("started again");
    assert_eq!(next.is_sent().await, "second");
    assert_eq!(agent.was_sent(), Vec::<String>::new());
}

/// Starts the session's agent again in place of `agent`, as the end of a turn does that found
/// changed settings and a waiting message.
fn replaces(bench: &Bench, agent: &Agent) -> Launched {
    let core = &bench.core;
    let backend: Arc<Quiet> = Arc::clone(&bench.quiet);
    let shared = Shared {
        store: Arc::clone(&core.store),
        live: Arc::clone(&core.live),
        terminals: Arc::clone(&core.terminals),
        paths: core.paths.clone(),
        spool: core.paths.view_spool(bench.id),
        agent: CLAUDE.to_string(),
        backend,
        spec: agent.spec.clone(),
        repolore: RepoloreUse::None,
        devices: None,
        server: ServerName::Plain,
        reread: None,
    };
    relaunch(&shared, bench.id, Restart::Settings).expect("starts, or need not")
}

#[tokio::test]
async fn an_agent_is_replaced_between_turns_only() {
    let mut bench = Bench::new().await;
    let agent = bench.start();
    // A message came after the turn's end was looked at.
    let held = bench.hold();
    let sent = bench.sends("first").await;
    assert_eq!(replaces(&bench, &agent), Launched::Not);
    drop(held);
    assert_eq!(came(sent).await.expect("goes"), Reached::Agent);
    assert!(bench.started().is_none(), "replaced");

    // Its turn's end sees to it, and with nothing to send the agent is only stopped.
    agent.says(DONE);
    bench.until(|bench| !bench.runs()).await;
    assert_eq!(replaces(&bench, &agent), Launched::Not);
    assert!(bench.started().is_none(), "started though it was stopped");

    let next = bench.start();
    assert_eq!(replaces(&bench, &next), Launched::Runs);
    assert!(bench.started().is_some(), "not replaced");
}

#[tokio::test]
async fn an_agent_between_turns_is_stopped_for_new_settings_at_once() {
    let bench = Bench::new().await;
    let _agent = bench.start();
    let (live, store) = (&bench.core.live, &bench.core.store);
    live.restart_when_idle(store, bench.id, SessionStatus::Idle, Restart::Settings);
    assert!(!bench.runs());
}

// On threads of its own: a message sent too early would wait where the first is held, and have the
// test wait for ever rather than fail.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_turn_the_agent_ends_meanwhile_sends_nothing_ahead_of_the_message() {
    let mut bench = Bench::new().await;
    let mut agent = bench.start();
    bench
        .core
        .session_enqueue(bench.id, "later")
        .expect("queues");
    let held = bench.hold();
    let sent = bench.sends("first").await;
    // Of a turn it began by itself.
    agent.says(DONE);
    bench.heard(turn_over).await;
    // Its end has been dealt with by the time what comes after it is recorded.
    agent.says(still_running());
    bench
        .heard(|event| matches!(event, AgentEvent::Background { .. }))
        .await;
    drop(held);
    assert_eq!(came(sent).await.expect("goes"), Reached::Agent);
    assert_eq!(agent.was_sent(), ["first"]);
    agent.says(DONE);
    assert_eq!(agent.is_sent().await, "later");
}

#[tokio::test]
async fn a_message_for_no_agent_is_refused_with_nothing_recorded() {
    let bench = Bench::new().await;
    let before = bench.core.session_events(bench.id).expect("reads");
    let sent = bench.core.send_as(bench.id, "hello", Origin::default());
    assert!(matches!(sent, Err(Error::SessionNotRunning(_))), "{sent:?}");
    let after = bench.core.session_events(bench.id).expect("reads");
    assert_eq!((after, bench.waiting()), (before, vec![]));
}

#[tokio::test]
async fn a_message_on_its_way_as_its_agent_ended_goes_behind_those_it_was_sent_before() {
    let mut bench = Bench::new().await;
    let agent = bench.start();
    assert_eq!(bench.send("first"), Reached::Agent);
    let held = bench.hold();
    let sent = bench.sends("second").await;
    bench.ends(&agent).await;
    drop(held);
    assert_eq!(came(sent).await.expect("waits"), Reached::Queue);
    let left = [
        ("first".to_string(), None),
        ("second".to_string(), Some(bench.id)),
    ];
    assert_eq!(bench.waiting(), left);
}

#[tokio::test]
async fn a_message_its_agent_takes_no_more_waits_once_behind_those_it_was_sent_before() {
    let mut bench = Bench::new().await;
    let mut agent = bench.start();
    assert_eq!(bench.send("first"), Reached::Agent);
    agent.commands.close();
    // Its end is not known yet, and still nobody is told that it has the message.
    assert_eq!(bench.send("second"), Reached::Queue);
    assert_eq!(bench.waiting(), [("second".to_string(), None)]);
    bench.ends(&agent).await;
    let left = ["first", "second"].map(|text| (text.to_string(), None));
    assert_eq!(bench.waiting(), left);
    assert_eq!(bench.status(), SessionStatus::Errored);
}

/// Sends a message, has the agent say `events` and end by itself, and says what waits then.
async fn left_after(events: Vec<AgentEvent>) -> Vec<String> {
    left_of(&["hello"], events).await
}

/// What waits of `texts`, sent one after the other to an agent that says `events` and ends by
/// itself.
async fn left_of(texts: &[&str], events: Vec<AgentEvent>) -> Vec<String> {
    let mut bench = Bench::new().await;
    let agent = bench.start();
    for text in texts {
        assert_eq!(bench.send(text), Reached::Agent);
    }
    let said = format!("{events:?}");
    for event in events {
        agent.says(event);
    }
    bench.ends(&agent).await;
    assert_eq!(bench.status(), SessionStatus::Errored, "{said}");
    bench.waiting().into_iter().map(|(text, _)| text).collect()
}

fn opened() -> AgentEvent {
    AgentEvent::Init {
        agent_session_id: "conversation-1".into(),
        model: "made-up".into(),
        permission_mode: "default".into(),
        api_key_source: "none".into(),
        mcp_servers: vec![],
        skills: 0,
        slash_commands: vec![],
        capabilities: vec![],
        agent_version: None,
    }
}

#[tokio::test]
async fn a_message_waits_again_if_its_agent_ended_with_no_sign_of_a_turn() {
    let of_earlier = AgentEvent::Sub {
        parent: "toolu_1".into(),
        event: Box::new(AgentEvent::Text { text: "hi".into() }),
    };
    let between_turns = [
        AgentEvent::Suggestion { text: "hi".into() },
        still_running(),
        AgentEvent::ModelsListed { models: vec![] },
        of_earlier,
    ];
    assert_eq!(left_after(vec![]).await, ["hello"]);
    assert_eq!(left_after(vec![opened()]).await, ["hello"]);
    assert_eq!(left_after(between_turns.to_vec()).await, ["hello"]);
}

#[tokio::test]
async fn that_claude_code_opened_the_conversation_says_it_took_in_the_command_whose_turn_it_is() {
    let command = "/ultrareview 12";
    let nothing = Vec::<String>::new();
    assert_eq!(left_of(&[command], vec![]).await, [command]);
    assert_eq!(left_of(&[command], vec![opened()]).await, nothing);
    assert_eq!(
        left_of(&[command, "hello"], vec![opened()]).await,
        ["hello"]
    );
    // The turn of the message before it.
    let both = ["hello", command];
    assert_eq!(left_of(&both, vec![opened()]).await, both);
}

#[tokio::test]
async fn a_message_does_not_wait_again_once_its_agent_showed_a_turn() {
    let tokens = Tokens {
        input: 1,
        output: 1,
    };
    let signs = [
        AgentEvent::Heard {
            text: "hello".into(),
        },
        AgentEvent::TextDelta { text: "h".into() },
        // All that is heard of the first pieces of its thinking.
        AgentEvent::TurnTokens {
            tokens,
            phase: TokenPhase::Response,
        },
        AgentEvent::Compacting { running: true },
        DONE,
        // One nobody has thought of.
        AgentEvent::Other {
            raw: serde_json::Value::Null,
        },
    ];
    for sign in signs {
        let left = left_after(vec![opened(), sign.clone()]).await;
        assert_eq!(left, Vec::<String>::new(), "{sign:?}");
    }
}

#[tokio::test]
async fn nothing_waits_again_after_a_stop() {
    let mut bench = Bench::new().await;
    let agent = bench.start();
    assert_eq!(bench.send("hello"), Reached::Agent);
    bench.core.session_stop(bench.id);
    agent.says(STOPPED);
    bench.heard(exited).await;
    assert_eq!(
        (bench.waiting(), bench.status()),
        (vec![], SessionStatus::Idle)
    );
}

/// What becomes of a signal that killed an agent Swarmed had begun to end: nothing.
const SWARMEDS_OWN: (AgentEvent, SessionStatus, bool) = (STOPPED, SessionStatus::Idle, false);

#[tokio::test]
async fn an_agent_that_a_signal_killed_stopped_with_an_error() {
    let mut bench = Bench::new().await;
    let agent = bench.start();
    let failed = (KILLED, SessionStatus::Errored, true);
    assert_eq!(bench.killed(&agent).await, failed);
    let agent = bench.start();
    assert_eq!(bench.send("hello"), Reached::Agent);
    assert_eq!(bench.killed(&agent).await, failed);
}

#[tokio::test]
async fn an_agent_killed_once_it_was_stopped_or_its_session_closed_did_not_fail() {
    let ways: [fn(&Core, i64); 2] = [Core::session_stop, |core, id| {
        core.session_close(id, false).expect("closes");
    }];
    for ends in ways {
        let mut bench = Bench::new().await;
        let agent = bench.start();
        assert_eq!(bench.send("hello"), Reached::Agent);
        ends(&bench.core, bench.id);
        assert_eq!(bench.killed(&agent).await, SWARMEDS_OWN);
    }
}

#[tokio::test]
async fn an_agent_killed_once_it_was_to_start_again_for_new_settings_did_not_fail() {
    let mut bench = Bench::new().await;
    let agent = bench.start();
    let settings = SessionSettings {
        effort: Some(Effort::High),
        ..SessionSettings::default()
    };
    let changed = bench.core.session_configure(bench.id, &settings);
    changed.expect("changes");
    assert!(!bench.runs());
    assert_eq!(bench.killed(&agent).await, SWARMEDS_OWN);

    // With another in its place already, its end is not the session's.
    let agent = bench.start();
    let run = bench.core.live.run_of(bench.id).expect("runs");
    let before = bench.core.session_events(bench.id).expect("reads");
    assert_eq!(replaces(&bench, &agent), Launched::Runs);
    agent.says(KILLED);
    bench.until_over(run).await;
    let after = bench.core.session_events(bench.id).expect("reads");
    assert_eq!(after, before);
    assert_eq!((bench.runs(), bench.status()), (true, SessionStatus::Idle));
}

#[tokio::test]
async fn an_agent_killed_as_swarmed_quits_did_not_fail() {
    let mut bench = Bench::new().await;
    let agent = bench.start();
    assert_eq!(bench.send("hello"), Reached::Agent);
    bench.core.leave().await;
    assert_eq!(bench.killed(&agent).await, SWARMEDS_OWN);
}

#[tokio::test]
async fn what_an_agent_was_to_be_told_besides_goes_with_the_message_once_it_is_sent_again() {
    let mut bench = Bench::new().await;
    let mut agent = bench.start();
    assert_eq!(bench.send("one"), Reached::Agent);
    assert_eq!(agent.is_sent().await, "one");
    agent.says(DONE);
    bench.heard(turn_over).await;
    let worktree = bench.dir.path().join("data/worktrees/demo/one");
    git(&worktree, &["switch", "--quiet", "-c", "moved"]);
    assert_eq!(bench.send("two"), Reached::Agent);
    let told = agent.is_sent().await;
    let along = told
        .strip_prefix("two")
        .expect("as typed first")
        .to_string();
    assert!(along.contains("is on `moved` now"), "{told}");
    bench.ends(&agent).await;

    let queue = bench.core.session_queue(bench.id).expect("reads");
    assert_eq!(queue[0].text, "two");
    let edited = bench
        .core
        .session_queue_edit(bench.id, queue[0].id, "two, then three");
    edited.expect("edits");
    let mut next = bench.start();
    bench.core.session_send_queued(bench.id).expect("sends");
    assert_eq!(next.is_sent().await, format!("two, then three{along}"));
}

/// A command that Claude Code carries out itself.
const COMMAND: &str = "/config verbose=true";

/// Whether `sent` is `text` and below it, once, each of what [`Bench::changes_all`] changed.
#[track_caller]
fn carries_all(sent: &str, text: &str) {
    assert!(sent.starts_with(&format!("{text}\n\n")), "{sent}");
    for once in ["<worktree>", "<role>", "<sessions>"] {
        assert_eq!(sent.matches(once).count(), 1, "{once}: {sent}");
    }
}

#[tokio::test]
async fn a_command_goes_alone_and_what_was_to_go_with_it_goes_once_with_the_next_message() {
    for command in [COMMAND, "/compact keep the plan", "/goal the tests pass"] {
        let mut bench = Bench::new().await;
        let mut agent = bench.start();
        assert_eq!(bench.told(&mut agent, "one").await, "one");
        bench.changes_all();
        assert_eq!(bench.told(&mut agent, command).await, command);
        assert_eq!(bench.told(&mut agent, command).await, command);
        carries_all(&bench.told(&mut agent, "two").await, "two");
        assert_eq!(bench.told(&mut agent, "three").await, "three");
    }
}

#[tokio::test]
async fn a_command_goes_alone_whichever_blank_follows_it() {
    let mut bench = Bench::new().await;
    let mut agent = bench.start();
    assert_eq!(bench.told(&mut agent, "one").await, "one");
    bench.changes_all();
    for blank in ['\n', '\u{a0}', '\u{feff}'] {
        let command = format!("/config{blank}verbose=true");
        assert_eq!(bench.told(&mut agent, &command).await, command);
    }
    carries_all(&bench.told(&mut agent, "two").await, "two");
}

#[test]
fn what_is_over_without_a_turns_end_does_not_make_a_commands_turn_the_models() {
    let said = |text: &str| Origin::default().recorded(text);
    let taken_in = AgentEvent::TakenIn {
        agent: CLAUDE.into(),
        conversation: "earlier".into(),
        cost_before: None,
        from: None,
        left_changes: false,
    };
    let rewound = AgentEvent::Rewound {
        to: 1,
        files: false,
        resume_at: None,
        commits_since: None,
    };
    let started_anew = AgentEvent::CopyStartedAnew {
        conversation: "gone".into(),
    };
    let turn = |text: &str| match text {
        COMMAND => Turn::Command,
        _ => Turn::Model,
    };
    let forked = AgentEvent::Forked { from: 7 };
    for mark in [EXITED, forked, taken_in, started_anew, rewound] {
        let events = [said("one"), mark.clone(), said(COMMAND), DONE];
        let brought = Brought::by(&events, turn);
        let something: Vec<usize> = (0..4).filter(|at| brought.something(*at)).collect();
        assert_eq!(something, [0, 1], "{mark:?}");
        let under_way = Brought::by(&events[..3], turn).under_way;
        assert_eq!(under_way, Some(Turn::Command), "{mark:?}");
    }
    // Told to the agent in the middle of the model's turn, a command starts no turn there.
    let events = [said("one"), said(COMMAND), DONE];
    let brought = Brought::by(&events, turn);
    let something: Vec<usize> = (0..3).filter(|at| brought.something(*at)).collect();
    assert_eq!(something, [0, 2]);
}

#[tokio::test]
async fn a_command_as_the_first_message_leaves_what_changes_after_it_to_be_told() {
    let mut bench = Bench::new().await;
    let mut agent = bench.start();
    assert_eq!(bench.told(&mut agent, COMMAND).await, COMMAND);
    bench.changes_all();
    carries_all(&bench.told(&mut agent, "one").await, "one");
}

#[tokio::test]
async fn a_forks_first_message_goes_alone_if_it_is_a_command() {
    for command in [COMMAND, "/goal the tests pass"] {
        let mut bench = Bench::new().await;
        let mut agent = bench.start();
        assert_eq!(bench.told(&mut agent, "one").await, "one");
        let fork = bench.core.session_fork(bench.id, None, None);
        bench.id = fork.expect("forks").id;
        let mut agent = bench.start();
        assert_eq!(bench.told(&mut agent, command).await, command);
        let sent = bench.told(&mut agent, "two").await;
        assert!(
            sent.starts_with("two\n\n<earlier-conversation>") && sent.contains("User:\none\n"),
            "{sent}"
        );
        assert_eq!(bench.told(&mut agent, "three").await, "three");
    }
}

/// A way to hand a message to session `id`, whose agent is between turns or not running.
type Way = fn(&Core, i64, &str) -> Result<()>;

const WAYS: [(&str, Way); 7] = [
    ("sent", |core, id, text| {
        core.session_start(id, Auth::default())?;
        core.session_send(id, text)
    }),
    ("the message an agent is started for", |core, id, text| {
        core.session_message(id, text, &Attached::default(), Auth::default())
    }),
    ("the next in the queue", |core, id, text| {
        core.session_enqueue(id, text)?;
        core.session_resume_queue(id, Auth::default())
    }),
    ("sent now from the queue", |core, id, text| {
        let queue = core.session_enqueue(id, text)?;
        core.session_send_now(id, queue[0].id, Auth::default())
    }),
    ("sent now as typed", |core, id, text| {
        core.session_send_text_now(id, text, Auth::default())
    }),
    ("told between turns", |core, id, text| {
        core.session_start(id, Auth::default())?;
        let queue = core.session_enqueue(id, text)?;
        core.session_tell_now(id, queue[0].id)
    }),
    ("sent by a schedule", |core, id, text| {
        core.deliver_into(id, text, Origin::default()).map(drop)
    }),
];

#[tokio::test]
async fn a_command_goes_alone_whichever_way_it_goes() {
    for (how, goes) in WAYS {
        let mut bench = Bench::new().await;
        let mut agent = bench.start();
        assert_eq!(bench.told(&mut agent, "one").await, "one");
        bench.core.session_stop(bench.id);
        agent.says(STOPPED);
        bench.heard(exited).await;
        bench.changes_all();
        goes(&bench.core, bench.id, COMMAND).expect(how);
        let mut agent = bench.started().expect(how);
        assert_eq!(agent.is_sent().await, COMMAND, "{how}");
        bench.turn_ends(&agent).await;
        carries_all(&bench.told(&mut agent, "two").await, "two");
    }
}

#[tokio::test]
async fn a_command_that_waited_for_a_turns_end_goes_alone_before_what_waits_behind_it() {
    let mut bench = Bench::new().await;
    let mut agent = bench.start();
    assert_eq!(bench.send("one"), Reached::Agent);
    assert_eq!(agent.is_sent().await, "one");
    for text in [COMMAND, "two"] {
        bench.core.session_enqueue(bench.id, text).expect("queues");
    }
    let changed = bench.core.session_set_role(bench.id, Some("implementer"));
    changed.expect("changes");
    bench.turn_ends(&agent).await;
    assert_eq!(agent.is_sent().await, COMMAND);
    bench.turn_ends(&agent).await;
    let sent = agent.is_sent().await;
    assert!(sent.starts_with("two\n\n<role>"), "{sent}");
}

#[tokio::test]
async fn a_command_whose_agent_ended_before_it_had_it_goes_alone_again() {
    let mut bench = Bench::new().await;
    let mut agent = bench.start();
    assert_eq!(bench.told(&mut agent, "one").await, "one");
    bench.changes_all();
    assert_eq!(bench.send(COMMAND), Reached::Agent);
    bench.ends(&agent).await;
    assert_eq!(bench.waiting(), [(COMMAND.to_string(), None)]);
    let mut next = bench.start();
    bench.core.session_send_queued(bench.id).expect("sends");
    assert_eq!(next.is_sent().await, COMMAND);
    bench.turn_ends(&next).await;
    carries_all(&bench.told(&mut next, "two").await, "two");
}

/// A session whose message "two" waits again with what it was sent with, and was edited into
/// [`COMMAND`] since, and the agent that was started after.
async fn edited_into_a_command() -> (Bench, Agent) {
    let mut bench = Bench::new().await;
    let mut agent = bench.start();
    assert_eq!(bench.told(&mut agent, "one").await, "one");
    bench.changes_all();
    assert_eq!(bench.send("two"), Reached::Agent);
    carries_all(&agent.is_sent().await, "two");
    bench.ends(&agent).await;
    let edited = bench
        .core
        .session_queue_edit(bench.id, bench.first_waiting(), COMMAND);
    edited.expect("edits");
    let next = bench.start();
    (bench, next)
}

#[tokio::test]
async fn a_message_edited_into_a_command_leaves_what_it_had_along_to_the_next_one() {
    let (mut bench, mut agent) = edited_into_a_command().await;
    bench.core.session_send_queued(bench.id).expect("sends");
    assert_eq!(agent.is_sent().await, COMMAND);
    bench.turn_ends(&agent).await;
    carries_all(&bench.told(&mut agent, "three").await, "three");
    assert_eq!(bench.told(&mut agent, "four").await, "four");
}

#[tokio::test]
async fn a_command_stopped_on_its_way_leaves_what_it_had_along_to_the_next_message_once() {
    let (mut bench, agent) = edited_into_a_command().await;
    let held = bench.hold();
    let sent = bench.has(Core::session_send_queued);
    bench.heard(|event| is_message(event, COMMAND)).await;
    bench.core.session_stop(bench.id);
    drop(held);
    assert!(matches!(came(sent).await, Err(Error::AgentStopped(_))));
    assert_eq!(bench.waiting(), [(COMMAND.to_string(), None)]);
    agent.says(STOPPED);
    bench.heard(exited).await;

    let mut next = bench.start();
    bench.core.session_send_queued(bench.id).expect("sends");
    assert_eq!(next.is_sent().await, COMMAND);
    bench.turn_ends(&next).await;
    carries_all(&bench.told(&mut next, "three").await, "three");
    assert_eq!(bench.told(&mut next, "four").await, "four");
}

#[tokio::test]
async fn what_was_held_back_goes_with_the_queue_of_a_session_that_is_closed() {
    let (mut bench, mut agent) = edited_into_a_command().await;
    bench.core.session_send_queued(bench.id).expect("sends");
    assert_eq!(agent.is_sent().await, COMMAND);
    bench.turn_ends(&agent).await;
    let held_back = || lock(&bench.core.live.handovers.held_back).len();
    assert_eq!(held_back(), 1);
    bench.core.session_close(bench.id, false).expect("closes");
    assert_eq!(held_back(), 0);
}

#[tokio::test]
async fn a_skill_named_like_a_command_is_told_with_what_its_call_had_along() {
    let (mut bench, mut agent) = edited_into_a_command().await;
    let saved = bench.core.skill_save("config", "Say less.", "Cut it down.");
    saved.expect("saves");
    assert_eq!(bench.send("three"), Reached::Agent);
    assert_eq!(agent.is_sent().await, "three");
    let told = bench.core.session_tell_now(bench.id, bench.first_waiting());
    told.expect("tells");
    let sent = agent.is_sent().await;
    carries_all(
        &sent,
        "The user calls the skill `config`. Follow what it says:",
    );
    assert!(sent.contains("Cut it down."), "{sent}");
    bench.turn_ends(&agent).await;
    assert_eq!(bench.told(&mut agent, "four").await, "four");
}

#[tokio::test]
async fn a_command_told_in_the_middle_of_a_turn_goes_alone_too() {
    let (mut bench, mut agent) = edited_into_a_command().await;
    assert_eq!(bench.send("three"), Reached::Agent);
    assert_eq!(agent.is_sent().await, "three");
    let told = bench.core.session_tell_now(bench.id, bench.first_waiting());
    told.expect("tells");
    assert_eq!(agent.is_sent().await, COMMAND);
    assert_eq!(bench.waiting(), []);
    agent.says(AgentEvent::Heard {
        text: COMMAND.into(),
    });
    bench.turn_ends(&agent).await;
    carries_all(&bench.told(&mut agent, "four").await, "four");
    assert_eq!(bench.told(&mut agent, "five").await, "five");
}

#[tokio::test]
async fn a_message_told_in_a_commands_own_turn_goes_first_after_it_with_all_there_is_to_tell() {
    let mut bench = Bench::new().await;
    let mut agent = bench.start();
    assert_eq!(bench.told(&mut agent, "one").await, "one");
    bench.changes_all();
    assert_eq!(bench.send("/compact"), Reached::Agent);
    assert_eq!(agent.is_sent().await, "/compact");
    bench
        .core
        .session_enqueue(bench.id, "later")
        .expect("queues");
    let queue = bench.core.session_enqueue(bench.id, "two").expect("queues");
    let told = bench.core.session_tell_now(bench.id, queue[1].id);
    told.expect("puts it first");
    assert_eq!(agent.was_sent(), Vec::<String>::new());
    let waiting = ["two", "later"].map(|text| (text.to_string(), None));
    assert_eq!(bench.waiting(), waiting);
    bench.turn_ends(&agent).await;
    carries_all(&agent.is_sent().await, "two");
}

#[tokio::test]
async fn a_message_told_while_the_agent_works_on_a_goal_goes_at_once_and_brings_nothing_along() {
    let mut bench = Bench::new().await;
    let mut agent = bench.start();
    assert_eq!(bench.told(&mut agent, "one").await, "one");
    bench.changes_all();
    let goal = "/goal the tests pass";
    assert_eq!(bench.send(goal), Reached::Agent);
    assert_eq!(agent.is_sent().await, goal);
    bench
        .core
        .session_enqueue(bench.id, "a hint")
        .expect("queues");
    let told = bench.core.session_tell_now(bench.id, bench.first_waiting());
    told.expect("tells");
    assert_eq!(agent.is_sent().await, "a hint");
    agent.says(AgentEvent::Heard {
        text: "a hint".into(),
    });
    bench.heard(|event| is_message(event, "a hint")).await;
    bench.turn_ends(&agent).await;
    carries_all(&bench.told(&mut agent, "two").await, "two");
    assert_eq!(bench.told(&mut agent, "three").await, "three");
}

/// Has the agent `quiet` started last end by itself, and waits until that is heard.
fn ends(core: &Core, quiet: &Quiet) {
    let mut bus = core.subscribe();
    let agent = lock(&quiet.0).pop().expect("started");
    agent.says(EXITED);
    while !exited(&bus.blocking_recv().expect("open").event) {}
}

/// What came of a message sent directly to session `id`, of whose agents the first `that_end` end
/// by themselves before it is, and how often one was started.
fn sent_directly(core: &Core, quiet: &Quiet, id: i64, that_end: u32) -> (Result<Reached>, u32) {
    let starts = std::cell::Cell::new(0);
    let start = || {
        core.session_start(id, Auth::default())?;
        starts.set(starts.get() + 1);
        if starts.get() <= that_end {
            ends(core, quiet);
        }
        Ok(())
    };
    let sent = started_and_sent(start, || core.send_as(id, "hello", Origin::default()));
    (sent, starts.get())
}

#[tokio::test]
async fn a_direct_send_starts_an_agent_that_ended_before_it_once_more_and_no_further() {
    let sent = async |that_end| {
        let bench = Bench::new().await;
        let quiet = Arc::clone(&bench.quiet);
        came(bench.has(move |core, id| sent_directly(core, &quiet, id, that_end))).await
    };
    assert!(matches!(sent(0).await, (Ok(Reached::Agent), 1)));
    assert!(matches!(sent(1).await, (Ok(Reached::Agent), 2)));
    let refused = sent(9).await;
    assert!(
        matches!(refused, (Err(Error::SessionNotRunning(_)), 2)),
        "{refused:?}"
    );
}

#[tokio::test]
async fn another_session_is_told_its_message_was_started_on_only_if_an_agent_has_it() {
    let mut bench = Bench::new().await;
    let from = bench
        .core
        .session_new("demo", "one", &SessionOptions::default());
    let from = from.expect("creates").id;
    let leaves = move |core: &Core, id: i64| core.peer_message(from, id, "hello");

    let held = bench.hold();
    let left = bench.has(leaves);
    bench
        .heard(|event| matches!(event, AgentEvent::UserMessage { .. }))
        .await;
    let agent = bench.started().expect("started");
    bench.ends(&agent).await;
    drop(held);
    assert_eq!(came(left).await.expect("leaves"), Delivery::Left);
    let waiting = bench.waiting();
    assert_eq!(
        (waiting.len(), waiting[0].1),
        (1, Some(from)),
        "{waiting:?}"
    );

    let left = came(bench.has(leaves)).await.expect("leaves");
    assert_eq!(left, Delivery::Sent);
    let sent = bench.started().expect("started").was_sent();
    assert!(sent[0].contains("hello"), "{sent:?}");
}

/// Whether what a schedule or a watch says of where its prompt `went` is that it waits, by its
/// kind and by the words an older Swarmed reads the kind from.
fn is_said_to_wait(went: &Went) {
    let ran = went.ran(None);
    let said = (ran.said.as_str(), ran.kind, RunKind::of_words(&ran.said));
    let queued = RunKind::Queued;
    assert_eq!(said, ("Queued, as its agent ended", queued, queued));
}

#[tokio::test]
async fn what_is_sent_by_itself_waits_if_the_agent_started_for_it_ended_first() {
    let mut bench = Bench::new().await;
    let queues = bench.hold_queues();
    let went = bench.has(|core, id| core.deliver_into(id, "scheduled", Origin::default()));
    bench.until(Bench::runs).await;
    let agent = bench.started().expect("started");
    bench.ends(&agent).await;
    drop(queues);
    let went = came(went)
        .await
        .expect("is no failure, or it would be sent again");
    is_said_to_wait(&went);
    assert_eq!(bench.waiting(), [("scheduled".to_string(), None)]);
    assert!(bench.started().is_none(), "started once more");

    let queues = bench.hold_queues();
    let went = bench.has(Core::continue_now);
    bench.until(Bench::runs).await;
    let agent = bench.started().expect("started");
    bench.ends(&agent).await;
    drop(queues);
    let went = came(went).await;
    assert!(matches!(went, Err(Error::SessionNotRunning(_))), "{went:?}");
    let waiting = [crate::CONTINUE_MESSAGE, "scheduled"].map(|it| (it.to_string(), None));
    assert_eq!(bench.waiting(), waiting);
    assert!(bench.started().is_none(), "started once more");
}

#[tokio::test]
async fn what_is_sent_by_itself_waits_if_its_agent_ended_as_it_was_sent() {
    let mut bench = Bench::new().await;
    let held = bench.hold();
    let went = bench.has(|core, id| core.deliver_into(id, "scheduled", Origin::default()));
    bench.heard(|event| is_message(event, "scheduled")).await;
    let agent = bench.started().expect("started");
    bench.ends(&agent).await;
    drop(held);
    let went = came(went).await.expect("waits");
    is_said_to_wait(&went);
    assert_eq!(bench.waiting(), [("scheduled".to_string(), None)]);
}

#[tokio::test]
async fn what_is_sent_by_itself_is_no_reason_to_send_what_an_agent_just_ended_on() {
    let mut bench = Bench::new().await;
    // Nothing waits yet as the news comes, for which an agent is started.
    let queues = bench.hold_queues();
    let went = bench.has(|core, id| core.deliver_into(id, "news", Origin::default()));
    bench.until(Bench::runs).await;
    let agent = bench.started().expect("started");
    assert_eq!(bench.send("hello"), Reached::Agent);
    bench.ends(&agent).await;
    let mut next = bench.start();
    drop(queues);
    is_said_to_wait(&came(went).await.expect("waits"));
    let waiting = ["hello", "news"].map(|text| (text.to_string(), None));
    assert_eq!(bench.waiting(), waiting);
    assert_eq!(next.was_sent(), Vec::<String>::new());

    // The user sends it, and what waits goes after its turn as after any.
    bench.core.session_send_queued(bench.id).expect("sends");
    assert_eq!(next.is_sent().await, "hello");
    next.says(DONE);
    assert_eq!(next.is_sent().await, "news");
}

#[tokio::test]
async fn a_session_that_starts_another_is_told_if_that_has_not_begun() {
    let bench = Bench::new().await;
    let spawns = |core: &Core, id: i64| {
        let asked = serde_json::json!({ "prompt": "Write the tests" });
        core.peer_call(id, "spawn_session", &asked)
    };
    let said = came(bench.has(spawns)).await.expect("starts");
    assert!(said.contains("It works beside you"), "{said}");
    let _works = bench.started().expect("started");

    let mut bus = bench.core.subscribe();
    let held = bench.hold();
    let said = bench.has(spawns);
    let mut published = soon(bus.recv()).await.expect("open");
    while !matches!(published.event, AgentEvent::UserMessage { .. }) {
        published = soon(bus.recv()).await.expect("open");
    }
    bench.started().expect("started").says(EXITED);
    let runs = |bench: &Bench| bench.core.live.is_running(published.session_id);
    bench.until(|bench| !runs(bench)).await;
    drop(held);
    let ended = came(said).await.expect("starts");

    // As another Swarmed holds it while it replaces the agent's program.
    let locks = bench.dir.path().join("data/run/agents");
    std::fs::create_dir_all(&locks).expect("makes");
    let lock = File::create(locks.join("claude.lock")).expect("makes");
    lock.try_lock().expect("nobody has it");
    let updating = came(bench.has(spawns)).await.expect("starts");
    for said in [ended, updating] {
        assert!(
            said.contains("It has not begun: your prompt waits"),
            "{said}"
        );
        assert!(!said.contains("works beside you"), "{said}");
    }
}

#[tokio::test]
async fn a_decision_on_a_request_that_went_with_its_agent_is_not_recorded() {
    let mut bench = Bench::new().await;
    let agent = bench.start();
    assert_eq!(bench.send("hello"), Reached::Agent);
    agent.says(AgentEvent::PermissionRequest {
        request_id: "ask-1".into(),
        tool_name: "Bash".into(),
        input: serde_json::json!({ "command": "ls" }),
        description: None,
        mcp_call: None,
    });
    bench
        .heard(|event| matches!(event, AgentEvent::PermissionRequest { .. }))
        .await;
    // As its agent's end is recorded once the decision has found the request open.
    let (says, has_it) = blocking::channel();
    let ending = bench.has(move |core, id| {
        let handover = core.live.handover(id);
        let _held = lock(&handover);
        says.send(()).expect("waited for");
        let decides = || core.live.deciding.try_lock().is_err();
        std::iter::repeat_with(decides)
            .take_while(|decides| !decides)
            .for_each(|_| std::thread::yield_now());
        core.live.note(&core.store, id, EXITED)
    });
    has_it.recv().expect("taken");
    let decided = bench.has(|core, id| core.session_allow(id, "ask-1"));
    came(ending).await.expect("records");
    came(decided).await.expect("is passed over");
    let events = bench.core.session_events(bench.id).expect("reads");
    let answered = |event: &AgentEvent| matches!(event, AgentEvent::PermissionAnswered { .. });
    assert!(!events.iter().any(answered), "{events:?}");
    assert_eq!(bench.status(), SessionStatus::Errored);
}

#[tokio::test]
async fn a_setting_chosen_for_an_agent_that_ended_first_is_not_said_to_be_told() {
    let mut bench = Bench::new().await;
    let auth = Auth::default;
    let asks = bench
        .core
        .session_message(bench.id, "/config", &Attached::default(), auth());
    asks.expect("asks");
    let asked = bench
        .heard(|event| matches!(event, AgentEvent::CommandAsked { .. }))
        .await;
    let AgentEvent::CommandAsked {
        request_id,
        questions,
        ..
    } = asked
    else {
        unreachable!("it was picked");
    };
    let chosen = [(questions[0].question.clone(), "Off".to_string())].into();
    let held = bench.hold();
    let answers = bench
        .has(move |core, id| core.session_command_answer(id, &request_id, Some(chosen), auth()));
    bench
        .heard(|event| matches!(event, AgentEvent::UserMessage { .. }))
        .await;
    let agent = bench.started().expect("started");
    bench.ends(&agent).await;
    drop(held);
    came(answers).await.expect("waits");
    let answered = bench
        .heard(|event| matches!(event, AgentEvent::CommandAnswered { .. }))
        .await;
    let command = &bench.waiting()[0].0;
    let said = format!(
        "Claude Code ended before it was told. It is told once this session goes on: {command}"
    );
    assert!(
        matches!(&answered, AgentEvent::CommandAnswered { said: told, .. } if *told == said),
        "{answered:?}"
    );
}
