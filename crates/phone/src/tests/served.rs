//! A request as the small host has it, and the ways it answers one.

use std::collections::BTreeMap;
use std::io::Write;

use flate2::Compression;
use flate2::write::GzEncoder;
use iroh::endpoint::{Connection, RecvStream, SendStream, VarInt};
use swarmed_protocol::{AnswerHead, CloseCode, Coding, Press, RequestHead, frame};
use tokio::time::timeout;

use super::PATIENCE;

/// A request, and the stream it came on.
pub(super) struct Asked {
    pub(super) head: RequestHead,
    pub(super) body: Vec<u8>,
    pub(super) to_phone: SendStream,
    pub(super) from_phone: RecvStream,
}

/// The next request, once all of it came.
pub(super) async fn asked(host: &Connection) -> Asked {
    let mut asked = begun(host).await;
    let length = usize::try_from(asked.head.length).expect("a body that fits");
    asked.body = vec![0; length];
    let read = asked.from_phone.read_exact(&mut asked.body).await;
    read.expect("the whole body");
    asked
}

/// The next request, of which the host reads nothing but the head.
pub(super) async fn begun(host: &Connection) -> Asked {
    let next = timeout(PATIENCE, host.accept_bi()).await;
    let (to_phone, mut from_phone) = next.expect("a request in time").expect("a connection");
    let mut prefix = [0; frame::PREFIX];
    from_phone.read_exact(&mut prefix).await.expect("a length");
    let length = frame::body_length(prefix, frame::REQUEST_HEAD).expect("a short head");
    let mut head = vec![0; length];
    from_phone.read_exact(&mut head).await.expect("a head");
    Asked {
        head: RequestHead::read(&head).expect("a head that can be read"),
        body: Vec::new(),
        to_phone,
        from_phone,
    }
}

impl Asked {
    /// Writes `bytes` to the phone, and leaves the stream open.
    pub(super) async fn writes(&mut self, bytes: &[u8]) {
        self.to_phone.write_all(bytes).await.expect("a phone");
    }

    /// Answers with `body` in JSON, and ends the stream.
    pub(super) async fn answers(mut self, status: u16, body: &str) {
        self.writes(&json(status, body)).await;
    }

    /// Waits until the phone wants no more of the answer.
    pub(super) async fn given_up(&self) {
        let stopped = timeout(PATIENCE, self.to_phone.stopped()).await;
        let stopped = stopped.expect("the phone gives up in time");
        assert!(matches!(stopped, Ok(Some(_))), "{stopped:?}");
    }
}

/// The head of an answer as it crosses.
pub(super) fn head(status: u16, coding: Option<Coding>, length: Option<usize>) -> Vec<u8> {
    let kind = ("Content-Type".into(), "application/json".into());
    let head = AnswerHead {
        status,
        headers: BTreeMap::from([kind]),
        coding,
        length: length.map(|length| u64::try_from(length).expect("a length")),
    };
    head.framed().expect("a short head")
}

/// An answer in JSON as it crosses.
pub(super) fn json(status: u16, body: &str) -> Vec<u8> {
    let head = head(status, None, Some(body.len()));
    [head.as_slice(), body.as_bytes()].concat()
}

pub(super) fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut gzip = GzEncoder::new(Vec::new(), Compression::default());
    gzip.write_all(bytes).expect("room in memory");
    gzip.finish().expect("room in memory")
}

pub(super) fn closes(host: &Connection, code: CloseCode) {
    host.close(VarInt::from_u32(code.number()), b"");
}

pub(super) fn press() -> Press {
    Press {
        key: "7788778877887788".into(),
        run: "a run".into(),
    }
}

/// What the phone does and what the host does, side by side.
pub(super) async fn both<A, B>(
    phone: impl Future<Output = A>,
    host: impl Future<Output = B>,
) -> (A, B) {
    let both = async { tokio::join!(phone, host) };
    timeout(PATIENCE, both).await.expect("both come to an end")
}
