//! What a session still waits on, read from its stored events (#850).
//!
//! A front end that shows only what waits, such as the phone app's home screen, needs the
//! request and not the conversation around it, which is hundreds of times as large.
//! [`Core::session_waiting`] answers with the few events that say it: those that opened a request
//! nobody has settled, and for a session that failed the one that says how its agent stopped.
//!
//! - **The rule is the UI's, and the two belong together.** `isOpenRequest` in
//!   `ui/src/pending.ts`, over what `toItems` in `ui/src/transcript.ts` makes of a whole history,
//!   says which requests a conversation shows as open. [`places`] picks the same ones here: change
//!   both in one change.
//! - **What settles a request.** One for permission belongs to its turn: a decision, its
//!   withdrawal, the next message, the turn's end and the agent's end close it, as they do for the
//!   session's status ([`closes_requests`], [`Open`](super::Open)). A proposed change, a site and
//!   a command's question outlast the turn and the agent, and only their own answer settles them.
//!   A rewind settles whatever was asked in the part it dropped, which front ends fold away.
//! - **Whom a request was put to comes with it** ([`AgentEvent::RequestPut`]): an architect that
//!   decides in the user's place (`deciding.rs`), or why that one left it to the user after all.
//! - **A sub-agent's events** ([`AgentEvent::Sub`]) open and settle nothing: what a sub-agent
//!   wants allowed is asked as the session's own agent asks.
//! - **It is not the status.** The status follows requests for permission and sites alone, so a
//!   session that waits only on a proposed change or a command's question is idle, and has it
//!   here. A session put back to idle because its Swarmed went in the middle of a request still
//!   has that request here, as its conversation still shows it. And an interactive helper that
//!   waits in its terminal ([`AgentEvent::HelperState`]) has nothing here.
//! - **Ids are taken as unique.** Every proposal, site and command's question has an id of its
//!   own. An answer here settles all that was asked before it under its id, and the UI's settles
//!   one request: where one was asked twice under the same id, the two part ways.
//! - **Little is parsed and sent.** The store leaves out every event that cannot matter
//!   ([`Store::events_that_may_wait`]), by its type alone. It still reads the text of each to
//!   tell its type: what a long history saves is the parsing and the sending, not the reading.

use std::collections::HashSet;

use rusqlite::params;

use super::{SessionHistory, SessionStatus, closes_requests, event_from_json};
use crate::agent::AgentEvent;
use crate::error::Result;
use crate::store::Store;
use crate::{Core, rewind};

/// The stored types read from the whole history: what outlasts a turn and what settles it, a
/// rewind and the messages it counts by, and the agent's end.
const LASTING: [&str; 9] = [
    "config_proposed",
    "config_answered",
    "site_asked",
    "site_answered",
    "command_asked",
    "command_answered",
    "user_message",
    "rewound",
    "exited",
];

/// The stored types read only from after the last of [`CLOSING`]: a request for permission from
/// before it is closed, whoever had it.
const OF_A_TURN: [&str; 4] = [
    "permission_request",
    "request_put",
    "permission_answered",
    "permission_withdrawn",
];

/// The stored types of the events [`closes_requests`] picks.
const CLOSING: [&str; 3] = ["user_message", "turn_done", "exited"];

/// The kinds of request. An id says which request is meant only among those of its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Permission,
    Proposal,
    Site,
    Command,
}

/// The request `event` opens or says whom it was put to, by its kind and id, if it does either.
fn opened(event: &AgentEvent) -> Option<(Kind, &str)> {
    match event {
        AgentEvent::PermissionRequest { request_id, .. }
        | AgentEvent::RequestPut { request_id, .. } => Some((Kind::Permission, request_id)),
        AgentEvent::ConfigProposed { request_id, .. } => Some((Kind::Proposal, request_id)),
        AgentEvent::SiteAsked { request_id, .. } => Some((Kind::Site, request_id)),
        AgentEvent::CommandAsked { request_id, .. } => Some((Kind::Command, request_id)),
        _ => None,
    }
}

