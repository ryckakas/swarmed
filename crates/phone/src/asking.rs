//! Asking a host for something over a [`Link`]: a stream of its own for each request, the head and
//! the body on it, and the host's answer.
//!
//! - **What is not known is said** ([`AskError`]). A request counts as not sent only while its last
//!   byte was not yet handed over: a host runs nothing before it has the whole body. After that, no
//!   answer means that it may have been done. Nothing is ever sent again here.
//! - **The host may answer before it has everything,** as when it refuses a body by its length. So
//!   the phone listens while it still writes, and writes no more once an answer has begun.
//! - **A request that is given up is reset** ([`Exchange`]), and never just dropped.
//! - **Waiting ends with the link.** An answer that has begun, and one that only has to be read, may
//!   fall silent for `Limits::silence` at most. Until a command begins to answer there is no other
//!   limit, since making a task may take minutes.
//! - **A long wait casts doubt on the link,** once for each request (`Limits::unanswered`): whoever
//!   keeps the link then looks whether the host is still there (`kept.rs`). So a host that is only
//!   slow is waited for, and one that is gone shows soon.

use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use iroh::endpoint::{RecvStream, SendStream};
use swarmed_protocol::{AnswerHead, CameOf, CloseCode, Press, Refused, frame};
use tokio::time::timeout;

use crate::answer::{Answer, Body, Room};
use crate::link::{Ended, Link};
use crate::request::Request;

/// The status of an answer that is no refusal.
pub(crate) const OK: u16 = 200;

/// Why there is no answer to what the phone asked for.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AskError {
    /// It was not sent, or not all of it, so the host cannot have done it.
    #[error("the host was not reached, so this was not sent")]
    NotSent,
    /// All of it was sent and no whole answer came. The host may have done it all the same. For a
    /// press that was asked after, the host could not say either, or was not reached in time.
    #[error("the host did not answer, so this may be done or not")]
    NoAnswer,
    /// The phone asked what came of the press: the host had not seen it, and will not do it if it
    /// arrives after all.
    #[error("this did not reach the host, and is not done")]
    NotDone,
    /// The phone asked what came of the press: it was done, and the host no longer keeps what it
    /// answered. That may have been a refusal, as of what no longer waits for an answer.
    #[error("this was done, and the host no longer keeps what it answered")]
    AnswerGone,
    /// The host said that it no longer knows the phone: it was revoked. The app forgets what it
    /// holds of the host.
    #[error("the host no longer knows this phone")]
    NotPaired,
    /// The answer is larger than a phone has room for beside the others that arrive, or than the
    /// request allows. What was asked for is done all the same.
    #[error("the host's answer is larger than this app can take")]
    TooLarge,
    /// The answer is nothing this version can read. What was asked for may be done all the same.
    #[error("this app does not understand the host's answer")]
    NotUnderstood,
    /// The host refuses to say what is going on, or what came of a press. Any other refusal is an
    /// [`Answer`].
    #[error("{error}")]
    Refused {
        /// The status, by HTTP's numbers.
        status: u16,
        /// Why, in the host's words for the user.
        error: String,
    },
}

/// Why an answer broke off, before it is known what that means for the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Broken {
    /// Nothing more comes: the link ended, or the host gave up, broke off or fell silent.
    Off,
    TooLarge,
    NotUnderstood,
}

/// The stream of one request.
///
/// iroh ends a stream that is dropped as if all of it had been written. To the host, a request that
/// was given up halfway would look whole but for its length, and one that was still on its way
/// would arrive. So dropping this resets it, which does nothing once all has arrived.
pub(crate) struct Exchange {
    to_host: SendStream,
    pub(crate) from_host: RecvStream,
    pub(crate) silence: Duration,
    room: Arc<Room>,
}

impl Drop for Exchange {
    fn drop(&mut self) {
        // An error says that all has arrived already, or that the connection has ended.
        let _all_arrived = self.to_host.reset(CloseCode::Done.number().into());
    }
}

impl Link {
    /// Asks the host for something, and gives its answer. A refusal is an answer too.
    ///
    /// Dropping this gives the request up. The host may have done it by then.
    pub async fn ask(&self, request: &Request) -> Result<Answer, AskError> {
        let mut sent = false;
        let answer = async {
            let (mut exchange, head) = self.begun(request, &mut sent).await?;
            let most = request.most(self.limits.body);
            let body = exchange.body(&head, most).await?;
            Ok(Answer {
                status: head.status,
                headers: head.headers,
                body,
            })
        };
        let answer = answer.await;
        answer.map_err(|broken| self.meaning(broken, sent))
    }

    /// Asks what came of `press`, which never starts it. While the host still runs it, this waits.
    ///
    /// [`CameOf::NotDone`] is certain: from then on the host does not do it, even if it arrives
    /// after all.
    pub async fn came_of(&self, press: &Press) -> Result<CameOf, AskError> {
        let answer = self.ask(&Request::after(press)).await?;
        if answer.status != OK {
            return Err(refused(answer.status, &answer.body));
        }
        Ok(CameOf::read(&answer.body))
    }

