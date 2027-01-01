//! What becomes of a message that is one of the agent's own commands, against the scripted
//! fake agent, which stands in for Claude Code.

use std::collections::BTreeMap;
use std::sync::Arc;

use swarmed_core::agent::{AgentEvent, Asked, Auth, Effort};
use swarmed_core::{
    Attached, CHATS, CommandKind, Core, Error, FirstSession, NewTaskOptions, Session,
    SessionOptions, SessionStatus, hooks,
};
use tokio::sync::broadcast::Receiver;

use crate::common::{self, core_with_project, fixture, next, turn};
use crate::sessions::{printed, settled};

async fn core_with_session(fx: &common::Fixture) -> (Core, Session) {
    let core = core_with_project(fx).await;
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let session = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("test setup");
    (core, session)
}

fn said(core: &Core, id: i64) -> Vec<String> {
    let events = core.session_events(id).expect("reads");
    let messages = events.into_iter().filter_map(|event| match event {
        AgentEvent::UserMessage { text, .. } => Some(text),
        _ => None,
    });
    messages.collect()
}

/// The next question a command put to the user: its id and what it asks.
async fn asked(bus: &mut Receiver<swarmed_core::SessionEvent>) -> (String, Vec<Asked>) {
    loop {
        if let AgentEvent::CommandAsked {
            request_id,
            questions,
            ..
        } = next(bus).await.event
        {
            return (request_id, questions);
        }
    }
}

/// What the next answer to a command's question came to.
async fn answered(bus: &mut Receiver<swarmed_core::SessionEvent>) -> (String, String) {
    loop {
        if let AgentEvent::CommandAnswered { request_id, said } = next(bus).await.event {
            return (request_id, said);
        }
    }
}

fn answers(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    let pairs = pairs.iter();
    pairs
        .map(|(question, answer)| ((*question).to_string(), (*answer).to_string()))
        .collect()
}

/// Skips ahead to the next event of the session that `wanted` holds for.
async fn until(bus: &mut Receiver<swarmed_core::SessionEvent>, wanted: fn(&AgentEvent) -> bool) {
    while !wanted(&next(bus).await.event) {}
}

/// The answer that changes the first setting asked about and leaves the rest.
fn first_off(at: usize) -> &'static str {
    if at == 0 { "Off" } else { "Leave as it is" }
}

#[tokio::test]
async fn a_screen_command_starts_the_agent_asks_it_and_sends_no_message() {
    let fx = fixture();
    let (core, session) = core_with_session(&fx).await;
    let mut bus = core.subscribe();
    assert_eq!(core.running_sessions(), [0_i64; 0]);

    core.session_message(
        session.id,
        " /usage ",
        &Attached::default(),
        Auth::Subscription,
    )
    .expect("is shown");
    let published = next(&mut bus).await;
    let AgentEvent::Screen {
        command,
        title,
        sections,
        ..
    } = &published.event
    else {
        panic!("not a screen: {published:?}");
    };
    assert_eq!((command.as_str(), title.as_str()), ("usage", "Usage"));
    assert_eq!(sections[0].rows[0].value, "usage");
    // It is no turn: nothing was said, the session is as idle as before and has no title.
    assert_eq!(published.status, None);
    let stored = core.session(session.id).expect("exists");
    assert_eq!(stored.status, SessionStatus::Idle);
    assert_eq!(stored.title, "");
    assert!(!stored.unread);
    assert_eq!(said(&core, session.id), [""; 0]);
    // The screen stays in the conversation's history, for the user alone.
    let kept = core.session_events(session.id).expect("reads");
    assert!(kept.contains(&published.event));

    // In a running session it is the same through the plain send.
    core.session_send(session.id, "/status").expect("is shown");
    let shown = next(&mut bus).await.event;
    assert!(matches!(shown, AgentEvent::Screen { command, .. } if command == "status"));
}

