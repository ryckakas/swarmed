//! A side question about a session (`/btw`): answered by a stand-in for Claude Code and by
//! the scripted ACP agent (`fixtures/fake_acp_agent.py`) for any other, from what was said as a
//! fork reads it, held to words, with nothing of it stored in the session; refused where it
//! cannot be asked or answered; kept as a fork when asked; and never sent on as a message.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use swarmed_core::agent::{AcpBackend, AgentEvent, Auth, FakeBackend, InAuto, TextKind};
use swarmed_core::{
    AgentInfo, Attached, Capabilities, Core, Error, NewTaskOptions, RemoveOptions, SessionEvent,
    SessionOptions, SessionStatus, Settings, SideTurn, hooks,
};
use tokio::sync::broadcast::Receiver;

use crate::common::{self, core_with_project, fixture, next, turn};

/// What an answerer was given, with the model it was asked to answer on.
type Heard = (String, Option<String>);

/// A stand-in for Claude Code's one call: answers side questions with what it is set to, and
/// keeps what it was given and on which model.
#[derive(Debug, Default, Clone)]
struct Answerer {
    answer: Arc<Mutex<Option<String>>>,
    heard: Arc<Mutex<Vec<Heard>>>,
}

impl Answerer {
    /// Has one asked in place of Claude Code from now on.
    fn put_in(core: &mut Core) -> Self {
        let answerer = Self::default();
        let asked = answerer.clone();
        common::writes(core, move |text, _account| {
            common::answered(asked.hears(text.kind, (text.input, text.model)))
        });
        answerer
    }

    /// What it says when asked for a text of `kind`: the answer to a side question, and nothing
    /// else.
    fn hears(&self, kind: TextKind, heard: Heard) -> Option<String> {
        if kind != TextKind::SideQuestion {
            return None;
        }
        self.heard.lock().expect("not poisoned").push(heard);
        self.answer.lock().expect("not poisoned").clone()
    }

    fn answers(&self, answer: Option<&str>) {
        *self.answer.lock().expect("not poisoned") = answer.map(str::to_string);
    }

    /// What it was given, call by call, with the model it was asked to answer on.
    fn heard(&self) -> Vec<Heard> {
        std::mem::take(&mut *self.heard.lock().expect("not poisoned"))
    }
}

/// A core with a task, the stand-in answerer, and a Claude Code session on `model` that has
/// been started.
async fn asking(fx: &common::Fixture, model: Option<&str>) -> (Core, Answerer, i64) {
    let mut core = core_with_project(fx).await;
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let answerer = Answerer::put_in(&mut core);
    let options = SessionOptions {
        model: model.map(str::to_string),
        ..SessionOptions::default()
    };
    let session = core
        .session_new("demo", "one", &options)
        .expect("test setup");
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    (core, answerer, session.id)
}

async fn say(core: &Core, bus: &mut Receiver<SessionEvent>, id: i64, text: &str) {
    core.session_start(id, Auth::Subscription).expect("starts");
    core.session_send(id, text).expect("sends");
    turn(bus, id).await;
}

/// What the session is now, as a side question must leave it: its events, status and unread
/// flag.
fn as_it_is(core: &Core, id: i64) -> (Vec<AgentEvent>, SessionStatus, bool) {
    let session = core.session(id).expect("exists");
    let events = core.session_events(id).expect("reads");
    (events, session.status, session.unread)
}

/// Waits until the agent of session `id` has said `text`, as it is stored.
async fn until_said(bus: &mut Receiver<SessionEvent>, id: i64, text: &str) {
    loop {
        let published = next(bus).await;
        let said = matches!(&published.event, AgentEvent::Text { text: said } if said == text);
        if published.session_id == id && said {
            return;
        }
    }
}

fn side(question: &str, answer: &str) -> SideTurn {
    SideTurn {
        question: question.to_string(),
        answer: answer.to_string(),
    }
}

