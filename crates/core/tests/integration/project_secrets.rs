//! A repository's secrets, against the scripted agent: an agent asks for one by name through
//! `configure`, the user answers with its value, and the value goes to the keychain and the
//! repository's agents, and nowhere else.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};
use swarmed_core::agent::{AgentEvent, Auth};
use swarmed_core::{
    CHATS, Core, Error, NewTaskOptions, Session, SessionEvent, SessionOptions, hooks,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::TryRecvError;

use crate::common::{self, core_with_project, fixture, next, turn, write_config};

/// What the user types: plainly made up, and like no key.
const VALUE: &str = "a made-up value for the test";

/// What the agent gives as the reason.
const WHY: &str = "The payment tests call the test API.";

async fn core_with_task(fx: &common::Fixture) -> Arc<Core> {
    let core = core_with_project(fx).await;
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    Arc::new(core)
}

/// A session of `task` in `project` with its agent running.
fn started_in(core: &Core, project: &str, task: &str) -> Session {
    let session = core
        .session_new(project, task, &SessionOptions::default())
        .expect("test setup");
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    session
}

/// One request to the core as the tool server makes it, and the core's answer.
pub(super) async fn asked(socket: &Path, request: Value) -> Value {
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
    serde_json::from_str(&line).expect("json")
}

/// Calls the `configure` tool for `session` and returns whether it worked and what it said.
pub(super) async fn configure(socket: &Path, session: i64, arguments: Value) -> (bool, String) {
    let request = json!({ "session": session, "tool": "configure", "arguments": arguments });
    let reply = asked(socket, request).await;
    let text = reply["text"].as_str().unwrap_or_default().to_string();
    (reply["ok"] == true, text)
}

/// A proposed change as the conversation shows it.
pub(super) struct Proposed {
    pub(super) request_id: String,
    title: String,
    detail: String,
    secret: Option<String>,
}

/// Skips ahead to the next proposed change.
pub(super) async fn proposed(bus: &mut Receiver<SessionEvent>) -> Proposed {
    loop {
        if let AgentEvent::ConfigProposed {
            request_id,
            title,
            detail,
            secret,
        } = next(bus).await.event
        {
            return Proposed {
                request_id,
                title,
                detail,
                secret,
            };
        }
    }
}

/// Skips ahead to the end of `session`'s agent.
async fn exited(bus: &mut Receiver<SessionEvent>, session: i64) {
    loop {
        let heard = next(bus).await;
        if heard.session_id == session && matches!(heard.event, AgentEvent::Exited { .. }) {
            return;
        }
    }
}

/// What the agent of `session` says to `message`: its last words in the turn.
async fn answer(
    core: &Core,
    bus: &mut Receiver<SessionEvent>,
    session: i64,
    message: &str,
) -> String {
    core.session_send(session, message).expect("sends");
    last_words(&turn(bus, session).await)
}

fn last_words(events: &[AgentEvent]) -> String {
    let said = events.iter().rev().find_map(|event| match event {
        AgentEvent::Text { text } => Some(text.clone()),
        _ => None,
    });
    said.expect("the agent answers")
}

/// Everything published since `bus` last looked.
fn heard(bus: &mut Receiver<SessionEvent>) -> Vec<SessionEvent> {
    let mut events = vec![];
    loop {
        match bus.try_recv() {
            Ok(event) => events.push(event),
            Err(TryRecvError::Lagged(_)) => {}
            Err(TryRecvError::Empty | TryRecvError::Closed) => return events,
        }
    }
}

/// Every file under `dir`, folders within it too.
fn files_under(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut found = vec![];
    let mut left = vec![dir.to_path_buf()];
    while let Some(dir) = left.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let (folders, files): (Vec<_>, Vec<_>) = entries
            .flatten()
            .map(|entry| entry.path())
            .partition(|path| path.is_dir());
        left.extend(folders);
        found.extend(files);
    }
    found
}

pub(super) fn save(name: &str) -> Value {
    json!({ "kind": "secret", "op": "save", "name": name, "why": WHY })
}