#[tokio::test]
async fn a_screen_command_with_words_after_it_and_a_skill_are_sent_as_typed() {
    let fx = fixture();
    let (core, session) = core_with_session(&fx).await;
    let mut bus = core.subscribe();
    for typed in ["/mcp reconnect docs", "/review this", "/no-such-command"] {
        core.session_message(session.id, typed, &Attached::default(), Auth::Subscription)
            .expect("sends");
        let events = turn(&mut bus, session.id).await;
        let echoed = AgentEvent::Text {
            text: format!("echo: {typed}"),
        };
        assert!(events.contains(&echoed), "{typed}: {events:?}");
    }
    assert_eq!(said(&core, session.id).len(), 3);
}

/// Has the session's terminal print `term-` and `number`, and waits until it is done.
pub(crate) async fn prints(core: &Core, id: i64, number: u32) {
    let mut output = core.subscribe_terminals();
    core.terminal_open(id, 80, 24).expect("opens");
    // The sum shows the command ran: its text alone is echoed by the terminal too.
    let typed = format!("echo term-$(({number} + 0))\n");
    core.terminal_write(id, &typed).expect("types");
    let heard = printed(&mut output, &format!("term-{number}")).await;
    settled(&mut output, heard).await;
}

/// What the agent was sent with the turn that ends next, as it says it back.
pub(crate) async fn sent(bus: &mut Receiver<swarmed_core::SessionEvent>, id: i64) -> String {
    let events = turn(bus, id).await;
    let reply = events.iter().find_map(|event| match event {
        AgentEvent::Text { text } => text.strip_prefix("echo: "),
        _ => None,
    });
    reply.expect("the agent replied").to_string()
}

#[tokio::test]
async fn a_command_goes_without_what_the_terminal_printed_and_the_next_message_with_it_once() {
    let fx = fixture();
    let (core, session) = core_with_session(&fx).await;
    let mut bus = core.subscribe();
    let sends = |text: &str| {
        core.session_message(session.id, text, &Attached::default(), Auth::Subscription)
            .expect("sends");
    };
    let typed = [
        "/config thinking=false",
        "/mcp reconnect docs",
        "/compact keep the plan",
    ];
    for (number, typed) in (41..).zip(typed) {
        prints(&core, session.id, number).await;
        sends(typed);
        assert_eq!(sent(&mut bus, session.id).await, typed);
        sends("go on");
        let told = sent(&mut bus, session.id).await;
        assert!(
            told.starts_with("go on\n\n<terminal>") && told.contains(&format!("term-{number}")),
            "{typed}: {told}"
        );
        sends("and on");
        assert_eq!(sent(&mut bus, session.id).await, "and on", "{typed}");
    }

    // So do the answers to Swarmed's own questions about those settings.
    prints(&core, session.id, 51).await;
    sends("/config");
    let (request_id, questions) = asked(&mut bus).await;
    let chosen = answers(&[(&questions[0].question, "Off")]);
    core.session_command_answer(session.id, &request_id, Some(chosen), Auth::Subscription)
        .expect("is passed on");
    let told = sent(&mut bus, session.id).await;
    assert_eq!(told, "/config autoCompact=false");
    sends("go on");
    let told = sent(&mut bus, session.id).await;
    assert!(told.contains("term-51"), "{told}");
}

#[tokio::test]
async fn a_prompt_to_the_model_and_a_skill_named_like_a_command_go_with_what_the_terminal_printed()
{
    let fx = fixture();
    let (core, session) = core_with_session(&fx).await;
    core.skill_save("compact", "Say less.", "Cut it down.")
        .expect("saves");
    let mut bus = core.subscribe();
    for (number, typed, said) in [
        (41, "/review this", "/review this"),
        (42, "/compact this", "Cut it down."),
    ] {
        prints(&core, session.id, number).await;
        core.session_message(session.id, typed, &Attached::default(), Auth::Subscription)
            .expect("sends");
        let told = sent(&mut bus, session.id).await;
        let shown = format!("term-{number}");
        assert!(told.contains(said) && told.contains(&shown), "{told}");
        // It was told, so the next message does not repeat it.
        core.session_send(session.id, "go on").expect("sends");
        assert_eq!(sent(&mut bus, session.id).await, "go on", "{typed}");
    }
}

