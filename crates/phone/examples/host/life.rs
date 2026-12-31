//! What goes on in the made-up sessions, in memory only: the overview and the conversations change
//! with what a phone does and with what is typed here, and one conversation goes on by itself.
//!
//! **It follows the core** in what a phone sees of it (`crates/core/src/sessions.rs`): each event
//! that is kept has an id higher than all before, a history says up to which it goes, and a piece of
//! a text that is still being written is only shown. So a page that reads and listens at once has
//! everything once.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use tokio::sync::broadcast;
use tokio::time::sleep;

use crate::lots;
use crate::made_up::by_argument;
use crate::starts;

/// How many events wait for a phone that is slow, before it is told that it missed some: as many as
/// at a real host.
pub(crate) const WAITING: usize = 4096;

/// How many events a conversation keeps, of which the oldest go first: one goes on by itself.
const MOST_KEPT: usize = 5000;

/// How long a message may be, in bytes.
const LONGEST: usize = 64 * 1024;

/// What the session that is at work says, over and over, and how fast.
const SAYS: [&str; 4] = [
    "**The lines first.** The cart is a list of lines. Each has a name, a price in cents and a \
     count. Nothing else goes into the total, so the names do not matter here.",
    "**Then the cost of a line.** That is its price as often as its count says:\n\n```ts\nfunction \
     cost({ price, count }: Line): number {\n    return price * count;\n}\n```\n\nTwo packs of tea \
     for 3.50 cost 7.00.",
    "**Then the sum.** It begins at nothing and takes each line's cost in turn:\n\n1. 0.00 and 7.00 \
     for the tea are 7.00.\n2. 7.00 and 9.00 for the cup are 16.00.",
    "**Why in cents.** A computer cannot hold 0.10 exactly, and the small errors add up. Whole \
     cents have none. Only the page turns them into 16.00, as it shows them. I will go through it \
     once more.",
];
const LETTERS_AT_ONCE: usize = 14;
const PIECE_EVERY: Duration = Duration::from_millis(120);
const REST: Duration = Duration::from_secs(3);

pub(crate) struct Life {
    now: Mutex<Now>,
    told: broadcast::Sender<Value>,
}

struct Now {
    /// The projects with their tasks and sessions, as `overview` answers them.
    overview: Value,
    /// The events of each session, oldest first.
    histories: BTreeMap<i64, Vec<Value>>,
    /// The id of the last event that was kept.
    last: i64,
    /// How many tasks were started.
    started: i64,
}

impl Life {
    /// `histories` is the answer to `session_events`, by the session's `id`.
    pub(crate) fn new(overview: Value, histories: &Value) -> Result<Self, String> {
        let wrong = || "session_events.json does not give the events by the session's id";
        let (_, by_id) = by_argument(histories).ok_or_else(wrong)?;
        let histories = by_id.iter().map(|(id, history)| {
            let events = history.get("events").and_then(Value::as_array);
            Some((id.parse().ok()?, events?.clone()))
        });
        let histories = histories.collect::<Option<_>>().ok_or_else(wrong)?;
        Ok(Self {
            now: Mutex::new(Now {
                overview,
                histories,
                last: 0,
                started: 0,
            }),
            told: broadcast::Sender::new(WAITING),
        })
    }

    pub(crate) fn overview(&self) -> Value {
        self.lock().overview.clone()
    }

    /// What happens from now on.
    pub(crate) fn listens(&self) -> broadcast::Receiver<Value> {
        self.told.subscribe()
    }

    /// The conversation of the session `id`, or only what it `waits` for the user with.
    pub(crate) fn history(&self, id: i64, waits: bool) -> Result<Value, String> {
        let now = self.lock();
        let events = now.histories.get(&id).ok_or_else(no_session)?;
        let events = if waits {
            waiting(events)
        } else {
            events.clone()
        };
        Ok(json!({ "events": events, "upto": now.last }))
    }