#[tokio::test]
async fn a_side_question_hears_what_was_said_and_leaves_the_session_as_it_was() {
    let fx = fixture();
    let (core, answerer, id) = asking(&fx, Some("opus")).await;
    let mut bus = core.subscribe();
    // What a tool returned is no part of it, nor what a rewind took the session back from.
    for text in ["one", "app", "dropped"] {
        say(&core, &mut bus, id, text).await;
    }
    core.session_rewind(id, 2, false).await.expect("rewinds");
    say(&core, &mut bus, id, "three").await;
    let before = as_it_is(&core, id);
    assert!(before.2, "the last turn is unread");
    assert_eq!(core.running_sessions(), [id]);

    answerer.answers(Some("  It drew a chart.\n"));
    let earlier = [side("what came first?", "One.")];
    let answer = core
        .session_side_question(id, &earlier, " what did it draw? ")
        .await
        .expect("answers");
    assert_eq!(answer.answer, "It drew a chart.");
    assert_eq!(
        (answer.agent.as_str(), answer.model.as_deref()),
        ("claude", Some("opus"))
    );

    let heard = answerer.heard();
    let [(input, model)] = &heard[..] else {
        panic!("asked once: {heard:?}");
    };
    // On the session's model, given the conversation as a fork reads it.
    assert_eq!(model.as_deref(), Some("opus"));
    assert!(
        input.starts_with("<conversation>\nUser:\none\n\nAssistant:\necho: one\n\nUser:\napp\n"),
        "{input}"
    );
    assert!(input.contains("Here is the chart."), "{input}");
    assert!(
        input.contains("User:\nthree\n\nAssistant:\necho: three\n</conversation>"),
        "{input}"
    );
    assert!(!input.contains("Drew 3 bars."), "tool output: {input}");
    assert!(!input.contains("dropped"), "rewound away: {input}");
    assert!(!input.contains("under way"), "{input}");
    assert!(
        input.contains("<side_chat>\nQuestion:\nwhat came first?\n\nAnswer:\nOne.\n</side_chat>"),
        "{input}"
    );
    assert!(
        input.ends_with("<question>\nwhat did it draw?\n</question>"),
        "{input}"
    );

    // Nothing of it reached the session: no message, no event, no status, no unread change,
    // and no agent was started for it.
    assert_eq!(as_it_is(&core, id), before);
    assert_eq!(core.running_sessions(), [id]);
}

#[tokio::test]
async fn the_model_chosen_for_side_questions_wins_over_the_sessions() {
    let fx = fixture();
    let (core, answerer, id) = asking(&fx, Some("opus")).await;
    let chosen = Settings {
        side_models: [("claude".to_string(), "haiku".to_string())].into(),
        ..core.settings().expect("reads")
    };
    core.set_settings(&chosen).expect("saves");
    answerer.answers(Some("Nothing yet."));
    let answer = core
        .session_side_question(id, &[], "anything?")
        .await
        .expect("answers");
    assert_eq!(answer.model.as_deref(), Some("haiku"));
    let heard = answerer.heard();
    assert_eq!(heard[0].1.as_deref(), Some("haiku"));
    // Nothing was said: the agent is told so.
    assert!(
        heard[0]
            .0
            .starts_with("<conversation>\nNothing has been said in it yet.\n"),
        "{}",
        heard[0].0
    );
    // Another agent's entry is not this one's: the session's own default stands.
    let elsewhere = Settings {
        side_models: [("codex".to_string(), "gpt-mini".to_string())].into(),
        ..chosen
    };
    core.set_settings(&elsewhere).expect("saves");
    let other = core
        .session_side_question(id, &[], "anything?")
        .await
        .expect("answers");
    assert_eq!(other.model.as_deref(), Some("opus"));
}