#[tokio::test]
async fn a_skill_of_the_users_named_like_a_command_is_what_is_called() {
    let fx = fixture();
    let (core, session) = core_with_session(&fx).await;
    // One by the name of a screen, one by the name of a command that needs a terminal.
    for name in ["status", "login"] {
        core.skill_save(name, "Say how the work stands.", "Sum it up.")
            .expect("saves");
    }
    let mut bus = core.subscribe();
    for typed in ["/status", "/login"] {
        core.session_message(session.id, typed, &Attached::default(), Auth::Subscription)
            .expect("sends");
        let events = turn(&mut bus, session.id).await;
        let shown = |event: &AgentEvent| matches!(event, AgentEvent::Screen { .. });
        assert!(!events.iter().any(shown), "{typed}: {events:?}");
    }
    assert_eq!(said(&core, session.id), ["/status", "/login"]);
}

#[tokio::test]
async fn a_config_answer_given_while_the_agent_works_says_that_it_waits() {
    let fx = fixture();
    let (core, session) = core_with_session(&fx).await;
    let mut bus = core.subscribe();
    core.session_message(
        session.id,
        "/config",
        &Attached::default(),
        Auth::Subscription,
    )
    .expect("asks");
    let (request_id, questions) = asked(&mut bus).await;
    core.session_message(session.id, "slow", &Attached::default(), Auth::Subscription)
        .expect("sends");
    until(&mut bus, |event| matches!(event, AgentEvent::Text { .. })).await;
    let chosen = [(questions[0].question.as_str(), first_off(0))];
    core.session_command_answer(
        session.id,
        &request_id,
        Some(answers(&chosen)),
        Auth::Subscription,
    )
    .expect("waits");
    let (_, what) = answered(&mut bus).await;
    assert_eq!(
        what,
        "Claude Code is told once it is free: /config autoCompact=false"
    );
    assert_eq!(core.session_queue(session.id).expect("reads").len(), 1);
    core.session_interrupt(session.id).expect("stops");
}

#[tokio::test]
async fn a_terminal_command_is_refused_before_anything_is_started_or_said() {
    let fx = fixture();
    let (core, session) = core_with_session(&fx).await;
    let refused = core.session_message(
        session.id,
        "/login",
        &Attached::default(),
        Auth::Subscription,
    );
    let Err(Error::TerminalOnly { command, instead }) = &refused else {
        panic!("not refused: {refused:?}");
    };
    assert_eq!(command, "login");
    assert!(instead.contains("sign-in"), "{instead}");
    let told = refused.expect_err("refused").to_string();
    assert!(told.starts_with("/login is not sent. "), "{told}");
    // By another of its names as well: `/new` empties the conversation as `/clear` does.
    let cleared = core
        .session_message(session.id, "/new", &Attached::default(), Auth::Subscription)
        .expect_err("refused")
        .to_string();
    assert!(
        cleared.contains("start a new session in the task"),
        "{cleared}"
    );
    assert_eq!(core.running_sessions(), [0_i64; 0]);
    assert_eq!(core.session_events(session.id).expect("reads"), []);
}

#[tokio::test]
async fn a_refused_command_cannot_wait_in_the_queue_either() {
    let fx = fixture();
    let (core, session) = core_with_session(&fx).await;
    // What waits is sent as typed, so it is refused on its way in, by any of its names.
    for text in ["/new", "/add-dir /tmp", "/rc"] {
        let refused = core.session_enqueue(session.id, text);
        assert!(
            matches!(refused, Err(Error::TerminalOnly { .. })),
            "{text}: {refused:?}"
        );
    }
    let [waiting] = &core.session_enqueue(session.id, "hello").expect("waits")[..] else {
        panic!("one message waits");
    };
    // Nor can a message that waits be changed into one.
    let changed = core.session_queue_edit(session.id, waiting.id, "/clear");
    assert!(
        matches!(changed, Err(Error::TerminalOnly { .. })),
        "{changed:?}"
    );
    let texts: Vec<String> = core
        .session_queue(session.id)
        .expect("reads")
        .into_iter()
        .map(|message| message.text)
        .collect();
    assert_eq!(texts, ["hello"]);
}