    /// Answers the permission request `request` of the session `id`. One that is not open any more
    /// is let be, as the core does.
    pub(crate) fn answers(&self, id: i64, request: &str, allowed: bool) -> Result<(), String> {
        let mut now = self.lock();
        let events = now.histories.get(&id).ok_or_else(no_session)?;
        let is_open = open(events).any(|event| event["request_id"] == request);
        if !is_open {
            return Ok(());
        }
        let answered = json!({
            "type": "permission_answered", "request_id": request, "allowed": allowed,
        });
        self.keeps(&mut now, id, "working", &answered);
        self.keeps(&mut now, id, "idle", &lots::ended());
        Ok(())
    }

    /// Has the session `id` ask whether an app may call `tool` with this `input`, and gives the
    /// request's id.
    pub(crate) fn asks_for_an_app(
        &self,
        id: i64,
        tool: &str,
        input: &Value,
    ) -> Result<String, String> {
        let mut now = self.lock();
        now.histories.get(&id).ok_or_else(no_session)?;
        let request_id = format!("called-{}", now.last);
        let request = json!({
            "type": "permission_request", "request_id": request_id, "tool_name": tool,
            "input": input, "description": null,
        });
        self.keeps(&mut now, id, "waiting", &request);
        Ok(request_id)
    }

    /// Waits until the permission request `request` of the session `id` is not open any more, and
    /// gives whether it was allowed. One that a later message closed was not.
    pub(crate) async fn decided(&self, id: i64, request: &str) -> bool {
        let mut told = self.listens();
        let mut decision = self.decision(id, request);
        while decision.is_none() {
            // An error says that some was missed, and what came of it is in the history.
            let _heard = told.recv().await;
            decision = self.decision(id, request);
        }
        decision == Some(true)
    }

    /// Whether the permission request `request` was allowed, or none while it is open.
    fn decision(&self, id: i64, request: &str) -> Option<bool> {
        let now = self.lock();
        let events = now.histories.get(&id).map_or(&[][..], Vec::as_slice);
        let mut answers = events.iter().rev().filter(|event| {
            event["type"] == "permission_answered" && event["request_id"] == request
        });
        if let Some(answer) = answers.next() {
            return Some(answer["allowed"] == true);
        }
        let is_open = open(events).any(|event| event["request_id"] == request);
        (!is_open).then_some(false)
    }

    /// Takes a message to the session `id`. Nobody answers it.
    pub(crate) fn hears(&self, id: i64, text: &str) -> Result<(), String> {
        if text.len() > LONGEST {
            return Err("That is longer than this stand-in takes.".to_owned());
        }
        let mut now = self.lock();
        let status = now.status(id).ok_or_else(no_session)?;
        let status = if status == "working" { status } else { "idle" };
        let message = json!({ "type": "user_message", "text": text });
        self.keeps(&mut now, id, status, &message);
        Ok(())
    }

    /// Starts a task called `name` in the project of this name, with one session that hears `prompt`,
    /// and gives both. Nobody answers it.
    pub(crate) fn starts(&self, project: &str, name: &str, prompt: &str) -> Result<Value, String> {
        let mut now = self.lock();
        let (task, id) = now.adds(project, name)?;
        let session = task["sessions"][0].clone();
        let message = json!({ "type": "user_message", "text": prompt });
        self.keeps(&mut now, id, "idle", &message);
        Ok(json!({ "task": task, "session": session }))
    }

    /// Has a session that is idle ask for permission. False if none is.
    pub(crate) fn asks(&self) -> bool {
        let mut now = self.lock();
        // The last one, since chats come first and run no commands.
        let Some(id) = now
            .sessions()
            .rfind(|one| one["status"] == "idle")
            .and_then(id_of)
        else {
            return false;
        };
        let request = json!({
            "type": "permission_request", "request_id": format!("asked-{}", now.last),
            "tool_name": "Bash", "input": { "command": "npm test" },
            "description": "Run all tests",
        });
        self.keeps(&mut now, id, "waiting", &request);
        true
    }

