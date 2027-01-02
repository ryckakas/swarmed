//! That nothing which was said in a conversation is in a push: an agent of the test's own puts marked
//! words everywhere that an agent can, and none of them comes out at the phone.

use std::collections::BTreeMap;

use serde_json::json;
use swarmed_core::agent::{AgentCommand, AgentEvent, AgentHandle, Auth, SessionSpec};
use swarmed_core::{Attached, SessionStatus};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::*;

/// In every word that is said, by the user or an agent, and in none that names anything.
const MARK: &str = "xyzzy";

/// An agent that asks to run something, puts a question, answers and fails, one for each message,
/// with [`MARK`] in all it says.
#[derive(Debug, Default)]
struct Marked;

impl AgentBackend for Marked {
    fn start(&self, _spec: SessionSpec) -> swarmed_core::Result<AgentHandle> {
        let (says, events) = unbounded_channel();
        let (commands, heard) = unbounded_channel();
        let turns = tokio::spawn(answers(heard, says));
        Ok(AgentHandle {
            events,
            commands,
            pid: None,
            tasks: vec![turns.abort_handle()],
        })
    }
}

fn marked(what: &str) -> String {
    format!("{MARK} {what}")
}

/// What comes before each of the three: a tool called, with what it was given and gave back.
fn at_work() -> [AgentEvent; 4] {
    [
        AgentEvent::Thinking {
            text: marked("thought"),
        },
        AgentEvent::ToolUse {
            id: "tool-1".to_string(),
            name: marked("tool"),
            input: json!({ "command": marked("input") }),
        },
        AgentEvent::ToolResult {
            tool_use_id: "tool-1".to_string(),
            content: marked("result"),
            is_error: false,
            images: Vec::new(),
            returned: Vec::new(),
        },
        AgentEvent::Text {
            text: marked("text"),
        },
    ]
}

fn asks(id: &str, tool: &str, input: serde_json::Value) -> AgentEvent {
    AgentEvent::PermissionRequest {
        request_id: id.to_string(),
        tool_name: tool.to_string(),
        input,
        description: Some(marked("description")),
        mcp_call: None,
    }
}

async fn answers(mut heard: UnboundedReceiver<AgentCommand>, says: UnboundedSender<AgentEvent>) {
    let question = json!({ "questions": [{
        "question": marked("question"), "header": MARK, "multiSelect": false,
        "options": [{ "label": marked("option"), "description": marked("option") }],
    }] });
    let mut ends = vec![
        AgentEvent::Exited {
            code: Some(1),
            stderr: marked("error"),
            signal: None,
        },
        AgentEvent::TurnDone {
            is_error: false,
            result: Some(marked("answer")),
            cost_usd: None,
            duration_ms: None,
            tokens: None,
        },
        asks("r2", "AskUserQuestion", question),
        asks("r1", &marked("tool"), json!({ "command": marked("input") })),
    ];
    while let Some(command) = heard.recv().await {
        let goes_on = matches!(
            command,
            AgentCommand::UserMessage(_) | AgentCommand::Allow { .. } | AgentCommand::Answer { .. }
        );
        if !goes_on {
            continue;
        }
        for event in at_work().into_iter().chain(ends.pop()) {
            says.send(event).ok();
        }
    }
}

/// Waits until session `id` stands at `status`, with an answer nobody has read if `unread`.
async fn until(core: &Core, id: i64, status: SessionStatus, unread: bool) {
    for _ in 0..500 {
        let session = core.session(id).expect("reads");
        if (session.status, session.unread) == (status, unread) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("it never stood at {status:?}");
}

fn say(core: &Core, id: i64, text: &str) {
    core.session_message(id, text, &Attached::default(), Auth::Subscription)
        .expect("sends");
}

/// What the phone is told now, all of it, and that `kind` is in it.
#[track_caller]
fn told_all(core: &Core, now: PhonePushTime, kind: WaitingKind) -> (String, PhonePushTime) {
    let (message, now) = told(core, now);
    assert_eq!(listed(&message), [("Fix the login".to_string(), kind)]);
    let said = PIXEL.opened(&message);
    let sent: Vec<&str> = message.headers().map(|(_, value)| value).collect();
    let said = format!("{said}{}{}", message.address(), sent.concat());
    core.phone_push_came(message, TAKEN, now).expect("hears");
    (said, now)
}

#[tokio::test]
async fn nothing_that_was_said_is_in_any_push() {
    let fx = fixture();
    let core = sending_on(&fx, Arc::new(Marked)).await;
    let one = session(&core, "Fix the login").id;
    let now = PhonePushTime::now();

    say(&core, one, &marked("first message"));
    until(&core, one, SessionStatus::Waiting, false).await;
    // As if a while ago, since the test does not wait: that the question comes later than what the
    // phone was told is what makes it another one.
    set_back(&fx, one);
    let (asked, now) = told_all(&core, now, WaitingKind::NeedsYou);

    // Allowed, it goes on to a question.
    core.session_allow(one, "r1").expect("allows");
    asks_again(&fx, &core, one).await;
    let (questioned, now) = told_all(&core, now, WaitingKind::NeedsYou);

    let answers = BTreeMap::from([(marked("question"), marked("option"))]);
    core.session_answer(one, "r2", answers).expect("answers");
    until(&core, one, SessionStatus::Idle, true).await;
    let (finished, now) = told_all(&core, now, WaitingKind::Finished);

    say(&core, one, &marked("later message"));
    until(&core, one, SessionStatus::Errored, true).await;
    let (failed, _) = told_all(&core, now, WaitingKind::Failed);

    for said in [asked, questioned, finished, failed] {
        // Nor what was asked for, or by which request, without the marked words.
        let told =
            [MARK, "\"r1", "\"tool", "\"question", "\"command"].map(|one| said.contains(one));
        assert_eq!(told, [false; 5], "{said}");
    }
}

/// Puts back when session `id` came to wait.
fn set_back(fx: &Fixture, id: i64) {
    let sql = "UPDATE sessions SET status_changed_at = status_changed_at - 60 WHERE id = ?1";
    db(fx).execute(sql, [id]).expect("writes");
}

/// Waits until session `id` waits since another time than [`set_back`] set.
async fn asks_again(fx: &Fixture, core: &Core, id: i64) {
    let sql = "SELECT status = 'waiting' AND status_changed_at > unixepoch() - 30 \
               FROM sessions WHERE id = ?1";
    for _ in 0..500 {
        let again: bool = db(fx)
            .query_row(sql, [id], |row| row.get(0))
            .expect("reads");
        if again {
            return until(core, id, SessionStatus::Waiting, false).await;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("it never asked again");
}

/// What is said of a session after all: it is called by the beginning of its first message until it
/// has another title, on the phone as everywhere.
#[tokio::test]
async fn a_session_without_a_title_is_called_by_the_beginning_of_its_first_message() {
    let fx = fixture();
    let core = sending(&fx).await;
    let one = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates")
        .id;
    let message = format!(
        "Please look at the login{}\nand {MARK}",
        " again".repeat(40)
    );
    say(&core, one, &message);
    until(&core, one, SessionStatus::Idle, true).await;
    let (message, _) = told(&core, PhonePushTime::now());
    let title = core.session(one).expect("reads").title;
    assert!(title.starts_with("Please look at the login again"));
    assert_eq!(listed(&message), [(title, WaitingKind::Finished)]);
    let said = PIXEL.opened(&message);
    assert_eq!(said.matches("login").count(), 1, "{said}");
    assert!(!said.contains(MARK), "{said}");
}