#[tokio::test]
async fn a_secret_s_value_goes_from_the_answer_to_the_keychain_and_nowhere_else() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let mut everything = core.subscribe();
    let session = started_in(&core, "demo", "one");
    let socket = core.serve_session_tools().expect("serves");

    let (ok, said) = configure(&socket, session.id, save("STRIPE_TEST_KEY")).await;
    assert!(ok, "{said}");
    assert!(said.starts_with("Proposed to the user."), "{said}");
    assert!(said.contains("`$STRIPE_TEST_KEY`"), "{said}");
    assert!(said.contains("Never print it"), "{said}");
    let asked = proposed(&mut bus).await;
    assert_eq!(asked.secret.as_deref(), Some("STRIPE_TEST_KEY"));
    assert_eq!(asked.title, "Keep the secret `STRIPE_TEST_KEY` for demo?");
    assert_eq!(asked.detail, WHY);
    // Nothing is kept, and no front end told of a change, until the user answers.
    assert_eq!(core.project_secrets("demo").expect("lists"), [""; 0]);
    assert!(
        !heard(&mut bus)
            .iter()
            .any(|heard| matches!(heard.event, AgentEvent::ConfigChanged { .. }))
    );

    core.config_answer_secret(&asked.request_id, VALUE)
        .expect("keeps");
    assert_eq!(
        core.project_secrets("demo").expect("lists"),
        ["STRIPE_TEST_KEY"]
    );
    // The agent that asked was between turns: it is stopped at once, to start with it.
    exited(&mut bus, session.id).await;
    assert_eq!(core.running_sessions(), [0_i64; 0]);
    let answered = AgentEvent::ConfigAnswered {
        request_id: asked.request_id.clone(),
        accepted: true,
    };
    let events = core.session_events(session.id).expect("reads");
    assert!(events.contains(&answered));

    // Nothing of Swarmed's holds the value: no event stored or heard, no file it wrote.
    for event in &events {
        let stored = serde_json::to_string(event).expect("serialises");
        assert!(!stored.contains(VALUE), "{stored}");
    }
    let published = heard(&mut everything);
    assert!(published.iter().any(|heard| heard.event == answered));
    assert!(published.iter().any(|heard| {
        heard.event
            == AgentEvent::ConfigChanged {
                kind: "secret".into(),
            }
    }));
    for heard in &published {
        let told = serde_json::to_string(&heard.event).expect("serialises");
        assert!(!told.contains(VALUE), "{told}");
    }
    let files = files_under(&fx.paths.data_dir);
    assert!(files.iter().any(|file| file.ends_with("swarmed.db")));
    for file in files {
        let bytes = std::fs::read(&file).unwrap_or_default();
        let holds = bytes
            .windows(VALUE.len())
            .any(|part| part == VALUE.as_bytes());
        assert!(!holds, "{} holds the value", file.display());
    }

    // Only now does the conversation get it: the agent started again has it as its variable.
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    let value = answer(&core, &mut bus, session.id, "env: STRIPE_TEST_KEY").await;
    assert_eq!(value, VALUE);
}

#[tokio::test]
async fn a_call_that_carries_a_value_is_refused_without_saying_it_back() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let session = started_in(&core, "demo", "one");
    let socket = core.serve_session_tools().expect("serves");

    let carrying = [
        json!({ "kind": "secret", "op": "save", "name": "STRIPE_TEST_KEY", "why": WHY,
            "value": VALUE }),
        json!({ "kind": "secret", "op": "save", "name": "STRIPE_TEST_KEY", "why": WHY,
            "text": VALUE }),
        json!({ "kind": "secret", "op": "save", "name": "STRIPE_TEST_KEY", "why": WHY,
            "variables": { "STRIPE_TEST_KEY": VALUE } }),
        json!({ "kind": "secret", "op": "list", "value": VALUE }),
        json!({ "kind": "secret", "op": "save", "name": VALUE, "why": WHY }),
        json!({ "kind": "secret", "op": "remove", "name": VALUE }),
        json!({ "kind": "secret", "op": "save", "name": "STRIPE_TEST_KEY",
            "why": format!("For the tests:\n{VALUE}") }),
    ];
    for call in carrying {
        let (ok, said) = configure(&socket, session.id, call.clone()).await;
        assert!(!ok, "{call}: {said}");
        assert!(!said.contains("made-up"), "{call}: {said}");
        assert!(said.contains("Nothing of this call was kept") || said.contains("no secret"));
    }
    let (ok, said) = configure(
        &socket,
        session.id,
        json!({ "kind": "secret", "op": "save",
        "name": "STRIPE_TEST_KEY", "value": VALUE }),
    )
    .await;
    assert!(!ok);
    assert_eq!(
        said,
        "a secret is asked for by `name` and `why` alone; the user types its value. Nothing of \
         this call was kept."
    );
    // A call without a why, and one that leaves what it does not need empty, as some agents do.
    let (ok, said) = configure(
        &socket,
        session.id,
        json!({ "kind": "secret", "op": "save",
        "name": "STRIPE_TEST_KEY" }),
    )
    .await;
    assert!(!ok, "{said}");
    assert!(said.starts_with("`why` is one line"), "{said}");
    // Nothing was put to the user, kept, or told to a front end.
    for heard in heard(&mut bus) {
        let proposed = matches!(
            heard.event,
            AgentEvent::ConfigProposed { .. } | AgentEvent::ConfigChanged { .. }
        );
        assert!(!proposed, "{heard:?}");
    }
    assert_eq!(core.project_secrets("demo").expect("lists"), [""; 0]);
    let empties = json!({ "kind": "secret", "op": "save", "name": "STRIPE_TEST_KEY",
        "why": WHY, "text": "", "variables": {}, "everywhere": false, "id": null });
    let (ok, said) = configure(&socket, session.id, empties).await;
    assert!(ok, "{said}");
}