    /// Puts a long past before the first conversation, as if it had always been there, so nobody is
    /// told. False if there is no conversation.
    pub(crate) fn has_a_past(&self) -> bool {
        let mut now = self.lock();
        let first = now.sessions().next().and_then(id_of);
        let Some(history) = first.and_then(|id| now.histories.get_mut(&id)) else {
            return false;
        };
        history.splice(..0, lots::past());
        true
    }

    /// Has the first session say a great deal at once. False if there is none.
    pub(crate) fn says_much(&self) -> bool {
        let mut now = self.lock();
        let Some(id) = now.sessions().next().and_then(id_of) else {
            return false;
        };
        for event in lots::burst() {
            self.keeps(&mut now, id, "working", &event);
        }
        self.keeps(&mut now, id, "idle", &lots::ended());
        true
    }

    /// Lets the first session that is at work go on, for as long as this is polled. It rests while
    /// nobody listens.
    pub(crate) async fn goes_on(&self) {
        let id = {
            let now = self.lock();
            now.sessions()
                .find(|one| one["status"] == "working")
                .and_then(id_of)
        };
        let Some(id) = id else {
            return std::future::pending().await;
        };
        for text in SAYS.iter().cycle() {
            self.says(id, text).await;
        }
    }

    /// Writes `text` in small pieces, and then keeps the whole of it.
    async fn says(&self, id: i64, text: &str) {
        let letters: Vec<char> = text.chars().collect();
        for piece in letters.chunks(LETTERS_AT_ONCE) {
            self.somebody_listens().await;
            let piece: String = piece.iter().collect();
            self.shows(id, &json!({ "type": "text_delta", "text": piece }));
            sleep(PIECE_EVERY).await;
        }
        let whole = json!({ "type": "text", "text": text });
        self.keeps(&mut self.lock(), id, "working", &whole);
        sleep(REST).await;
    }

    async fn somebody_listens(&self) {
        while self.told.receiver_count() == 0 {
            sleep(PIECE_EVERY).await;
        }
    }

    /// Tells of `event`, which no history has.
    fn shows(&self, id: i64, event: &Value) {
        self.tells(json!({
            "session_id": id, "event_id": null, "status": null, "unread": null, "background": null,
            "active_at": null, "status_since": null, "event": event,
        }));
    }

    /// Adds `event` to the session `id`, which stands as `status` after it, and tells of it. All
    /// under one lock, so that the ids come in their order.
    fn keeps(&self, now: &mut Now, id: i64, status: &str, event: &Value) {
        now.last += 1;
        let at = seconds();
        let since = now.stands(id, status, at).then_some(at);
        let history = now.histories.entry(id).or_default();
        if history.len() >= MOST_KEPT {
            history.remove(0);
        }
        history.push(event.clone());
        self.tells(json!({
            "session_id": id, "event_id": now.last, "status": status, "unread": null,
            "background": null, "active_at": at, "status_since": since, "event": event,
        }));
    }

    fn tells(&self, event: Value) {
        // An error says that nobody listens.
        let _heard = self.told.send(event);
    }

