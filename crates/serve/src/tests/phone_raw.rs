//! A paired phone in the hands of a caller that does what the app never does: it writes heads as it
//! likes, stops halfway, and reads nothing.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use iroh::endpoint::{
    Connection, QuicTransportConfig, ReadError, RecvStream, SendStream, VarInt, WriteError,
};
use iroh::{Endpoint, EndpointAddr, SecretKey};
use serde_json::{Value, json};
use swarmed_phone::PhoneKey;
use swarmed_protocol::{AnswerHead, PRESS_PATH, Press, frame};
use tokio::sync::oneshot;
use tokio::time::timeout;

use super::phone_world::{
    PATIENCE, Relay, World, opened, raw, through, welcomed, welcomed_with_words,
};
use crate::desk::Desk;

/// The connection of a paired phone, which was welcomed.
pub(super) struct RawPhone {
    pub(super) connection: Connection,
    endpoint: Endpoint,
    host: EndpointAddr,
}

/// One request of it.
pub(super) struct Exchange {
    to_host: SendStream,
    from_host: RecvStream,
}

/// A whole answer to one.
#[derive(Debug)]
pub(super) struct Answered {
    pub(super) head: AnswerHead,
    pub(super) body: Vec<u8>,
}

impl RawPhone {
    /// The phone with this key, which is paired with `host`, and connected to it through `relay`.
    pub(super) async fn new(host: &World, relay: &Relay, key: &PhoneKey) -> Self {
        Self::taking(host, relay, key, 1024 * 1024).await
    }

    /// The same, which takes no more than `bytes` of a stream before it reads them.
    pub(super) async fn taking(host: &World, relay: &Relay, key: &PhoneKey, bytes: u32) -> Self {
        Self::unread(host, relay, key, bytes).await.0
    }

    /// The same, with the stream on which the host says more, for whoever wants to read it.
    pub(super) async fn unread(
        host: &World,
        relay: &Relay,
        key: &PhoneKey,
        bytes: u32,
    ) -> (Self, RecvStream) {
        let takes = QuicTransportConfig::builder().stream_receive_window(VarInt::from_u32(bytes));
        let caller = raw(SecretKey::from_bytes(&key.to_bytes()), Some(&relay.map));
        let endpoint = opened(caller.transport_config(takes.build())).await;
        let host = through(relay, host.id());
        let (connection, words) = welcomed_with_words(&endpoint, host.clone()).await;
        let phone = Self {
            connection,
            endpoint,
            host,
        };
        (phone, words)
    }

    /// The phone that `endpoint` is, connected to `host`.
    pub(super) async fn with(endpoint: Endpoint, host: EndpointAddr) -> Self {
        Self {
            connection: welcomed(&endpoint, host.clone()).await,
            endpoint,
            host,
        }
    }

    /// One more connection of the same phone.
    pub(super) async fn again(&self) -> Self {
        Self::with(self.endpoint.clone(), self.host.clone()).await
    }

    /// A stream for a request, once the host lets it have one.
    pub(super) async fn stream(&self) -> Exchange {
        let opened = timeout(PATIENCE, self.connection.open_bi()).await;
        let (to_host, from_host) = opened.expect("in time").expect("a stream");
        Exchange { to_host, from_host }
    }

    /// Begins a request with this head, and whatever body it names still to come.
    pub(super) async fn begins(&self, head: &Value) -> Exchange {
        let mut exchange = self.stream().await;
        exchange.says(&framed(head)).await;
        exchange
    }

    /// Makes a request without a body, and gives its answer.
    pub(super) async fn asks(&self, head: &Value) -> Answered {
        self.asks_with(head, b"").await
    }

    /// The same with a body, whatever length `head` names.
    pub(super) async fn asks_with(&self, head: &Value, body: &[u8]) -> Answered {
        let mut exchange = self.begins(head).await;
        exchange.says(body).await;
        exchange.to_host.finish().expect("says all");
        exchange.answer().await
    }
}

impl Exchange {
    /// Writes `bytes`. That the host does not want them any more is no error: it may have answered.
    pub(super) async fn says(&mut self, bytes: &[u8]) {
        let written = timeout(PATIENCE, self.to_host.write_all(bytes)).await;
        let written = written.expect("in time");
        assert!(matches!(written, Ok(()) | Err(WriteError::Stopped(_))));
    }

    /// Waits until the host has read all that it wants of the request, and so has begun on it.
    pub(super) async fn is_taken(&mut self) {
        let stopped = timeout(PATIENCE, self.to_host.stopped()).await;
        stopped.expect("in time").expect("the connection stays");
    }