#[tokio::test]
async fn the_model_command_asks_and_the_answer_is_set_without_a_message() {
    let fx = fixture();
    let (core, session) = core_with_session(&fx).await;
    let mut bus = core.subscribe();
    core.session_message(
        session.id,
        "/model",
        &Attached::default(),
        Auth::Subscription,
    )
    .expect("asks");
    let (request_id, questions) = asked(&mut bus).await;
    let [question] = &questions[..] else {
        panic!("one question: {questions:?}");
    };
    let labels: Vec<&str> = question.options.iter().map(|o| o.label.as_str()).collect();
    // The models by their names: until Claude Code's are read, its four aliases'.
    assert_eq!(labels, ["Default", "Opus", "Sonnet", "Haiku", "Fable"]);
    // Asking starts no agent and is no turn.
    assert_eq!(core.running_sessions(), [0_i64; 0]);
    assert_eq!(
        core.session(session.id).expect("exists").status,
        SessionStatus::Idle
    );

    // Answered by its name, it is chosen by its value.
    let answer = Some(answers(&[(&question.question, "Opus")]));
    core.session_command_answer(session.id, &request_id, answer.clone(), Auth::Subscription)
        .expect("is set");
    let (of, what) = answered(&mut bus).await;
    assert_eq!(of, request_id);
    assert_eq!(what, "This session's model is now opus.");
    let stored = core.session(session.id).expect("exists");
    assert_eq!(stored.model.as_deref(), Some("opus"));
    assert_eq!(said(&core, session.id), [""; 0]);

    // A second answer to the same question finds it closed and changes nothing.
    let other = Some(answers(&[(&question.question, "haiku")]));
    core.session_command_answer(session.id, &request_id, other, Auth::Subscription)
        .expect("is ignored");
    core.session_command_answer(session.id, "model-0", answer, Auth::Subscription)
        .expect("is ignored");
    let stored = core.session(session.id).expect("exists");
    assert_eq!(stored.model.as_deref(), Some("opus"));
}

#[tokio::test]
async fn a_setting_named_with_its_command_is_set_at_once_and_one_put_aside_changes_nothing() {
    let fx = fixture();
    let (core, session) = core_with_session(&fx).await;
    let mut bus = core.subscribe();
    core.session_message(
        session.id,
        "/effort High",
        &Attached::default(),
        Auth::Subscription,
    )
    .expect("is set");
    let (_, what) = answered(&mut bus).await;
    assert_eq!(what, "This session's effort is now High.");
    let stored = core.session(session.id).expect("exists");
    assert_eq!(stored.effort, Some(Effort::High));

    core.session_message(
        session.id,
        "/model default",
        &Attached::default(),
        Auth::Subscription,
    )
    .expect("is set");
    let (_, what) = answered(&mut bus).await;
    assert_eq!(what, "This session's model is now the default.");
    assert_eq!(core.session(session.id).expect("exists").model, None);

    let wrong = core.session_message(
        session.id,
        "/effort enormous",
        &Attached::default(),
        Auth::Subscription,
    );
    assert!(
        matches!(&wrong, Err(Error::NotAChoice { command, answer }) if command == "effort" && answer == "enormous"),
        "{wrong:?}"
    );
    assert_eq!(
        core.session(session.id).expect("exists").effort,
        Some(Effort::High)
    );

    core.session_message(
        session.id,
        "/effort",
        &Attached::default(),
        Auth::Subscription,
    )
    .expect("asks");
    let (request_id, _) = asked(&mut bus).await;
    core.session_command_answer(session.id, &request_id, None, Auth::Subscription)
        .expect("is put aside");
    let (of, what) = answered(&mut bus).await;
    assert_eq!((of, what.as_str()), (request_id, "Nothing was changed."));
    assert_eq!(
        core.session(session.id).expect("exists").effort,
        Some(Effort::High)
    );
}