    fn lock(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Now {
    fn sessions(&self) -> impl DoubleEndedIterator<Item = &Value> {
        let tasks = all(&self.overview).flat_map(|project| all(&project["tasks"]));
        tasks.flat_map(|task| all(&task["sessions"]))
    }

    fn status(&self, id: i64) -> Option<&'static str> {
        let session = self.sessions().find(|one| id_of(one) == Some(id))?;
        let status = session["status"].as_str();
        let known = ["idle", "waiting", "working", "errored"];
        known.into_iter().find(|known| Some(*known) == status)
    }

    /// Adds a task called `name` to the project of this name, and gives it with its session's id.
    fn adds(&mut self, project: &str, name: &str) -> Result<(Value, i64), String> {
        let mut projects = self.overview.as_array_mut().into_iter().flatten();
        let project = projects.find(|one| one["name"] == project);
        let project = project.ok_or("There is no such project.")?;
        let (task, id) = starts::task(project, name, self.started, seconds())?;
        if let Some(tasks) = project["tasks"].as_array_mut() {
            tasks.push(task.clone());
        }
        self.started += 1;
        Ok((task, id))
    }

    /// Puts the session `id` down as `status` since `at`. Whether it was another before.
    fn stands(&mut self, id: i64, status: &str, at: i64) -> bool {
        let projects = self.overview.as_array_mut().into_iter().flatten();
        let tasks = projects.filter_map(|project| project["tasks"].as_array_mut());
        let mut tasks = tasks.flatten();
        let Some(task) =
            tasks.find(|task| all(&task["sessions"]).any(|one| id_of(one) == Some(id)))
        else {
            return false;
        };
        let mut sessions = task["sessions"].as_array_mut().into_iter().flatten();
        let Some(session) = sessions.find(|one| id_of(one) == Some(id)) else {
            return false;
        };
        session["active_at"] = at.into();
        let changed = session["status"] != status;
        if changed {
            session["status"] = status.into();
            session["status_since"] = at.into();
        }
        let runs = |one: &&Value| one["status"] == "working" || one["status"] == "waiting";
        let running = all(&task["sessions"]).filter(runs);
        task["running"] = running.filter_map(id_of).collect();
        changed
    }
}

/// What a session with these events waits for the user with: its open requests, and how it ended if
/// it did.
fn waiting(events: &[Value]) -> Vec<Value> {
    let ended = events.last().filter(|event| event["type"] == "exited");
    open(events).chain(ended).cloned().collect()
}

/// The permission requests that nobody has answered. A later message, and the turn's end, close
/// those before them.
fn open(events: &[Value]) -> impl Iterator<Item = &Value> {
    let closes = |event: &Value| {
        let kinds = ["user_message", "turn_done", "exited"];
        kinds.iter().any(|kind| event["type"] == *kind)
    };
    let since = events.iter().rposition(closes).map_or(0, |last| last + 1);
    let events = events.get(since..).unwrap_or_default();
    let requests = events
        .iter()
        .filter(|event| event["type"] == "permission_request");
    requests.filter(|request| {
        let of_it = |event: &&Value| event["request_id"] == request["request_id"];
        // The request itself, and nothing that answers it.
        events.iter().filter(of_it).count() == 1
    })
}

fn all(list: &Value) -> impl DoubleEndedIterator<Item = &Value> {
    list.as_array().into_iter().flatten()
}

fn id_of(session: &Value) -> Option<i64> {
    session["id"].as_i64()
}

fn no_session() -> String {
    "There is no such session.".to_owned()
}

/// The time in seconds since 1970.
pub(crate) fn seconds() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    let seconds = since.unwrap_or_default().as_secs();
    i64::try_from(seconds).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::{Value, json};
    use tokio::time::timeout;

    use super::{Life, MOST_KEPT};
    use crate::lots::{AT_ONCE, past};

    /// Session 1 is idle, 2 waits with a request, 3 is at work and 4 has failed.
    fn life() -> Life {
        let session = |id: i64, status: &str| json!({ "id": id, "status": status });
        let first = [session(1, "idle"), session(2, "waiting")];
        let second = [session(3, "working"), session(4, "errored")];
        let overview = json!([
            { "tasks": [{ "sessions": first, "running": [2] }] },
            { "tasks": [{ "sessions": second, "running": [3] }] },
        ]);
        let request = json!({ "type": "permission_request", "request_id": "r" });
        let exited = json!({ "type": "exited", "code": 1 });
        let histories = json!({ "by": "id", "answers": {
            "1": { "events": [] },
            "2": { "events": [{ "type": "text", "text": "May I?" }, request] },
            "3": { "events": [] },
            "4": { "events": [exited] },
        } });
        Life::new(overview, &histories).expect("sessions")
    }

