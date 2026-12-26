//! What the app asks of a host.

use std::fmt;

use swarmed_protocol::{Door, Method, PRESS_PATH, Press, RequestHead, frame::TooLong};

/// A request to a host, for [`Link::ask`](crate::Link::ask) or [`Kept::ask`](crate::Kept::ask).
///
/// **It has no headers, and no way to give it any.** The app makes a request for something the page
/// asked for, and the page's own request has headers: a cookie, an origin, a token. The host knows
/// a phone by its key alone, so none of them may count for anything, and none leaves the phone
/// (#825). The host refuses three of them all the same, whoever wrote the request.
#[derive(Clone, PartialEq, Eq)]
pub struct Request {
    door: Door,
    method: Method,
    path: String,
    body: Vec<u8>,
    press: Option<Press>,
}

impl Request {
    /// A request without a body, for `path` at `door`. The path begins with a slash.
    #[must_use]
    pub fn new(door: Door, method: Method, path: impl Into<String>) -> Self {
        Self {
            door,
            method,
            path: path.into(),
            body: Vec::new(),
            press: None,
        }
    }

    /// For one of the files of the host's UI.
    #[must_use]
    pub fn file(path: impl Into<String>) -> Self {
        Self::new(Door::File, Method::Get, path)
    }

    /// For a document of an agent's, by the path of its address.
    #[must_use]
    pub fn view(path: impl Into<String>) -> Self {
        Self::new(Door::View, Method::Get, path)
    }

    /// For what the host serves: its commands, its run and the address of agents' documents.
    #[must_use]
    pub fn listing() -> Self {
        Self::new(Door::Call, Method::Get, "/api")
    }

    /// For `command` to be run, with its arguments in JSON.
    #[must_use]
    pub fn call(command: &str, arguments: impl Into<Vec<u8>>) -> Self {
        Self::new(Door::Call, Method::Post, format!("/api/call/{command}")).with_body(arguments)
    }

    /// The same request with this body.
    #[must_use]
    pub fn with_body(mut self, body: impl Into<Vec<u8>>) -> Self {
        self.body = body.into();
        self
    }

    /// The same request under the name of the press that made it, so that it is done only once and
    /// can be asked after.
    #[must_use]
    pub fn with_press(mut self, press: Press) -> Self {
        self.press = Some(press);
        self
    }

    /// For the events, which [`Link::events`](crate::Link::events) alone asks for: their answer has
    /// no end.
    pub(crate) fn events() -> Self {
        Self::new(Door::Call, Method::Get, "/api/events")
    }

    /// For what came of `press`.
    pub(crate) fn after(press: &Press) -> Self {
        Self::new(Door::Call, Method::Post, PRESS_PATH).with_press(press.clone())
    }

    /// Whether it only reads, as every `GET` does: it may be asked again, and be late.
    pub(crate) fn only_reads(&self) -> bool {
        self.method == Method::Get
    }

    pub(crate) const fn press(&self) -> Option<&Press> {
        self.press.as_ref()
    }

    pub(crate) fn body(&self) -> &[u8] {
        &self.body
    }

    /// The head as it goes before the body.
    pub(crate) fn head(&self) -> Result<Vec<u8>, TooLong> {
        let head = RequestHead {
            door: self.door,
            method: self.method,
            path: self.path.clone(),
            // A length no 64 bits hold is no body there could be.
            length: u64::try_from(self.body.len()).unwrap_or(u64::MAX),
            press: self.press.clone(),
            headers: std::collections::BTreeMap::new(),
        };
        head.framed()
    }
}

/// Without the path, the body and the press, which say what the user does.
impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Request")
            .field("door", &self.door)
            .field("method", &self.method)
            .finish_non_exhaustive()
    }
}