    /// The answer as far as it has come: its head, and all of its body or why it broke off.
    pub(super) async fn heard(&mut self) -> Result<Answered, ReadError> {
        let prefix = self.bytes(frame::PREFIX).await?;
        let prefix = prefix.try_into().expect("a whole length");
        let length = frame::body_length(prefix, frame::ANSWER_HEAD).expect("fits");
        let head = self.bytes(length).await?;
        let head = AnswerHead::read(&head).expect("a head");
        let length = usize::try_from(head.length.unwrap_or(0)).expect("a length");
        let body = self.bytes(length).await?;
        Ok(Answered { head, body })
    }

    /// The next `length` bytes.
    async fn bytes(&mut self, length: usize) -> Result<Vec<u8>, ReadError> {
        let mut bytes = Vec::new();
        while bytes.len() < length {
            let read = self.from_host.read_chunk(length - bytes.len());
            let read = timeout(PATIENCE, read).await.expect("in time")?;
            bytes.extend_from_slice(&read.expect("the stream ends before its answer does"));
        }
        Ok(bytes)
    }

    /// The whole answer, which nothing follows.
    pub(super) async fn answer(mut self) -> Answered {
        let answered = self.heard().await.expect("an answer");
        let after = timeout(PATIENCE, self.from_host.read_chunk(1)).await;
        assert_eq!(after.expect("in time").expect("ends"), None);
        answered
    }

    /// Reads until the stream is over, and says whether it broke off.
    pub(super) async fn breaks_off(&mut self) -> bool {
        let read = timeout(PATIENCE, self.end()).await.expect("ends in time");
        assert!(
            matches!(read, Ok(None) | Err(ReadError::Reset(_))),
            "{read:?}"
        );
        read.is_err()
    }

    async fn end(&mut self) -> Result<Option<Bytes>, ReadError> {
        while self.from_host.read_chunk(usize::MAX).await?.is_some() {}
        Ok(None)
    }

    /// The next bytes there are, or none once the stream is over.
    pub(super) async fn next(&mut self) -> Option<Vec<u8>> {
        let read = timeout(PATIENCE, self.from_host.read_chunk(64)).await;
        read.expect("in time").ok().flatten().map(Vec::from)
    }

    /// Whether nothing at all is heard for a while.
    pub(super) async fn is_silent(&mut self) -> bool {
        let short = Duration::from_millis(300);
        timeout(short, self.from_host.read_chunk(1)).await.is_err()
    }
}

impl Answered {
    pub(super) fn json(&self) -> Value {
        serde_json::from_slice(&self.body).expect("JSON")
    }

    /// The words of a refusal.
    pub(super) fn error(&self) -> String {
        let error = self.json()["error"].as_str().map(str::to_owned);
        error.unwrap_or_else(|| panic!("no refusal: {self:?}"))
    }
}

/// `head` as it goes onto the stream.
pub(super) fn framed(head: &Value) -> Vec<u8> {
    frame::framed(head.to_string().as_bytes(), usize::MAX).expect("fits")
}

/// The head of a request that has no body.
pub(super) fn get(door: &str, path: &str) -> Value {
    json!({ "door": door, "method": "GET", "path": path, "length": 0 })
}

/// The head of a call of `command`, whose arguments are `length` bytes long.
pub(super) fn call(command: &str, length: usize) -> Value {
    let path = format!("/api/call/{command}");
    json!({ "door": "call", "method": "POST", "path": path, "length": length })
}

/// The same as the press `press`.
pub(super) fn pressed(command: &str, length: usize, press: &Press) -> Value {
    let mut head = call(command, length);
    head["press"] = json!(press);
    head
}

/// The head of a request for what came of `press`.
pub(super) fn after(press: &Press) -> Value {
    json!({ "door": "call", "method": "POST", "path": PRESS_PATH, "length": 0, "press": press })
}

/// The press `key` for the run that `desk` is.
pub(super) fn press(desk: &Desk, key: &str) -> Press {
    let run = desk.presses().run().expect("a run").to_owned();
    Press {
        key: key.to_owned(),
        run,
    }
}

/// The header `name` of an answer.
pub(super) fn header<'a>(headers: &'a BTreeMap<String, String>, name: &str) -> Option<&'a str> {
    headers.get(name).map(String::as_str)
}

/// The thread on which the ordered commands run, held up until this is dropped: every such command
/// waits meanwhile, as behind one that takes long.
pub(super) struct HeldUp {
    _goes_on: oneshot::Sender<()>,
}

impl HeldUp {
    pub(super) async fn new(desk: &Arc<Desk>) -> Self {
        let (goes_on, held) = oneshot::channel();
        let (begins, begun) = oneshot::channel();
        let ordered = desk.ordered().expect("runs");
        let waits = ordered.run(
            move || {
                begins.send(()).expect("is waited for");
                let _dropped = held.blocking_recv();
                Ok(Value::Null)
            },
            || crate::table::Refusal::failed("nothing"),
        );
        drop(waits);
        begun.await.expect("begins");
        Self { _goes_on: goes_on }
    }
}
