//! What a phone is answered, with the headers that a real host gives it
//! (`crates/serve/src/phone/requests/answering.rs`), whose words these are too.

use std::collections::BTreeMap;
use std::io::Write;

use flate2::Compression;
use flate2::write::GzEncoder;
use serde_json::{Value, json};
use swarmed_protocol::{AnswerHead, Coding, NotStarted, Refused, frame::TooLong};

const JSON: &str = "application/json";

/// The fewest bytes that are packed, as `crates/serve/src/compress.rs` has it.
const WORTH_FROM: usize = 1024;

/// Just under what a phone has room for, which is 64 MiB (`crates/phone/src/call.rs`).
pub(crate) const HUGE: usize = 64 * 1024 * 1024 - 1024;

/// The types that shrink, beside every `text/`.
const SHRINKING: [&str; 3] = [JSON, "image/svg+xml", "application/wasm"];

/// A whole answer.
#[derive(Clone)]
pub(crate) struct Reply {
    head: AnswerHead,
    body: Vec<u8>,
}

impl Reply {
    /// `body`, of the type `mime`.
    pub(crate) fn new(mime: &str, body: Vec<u8>) -> Self {
        Self {
            head: head(200, mime),
            body,
        }
    }

    /// What a call is answered: JSON that is never to be kept.
    pub(crate) fn json(status: u16, said: &Value) -> Self {
        Self {
            head: head(status, JSON),
            body: said.to_string().into_bytes(),
        }
        .with("Cache-Control", "no-store")
    }

    /// A refusal in words. `press` says why nothing was started, if the call named a press.
    pub(crate) fn refused(status: u16, error: &str, press: Option<NotStarted>) -> Self {
        let error = error.to_owned();
        Self::json(status, &json!(Refused { error, press }))
    }

    pub(crate) fn nothing_here() -> Self {
        Self::refused(404, "Nothing is here.", None)
    }

    /// `405`: only `taken` is.
    pub(crate) fn other_way(taken: &str) -> Self {
        Self::refused(405, &format!("Only {taken} is taken here."), None)
    }

    /// The same with this header too.
    pub(crate) fn with(mut self, name: &str, value: &str) -> Self {
        self.head.headers.insert(name.to_owned(), value.to_owned());
        self
    }

    /// The same without this header.
    pub(crate) fn without(mut self, name: &str) -> Self {
        self.head.headers.remove(name);
        self
    }

    /// The same with its body in gzip, where that is worth it and not done yet.
    pub(crate) fn packed(mut self) -> Self {
        let mime = self.head.headers.get("Content-Type");
        let shrinks = mime.is_some_and(|mime| shrinks(mime));
        if self.head.coding.is_some() || !shrinks || self.body.len() < WORTH_FROM {
            return self;
        }
        if let Some(packed) = gzipped(&self.body) {
            self.body = packed;
            self.head.coding = Some(Coding::Gzip);
        }
        self
    }

    /// The same, and `if_so` with so many spaces behind it that a phone just has room for it alone.
    /// They change nothing in JSON, and are next to nothing until they are unpacked. What was packed
    /// before is left out: spaces alone are as large.
    pub(crate) fn huge_if(mut self, if_so: bool) -> Self {
        if !if_so {
            return self;
        }
        if self.head.coding.take().is_some() {
            self.body.clear();
        }
        self.body.resize(HUGE, b' ');
        self.packed()
    }

    pub(crate) const fn status(&self) -> u16 {
        self.head.status
    }

    /// The body of an answer to a call.
    pub(crate) fn said(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_default()
    }

    /// The head as it goes onto the stream, and the body behind it.
    pub(crate) fn framed(mut self) -> (Result<Vec<u8>, TooLong>, Vec<u8>) {
        self.head.length = u64::try_from(self.body.len()).ok();
        (self.head.framed(), self.body)
    }
}

/// The head of the events, whose lines follow until the stream ends.
pub(crate) fn head_of_events() -> AnswerHead {
    let mut head = head(200, "application/x-ndjson");
    let kept = ("Cache-Control".to_owned(), "no-store".to_owned());
    head.headers.extend([kept]);
    head
}

fn head(status: u16, mime: &str) -> AnswerHead {
    let headers = [
        ("Content-Type", mime),
        ("Referrer-Policy", "no-referrer"),
        ("X-Content-Type-Options", "nosniff"),
    ];
    let headers = headers.map(|(name, value)| (name.to_owned(), value.to_owned()));
    AnswerHead {
        status,
        headers: BTreeMap::from(headers),
        coding: None,
        length: None,
    }
}

fn shrinks(mime: &str) -> bool {
    let kind = mime.split(';').next().unwrap_or_default();
    kind.starts_with("text/") || SHRINKING.contains(&kind)
}

fn gzipped(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).ok()?;
    encoder.finish().ok()
}