    fn waits(life: &Life, id: i64) -> Vec<Value> {
        let history = life.history(id, true).expect("a session");
        history["events"].as_array().expect("events").clone()
    }

    fn status(life: &Life, project: usize, session: usize) -> Value {
        life.overview()[project]["tasks"][0]["sessions"][session]["status"].clone()
    }

    #[test]
    fn a_request_that_is_answered_goes() {
        let life = life();
        let mut heard = life.listens();
        assert_eq!(waits(&life, 2).len(), 1);
        life.answers(2, "another", true).expect("a session");
        assert_eq!(waits(&life, 2).len(), 1);
        life.answers(2, "r", true).expect("a session");
        assert_eq!(waits(&life, 2), Vec::<Value>::new());
        assert_eq!(status(&life, 0, 1), "idle");
        assert_eq!(life.overview()[0]["tasks"][0]["running"], json!([]));
        let answered = heard.try_recv().expect("an event");
        assert_eq!(answered["event"]["allowed"], true);
        assert_eq!(
            (&answered["event_id"], &answered["status"]),
            (&json!(1), &json!("working"))
        );
        assert_eq!(heard.try_recv().expect("the turn's end")["status"], "idle");
        // Asked for by a phone that had not heard of it yet.
        life.answers(2, "r", false).expect("a session");
        assert!(heard.try_recv().is_err());
    }

    /// Has an app in the session 1 call a tool, and gives the request that asks about it.
    fn calls(life: &Life) -> String {
        let asked = life.asks_for_an_app(1, "mcp__tides__refresh", &json!({ "days": 7 }));
        asked.expect("a session")
    }

    #[tokio::test]
    async fn an_app_hears_what_was_said_to_its_call_and_a_later_message_is_a_no() {
        let life = life();
        let request = calls(&life);
        assert_eq!(status(&life, 0, 0), "waiting");
        assert_eq!(life.decision(1, &request), None);
        let mut waits = std::pin::pin!(life.decided(1, &request));
        let early = timeout(Duration::from_millis(20), waits.as_mut()).await;
        assert!(early.is_err(), "nothing was said yet");
        life.answers(1, &request, true).expect("a session");
        assert!(waits.await);
        // As for a page that asks what came of its press.
        assert!(life.decided(1, &request).await);

        let refused = calls(&life);
        life.answers(1, &refused, false).expect("a session");
        assert!(!life.decided(1, &refused).await);
        let passed_over = calls(&life);
        life.hears(1, "Leave it.").expect("a session");
        assert!(!life.decided(1, &passed_over).await);
        assert!(life.asks_for_an_app(9, "a", &json!({})).is_err());
    }

    #[test]
    fn a_message_is_in_the_conversation_and_closes_what_was_asked() {
        let life = life();
        life.hears(2, "No, wait.").expect("a session");
        let history = life.history(2, false).expect("a session");
        assert_eq!(
            history["events"][2],
            json!({ "type": "user_message", "text": "No, wait." })
        );
        assert_eq!(history["upto"], 1);
        assert_eq!(waits(&life, 2), Vec::<Value>::new());
        assert_eq!(status(&life, 0, 1), "idle");
        life.hears(3, "Go on.").expect("a session");
        assert_eq!(status(&life, 1, 0), "working");
        assert!(life.hears(9, "Hello?").is_err());
    }