    /// Sends `request` and hears the head of its answer. `sent` is set once the last byte was
    /// handed over.
    pub(crate) async fn begun(
        &self,
        request: &Request,
        sent: &mut bool,
    ) -> Result<(Exchange, AnswerHead), Broken> {
        let begun = async {
            // One that is too long for a head cannot be sent.
            let head = request.head().map_err(|_| Broken::Off)?;
            let mut exchange = self.exchange().await?;
            let head = exchange.asks(self, (&head, request.body()), sent).await?;
            Ok((exchange, head))
        };
        if request.only_reads() {
            return within(self.limits.silence, begun).await?;
        }
        begun.await
    }

    /// A stream for a request. The host lets a phone have only so many at once, so it may take
    /// until another is over.
    async fn exchange(&self) -> Result<Exchange, Broken> {
        let opened = self.connection.open_bi().await;
        let (to_host, from_host) = opened.map_err(|_ended| Broken::Off)?;
        Ok(Exchange {
            to_host,
            from_host,
            silence: self.limits.silence,
            room: Arc::clone(&self.room),
        })
    }

    /// What it means for a request that its answer is `broken`.
    pub(crate) fn meaning(&self, broken: Broken, sent: bool) -> AskError {
        match broken {
            Broken::TooLarge => AskError::TooLarge,
            Broken::NotUnderstood => AskError::NotUnderstood,
            Broken::Off if self.has_ended() == Some(Ended::NotPaired) => AskError::NotPaired,
            Broken::Off if sent => AskError::NoAnswer,
            Broken::Off => AskError::NotSent,
        }
    }
}

impl Exchange {
    /// Writes the request, and hears the head of the answer, whichever comes first.
    async fn asks(
        &mut self,
        link: &Link,
        (head, body): (&[u8], &[u8]),
        sent: &mut bool,
    ) -> Result<AnswerHead, Broken> {
        let Self {
            to_host,
            from_host,
            silence,
            ..
        } = self;
        let mut answered = pin!(heard(from_host, *silence));
        tokio::select! {
            biased;
            answered = &mut answered => return answered,
            () = writes(to_host, head, body, sent) => {}
        }
        // Only from here on: a body that is large takes its time to cross.
        if let Ok(answered) = timeout(link.limits.unanswered, &mut answered).await {
            return answered;
        }
        link.in_doubt.notify_one();
        answered.await
    }

    /// The body behind `head`, of at most `most` bytes, packed or not.
    pub(crate) async fn body(&mut self, head: &AnswerHead, most: usize) -> Result<Vec<u8>, Broken> {
        // Only the events have no length, and they are asked for in another way.
        let length = head.length.ok_or(Broken::NotUnderstood)?;
        let mut left = usize::try_from(length).map_err(|_| Broken::TooLarge)?;
        if left > most {
            return Err(Broken::TooLarge);
        }
        let mut body = Body::new(head.coding, most, Arc::clone(&self.room));
        while left > 0 {
            let read = within(self.silence, self.from_host.read_chunk(left)).await?;
            // A stream that ends early was cut off, however it ended.
            let bytes = read.ok().flatten().ok_or(Broken::Off)?;
            left -= bytes.len();
            body.takes(&bytes)?;
        }
        body.whole()
    }
}

/// Writes a whole request. Where that fails the host may still have answered, or the connection has
/// ended, and either is heard on the way back.
async fn writes(to_host: &mut SendStream, head: &[u8], body: &[u8], sent: &mut bool) {
    if to_host.write_all(head).await.is_ok() && to_host.write_all(body).await.is_ok() {
        *sent = true;
        let _ended = to_host.finish();
    }
}

/// The head of an answer, whose first byte may take as long as it does.
async fn heard(from_host: &mut RecvStream, silence: Duration) -> Result<AnswerHead, Broken> {
    let mut prefix = [0; frame::PREFIX];
    let begun = from_host.read(&mut prefix).await;
    let begun = begun.ok().flatten().ok_or(Broken::Off)?;
    filled(from_host, &mut prefix[begun..], silence).await?;
    let length = frame::body_length(prefix, frame::ANSWER_HEAD);
    let mut head = vec![0; length.map_err(|_| Broken::NotUnderstood)?];
    filled(from_host, &mut head, silence).await?;
    AnswerHead::read(&head).map_err(|_| Broken::NotUnderstood)
}

/// Fills `room` from the stream.
async fn filled(
    from_host: &mut RecvStream,
    room: &mut [u8],
    silence: Duration,
) -> Result<(), Broken> {
    let mut at = 0;
    while at < room.len() {
        let read = within(silence, from_host.read(&mut room[at..])).await?;
        at += read.ok().flatten().ok_or(Broken::Off)?;
    }
    Ok(())
}

/// What `waited` comes to, unless it takes longer than `limit`.
pub(crate) async fn within<T>(
    limit: Duration,
    waited: impl Future<Output = T>,
) -> Result<T, Broken> {
    timeout(limit, waited).await.map_err(|_| Broken::Off)
}

/// The error for a refusal where the app needs something else than an answer.
pub(crate) fn refused(status: u16, body: &[u8]) -> AskError {
    let error = Refused::read(body).map_or_else(
        |_| format!("the host refused with status {status}"),
        |refused| refused.error,
    );
    AskError::Refused { status, error }
}