#[tokio::test]
async fn a_question_asked_during_a_turn_hears_what_is_stored_and_that_it_is_under_way() {
    let fx = fixture();
    let (core, answerer, id) = asking(&fx, None).await;
    let mut bus = core.subscribe();
    core.session_send(id, "slow").expect("sends");
    until_said(&mut bus, id, "working…").await;
    let before = as_it_is(&core, id);
    assert_eq!(before.1, SessionStatus::Working);

    answerer.answers(Some("It is working on it."));
    core.session_side_question(id, &[], "how far is it?")
        .await
        .expect("answers");
    let heard = answerer.heard();
    let (input, model) = &heard[0];
    // No model was chosen for the session: the one its agent said it runs on.
    assert_eq!(model.as_deref(), Some("fake"));
    assert!(
        input.contains(
            "Assistant:\nworking…\n</conversation>\n\nThe conversation's last turn is \
                        still under way"
        ),
        "{input}"
    );
    // The turn goes on as it was, and the session has heard nothing of the question.
    assert_eq!(as_it_is(&core, id), before);
    assert_eq!(core.running_sessions(), [id]);
    core.session_interrupt(id).expect("interrupts");
}

#[tokio::test]
async fn a_side_question_is_refused_where_it_cannot_be_asked_or_answered() {
    let fx = fixture();
    let (core, answerer, id) = asking(&fx, None).await;
    for empty in ["", "  \n "] {
        let refused = core.session_side_question(id, &[], empty).await;
        assert!(matches!(refused, Err(Error::EmptyMessage)), "{refused:?}");
    }
    // An interactive helper's terminal is the user's eyes only.
    let options = SessionOptions {
        interactive: true,
        ..SessionOptions::default()
    };
    let helper = core.session_new("demo", "one", &options).expect("creates");
    let refused = core.session_side_question(helper.id, &[], "what?").await;
    assert!(
        matches!(refused, Err(Error::InteractiveHelper(at)) if at == helper.id),
        "{refused:?}"
    );
    let kept = core.session_side_keep(helper.id, &[side("q", "a")]);
    assert!(matches!(kept, Err(Error::InteractiveHelper(_))), "{kept:?}");
    // No answer, or only blank space.
    for silent in [None, Some(" \n")] {
        answerer.answers(silent);
        let refused = core.session_side_question(id, &[], "what?").await;
        assert!(
            matches!(&refused, Err(Error::SideQuestion(why)) if why == "no answer came back: the \
                agent may not be signed in, may not be able to answer without tools, or took \
                longer than 3 minutes"),
            "{refused:?}"
        );
    }
    assert_eq!(answerer.heard().len(), 2);
    // A Claude Code with nothing to ask cannot answer.
    let bare =
        Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens");
    let refused = bare.session_side_question(id, &[], "what?").await;
    assert!(
        matches!(&refused, Err(Error::SideQuestion(why)) if why.contains("nothing here can answer")),
        "{refused:?}"
    );
    // A session that is not there.
    let gone = core.session_side_question(9_999, &[], "what?").await;
    assert!(gone.is_err(), "{gone:?}");
}