/// The request `event` settles, by its kind and id, if it settles one by name.
fn settled(event: &AgentEvent) -> Option<(Kind, &str)> {
    match event {
        AgentEvent::PermissionAnswered { request_id, .. }
        | AgentEvent::PermissionWithdrawn { request_id } => Some((Kind::Permission, request_id)),
        AgentEvent::ConfigAnswered { request_id, .. } => Some((Kind::Proposal, request_id)),
        AgentEvent::SiteAnswered { request_id, .. } => Some((Kind::Site, request_id)),
        AgentEvent::CommandAnswered { request_id, .. } => Some((Kind::Command, request_id)),
        _ => None,
    }
}

/// Where in `events`, a session's from its first on, the requests stand that still wait, with
/// whom each was put to, and with `failed`, for a session whose status is errored, its agent's last end; in their order.
fn places(events: &[AgentEvent], failed: bool) -> Vec<usize> {
    let dropped = rewind::dropped(events);
    let mut answered = HashSet::new();
    let mut turn_closed = false;
    let mut waiting = Vec::new();
    // From the newest back, so that what settles a request is met before it, and an answer
    // reaches no later request of the same id. Histories stored before each request for
    // permission had an id of its own hold such: an agent started again counts from one again
    // in them.
    for (at, event) in events.iter().enumerate().rev() {
        answered.extend(settled(event));
        let waits = opened(event).is_some_and(|request| {
            !(answered.contains(&request) || (turn_closed && request.0 == Kind::Permission))
        });
        if waits && !dropped.iter().any(|range| range.contains(&at)) {
            waiting.push(at);
        }
        turn_closed |= closes_requests(event);
    }
    waiting.extend(stopped(events).filter(|_| failed));
    waiting.sort_unstable();
    waiting
}

/// Where in `events` the agent last ended, if no message was sent since. The status is read a
/// moment after the events: a failure stored in between is on its way to front ends, and an
/// earlier one the session has gone on from does not stand in for it.
fn stopped(events: &[AgentEvent]) -> Option<usize> {
    let last = |event: &AgentEvent| {
        matches!(
            event,
            AgentEvent::Exited { .. } | AgentEvent::UserMessage { .. }
        )
    };
    let at = events.iter().rposition(last)?;
    matches!(events[at], AgentEvent::Exited { .. }).then_some(at)
}

/// The condition that a stored event is of one of `types`.
fn is_one_of(types: &[&str]) -> String {
    // The event's type is the first thing in its JSON, which keeps these prefix matches.
    let is = |stored: &&str| format!("event LIKE '{{\"type\":\"{stored}\"%'");
    let each: Vec<String> = types.iter().map(is).collect();
    format!("({})", each.join(" OR "))
}

impl Store {
    /// Of a session's events up to event `upto`, oldest first, those that decide what waits:
    /// [`places`] picks the same events from these as from the whole history.
    fn events_that_may_wait(&self, session_id: i64, upto: i64) -> Result<Vec<AgentEvent>> {
        let sql = format!(
            "SELECT event FROM session_events WHERE session_id = ?1 AND id <= ?2 \
             AND ({lasting} OR ({of_a_turn} AND id > COALESCE((SELECT MAX(id) \
             FROM session_events WHERE session_id = ?1 AND id <= ?2 AND {closing}), 0))) \
             ORDER BY id",
            lasting = is_one_of(&LASTING),
            of_a_turn = is_one_of(&OF_A_TURN),
            closing = is_one_of(&CLOSING),
        );
        let mut statement = self.conn.prepare(&sql)?;
        let rows = statement.query_map(params![session_id, upto], |row| row.get::<_, String>(0))?;
        let texts = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(texts.iter().map(|text| event_from_json(text)).collect())
    }
}

