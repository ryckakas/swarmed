//! What the sessions that work for an architect ask, as the architect decides it in the user's
//! place: put to it, answered by its own agent, and still the user's to answer first.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Value, json};
use swarmed_core::agent::{AgentEvent, Auth, Supervision};
use swarmed_core::{
    Core, InboxKind, NewTaskOptions, NoticeKind, QueuedMessage, Session, SessionEvent,
    SessionOptions, SessionSettings, SessionStatus, hooks,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::broadcast::Receiver;

use crate::common::{self, core_with_project, fixture, next, turn};

/// An architect in Auto, as once its plan is approved, a planner that works for it, and an
/// implementer that works for the planner, in a core that serves their tools.
struct Team {
    core: Arc<Core>,
    bus: Receiver<SessionEvent>,
    architect: Session,
    planner: Session,
    implementer: Session,
}

async fn team(fx: &common::Fixture) -> Team {
    let mut core = core_with_project(fx).await;
    core.set_tool_server(PathBuf::from("/usr/local/bin/swarmed"));
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let core = Arc::new(core);
    core.serve_session_tools().expect("serves");
    let with = |role: &str| {
        let options = SessionOptions {
            role: Some(role.to_string()),
            title: Some(format!("the {role}")),
            ..SessionOptions::default()
        };
        core.session_new("demo", "one", &options).expect("creates")
    };
    let (architect, planner) = (with("architect"), with("planner"));
    let implementer = with("implementer");
    supervise(&core, &architect, Supervision::Auto);
    for (worker, lead) in [(&planner, &architect), (&implementer, &planner)] {
        core.session_set_parent(worker.id, Some(lead.id))
            .expect("works for it");
    }
    let bus = core.subscribe();
    let mut team = Team {
        core,
        bus,
        architect,
        planner,
        implementer,
    };
    // Told by now who works with them, which comes along with the first message.
    for id in [team.architect.id, team.implementer.id] {
        team.send(id, "hello");
        turn(&mut team.bus, id).await;
    }
    team
}

fn supervise(core: &Core, session: &Session, supervision: Supervision) {
    let settings = SessionSettings {
        model: session.model.clone(),
        supervision,
        effort: session.effort,
        fast: session.fast,
        compact_window: session.compact_window,
    };
    core.session_configure(session.id, &settings)
        .expect("chooses");
}

/// What became of putting a request to an architect.
struct Put {
    request: String,
    to: i64,
    failed: Option<String>,
}

impl Team {
    /// Sends `message` to session `id`, starting its agent.
    fn send(&self, id: i64, message: &str) {
        self.core
            .session_start(id, Auth::Subscription)
            .expect("starts");
        self.core.session_send(id, message).expect("sends");
    }

    /// The next event of session `id` that `wanted` makes something of.
    async fn until<T>(&mut self, id: i64, wanted: impl Fn(&SessionEvent) -> Option<T>) -> T {
        let mut found = None;
        while found.is_none() {
            let event = next(&mut self.bus).await;
            found = wanted(&event).filter(|_| event.session_id == id);
        }
        found.expect("just found")
    }

    /// The next request of session `id` that is put to an architect.
    async fn put(&mut self, id: i64) -> Put {
        let put = |event: &SessionEvent| match event.event.clone() {
            AgentEvent::RequestPut {
                request_id: request,
                to,
                failed,
            } => Some(Put {
                request,
                to,
                failed,
            }),
            _ => None,
        };
        self.until(id, put).await
    }

    /// Has the architect's agent call `send_message` to decide session `id`'s request, as `said`
    /// says beside the request's id, and gives what the tool answered.
    async fn decides(&mut self, id: i64, request: &str, said: Value) -> (bool, String) {
        let architect = self.architect.id;
        self.reports(id, request, &said).await;
        let answer = self.calls(architect, id, request, said).await;
        self.core.session_interrupt(architect).expect("stops");
        answer
    }

    /// Has the architect's agent report that it decides session `id`'s request so, in a turn
    /// that goes on.
    async fn reports(&mut self, id: i64, request: &str, said: &Value) {
        let architect = self.architect.id;
        self.at_rest(architect).await;
        let mut said = said.clone();
        said["request"] = json!(request);
        self.send(architect, &format!("decides: {id} {said}"));
        let called =
            |event: &SessionEvent| matches!(event.event, AgentEvent::ToolUse { .. }).then_some(());
        self.until(architect, called).await;
    }

    /// Waits for request `request` of session `id` to come back to the user, who is told, and
    /// gives what they are told of why.
    async fn back(&mut self, id: i64, request: &str) -> String {
        let given_back = |event: &SessionEvent| match &event.event {
            AgentEvent::RequestPut {
                request_id,
                failed: Some(why),
                ..
            } if request_id == request => Some((event.clone(), why.clone())),
            _ => None,
        };
        let (event, why) = self.until(id, given_back).await;
        let notice = self.core.notice_for(&event).expect("reads").expect("told");
        assert_eq!(notice.kind, NoticeKind::NeedsYou);
        assert_eq!(self.row(id).waits_on, None);
        why
    }

    /// Calls `send_message` in session `from`'s name to decide session `id`'s request, as a
    /// script would: with no call of its agent's to account for it.
    async fn calls(&self, from: i64, id: i64, request: &str, said: Value) -> (bool, String) {
        let mut arguments = said;
        arguments["session_id"] = json!(id);
        arguments["request"] = json!(request);
        tool(&self.core, from, "send_message", arguments).await
    }

    /// Waits until session `id`'s agent does nothing.
    async fn at_rest(&self, id: i64) {
        soon(|| {
            let status = self.core.session(id).expect("reads").status;
            !matches!(status, SessionStatus::Working | SessionStatus::Waiting)
        })
        .await;
    }

    fn row(&self, id: i64) -> Session {
        self.core.session(id).expect("reads")
    }

    fn queue(&self, id: i64) -> Vec<QueuedMessage> {
        self.core.session_queue(id).expect("reads")
    }
}

/// What the tool server answers session `from`'s call of `name`: whether it did it, and what
/// it said.
async fn tool(core: &Arc<Core>, from: i64, name: &str, arguments: Value) -> (bool, String) {
    let socket = core.serve_session_tools().expect("serves");
    let request = json!({ "session": from, "tool": name, "arguments": arguments });
    let mut stream = UnixStream::connect(&socket).await.expect("connects");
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
    let said = reply["text"].as_str().expect("text").to_string();
    (reply["ok"] == true, said)
}

/// Waits until `check` holds.
async fn soon(mut check: impl FnMut() -> bool) {
    for _ in 0..200 {
        if check() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("it never came to pass");
}

/// The result the agent got for the call it had asked about in `events`.
fn result_in(events: &[AgentEvent]) -> &str {
    let result = events.iter().find_map(|event| match event {
        AgentEvent::ToolResult { content, .. } => Some(content.as_str()),
        _ => None,
    });
    result.expect("the call ended")
}

#[tokio::test]
async fn a_planners_plan_is_put_to_its_architect_who_approves_it() {
    let fx = fixture();
    let mut team = team(&fx).await;
    let (architect, planner) = (team.architect.id, team.planner.id);
    let mut told = team.core.subscribe();
    team.send(planner, "plan the export");
    let put = team.put(planner).await;
    assert_eq!((put.to, put.failed), (architect, None));
    assert_eq!(team.row(planner).waits_on, Some(architect));

    // It reaches the architect as a message from the planner, with the plan in it.
    team.at_rest(architect).await;
    let asked = team.core.session_events(architect).expect("reads");
    let asked = asked.iter().find_map(|event| match event {
        AgentEvent::UserMessage {
            text,
            from_session: Some(from),
            ..
        } if *from == planner => Some(text.clone()),
        _ => None,
    });
    let asked = asked.expect("put to it");
    assert!(asked.contains("wants to have its plan approved"), "{asked}");
    assert!(asked.contains("1. Look into: plan the export"), "{asked}");
    assert!(
        asked.contains(&format!("`request` \"{}\"", put.request)),
        "{asked}"
    );
    // The user is not called for it, and the architect sees it wait where it looks.
    let mut heard = std::iter::from_fn(|| told.try_recv().ok());
    let request = heard.find(|event| matches!(event.event, AgentEvent::PermissionRequest { .. }));
    let request = request.expect("asked");
    assert_eq!(team.core.notice_for(&request).expect("reads"), None);
    let (_, listed) = tool(&team.core, architect, "list_sessions", json!({})).await;
    assert!(
        listed.contains(&format!("{planner}\twaiting for your decision\t")),
        "{listed}"
    );
    let reads = json!({ "session_id": planner });
    let (_, read) = tool(&team.core, architect, "read_session", reads.clone()).await;
    assert!(read.contains("wants to have its plan approved"), "{read}");
    let (_, read) = tool(&team.core, team.implementer.id, "read_session", reads).await;
    assert!(!read.contains("plan approved"), "not its to decide: {read}");

    let said = json!({ "decision": "allow", "text": "Start with the form." });
    let (ok, answer) = team.decides(planner, &put.request, said).await;
    assert!(ok, "{answer}");
    assert_eq!(answer, format!("Approved session {planner}'s plan."));
    team.at_rest(planner).await;
    let events = team.core.session_events(planner).expect("reads");
    assert!(events.contains(&AgentEvent::PermissionAnswered {
        request_id: put.request,
        allowed: true,
        by_session: Some(architect),
    }));
    let result = result_in(&events);
    let by = format!(
        "Session {architect} (\"the architect\", architect), which decides in the user's place, \
         approved your plan. Your role, the planner's, changes no files"
    );
    assert!(result.starts_with(&by), "{result}");
    assert!(
        result.ends_with("It said: Start with the form."),
        "{result}"
    );
    let planner = team.row(planner);
    assert_eq!(planner.supervision, Supervision::Auto, "out of plan mode");
    assert_eq!(planner.waits_on, None);
    assert_eq!(team.queue(planner.id), [], "what was said went with it");
}

/// The architect decides for the user on the Mac, so what the user has new sessions start in
/// holds here too, where a paired device's own approval goes on asking (`from_device.rs`).
#[tokio::test]
async fn a_plan_the_architect_approves_goes_on_in_the_mac_s_default_bypass_too() {
    let fx = fixture();
    let mut team = team(&fx).await;
    let mut settings = team.core.settings().expect("reads");
    settings.default_supervision = Supervision::Bypass;
    team.core.set_settings(&settings).expect("saves");
    // Not a planner, whose role has it go on in Auto.
    supervise(&team.core, &team.implementer, Supervision::Plan);
    let worker = team.implementer.id;
    team.send(worker, "plan the export");
    let put = team.put(worker).await;
    let said = json!({ "decision": "allow" });
    let (ok, answer) = team.decides(worker, &put.request, said).await;
    assert!(ok, "{answer}");
    team.at_rest(worker).await;
    assert_eq!(team.row(worker).supervision, Supervision::Bypass);
}

#[tokio::test]
async fn a_plan_the_architect_refuses_goes_back_with_what_to_change() {
    let fx = fixture();
    let mut team = team(&fx).await;
    let planner = team.planner.id;
    team.send(planner, "plan the export");
    let put = team.put(planner).await;
    let (ok, answer) = team
        .decides(planner, &put.request, json!({ "decision": "refuse" }))
        .await;
    assert!(!ok && answer.contains("say in `text`"), "{answer}");
    let said = json!({ "decision": "refuse", "text": "Split it in two." });
    let (ok, answer) = team.decides(planner, &put.request, said).await;
    assert!(ok, "{answer}");
    team.at_rest(planner).await;
    let events = team.core.session_events(planner).expect("reads");
    let result = result_in(&events);
    assert!(
        result.ends_with("refused this: Split it in two."),
        "{result}"
    );
    assert_eq!(team.row(planner).supervision, Supervision::Plan);
}

#[tokio::test]
async fn a_step_of_a_session_further_down_is_the_architects_to_allow_too() {
    let fx = fixture();
    let mut team = team(&fx).await;
    let (architect, implementer) = (team.architect.id, team.implementer.id);
    team.send(implementer, "run: git push");
    let put = team.put(implementer).await;
    assert_eq!(
        put.to, architect,
        "the planner between them decides nothing"
    );

    // Neither the planner, nor a call the architect's own agent is not seen to make.
    let allow = json!({ "decision": "allow" });
    let (ok, answer) = team
        .calls(team.planner.id, implementer, &put.request, allow.clone())
        .await;
    assert!(!ok && answer.contains("not yours to decide"), "{answer}");
    let (ok, answer) = team
        .calls(architect, implementer, &put.request, allow)
        .await;
    assert!(
        !ok && answer.contains("the architect's own agent"),
        "{answer}"
    );
    assert_eq!(team.row(implementer).status, SessionStatus::Waiting);

    let said = json!({ "decision": "allow", "text": "Then open the pull request." });
    let (ok, answer) = team.decides(implementer, &put.request, said).await;
    assert!(ok, "{answer}");
    assert!(answer.contains("when its turn ends"), "{answer}");
    let heard = |event: &SessionEvent| match &event.event {
        AgentEvent::Text { text } => text
            .contains("Then open the pull request.")
            .then(|| text.clone()),
        _ => None,
    };
    team.until(implementer, heard).await;
    let events = team.core.session_events(implementer).expect("reads");
    assert!(events.contains(&AgentEvent::Text {
        text: "ran it".into()
    }));
}

#[tokio::test]
async fn a_script_cannot_change_what_the_architect_decided() {
    let fx = fixture();
    let mut team = team(&fx).await;
    let (architect, planner) = (team.architect.id, team.planner.id);
    team.send(planner, "plan the export");
    let put = team.put(planner).await;
    let refuses = json!({ "decision": "refuse", "text": "Split it in two." });
    team.reports(planner, &put.request, &refuses).await;
    let allows = json!({ "decision": "allow" });
    let (ok, answer) = team.calls(architect, planner, &put.request, allows).await;
    assert!(
        !ok && answer.contains("the architect's own agent"),
        "{answer}"
    );
    assert_eq!(team.row(planner).status, SessionStatus::Waiting);
    // The agent's own call still counts, as it made it.
    let (ok, answer) = team.calls(architect, planner, &put.request, refuses).await;
    assert!(ok && answer.starts_with("Refused"), "{answer}");
}

#[tokio::test]
async fn a_decision_the_user_is_asked_about_waits_for_their_answer() {
    let fx = fixture();
    let mut team = team(&fx).await;
    let (architect, implementer) = (team.architect.id, team.implementer.id);
    team.send(implementer, "run: ls");
    let put = team.put(implementer).await;
    team.at_rest(architect).await;
    supervise(&team.core, &team.architect, Supervision::Ask);
    let allows = json!({ "decision": "allow" });
    team.reports(implementer, &put.request, &allows).await;
    let asked = |event: &SessionEvent| match &event.event {
        AgentEvent::PermissionRequest { request_id, .. } => Some(request_id.clone()),
        _ => None,
    };
    let asked = team.until(architect, asked).await;
    let early = allows.clone();
    let (ok, answer) = team
        .calls(architect, implementer, &put.request, early)
        .await;
    assert!(
        !ok && answer.contains("once the user allowed that call"),
        "{answer}"
    );
    assert_eq!(team.row(implementer).status, SessionStatus::Waiting);
    team.core.session_allow(architect, &asked).expect("allows");
    let (ok, answer) = team
        .calls(architect, implementer, &put.request, allows)
        .await;
    assert!(ok, "{answer}");
}

#[tokio::test]
async fn what_an_architect_had_comes_back_once_it_is_gone_or_goes_to_the_next() {
    let fx = fixture();
    let mut team = team(&fx).await;
    let (architect, planner, implementer) =
        (team.architect.id, team.planner.id, team.implementer.id);
    team.send(architect, "slow");
    team.send(implementer, "run: ls");
    let put = team.put(implementer).await;
    assert_eq!(team.queue(architect).len(), 1);

    // The planner works for another architect now, and with it all that works for it.
    let options = SessionOptions {
        role: Some("architect".to_string()),
        title: Some("the next one".to_string()),
        ..SessionOptions::default()
    };
    let next = team.core.session_new("demo", "one", &options);
    let next = next.expect("creates").id;
    team.send(next, "slow");
    team.core
        .session_set_parent(planner, Some(next))
        .expect("works for it");
    let again = team.put(implementer).await;
    assert_eq!((again.request, again.to), (put.request.clone(), next));
    assert_eq!(again.failed, None);
    assert_eq!(team.row(implementer).waits_on, Some(next));
    assert_eq!(team.queue(architect), [], "no longer its to decide");
    assert_eq!(team.queue(next).len(), 1);

    // Deleted while it has the request: nobody else would tell the user.
    team.core.session_delete(next).expect("deletes");
    let why = team.back(implementer, &put.request).await;
    assert_eq!(why, "no longer decides this");
    team.core
        .session_allow(implementer, &put.request)
        .expect("allows");
    team.at_rest(implementer).await;

    // Closed while it has one.
    team.core
        .session_set_parent(planner, Some(architect))
        .expect("works for it");
    team.send(implementer, "run: ls");
    let put = team.put(implementer).await;
    assert_eq!((put.to, put.failed), (architect, None));
    team.core.session_close(architect, false).expect("closes");
    team.back(implementer, &put.request).await;
}

#[tokio::test]
async fn questions_are_answered_one_by_one() {
    let fx = fixture();
    let mut team = team(&fx).await;
    let implementer = team.implementer.id;
    team.send(implementer, "asks: Keep the old one? | Rename it?");
    let put = team.put(implementer).await;
    for (short, why) in [
        (json!({ "answers": ["Yes"] }), "asks 2 questions"),
        (json!({ "decision": "allow" }), "in `answers`"),
    ] {
        let (ok, answer) = team.decides(implementer, &put.request, short).await;
        assert!(!ok && answer.contains(why), "{answer}");
    }
    let said = json!({ "answers": ["Yes", "Only its title"] });
    let (ok, answer) = team.decides(implementer, &put.request, said).await;
    assert!(ok, "{answer}");
    team.at_rest(implementer).await;
    let events = team.core.session_events(implementer).expect("reads");
    assert_eq!(
        result_in(&events),
        "answered: {\"Keep the old one?\": \"Yes\", \"Rename it?\": \"Only its title\"}"
    );
}

#[tokio::test]
async fn the_user_can_answer_first_and_the_architect_is_not_asked_any_more() {
    let fx = fixture();
    let mut team = team(&fx).await;
    let (architect, implementer) = (team.architect.id, team.implementer.id);
    team.send(architect, "slow");
    team.send(implementer, "run: ls");
    let put = team.put(implementer).await;
    let waiting = team.queue(architect);
    assert_eq!(waiting.len(), 1, "it waits for the architect's turn to end");
    assert_eq!(waiting[0].from_session, Some(implementer));
    // While the architect is at work the user is not asked; once it stopped, they are.
    let kinds = |team: &Team| {
        let inbox = team.core.inbox().expect("reads");
        let kinds = inbox.waits.iter().map(|item| (item.session_id, item.kind));
        kinds.collect::<Vec<_>>()
    };
    assert_eq!(kinds(&team), []);

    team.core
        .session_allow(implementer, &put.request)
        .expect("allows");
    let events = turn(&mut team.bus, implementer).await;
    assert!(events.contains(&AgentEvent::PermissionAnswered {
        request_id: put.request.clone(),
        allowed: true,
        by_session: None,
    }));
    soon(|| team.queue(architect).is_empty()).await;
    team.core.session_interrupt(architect).expect("stops");
    let (ok, answer) = team
        .decides(implementer, &put.request, json!({ "decision": "allow" }))
        .await;
    assert!(!ok && answer.contains("no longer waits"), "{answer}");

    // Asked while it is idle, it takes a turn; that over with no answer, the user is asked.
    team.at_rest(architect).await;
    team.send(implementer, "run: ls");
    let put = team.put(implementer).await;
    assert_eq!(put.failed, None);
    let given_back = |event: &SessionEvent| match &event.event {
        AgentEvent::RequestPut {
            failed: Some(why), ..
        } => Some((event.clone(), why.clone())),
        _ => None,
    };
    let (event, why) = team.until(implementer, given_back).await;
    assert_eq!(why, "stopped without an answer");
    let notice = team.core.notice_for(&event).expect("reads").expect("told");
    let told = format!("Its architect, session {architect}, stopped without an answer");
    assert!(notice.body.ends_with(&told), "{}", notice.body);
    assert_eq!(team.row(implementer).waits_on, None);
    assert!(kinds(&team).contains(&(implementer, InboxKind::NeedsYou)));
    // It can still answer it.
    let allow = json!({ "decision": "allow" });
    let (ok, answer) = team.decides(implementer, &put.request, allow).await;
    assert!(ok, "{answer}");
}

#[tokio::test]
async fn a_request_that_cannot_be_put_to_the_architect_is_the_users() {
    let fx = fixture();
    let mut team = team(&fx).await;
    let (architect, implementer) = (team.architect.id, team.implementer.id);
    // Its agent is no longer set up, as when the user removed it from Settings.
    team.core.session_stop(architect);
    soon(|| !team.core.running_sessions().contains(&architect)).await;
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    db.execute(
        "UPDATE sessions SET agent = 'gone' WHERE id = ?1",
        rusqlite::params![architect],
    )
    .expect("writes");
    team.send(implementer, "run: ls");
    let put = |event: &SessionEvent| {
        matches!(event.event, AgentEvent::RequestPut { .. }).then(|| event.clone())
    };
    let event = team.until(implementer, put).await;
    let notice = team.core.notice_for(&event).expect("reads").expect("told");
    assert_eq!(notice.kind, NoticeKind::NeedsYou);
    assert!(
        notice.body.contains("could not be asked"),
        "{}",
        notice.body
    );
    assert_eq!(team.row(implementer).waits_on, None);
}

#[tokio::test]
async fn with_the_setting_off_or_no_architect_above_everything_is_the_users() {
    let fx = fixture();
    let mut team = team(&fx).await;
    let (planner, implementer) = (team.planner.id, team.implementer.id);
    let mut settings = team.core.settings().expect("reads");
    assert!(
        settings.architect_decides,
        "on unless the user turns it off"
    );
    settings.architect_decides = false;
    team.core.set_settings(&settings).expect("saves");
    team.send(implementer, "run: ls");
    let asks = |event: &SessionEvent| match &event.event {
        AgentEvent::PermissionRequest { request_id, .. } => {
            Some((event.clone(), request_id.clone()))
        }
        _ => None,
    };
    let (event, request) = team.until(implementer, asks).await;
    let notice = team.core.notice_for(&event).expect("reads");
    assert_eq!(notice.expect("told").kind, NoticeKind::NeedsYou);
    let (ok, answer) = team
        .decides(implementer, &request, json!({ "decision": "allow" }))
        .await;
    assert!(!ok && answer.contains("not yours to decide"), "{answer}");
    team.core
        .session_allow(implementer, &request)
        .expect("allows");
    team.at_rest(implementer).await;

    // On again, but the planner between them is closed: nobody follows that work any more.
    settings.architect_decides = true;
    team.core.set_settings(&settings).expect("saves");
    team.core.session_close(planner, false).expect("closes");
    team.send(implementer, "run: ls");
    let (event, request) = team.until(implementer, asks).await;
    assert!(team.core.notice_for(&event).expect("reads").is_some());
    team.core
        .session_allow(implementer, &request)
        .expect("allows");
    team.at_rest(implementer).await;
    let events = team.core.session_events(implementer).expect("reads");
    let put = |event: &AgentEvent| matches!(event, AgentEvent::RequestPut { .. });
    assert!(!events.iter().any(put), "put to nobody");
}