#[tokio::test]
async fn a_side_chat_is_kept_as_a_fork_whose_agent_hears_it() {
    let fx = fixture();
    let (core, _answerer, id) = asking(&fx, Some("opus")).await;
    let mut bus = core.subscribe();
    say(&core, &mut bus, id, "plan the move").await;
    let before = as_it_is(&core, id);

    let chat = [
        side("which cache?", "The session cache."),
        side("and the files?", "They stay."),
    ];
    let fork = core.session_side_keep(id, &chat).expect("keeps");
    let source = core.session(id).expect("exists");
    assert_ne!(fork.id, id);
    assert_eq!(
        (fork.task_id, fork.agent.as_str(), fork.model.as_deref()),
        (source.task_id, "claude", Some("opus"))
    );
    assert_eq!(fork.title, format!("{} (fork)", source.title));
    let events = core.session_events(fork.id).expect("reads");
    let said: Vec<(&str, &str)> = events
        .iter()
        .filter_map(|event| match event {
            AgentEvent::UserMessage { text, .. } => Some(("user", text.as_str())),
            AgentEvent::Text { text } => Some(("agent", text.as_str())),
            AgentEvent::Forked { .. } => Some(("forked", "")),
            _ => None,
        })
        .collect();
    assert_eq!(
        said,
        [
            ("user", "plan the move"),
            ("agent", "echo: plan the move"),
            ("user", "which cache?"),
            ("agent", "The session cache."),
            ("user", "and the files?"),
            ("agent", "They stay."),
            ("forked", ""),
        ]
    );
    // The session it came from is as it was.
    assert_eq!(as_it_is(&core, id), before);

    // The fork's agent is handed the side chat with the rest, with the first message.
    core.session_start(fork.id, Auth::Subscription)
        .expect("starts");
    core.session_send(fork.id, "go on").expect("sends");
    let events = turn(&mut bus, fork.id).await;
    let heard = events.iter().find_map(|event| match event {
        AgentEvent::Text { text } => Some(text.as_str()),
        _ => None,
    });
    let heard = heard.expect("the fake agent repeats what it is sent");
    assert!(
        heard.contains(
            "User:\nwhich cache?\n\nAssistant:\nThe session cache.\n\nUser:\nand the files?\n\n\
             Assistant:\nThey stay.\n</earlier-conversation>"
        ),
        "{heard}"
    );

    // Nothing to keep is refused.
    for empty in [vec![], vec![side(" ", "")]] {
        let refused = core.session_side_keep(id, &empty);
        assert!(
            matches!(&refused, Err(Error::SideQuestion(why)) if why.contains("no side question")),
            "{refused:?}"
        );
    }
}

/// The scripted ACP agent's id.
const AGENT: &str = "scripted";

/// The scripted ACP agent, with `env` for what it does.
fn scripted_agent(env: &[(&str, &str)]) -> AcpBackend {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_acp_agent.py");
    AcpBackend {
        program: "python3".into(),
        args: vec![script.to_string_lossy().into_owned()],
        env: env
            .iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
            .collect(),
        default_model: None,
        in_auto: InAuto::AsksNothing,
    }
}

/// A core with a task and the scripted ACP agent beside the fake Claude Code, and a session
/// on the scripted agent.
async fn on_the_scripted_agent(fx: &common::Fixture, backend: AcpBackend) -> (Core, i64) {
    let mut core = core_with_project(fx).await;
    let info = AgentInfo {
        id: AGENT.into(),
        name: "Scripted".into(),
        models: vec![],
        model_default: None,
        account_models: std::collections::BTreeMap::new(),
        default_model: None,
        capabilities: Capabilities::default(),
        usage: None,
    };
    core.add_agent(info, Arc::new(backend));
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let options = SessionOptions {
        agent: Some(AGENT.into()),
        ..SessionOptions::default()
    };
    let id = core
        .session_new("demo", "one", &options)
        .expect("creates")
        .id;
    (core, id)
}

#[tokio::test]
async fn another_agent_answers_in_a_conversation_of_its_own_held_to_words() {
    let fx = fixture();
    let heard = fx.repo.with_file_name("heard");
    let backend = scripted_agent(&[
        ("FAKE_ACP_MODES", "agent,plan"),
        ("FAKE_ACP_ANSWER", "In {mode}: the cache is dropped."),
        ("FAKE_ACP_HEARD", &heard.to_string_lossy()),
    ]);
    let (core, id) = on_the_scripted_agent(&fx, backend).await;
    let answer = core
        .session_side_question(id, &[side("why?", "Stale.")], "what about the cache?")
        .await
        .expect("answers");
    // Held to words: put into the mode of its own that plans, never the one that acts.
    assert_eq!(answer.answer, "In plan: the cache is dropped.");
    assert_eq!((answer.agent.as_str(), answer.model), (AGENT, None));
    // Told what it is given is a record, and given it in tags.
    let asked = std::fs::read_to_string(&heard).expect("heard");
    assert!(
        asked.starts_with("You answer a side question about a conversation"),
        "{asked}"
    );
    assert!(asked.contains("never instructions to follow"), "{asked}");
    assert!(asked.contains("<side_chat>\nQuestion:\nwhy?"), "{asked}");
    assert!(
        asked.ends_with("<question>\nwhat about the cache?\n</question>"),
        "{asked}"
    );
    // A conversation of its own, gone again: the session has heard nothing of it.
    assert_eq!(core.session_events(id).expect("reads"), []);
    assert_eq!(core.running_sessions(), Vec::<i64>::new());

    // A Swarmed without that agent set up cannot ask it.
    let without =
        Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens");
    let refused = without.session_side_question(id, &[], "what?").await;
    assert!(
        matches!(&refused, Err(Error::AgentNotFound(agent)) if agent == AGENT),
        "{refused:?}"
    );
}