#[tokio::test]
async fn a_secret_is_kept_only_with_its_value_and_a_decline_keeps_nothing() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let session = started_in(&core, "demo", "one");
    let socket = core.serve_session_tools().expect("serves");
    configure(&socket, session.id, save("STRIPE_TEST_KEY")).await;
    let asked = proposed(&mut bus).await;

    // Accepted without a value, or with an empty one, it is refused and waits on.
    let refused = core.config_answer(&asked.request_id, true);
    assert!(
        matches!(&refused, Err(Error::Configure(why)) if why.contains("only with the value")),
        "{refused:?}"
    );
    let empty = core.config_answer_secret(&asked.request_id, "  \n");
    assert!(matches!(empty, Err(Error::EmptySecret)), "{empty:?}");
    assert_eq!(core.project_secrets("demo").expect("lists"), [""; 0]);
    assert_eq!(core.running_sessions(), [session.id]);

    // A value is no answer to a proposal of anything else, which stays open too.
    let rule = json!({ "kind": "rule", "op": "save", "text": "Keep it short." });
    configure(&socket, session.id, rule).await;
    let other = proposed(&mut bus).await;
    assert_eq!(other.secret, None);
    let wrong = core.config_answer_secret(&other.request_id, VALUE);
    assert!(matches!(wrong, Err(Error::Configure(_))), "{wrong:?}");
    core.config_answer(&other.request_id, false)
        .expect("declines");

    // Declined, it is gone, and nothing was kept.
    core.config_answer(&asked.request_id, false)
        .expect("declines");
    let late = core.config_answer_secret(&asked.request_id, VALUE);
    assert!(
        matches!(&late, Err(Error::Configure(why)) if why.contains("no longer open")),
        "{late:?}"
    );
    assert_eq!(core.project_secrets("demo").expect("lists"), [""; 0]);
    let declined = AgentEvent::ConfigAnswered {
        request_id: asked.request_id,
        accepted: false,
    };
    assert!(
        core.session_events(session.id)
            .expect("reads")
            .contains(&declined)
    );
    // The agent was not stopped for it.
    assert_eq!(core.running_sessions(), [session.id]);
}