#[tokio::test]
async fn config_asks_about_claude_codes_settings_and_tells_it_only_what_changes() {
    let fx = fixture();
    let (core, session) = core_with_session(&fx).await;
    let mut bus = core.subscribe();
    core.session_message(
        session.id,
        "/config",
        &Attached::default(),
        Auth::Subscription,
    )
    .expect("asks");
    let (request_id, questions) = asked(&mut bus).await;
    assert!(questions.len() > 1);
    let chosen: Vec<(&str, &str)> = questions
        .iter()
        .enumerate()
        .map(|(at, asked)| (asked.question.as_str(), first_off(at)))
        .collect();
    core.session_command_answer(
        session.id,
        &request_id,
        Some(answers(&chosen)),
        Auth::Subscription,
    )
    .expect("is passed on");
    let (_, what) = answered(&mut bus).await;
    assert_eq!(what, "Claude Code was told: /config autoCompact=false");
    // Claude Code takes its settings in words, so that is what it is sent, as a message.
    let events = turn(&mut bus, session.id).await;
    let echoed = AgentEvent::Text {
        text: "echo: /config autoCompact=false".to_string(),
    };
    assert!(events.contains(&echoed), "{events:?}");
    assert_eq!(said(&core, session.id), ["/config autoCompact=false"]);

    // Everything left as it is sends nothing.
    core.session_message(
        session.id,
        "/config",
        &Attached::default(),
        Auth::Subscription,
    )
    .expect("asks");
    let (request_id, questions) = asked(&mut bus).await;
    let unchanged: Vec<(&str, &str)> = questions
        .iter()
        .map(|asked| (asked.question.as_str(), "Leave as it is"))
        .collect();
    core.session_command_answer(
        session.id,
        &request_id,
        Some(answers(&unchanged)),
        Auth::Subscription,
    )
    .expect("changes nothing");
    let (_, what) = answered(&mut bus).await;
    assert_eq!(what, "Nothing was changed.");
    assert_eq!(said(&core, session.id).len(), 1);

    // Typed with its values, it goes to Claude Code as it stands.
    core.session_message(
        session.id,
        "/config thinking=false",
        &Attached::default(),
        Auth::Subscription,
    )
    .expect("sends");
    turn(&mut bus, session.id).await;
    assert_eq!(said(&core, session.id).len(), 2);
}

/// Asserts that a message was refused as one that sets what an agent may do without asking.
#[track_caller]
fn left_to_the_mode_menu<T: std::fmt::Debug>(refused: Result<T, Error>) {
    let said = refused.expect_err("refused").to_string();
    assert!(said.contains(" is not sent. "), "{said}");
    assert!(said.contains("chosen in the session's mode menu"), "{said}");
}

#[tokio::test]
async fn a_config_that_sets_the_permission_mode_is_refused_on_every_way_to_the_agent() {
    let fx = fixture();
    let (core, session) = core_with_session(&fx).await;
    let core = Arc::new(core);
    let id = session.id;
    let none = Attached::default();
    let mut bus = core.subscribe();
    // Typed, for now or for later, by either name of the command, alone or behind another pair.
    let typed = "/settings thinking=false permissionMode=dontAsk";
    left_to_the_mode_menu(core.session_message(id, typed, &none, Auth::Subscription));
    left_to_the_mode_menu(core.session_message_now(id, typed, &none, Auth::Subscription));
    left_to_the_mode_menu(core.session_enqueue_message(id, typed, &none));
    let waiting = core.session_enqueue(id, "hello").expect("waits");
    left_to_the_mode_menu(core.session_queue_edit(id, waiting[0].id, typed));
    let waiting = core.session_queue(id).expect("reads");
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].text, "hello");

    // As further pairs in an answer to what `/config` asks, which stays open.
    core.session_message(id, "/config", &none, Auth::Subscription)
        .expect("asks");
    let (request_id, questions) = asked(&mut bus).await;
    let style = questions.last().expect("asks").question.as_str();
    let answer = |answer: &str| {
        let answers = answers(&[(style, answer)]);
        core.session_command_answer(id, &request_id, Some(answers), Auth::Subscription)
    };
    left_to_the_mode_menu(answer("Concise permissionMode=auto"));
    assert_eq!(core.running_sessions(), [0_i64; 0]);
    assert_eq!(said(&core, id), [""; 0]);
    answer("Concise").expect("is passed on");
    turn(&mut bus, id).await;
    assert_eq!(said(&core, id)[0], "/config outputStyle=Concise");

    // In a running session too, and as the first message of a task, which is not made then.
    left_to_the_mode_menu(core.session_send(id, typed));
    for project in ["demo", CHATS] {
        let first = FirstSession {
            prompt: typed.to_owned(),
            ..FirstSession::default()
        };
        let options = NewTaskOptions::default();
        let sink = &hooks::discard;
        let started = core.task_start(project, "two", options, first, Auth::Subscription, sink);
        left_to_the_mode_menu(started.await.map(|(started, _)| started));
        assert!(core.task(project, "two").is_err());
    }
}

