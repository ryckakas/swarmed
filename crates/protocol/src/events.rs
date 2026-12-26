//! What a host tells a phone while it listens: the lines that answer `GET /api/events`.
//!
//! They are the lines a paired browser gets (`events.rs` in `crates/serve`): one JSON object each,
//! with a line feed behind it, which JSON never has within one. The name of its one field says what
//! kind of line it is. They follow the answer's head until the stream ends, and are no frames.
//!
//! - **What a session's event holds is open here,** since it is the core's and grows with it.
//! - **A phone never gets what is only for shells:** what terminals print, and what the tasks'
//!   browsers and emulators show. Those kinds of a browser's lines are no part of this.
//! - **A kind nobody knows is skipped** by whoever reads, as is a line that cannot be read.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One line of the events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EventLine {
    /// Something happened in a session: a `SessionEvent` of the core's.
    Session(Value),
    /// The phone fell so far behind that events were left out, so it has to read everything again.
    /// It is always `true`.
    Lagged(bool),
    /// A task's hook printed a line.
    Hook(HookLine),
    /// The connection still lives. It holds when this was sent, in milliseconds since 1970.
    Ping(u64),
}

/// One line that a task's hook printed as the task was made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookLine {
    /// The name of the task's project.
    pub project: String,
    /// The name of the task.
    pub task: String,
    /// The line, without its end.
    pub line: String,
}

/// A line as it is read, which may have more fields than the one that is known.
#[derive(Deserialize)]
struct Read {
    session: Option<Value>,
    lagged: Option<bool>,
    hook: Option<HookLine>,
    ping: Option<u64>,
}

impl EventLine {
    /// Reads one line, with or without its line feed. None for one to skip.
    #[must_use]
    pub fn read(line: &[u8]) -> Option<Self> {
        let read: Read = serde_json::from_slice(line).ok()?;
        let lagged = read.lagged.map(Self::Lagged);
        lagged
            .or_else(|| read.session.map(Self::Session))
            .or_else(|| read.hook.map(Self::Hook))
            .or_else(|| read.ping.map(Self::Ping))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::EventLine;

    #[test]
    fn a_line_is_read_with_its_line_feed_and_without() {
        let ping = Some(EventLine::Ping(7));
        assert_eq!(EventLine::read(b"{\"ping\":7}\n"), ping);
        assert_eq!(EventLine::read(b"{\"ping\":7}\r\n"), ping);
        assert_eq!(EventLine::read(b"{\"ping\":7}"), ping);
    }

    /// The first four are what a browser gets while the host serves shells.
    #[test]
    fn a_kind_nobody_knows_is_skipped() {
        for unknown in [
            json!({ "terminal": { "session_id": 1, "data": "bHM=" } }),
            json!({ "claude_terminal": { "session_id": 1, "data": "bHM=" } }),
            json!({ "browser": { "kind": "frame", "task_id": 1 } }),
            json!({ "device": { "kind": "frame", "task_id": 1 } }),
            json!({ "later": true }),
            json!({ "hook": "a line" }),
            json!({ "ping": "now" }),
            json!({}),
            json!("lagged"),
        ] {
            let line = unknown.to_string();
            assert_eq!(EventLine::read(line.as_bytes()), None, "{line}");
        }
    }

    #[test]
    fn a_line_cut_short_is_skipped() {
        let whole = br#"{"session":{"session_id":12}}"#;
        assert!(EventLine::read(whole).is_some());
        for length in 0..whole.len() {
            assert_eq!(EventLine::read(&whole[..length]), None, "{length}");
        }
    }
}