#[tokio::test]
async fn secrets_are_listed_by_name_and_removed_only_on_the_user_s_yes() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    core.set_project_secret("demo", "STRIPE_TEST_KEY", VALUE)
        .expect("keeps");
    core.set_project_secret("demo", "STAGING_TOKEN", "another made-up value")
        .expect("keeps");
    let session = started_in(&core, "demo", "one");
    let socket = core.serve_session_tools().expect("serves");

    let list = json!({ "kind": "secret", "op": "list" });
    let (ok, listed) = configure(&socket, session.id, list.clone()).await;
    assert!(ok, "{listed}");
    assert!(
        listed.ends_with("- STAGING_TOKEN\n- STRIPE_TEST_KEY"),
        "{listed}"
    );
    assert!(!listed.contains("made-up"), "{listed}");

    // A name the repository does not have is refused, and not said back.
    let unknown = json!({ "kind": "secret", "op": "remove", "name": "NOT_KEPT_HERE" });
    let (ok, said) = configure(&socket, session.id, unknown).await;
    assert!(!ok);
    assert!(!said.contains("NOT_KEPT_HERE"), "{said}");

    // Saved again, it says it replaces the one there is.
    configure(&socket, session.id, save("STRIPE_TEST_KEY")).await;
    let again = proposed(&mut bus).await;
    assert_eq!(
        again.title,
        "Keep a new value for the secret `STRIPE_TEST_KEY` of demo?"
    );
    core.config_answer(&again.request_id, false)
        .expect("declines");

    let remove = json!({ "kind": "secret", "op": "remove", "name": "STRIPE_TEST_KEY" });
    let (ok, said) = configure(&socket, session.id, remove.clone()).await;
    assert!(ok, "{said}");
    assert!(said.starts_with("Proposed to the user."), "{said}");
    let asked = proposed(&mut bus).await;
    assert_eq!(asked.title, "Remove the secret `STRIPE_TEST_KEY` of demo?");
    assert_eq!(asked.secret, None);
    assert!(
        asked.detail.contains("`$STRIPE_TEST_KEY`"),
        "{}",
        asked.detail
    );
    // Declined, it stays, and the agent still has it.
    core.config_answer(&asked.request_id, false)
        .expect("declines");
    assert_eq!(core.project_secrets("demo").expect("lists").len(), 2);
    let value = answer(&core, &mut bus, session.id, "env: STRIPE_TEST_KEY").await;
    assert_eq!(value, VALUE);

    // Accepted, it is gone, and the agent that asked starts again without it.
    configure(&socket, session.id, remove).await;
    let asked = proposed(&mut bus).await;
    core.config_answer(&asked.request_id, true)
        .expect("removes");
    assert_eq!(
        core.project_secrets("demo").expect("lists"),
        ["STAGING_TOKEN"]
    );
    exited(&mut bus, session.id).await;
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    let gone = answer(&core, &mut bus, session.id, "env: STRIPE_TEST_KEY").await;
    assert_eq!(gone, "unset");
    let kept = answer(&core, &mut bus, session.id, "env: STAGING_TOKEN").await;
    assert_eq!(kept, "another made-up value");
}

#[tokio::test]
async fn kept_during_a_turn_the_message_waiting_goes_to_an_agent_started_again_with_it() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let session = started_in(&core, "demo", "one");
    let socket = core.serve_session_tools().expect("serves");
    core.session_send(session.id, "slow").expect("sends");
    configure(&socket, session.id, save("STRIPE_TEST_KEY")).await;
    let asked = proposed(&mut bus).await;
    core.session_enqueue(session.id, "env: STRIPE_TEST_KEY")
        .expect("queues");

    // Kept in the middle of the turn: the agent is not stopped before the turn is over.
    core.config_answer_secret(&asked.request_id, VALUE)
        .expect("keeps");
    assert_eq!(core.running_sessions(), [session.id]);
    core.session_interrupt(session.id).expect("interrupts");
    turn(&mut bus, session.id).await;

    // The message that waited goes to the agent started again, with the new variable: never
    // to the one that runs on what it was started with.
    let events = turn(&mut bus, session.id).await;
    assert!(
        events
            .iter()
            .any(|event| matches!(event, AgentEvent::UserMessage { text, .. } if text == "env: STRIPE_TEST_KEY")),
        "{events:?}"
    );
    assert_eq!(last_words(&events), VALUE);
    assert_eq!(core.running_sessions(), [session.id]);
}