impl Core {
    /// What session `id` still waits on: of its history, oldest first and as stored, only the
    /// events that opened a request nobody has settled, and those that say which architect it was
    /// put to ([`AgentEvent::RequestPut`]).
    ///
    /// Those are [`AgentEvent::PermissionRequest`], [`AgentEvent::ConfigProposed`],
    /// [`AgentEvent::SiteAsked`] and [`AgentEvent::CommandAsked`]. For a session whose status is
    /// errored, its agent's last [`AgentEvent::Exited`] is among them, which says how it stopped.
    /// Everything else is left out: what was said, what was settled and how.
    ///
    /// The read goes as far as [`Core::session_history`] does, and
    /// [`upto`](SessionHistory::upto) says how far: not the id of the last event answered. So a
    /// front end that adds the events it hears with a higher id misses nothing and shows nothing
    /// twice. What other Swarmed processes stored is published first, as there.
    pub fn session_waiting(&self, id: i64) -> Result<SessionHistory> {
        let upto = self.others_noticed()?;
        let store = self.store();
        let failed = store.session_by_id(id)?.status == SessionStatus::Errored;
        let events = store.events_that_may_wait(id, upto)?;
        drop(store);
        let places = places(&events, failed);
        let waiting = events
            .into_iter()
            .enumerate()
            .filter(|(at, _)| places.contains(at))
            .map(|(_, event)| event)
            .collect();
        Ok(SessionHistory {
            events: waiting,
            upto,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use serde_json::json;

    use super::*;
    use crate::agent::{Asked, AskedOption, FakeBackend, SiteAnswer};
    use crate::sessions::Open;
    use crate::store::NewTask;
    use crate::{Paths, SessionOptions};

    /// A core with a repository and its task, in `dir`, and the task's id.
    fn core_with_task(dir: &Path) -> (Core, i64) {
        let paths = Paths {
            data_dir: dir.join("data"),
            worktrees_root: dir.join("worktrees"),
            claude_config: dir.join("claude.json"),
            codex_config: dir.join("codex.toml"),
            opencode_config_dir: dir.join("opencode"),
            grok_config: dir.join("grok/config.toml"),
            cursor_mcp: dir.join("cursor/mcp.json"),
            chrome_caches: None,
        };
        let core = Core::with_backend(paths, Arc::new(FakeBackend::default())).expect("opens");
        let task = {
            let store = core.store();
            let project = store.project_insert("p", dir).expect("inserts");
            let task = NewTask {
                project_id: project.id,
                name: "t",
                branch: "b",
                base_ref: "main",
                worktree_path: dir,
                slot: 1,
                environment: None,
                branch_made: true,
                issue: None,
                tracker_issue: None,
                fetched_head: None,
                account: None,
                group_task: None,
            };
            store.task_insert(&task).expect("inserts").id
        };
        (core, task)
    }

    /// A new session of `task` in which `events` happened, one after the other.
    fn session_with(core: &Core, task: i64, events: Vec<AgentEvent>) -> i64 {
        let session = core
            .session_insert(task, &SessionOptions::default())
            .expect("inserts");
        for event in events {
            core.live
                .note(&core.store, session.id, event)
                .expect("notes");
        }
        session.id
    }

    fn typed() -> AgentEvent {
        let typed = event_from_json(r#"{"type":"user_message","text":"go"}"#);
        assert!(matches!(typed, AgentEvent::UserMessage { .. }));
        typed
    }

    fn text() -> AgentEvent {
        AgentEvent::Text { text: "on".into() }
    }

    fn turn_done() -> AgentEvent {
        AgentEvent::TurnDone {
            is_error: false,
            result: None,
            cost_usd: None,
            duration_ms: None,
            tokens: None,
        }
    }

    fn exited(code: i32) -> AgentEvent {
        AgentEvent::Exited {
            code: Some(code),
            stderr: format!("ended with {code}"),
            signal: None,
        }
    }

    fn rewound(to: usize) -> AgentEvent {
        AgentEvent::Rewound {
            to,
            files: false,
            resume_at: None,
            commits_since: None,
        }
    }

    fn requested(id: &str) -> AgentEvent {
        AgentEvent::PermissionRequest {
            request_id: id.into(),
            tool_name: "Bash".into(),
            input: json!({ "command": "ls" }),
            description: None,
            mcp_call: None,
        }
    }

    fn decided(id: &str) -> AgentEvent {
        AgentEvent::PermissionAnswered {
            request_id: id.into(),
            allowed: true,
            by_session: None,
        }
    }

    fn put(id: &str, failed: Option<&str>) -> AgentEvent {
        AgentEvent::RequestPut {
            request_id: id.into(),
            to: 9,
            failed: failed.map(Into::into),
        }
    }

    fn withdrawn(id: &str) -> AgentEvent {
        AgentEvent::PermissionWithdrawn {
            request_id: id.into(),
        }
    }

    fn proposed(id: &str) -> AgentEvent {
        AgentEvent::ConfigProposed {
            request_id: id.into(),
            title: "Add a rule".into(),
            detail: "Answer briefly.".into(),
            secret: None,
        }
    }

    fn proposal_answered(id: &str) -> AgentEvent {
        AgentEvent::ConfigAnswered {
            request_id: id.into(),
            accepted: false,
        }
    }

    fn site_asked(id: &str) -> AgentEvent {
        AgentEvent::SiteAsked {
            request_id: id.into(),
            host: "example.com".into(),
            url: "https://example.com/".into(),
            tab: "T1".into(),
            local: false,
        }
    }

    fn site_answered(id: &str) -> AgentEvent {
        AgentEvent::SiteAnswered {
            request_id: id.into(),
            answer: SiteAnswer::Once,
        }
    }

    fn command_asked(id: &str) -> AgentEvent {
        AgentEvent::CommandAsked {
            request_id: id.into(),
            command: "model".into(),
            questions: vec![Asked {
                question: "Which model?".into(),
                header: "Model".into(),
                options: vec![AskedOption {
                    label: "default".into(),
                    description: String::new(),
                }],
                multi_select: false,
            }],
        }
    }

    fn command_answered(id: &str) -> AgentEvent {
        AgentEvent::CommandAnswered {
            request_id: id.into(),
            said: "Nothing was changed.".into(),
        }
    }

    /// Each case's name, what happened in a session, and the places in it of what the read
    /// answers with.
    type Cases = Vec<(&'static str, Vec<AgentEvent>, Vec<usize>)>;

    /// Holds each case's read to its places, and to what the rule picks from the whole history,
    /// so that what the store leaves out never matters.
    fn check(cases: Cases) {
        let dir = tempfile::tempdir().expect("temp dir");
        let (core, task) = core_with_task(dir.path());
        for (case, events, expected) in cases {
            let id = session_with(&core, task, events);
            let whole = core.session_history(id, false).expect("reads");
            let waiting = core.session_history(id, true).expect("reads");
            let picked: Vec<AgentEvent> = expected
                .iter()
                .map(|at| whole.events[*at].clone())
                .collect();
            assert_eq!(waiting.events, picked, "{case}");
            assert_eq!(waiting.upto, whole.upto, "{case}");
            let failed = core.session(id).expect("reads").status == SessionStatus::Errored;
            assert_eq!(places(&whole.events, failed), expected, "{case}");
        }
    }

    #[test]
    fn a_request_of_each_kind_waits_until_it_is_answered() {
        check(vec![
            ("permission", vec![typed(), requested("r")], vec![1]),
            (
                "permission, decided",
                vec![typed(), requested("r"), decided("r"), text()],
                vec![],
            ),
            (
                "permission, withdrawn",
                vec![typed(), requested("r"), withdrawn("r")],
                vec![],
            ),
            ("a change", vec![typed(), proposed("c")], vec![1]),
            (
                "a change, answered",
                vec![typed(), proposed("c"), proposal_answered("c")],
                vec![],
            ),
            ("a site", vec![typed(), site_asked("s")], vec![1]),
            (
                "a site, answered",
                vec![typed(), site_asked("s"), site_answered("s")],
                vec![],
            ),
            ("a command", vec![command_asked("model-1")], vec![0]),
            (
                "a command, answered",
                vec![command_asked("model-1"), command_answered("model-1")],
                vec![],
            ),
            ("nothing asked", vec![typed(), text(), turn_done()], vec![]),
            ("nothing said", vec![], vec![]),
        ]);
    }

    #[test]
    fn a_turn_closes_its_permission_requests_and_nothing_else() {
        let asked = || {
            vec![
                typed(),
                requested("r"),
                proposed("c"),
                site_asked("s"),
                command_asked("model-1"),
            ]
        };
        let then = |event| [asked(), vec![event]].concat();
        check(vec![
            ("all at once", asked(), vec![1, 2, 3, 4]),
            ("the next message", then(typed()), vec![2, 3, 4]),
            ("the turn's end", then(turn_done()), vec![2, 3, 4]),
            ("the agent's end", then(exited(0)), vec![2, 3, 4]),
            (
                "one of two answered",
                vec![typed(), requested("a"), requested("b"), decided("a")],
                vec![2],
            ),
            (
                "asked between turns, as by a sub-agent left in the background",
                vec![typed(), turn_done(), requested("r"), text()],
                vec![2],
            ),
        ]);
    }

    #[test]
    fn an_answer_settles_the_request_it_was_given_and_no_other_of_that_id() {
        let again = |last: Vec<AgentEvent>| {
            let first = vec![typed(), requested("1"), decided("1"), exited(0), typed()];
            [first, vec![requested("1")], last].concat()
        };
        let sub = AgentEvent::Sub {
            parent: "t1".into(),
            event: Box::new(requested("1")),
        };
        check(vec![
            ("counted from one again", again(vec![]), vec![5]),
            ("and decided", again(vec![decided("1")]), vec![]),
            (
                "one id in two kinds",
                vec![proposed("1"), command_asked("1"), command_answered("1")],
                vec![0],
            ),
            ("inside a sub-agent's event", vec![typed(), sub], vec![]),
        ]);
    }

    #[test]
    fn a_failed_session_says_how_its_agent_stopped_until_it_is_started_again() {
        check(vec![
            ("failed", vec![typed(), text(), exited(1)], vec![2]),
            (
                "failed with a request open and a site asked about",
                vec![typed(), requested("r"), site_asked("s"), exited(1)],
                vec![2, 3],
            ),
            (
                "asked about a site since",
                vec![typed(), exited(1), site_asked("s")],
                vec![1, 2],
            ),
            (
                "failed twice",
                vec![typed(), exited(1), typed(), exited(2)],
                vec![3],
            ),
            (
                "started again",
                vec![typed(), exited(1), typed(), text()],
                vec![],
            ),
            (
                "started again, and asked",
                vec![typed(), exited(1), typed(), requested("r")],
                vec![3],
            ),
            ("ended well", vec![typed(), turn_done(), exited(0)], vec![]),
        ]);
    }

    #[test]
    fn a_request_comes_with_the_architect_it_was_put_to_until_it_is_settled() {
        let back = put("r1", Some("stopped without an answer"));
        let asked = [requested("r1"), put("r1", None), text(), back];
        assert_eq!(places(&asked, false), [0, 1, 3]);
        let mut settled = asked.to_vec();
        settled.extend([requested("r2"), decided("r1")]);
        assert_eq!(places(&settled, false), [4]);
        let mut closed = asked.to_vec();
        closed.push(turn_done());
        assert_eq!(places(&closed, false), [0; 0]);
        // Read from the store, it is the same.
        let dir = tempfile::tempdir().expect("a directory");
        let (core, task) = core_with_task(dir.path());
        let id = session_with(&core, task, asked.to_vec());
        let read = core.session_waiting(id).expect("reads").events;
        assert_eq!(read, [&asked[0], &asked[1], &asked[3]].map(Clone::clone));
    }

    #[test]
    fn what_a_rewind_dropped_waits_no_more() {
        let first = || vec![typed(), proposed("a"), turn_done()];
        let second = || {
            vec![
                typed(),
                proposed("b"),
                command_asked("model-1"),
                turn_done(),
            ]
        };
        check(vec![
            (
                "back to before the second message",
                [first(), second(), vec![rewound(1)]].concat(),
                vec![1],
            ),
            (
                "asked again since",
                [first(), second(), vec![rewound(1), typed(), proposed("c")]].concat(),
                vec![1, 9],
            ),
            (
                "back to the start",
                [first(), second(), vec![rewound(0)]].concat(),
                vec![],
            ),
        ]);
    }

    /// A failure stored after the read's end is not in it, and one the session went on from is
    /// not told in its place.
    #[test]
    fn an_earlier_failure_does_not_stand_in_for_one_not_read_yet() {
        let events = [typed(), exited(1), typed(), text()];
        assert_eq!(places(&events, true), Vec::<usize>::new());
    }

    /// The session's status counts requests for permission and sites as open by the same rule.
    #[test]
    fn what_the_status_waits_on_is_what_the_read_answers_with() {
        let events = [
            typed(),
            requested("a"),
            site_asked("s"),
            requested("b"),
            decided("a"),
            turn_done(),
            typed(),
            requested("a"),
            requested("c"),
            site_asked("t"),
            site_answered("s"),
            withdrawn("c"),
            exited(0),
        ];
        let mut open = Open::default();
        for (at, event) in events.iter().enumerate() {
            open.after(event, || SessionStatus::Idle);
            let so_far = &events[..=at];
            let waiting: HashSet<(Kind, &str)> = places(so_far, false)
                .into_iter()
                .filter_map(|at| opened(&so_far[at]))
                .collect();
            let requests = open.requests.keys().map(|id| (Kind::Permission, &**id));
            let sites = open.sites.iter().map(|id| (Kind::Site, &**id));
            assert_eq!(waiting, requests.chain(sites).collect(), "after {at}");
        }
    }

    #[test]
    fn a_long_history_is_neither_parsed_nor_answered() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (core, task) = core_with_task(dir.path());
        let long = "x".repeat(3_000);
        let result = AgentEvent::ToolResult {
            tool_use_id: "t1".into(),
            content: long.clone(),
            is_error: false,
            images: vec![],
            returned: vec![],
        };
        let write = |id: &str| AgentEvent::PermissionRequest {
            request_id: id.into(),
            tool_name: "Write".into(),
            input: json!({ "file_path": "notes.txt", "content": long }),
            description: None,
            mcp_call: None,
        };
        let turn = [typed(), write("w"), decided("w"), result, turn_done()];
        let mut events: Vec<AgentEvent> = std::iter::repeat_n(turn, 100).flatten().collect();
        events.extend([typed(), requested("r"), text()]);
        let id = session_with(&core, task, events);

        let whole = core.session_history(id, false).expect("reads");
        let waiting = core.session_history(id, true).expect("reads");
        assert_eq!(waiting.events, [requested("r")]);
        // The read goes past the request, to the last event stored.
        assert_eq!(waiting.upto, whole.upto);
        let size = |history| serde_json::to_string(history).expect("JSON").len();
        assert!(size(&whole) > 600_000, "{}", size(&whole));
        assert!(size(&waiting) < 200, "{}", size(&waiting));
        // The messages, which a rewind counts by, and the request.
        let read = core.store().events_that_may_wait(id, whole.upto);
        assert_eq!(read.expect("reads").len(), 102);
    }

    #[test]
    fn the_read_goes_to_the_last_event_stored_whatever_waits() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (core, task) = core_with_task(dir.path());
        let id = session_with(&core, task, vec![typed(), requested("r"), text(), text()]);
        let mut bus = core.subscribe();
        core.live
            .note(&core.store, id, requested("s"))
            .expect("notes");
        let asked = bus.try_recv().expect("published").event_id.expect("stored");
        let other = session_with(&core, task, vec![typed()]);

        let waiting = core.session_waiting(id).expect("reads");
        assert_eq!(waiting.events, [requested("r"), requested("s")]);
        // Past the last request, as far as another session's event.
        assert_eq!(waiting.upto, asked + 1);
        let none = core.session_waiting(other).expect("reads");
        assert_eq!((none.events, none.upto), (vec![], asked + 1));
        assert!(core.session_waiting(other + 1).is_err(), "no such session");
    }
}
