//! Answering a request: what goes back on its stream, and for how long this Mac holds it.
//!
//! - **What is given up is reset** ([`Answering`]). iroh ends a stream that is dropped as if all of
//!   it had been written, so an answer that broke off would look whole but for its length.
//! - **An answer nobody takes is given up:** when nothing of it was taken for a while, and after
//!   some time in all, however steadily a little of it is.
//! - **Every answer has the headers its page needs,** by HTTP's names and as over HTTP
//!   (`server.rs`). How the body crosses is not among them.

use std::collections::BTreeMap;
use std::time::Duration;

use bytes::Bytes;
use hyper::StatusCode;
use hyper::header::HeaderValue;
use iroh::endpoint::SendStream;
use swarmed_protocol::{AnswerHead, CloseCode, Coding, frame::TooLong};
use tokio::time::timeout;

use super::limits::RequestLimits;
use crate::compress;
use crate::presses::Outcome;
use crate::table::Refusal;

const JSON: &str = "application/json";

/// A whole answer.
pub(super) struct Reply {
    head: AnswerHead,
    body: Bytes,
}

impl Reply {
    /// `body`, of the type `mime`.
    pub(super) fn new(mime: &str, body: impl Into<Bytes>) -> Self {
        Self {
            head: head(StatusCode::OK, mime),
            body: body.into(),
        }
    }

    /// The same with this header too.
    pub(super) fn with(mut self, name: &str, value: &str) -> Self {
        self.head.headers.insert(name.to_owned(), value.to_owned());
        self
    }

    /// The same, never to be kept by whoever shows it.
    pub(super) fn not_kept(self) -> Self {
        self.with("Cache-Control", "no-store")
    }

    /// The same with its body in gzip, by `pack`, where that is worth it.
    pub(super) async fn packed<F>(mut self, pack: impl FnOnce(Bytes) -> F) -> Self
    where
        F: Future<Output = Option<Bytes>>,
    {
        let mime = self.head.headers.get("Content-Type");
        let worth = mime.is_some_and(|mime| compress::worth(mime, self.body.len()));
        if !worth {
            return self;
        }
        if let Some(packed) = pack(Bytes::clone(&self.body)).await {
            self.body = packed;
            self.head.coding = Some(Coding::Gzip);
        }
        self
    }

    /// The head as it goes onto the stream, and the body behind it.
    fn framed(mut self) -> Result<(Vec<u8>, Bytes), TooLong> {
        self.head.length = u64::try_from(self.body.len()).ok();
        Ok((self.head.framed()?, self.body))
    }

    /// The same, or, where its head is longer than a phone takes, that this is not here for it.
    fn sent(self) -> Option<(Vec<u8>, Bytes)> {
        let framed = self.framed();
        framed.or_else(|_| Self::from(nothing_here()).framed()).ok()
    }
}

impl From<Outcome> for Reply {
    fn from(outcome: Outcome) -> Self {
        Self {
            head: head(outcome.status, JSON),
            body: outcome.body,
        }
        .not_kept()
    }
}

impl From<Refusal> for Reply {
    fn from(refused: Refusal) -> Self {
        Outcome::from(refused).into()
    }
}

/// `404`, the same for whatever is not there and for what is not this phone's.
pub(super) fn nothing_here() -> Refusal {
    Refusal {
        status: StatusCode::NOT_FOUND,
        message: "Nothing is here.".to_owned(),
    }
}

/// Whether `value` can be a header's: whatever shows the answer has to take it for one.
pub(super) fn fits_a_header(value: &str) -> bool {
    HeaderValue::from_str(value).is_ok()
}

/// The head of an answer whose body is of the type `mime`, and is not known to have an end yet.
pub(super) fn head(status: StatusCode, mime: &str) -> AnswerHead {
    let headers = [
        ("Content-Type", mime),
        ("Referrer-Policy", "no-referrer"),
        ("X-Content-Type-Options", "nosniff"),
    ];
    let headers = headers.map(|(name, value)| (name.to_owned(), value.to_owned()));
    AnswerHead {
        status: status.as_u16(),
        headers: BTreeMap::from(headers),
        coding: None,
        length: None,
    }
}

/// The way back to whoever asked. Dropped before all was said, it tells the phone that the rest does
/// not come.
pub(super) struct Answering {
    to_app: SendStream,
    whole: bool,
}

impl Drop for Answering {
    fn drop(&mut self) {
        if !self.whole {
            // An error says that the connection has ended.
            let _ended = self.to_app.reset(CloseCode::Done.number().into());
        }
    }
}

impl Answering {
    pub(super) const fn new(to_app: SendStream) -> Self {
        Self {
            to_app,
            whole: false,
        }
    }

    /// Waits until the phone does not want the answer any more, or has all of it.
    pub(super) fn unwanted(&self) -> impl Future<Output = ()> + use<> {
        let stopped = self.to_app.stopped();
        async move { drop(stopped.await) }
    }

    /// Has what is said here go before what is said on the connection's other streams.
    pub(super) fn goes_first(&self) {
        // An error says that nothing is heard here any more, which the next word finds out.
        let _over = self.to_app.set_priority(1);
    }

    /// Gives `reply`, as far as the phone takes it within `limits`.
    pub(super) async fn gives(mut self, reply: Reply, limits: &RequestLimits) {
        let Some((head, body)) = reply.sent() else {
            return;
        };
        let said = async {
            self.says(&head, limits.answer_silence).await?;
            self.says(&body, limits.answer_silence).await
        };
        if timeout(limits.answer, said).await.ok().flatten().is_some() {
            self.all_said();
        }
    }

    /// Says `bytes`, or as much of them as is taken: none once nothing was for as long as `silence`,
    /// or nobody is there.
    pub(super) async fn says(&mut self, bytes: &[u8], silence: Duration) -> Option<()> {
        let mut left = bytes;
        while !left.is_empty() {
            let taken = timeout(silence, self.to_app.write(left)).await;
            left = left.get(taken.ok()?.ok()?..)?;
        }
        Some(())
    }

    /// Ends the stream as one that is whole.
    pub(super) fn all_said(mut self) {
        // An error says that it has ended already.
        let _ended = self.to_app.finish();
        self.whole = true;
    }
}