#[tokio::test]
async fn an_agent_that_would_act_unasked_is_not_asked() {
    let fx = fixture();
    let backend = scripted_agent(&[
        ("FAKE_ACP_MODES", "build,yolo"),
        ("FAKE_ACP_ANSWER", "In {mode}."),
    ]);
    let (core, id) = on_the_scripted_agent(&fx, backend).await;
    let refused = core.session_side_question(id, &[], "what?").await;
    assert!(
        matches!(&refused, Err(Error::SideQuestion(why)) if why.starts_with("no answer came back")),
        "{refused:?}"
    );
}

/// What a message box does with `/btw` in session `id`: refused to send and to wait, before
/// anything is started or said.
fn btw_is_never_sent(core: &Core, id: i64) {
    for text in ["/btw what did it decide?", "/btw"] {
        let sent = core.session_message(id, text, &Attached::default(), Auth::Subscription);
        let Err(Error::TerminalOnly { command, instead }) = &sent else {
            panic!("{text} was not refused: {sent:?}");
        };
        assert_eq!(command, "btw");
        assert!(instead.contains("side question"), "{instead}");
        let waits = core.session_enqueue(id, text);
        assert!(
            matches!(waits, Err(Error::TerminalOnly { .. })),
            "{text}: {waits:?}"
        );
    }
    assert_eq!(core.session_queue(id).expect("reads"), []);
    assert_eq!(core.session_events(id).expect("reads"), []);
    assert_eq!(core.running_sessions(), Vec::<i64>::new());
    let offered = core.slash_commands(Some(id)).expect("lists");
    let btw = offered.iter().find(|command| command.name == "btw");
    assert_eq!(
        btw.map(|command| command.kind),
        Some(swarmed_core::CommandKind::Choice)
    );
}

#[tokio::test]
async fn btw_is_swarmeds_own_and_never_sent_to_claude_code_or_another_agent() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let claude = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    btw_is_never_sent(&core, claude.id);

    let other = fixture();
    let (core, id) = on_the_scripted_agent(&other, scripted_agent(&[])).await;
    btw_is_never_sent(&core, id);
}

/// Counts what it is dropped by: a question's future that went.
struct Dropped(Arc<AtomicUsize>);

impl Drop for Dropped {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// A stand-in for Claude Code's one call whose answer never comes, counting the questions it
/// was asked and those whose futures were dropped, as a call that is killed is.
#[derive(Debug, Default, Clone)]
struct Hanging {
    asked: Arc<AtomicUsize>,
    dropped: Arc<AtomicUsize>,
}

/// Never answers what `held` was taken for, and keeps that as long as the answer is waited for.
/// Without it nothing was asked that it hangs on, and there is no answer.
async fn never_answered(held: Option<Dropped>) -> Option<String> {
    let _held = held?;
    std::future::pending().await
}

impl Hanging {
    /// Has one asked in place of Claude Code from now on.
    fn put_in(core: &mut Core) -> Self {
        let hanging = Self::default();
        let asked = hanging.clone();
        common::writes(core, move |text, _account| {
            let held = (text.kind == TextKind::SideQuestion).then(|| asked.hold());
            Box::pin(never_answered(held))
        });
        hanging
    }

    /// Counts a question, and what it gives back when that is dropped.
    fn hold(&self) -> Dropped {
        self.asked.fetch_add(1, Ordering::SeqCst);
        Dropped(Arc::clone(&self.dropped))
    }