#[tokio::test]
async fn a_command_passed_on_while_the_agent_works_waits_its_turn() {
    let fx = fixture();
    let (core, session) = core_with_session(&fx).await;
    let mut bus = core.subscribe();
    core.session_message(session.id, "slow", &Attached::default(), Auth::Subscription)
        .expect("sends");
    until(&mut bus, |event| matches!(event, AgentEvent::Text { .. })).await;
    core.session_message(
        session.id,
        "/mcp reconnect docs",
        &Attached::default(),
        Auth::Subscription,
    )
    .expect("waits");
    let waiting = core.session_queue(session.id).expect("reads");
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].text, "/mcp reconnect docs");
    assert_eq!(said(&core, session.id), ["slow"]);
    assert_eq!(
        core.session(session.id).expect("exists").status,
        SessionStatus::Working
    );
    core.session_interrupt(session.id).expect("stops");
}

#[tokio::test]
async fn the_menu_marks_what_swarmed_does_with_each_command() {
    let fx = fixture();
    let (core, session) = core_with_session(&fx).await;
    let menu = core.slash_commands(Some(session.id)).expect("lists");
    let kind = |name: &str| {
        let found = menu.iter().find(|command| command.name == name);
        found.map(|command| command.kind)
    };
    assert_eq!(kind("usage"), Some(CommandKind::Screen));
    assert_eq!(kind("status"), Some(CommandKind::Screen));
    assert_eq!(kind("model"), Some(CommandKind::Setting));
    assert_eq!(kind("config"), Some(CommandKind::Setting));
    assert_eq!(kind("login"), None);
}

#[tokio::test]
async fn a_skipped_setting_is_left_as_it_is() {
    let fx = fixture();
    let (core, session) = core_with_session(&fx).await;
    let mut bus = core.subscribe();
    core.session_message(
        session.id,
        "/effort High",
        &Attached::default(),
        Auth::Subscription,
    )
    .expect("is set");
    answered(&mut bus).await;

    // Asked again, its one question skipped: the answers leave it out.
    core.session_message(
        session.id,
        "/effort",
        &Attached::default(),
        Auth::Subscription,
    )
    .expect("asks");
    let (request_id, _) = asked(&mut bus).await;
    core.session_command_answer(
        session.id,
        &request_id,
        Some(answers(&[])),
        Auth::Subscription,
    )
    .expect("changes nothing");
    let (_, what) = answered(&mut bus).await;
    assert_eq!(what, "Nothing was changed.");
    assert_eq!(
        core.session(session.id).expect("exists").effort,
        Some(Effort::High)
    );

    // Of Claude Code's settings, one skipped is not told, and the one answered is.
    core.session_message(
        session.id,
        "/config",
        &Attached::default(),
        Auth::Subscription,
    )
    .expect("asks");
    let (request_id, questions) = asked(&mut bus).await;
    let chosen = [(questions[0].question.as_str(), first_off(0))];
    core.session_command_answer(
        session.id,
        &request_id,
        Some(answers(&chosen)),
        Auth::Subscription,
    )
    .expect("tells");
    let (_, what) = answered(&mut bus).await;
    assert_eq!(what, "Claude Code was told: /config autoCompact=false");
}