#[tokio::test]
async fn every_agent_of_the_repository_gets_a_secret_and_no_other_does() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    // What the repository's environment sets is taken over by a secret of the same name.
    write_config(
        &fx,
        "[env]\nSTRIPE_TEST_KEY = \"from the config\"\nMODE = \"plain\"\n",
    );
    core.set_project_secret("demo", "STRIPE_TEST_KEY", VALUE)
        .expect("keeps");
    core.task_new("demo", "two", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let second = started_in(&core, "demo", "two");
    let value = answer(&core, &mut bus, second.id, "env: STRIPE_TEST_KEY").await;
    assert_eq!(value, VALUE);
    assert_eq!(
        answer(&core, &mut bus, second.id, "env: MODE").await,
        "plain"
    );
    // Swarmed's own variables are its own still.
    let own = answer(&core, &mut bus, second.id, "env: SWARMED_SESSION").await;
    assert_eq!(own, second.id.to_string());

    // Another repository's agent does not get it.
    let other = fx.repo.with_file_name("other");
    std::fs::create_dir(&other).expect("test setup");
    common::git(&other, &["init", "--quiet", "-b", "main"]);
    common::git(
        &other,
        &["commit", "--quiet", "--allow-empty", "-m", "init"],
    );
    core.project_add(&other, None).await.expect("adds");
    core.task_new("other", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let stranger = started_in(&core, "other", "one");
    let unset = answer(&core, &mut bus, stranger.id, "env: STRIPE_TEST_KEY").await;
    assert_eq!(unset, "unset");
    assert_eq!(core.project_secrets("other").expect("lists"), [""; 0]);

    // Nor does a chat's, and a chat can ask for none.
    let options = NewTaskOptions {
        free_name: true,
        ..NewTaskOptions::default()
    };
    let chat = core
        .task_new(CHATS, "ask", options, &hooks::discard)
        .await
        .expect("makes a chat");
    let chatting = started_in(&core, CHATS, &chat.name);
    let unset = answer(&core, &mut bus, chatting.id, "env: STRIPE_TEST_KEY").await;
    assert_eq!(unset, "unset");
    let socket = core.serve_session_tools().expect("serves");
    let (ok, said) = configure(&socket, chatting.id, save("STRIPE_TEST_KEY")).await;
    assert!(!ok);
    assert!(said.contains("a chat has none"), "{said}");
    let kept = core.set_project_secret(CHATS, "STRIPE_TEST_KEY", VALUE);
    assert!(matches!(kept, Err(Error::NoRepository)), "{kept:?}");

    // No secret takes the place of one of Swarmed's own variables.
    let (ok, said) = configure(&socket, second.id, save("SWARMED_SESSION")).await;
    assert!(!ok);
    assert!(said.starts_with("`name` is the variable"), "{said}");
    let reserved = core.set_project_secret("demo", "SWARMED_SESSION", VALUE);
    assert!(
        matches!(&reserved, Err(Error::ReservedSecretName(name)) if name == "SWARMED_SESSION"),
        "{reserved:?}"
    );
    let reserved = reserved.expect_err("refused").to_string();
    assert!(!reserved.contains(VALUE), "{reserved}");
    assert_eq!(
        core.project_secrets("demo").expect("lists"),
        ["STRIPE_TEST_KEY"]
    );
}

/// Only the names are seen here, which would go with the repository's row by themselves: that
/// the values leave the keychain too (`forget_project_secrets`) is held by the unit test in
/// `secrets.rs`, which reads the store.
#[tokio::test]
async fn a_repository_added_again_under_its_name_finds_none_of_its_secrets() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    core.set_project_secret("demo", "STRIPE_TEST_KEY", VALUE)
        .expect("keeps");

    core.project_remove("demo", true, &hooks::discard)
        .await
        .expect("removes");
    core.project_add(&fx.repo, None).await.expect("adds again");
    assert_eq!(core.project_secrets("demo").expect("lists"), [""; 0]);
    core.task_new("demo", "again", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let session = started_in(&core, "demo", "again");
    let unset = answer(&core, &mut bus, session.id, "env: STRIPE_TEST_KEY").await;
    assert_eq!(unset, "unset");
}

#[tokio::test]
async fn claude_code_is_refused_a_secret_under_a_name_it_is_never_given() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    // The scripted agent stands in for Claude Code.
    let session = started_in(&core, "demo", "one");
    assert_eq!(session.agent, swarmed_core::CLAUDE);
    let socket = core.serve_session_tools().expect("serves");

    for name in ["ANTHROPIC_TEST_KEY", "CLAUDE_TEST_TOKEN", "CLAUDEKEY"] {
        let (ok, said) = configure(&socket, session.id, save(name)).await;
        assert!(!ok, "{name}: {said}");
        assert_eq!(
            said,
            "Claude Code is not given variables whose names start with ANTHROPIC_ or CLAUDE, \
             which decide how it signs in and behaves: ask for the secret under another name. \
             Nothing of this call was kept."
        );
    }
    for heard in heard(&mut bus) {
        let proposed = matches!(heard.event, AgentEvent::ConfigProposed { .. });
        assert!(!proposed, "{heard:?}");
    }
    // A name that only holds one of those words is asked for as ever.
    let (ok, said) = configure(&socket, session.id, save("MY_CLAUDE_TOKEN")).await;
    assert!(ok, "{said}");
    assert_eq!(
        proposed(&mut bus).await.secret.as_deref(),
        Some("MY_CLAUDE_TOKEN")
    );
}
