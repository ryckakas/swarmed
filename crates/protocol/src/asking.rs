//! What a phone asks of a host that welcomed it: the head of a request.
//!
//! **Each request has a two-way stream of its own,** which the phone opens. It writes the head, a
//! frame as every message is, and behind it the body as it is, of the length the head names. The
//! host answers on the same stream (`answer.rs`).
//!
//! **A request the host does not know is refused alone.** A door or a method that a newer app may
//! ask for is read as unknown, so that the host can say so in words. A head that cannot be read
//! costs its own stream, and no other.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::first::Unreadable;
use crate::frame::{self, TooLong};
use crate::press::Press;

/// What a phone asks for, before the body.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestHead {
    /// Which part of the host the request is for.
    pub door: Door,
    /// What is to be done at `path`.
    pub method: Method,
    /// What is asked for at the door, beginning with a slash.
    pub path: String,
    /// How many bytes of body follow the head; 0 for none.
    pub length: u64,
    /// The name of the press that made the request, if one did. One that cannot be read makes the
    /// whole head unreadable, so that no press is run as a request without a name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub press: Option<Press>,
    /// The headers of the page's own request, which **`crates/phone` never fills in** and offers no
    /// way to.
    ///
    /// They have a place here so that a host can see them, whoever wrote the request: it refuses
    /// `Origin`, `Cookie` and `Authorization`, in capitals or small letters, at every door. By
    /// iroh a phone is known by its key alone, and none of the three may ever count for anything.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
}

/// Which part of a host a request is for.
///
/// Each has its own code in the host, so that no path at one leads to what another serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Door {
    /// The files of the host's UI, by the paths its page asks for. It takes [`Method::Get`] alone.
    File,
    /// A document of an agent's, a view or an MCP app, by the id the host handed out for it. It
    /// takes [`Method::Get`] alone.
    View,
    /// What a paired browser calls too: `/api`, `/api/events`, `/api/call/` with a command's name,
    /// and [`PRESS_PATH`](crate::PRESS_PATH).
    Call,
    /// The way off the host's list of paired devices, for the phone that asks and for no other. It
    /// takes [`Method::Post`] alone, at `/`, with no body, press or header, so that nothing in the
    /// request could name a phone: which one it is, its key has proven. A host from before this door
    /// was there refuses it as one it does not know.
    Leave,
    /// Notices for the phone that asks, while it is not connected (`push.rs`): how they stand by
    /// [`Method::Get`] at `/`, and by [`Method::Post`] where they go from now on, at `/`, that there
    /// are to be none, at [`PUSH_END_PATH`](crate::PUSH_END_PATH), and a sample, at
    /// [`PUSH_TRY_PATH`](crate::PUSH_TRY_PATH). A host from before this door was there refuses it as
    /// one it does not know.
    Push,
    /// One this version does not know, which it refuses.
    #[serde(other)]
    Unknown,
}

/// What a request does at its path, by HTTP's names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Method {
    /// It reads what is there.
    Get,
    /// It has something done.
    Post,
    /// One this version does not know, which it refuses.
    #[serde(other)]
    Unknown,
}

impl RequestHead {
    /// Reads a head's body.
    pub fn read(body: &[u8]) -> Result<Self, Unreadable> {
        serde_json::from_slice(body).map_err(|_| Unreadable)
    }

    /// The head as it goes onto the stream, before the request's body.
    pub fn framed(&self) -> Result<Vec<u8>, TooLong> {
        frame::message(self, frame::REQUEST_HEAD)
    }
}

/// Without the headers, whose values may be secrets of whoever wrote the request.
impl fmt::Debug for RequestHead {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RequestHead")
            .field("door", &self.door)
            .field("method", &self.method)
            .field("path", &self.path)
            .field("length", &self.length)
            .field("press", &self.press)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::{Value, json};

    use super::{Door, Method, RequestHead};
    use crate::first::Unreadable;
    use crate::frame;

    fn read(head: &Value) -> Result<RequestHead, Unreadable> {
        RequestHead::read(head.to_string().as_bytes())
    }

    /// A call to `path`, with `press` as it came.
    fn call(path: &str, press: &Value) -> Value {
        json!({ "door": "call", "method": "POST", "path": path, "length": 2, "press": press })
    }

    #[test]
    fn a_door_or_method_nobody_knows_is_read_and_is_none_that_there_is() {
        let head = |door: &str, method: &str| {
            let head = json!({ "door": door, "method": method, "path": "/api", "length": 0 });
            let head = read(&head).expect("a head");
            (head.door, head.method)
        };
        assert_eq!(head("call", "GET"), (Door::Call, Method::Get));
        assert_eq!(head("shell", "GET"), (Door::Unknown, Method::Get));
        assert_eq!(head("Call", "DELETE"), (Door::Unknown, Method::Unknown));
        assert_eq!(head("", "post"), (Door::Unknown, Method::Unknown));
    }

    /// Run as a call without a press, it could be done twice.
    #[test]
    fn a_press_that_cannot_be_read_makes_the_head_unreadable() {
        let sound = json!({ "key": "7788778877887788", "run": "a run" });
        let head = read(&call("/api/call/session_send", &sound)).expect("a head");
        assert_eq!(head.press.map(|press| press.run), Some("a run".into()));

        for unsound in [
            json!({ "key": "7788778877887788" }),
            json!({ "run": "a run" }),
            json!({ "key": 7, "run": "a run" }),
            json!("7788778877887788"),
            json!({}),
        ] {
            let head = read(&call("/api/call/session_send", &unsound));
            assert_eq!(head, Err(Unreadable), "{unsound}");
        }
    }

    #[test]
    fn a_head_without_what_it_always_has_is_refused() {
        let whole = call("/api", &Value::Null);
        assert!(read(&whole).is_ok());
        for field in ["door", "method", "path", "length"] {
            let mut part = whole.clone();
            part.as_object_mut().expect("an object").remove(field);
            assert_eq!(read(&part), Err(Unreadable), "without {field}");
        }
        let mut negative = whole;
        negative["length"] = json!(-1);
        assert_eq!(read(&negative), Err(Unreadable));
    }

    /// A field written twice could be read one way here and another way elsewhere.
    #[test]
    fn a_head_that_names_a_field_twice_is_refused() {
        let twice = r#"{"door":"file","door":"call","method":"GET","path":"/","length":0}"#;
        assert_eq!(RequestHead::read(twice.as_bytes()), Err(Unreadable));
    }

    #[test]
    fn a_head_over_its_limit_is_not_sent() {
        let head = |path: usize| RequestHead {
            door: Door::File,
            method: Method::Get,
            path: "/".repeat(path),
            length: 0,
            press: None,
            headers: BTreeMap::new(),
        };
        assert!(head(frame::REQUEST_HEAD / 2).framed().is_ok());
        let too_long = head(frame::REQUEST_HEAD).framed();
        assert_eq!(
            too_long.expect_err("over the limit").limit,
            frame::REQUEST_HEAD
        );
    }

    #[test]
    fn debug_shows_no_header() {
        let mut head = call("/api", &Value::Null);
        head["headers"] = json!({ "Cookie": "a secret" });
        let shown = format!("{:?}", read(&head).expect("a head"));
        assert!(!shown.contains("secret"), "{shown}");
        assert!(shown.contains("/api"), "{shown}");
    }
}