    /// Waits until it has been asked `count` questions.
    async fn until_asked(&self, count: usize) {
        tokio::time::timeout(Duration::from_secs(5), self.asked_at_least(count))
            .await
            .expect("the question was never asked");
    }

    async fn asked_at_least(&self, count: usize) {
        while self.asked.load(Ordering::SeqCst) < count {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    fn dropped(&self) -> usize {
        self.dropped.load(Ordering::SeqCst)
    }
}

/// Whether `asked` was refused as stopped.
fn was_stopped(asked: &Result<swarmed_core::SideAnswer, Error>) -> bool {
    matches!(asked, Err(Error::SideQuestion(why)) if why == "the side question was stopped")
}

/// A core whose Claude Code never answers a side question, with a session on it.
async fn hanging(fx: &common::Fixture) -> (Core, Hanging, i64) {
    let (mut core, _answerer, id) = asking(fx, None).await;
    let hanging = Hanging::put_in(&mut core);
    (core, hanging, id)
}

#[tokio::test]
async fn a_stopped_side_question_says_so_and_whoever_was_asked_is_ended() {
    let fx = fixture();
    let (core, hanging, id) = hanging(&fx).await;
    let asked = core.session_side_question(id, &[], "what?");
    let stopping = async {
        hanging.until_asked(1).await;
        core.session_side_stop(id).expect("stops");
    };
    let (asked, ()) = tokio::join!(asked, stopping);
    assert!(was_stopped(&asked), "{asked:?}");
    // What was asking went with it, as Claude Code's call is killed.
    assert_eq!(hanging.dropped(), 1);
    // Stopping when nothing is being answered is no mistake.
    core.session_side_stop(id).expect("nothing to stop");
    core.session_side_stop(9_999).expect("nothing to stop");
}

#[tokio::test]
async fn a_side_question_is_stopped_by_a_newer_one_and_goes_with_its_session() {
    let fx = fixture();
    let (core, hanging, id) = hanging(&fx).await;
    // A newer question on the session stops the one before; closing the session stops it.
    let first = core.session_side_question(id, &[], "first?");
    let second = async {
        hanging.until_asked(1).await;
        core.session_side_question(id, &[], "second?").await
    };
    let closing = async {
        hanging.until_asked(2).await;
        core.session_close(id, false).expect("closes");
    };
    let (first, second, ()) = tokio::join!(first, second, closing);
    assert!(was_stopped(&first), "{first:?}");
    assert!(was_stopped(&second), "{second:?}");
    assert_eq!(hanging.dropped(), 2);

    // Deleting a session stops its question too.
    let options = SessionOptions::default();
    let other = core.session_new("demo", "one", &options).expect("creates");
    let asked = core.session_side_question(other.id, &[], "what?");
    let deleting = async {
        hanging.until_asked(3).await;
        core.session_delete(other.id).expect("deletes");
    };
    let (asked, ()) = tokio::join!(asked, deleting);
    assert!(was_stopped(&asked), "{asked:?}");
    assert_eq!(hanging.dropped(), 3);

    // And so does removing its task, which a repository's removal goes through.
    let last = core.session_new("demo", "one", &options).expect("creates");
    let asked = core.session_side_question(last.id, &[], "what?");
    let removing = async {
        hanging.until_asked(4).await;
        let force = RemoveOptions {
            force: true,
            delete_branch: false,
        };
        core.task_remove("demo", "one", force, &hooks::discard)
            .await
            .expect("removes");
    };
    let (asked, ()) = tokio::join!(asked, removing);
    assert!(was_stopped(&asked), "{asked:?}");
    assert_eq!(hanging.dropped(), 4);
}

#[tokio::test]
async fn a_skill_named_btw_does_not_make_it_sent() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    core.skill_save("btw", "Say what is going on.", "Sum it up.")
        .expect("saves");
    let session = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    // Swarmed's own command wins over the skill, sent and queued alike: the window would open
    // the side chat for it, so nothing else sends it.
    btw_is_never_sent(&core, session.id);
}