    #[test]
    fn a_task_that_is_started_is_there_once_with_its_words() {
        let overview = json!([
            { "name": "shed", "tasks": [{
                "id": 1, "name": "roof", "running": [7], "closed": 2, "slot": 3,
                "sessions": [{ "id": 7, "task_id": 1, "status": "waiting", "agent": "claude" }],
            }] },
            { "name": "empty", "tasks": [] },
        ]);
        let life = Life::new(overview, &json!({ "by": "id", "answers": {} })).expect("sessions");
        let started = life
            .starts("shed", "hedge", "Plant a hedge")
            .expect("a task");
        let id = started["session"]["id"].as_i64().expect("an id");
        assert_eq!(started["session"]["task_id"], started["task"]["id"]);
        assert_eq!(started["task"]["slot"], 3, "the rest is as in the other");
        let tasks = life.overview()[0]["tasks"].clone();
        assert_eq!(tasks.as_array().map(Vec::len), Some(2));
        assert_eq!(
            (&tasks[1]["name"], &tasks[1]["closed"]),
            (&json!("hedge"), &json!(0))
        );
        assert_eq!(tasks[1]["running"], json!([]));
        let history = life.history(id, false).expect("a session");
        let said = json!([{ "type": "user_message", "text": "Plant a hedge" }]);
        assert_eq!(history["events"], said);
        life.hears(id, "And water it").expect("a session");

        for (project, name) in [
            ("shed", "hedge"),
            ("shed", ""),
            ("empty", "a"),
            ("none", "a"),
        ] {
            assert!(life.starts(project, name, "").is_err(), "{project} {name}");
        }
        let another = life.starts("shed", "fence", "").expect("a task");
        assert_ne!(another["session"]["id"], id);
    }

    #[test]
    fn a_session_that_failed_waits_with_how_it_ended() {
        let life = life();
        assert_eq!(waits(&life, 4)[0]["type"], "exited");
        life.hears(4, "Again.").expect("a session");
        assert_eq!(waits(&life, 4), Vec::<Value>::new());
    }

    #[test]
    fn an_idle_session_asks_until_none_is_idle() {
        let life = life();
        assert!(life.asks());
        assert_eq!(status(&life, 0, 0), "waiting");
        assert_eq!(waits(&life, 1)[0]["tool_name"], "Bash");
        assert!(!life.asks());
    }

    #[test]
    fn a_long_past_is_several_megabytes_and_waits_for_nothing() {
        let life = life();
        life.hears(1, "The last one.").expect("a session");
        let mut heard = life.listens();
        assert!(life.has_a_past());
        assert!(heard.try_recv().is_err());
        let history = life.history(1, false).expect("a session");
        let events = history["events"].as_array().expect("events");
        assert_eq!(events.len(), past().len() + 1);
        assert_eq!(events.last().expect("one")["text"], "The last one.");
        let length = history.to_string().len();
        assert!((3_000_000..8_000_000).contains(&length), "{length}");
        assert_eq!(waits(&life, 1), Vec::<Value>::new());
    }

    #[test]
    fn a_great_deal_at_once_is_all_told_and_kept() {
        let life = life();
        assert!(life.has_a_past());
        let mut heard = life.listens();
        assert!(life.says_much());
        for number in 1..=AT_ONCE {
            let text = format!("Number {number} of {AT_ONCE}.");
            assert_eq!(heard.try_recv().expect("an event")["event"]["text"], text);
        }
        assert_eq!(heard.try_recv().expect("the turn's end")["status"], "idle");
        assert!(heard.try_recv().is_err());
        let history = life.history(1, false).expect("a session");
        let events = history["events"].as_array().expect("events");
        assert_eq!(events.len(), past().len() + AT_ONCE + 1);
        assert_eq!(status(&life, 0, 0), "idle");
    }

    #[test]
    fn a_conversation_does_not_grow_without_end() {
        let life = life();
        for number in 0..=MOST_KEPT {
            life.hears(1, &number.to_string()).expect("a session");
        }
        let history = life.history(1, false).expect("a session");
        let events = history["events"].as_array().expect("events");
        assert_eq!((events.len(), &events[0]["text"]), (MOST_KEPT, &json!("1")));
    }
}
