//! The stream of events of one connection, as `GET /api/events` is over HTTP (`events.rs`).
//!
//! - **One for a connection.** A phone that listens anew has given up on the stream before, and may
//!   not have come to say so. So a second one ends the first ([`Listening`]).
//! - **It goes before files and answers,** so that a long conversation on its way holds no event
//!   up.
//! - **Nothing of terminals,** nor of the tasks' browsers and emulators, is followed for a phone. So
//!   a change of `remote_shell` changes nothing here, and ends nothing.
//! - **It ends** with the connection, once the phone is not paired any more, and once the phone has
//!   taken nothing for some time.

use std::sync::{Mutex, OnceLock, PoisonError};

use bytes::Bytes;
use hyper::StatusCode;
use tokio::sync::{mpsc, oneshot};

use super::answering::{Answering, head};
use super::limits::RequestLimits;
use crate::events::{Following, encoded};

/// The one stream of events that a connection has.
#[derive(Default)]
pub(super) struct Listening {
    now: Mutex<Option<oneshot::Sender<()>>>,
    /// Set with the first.
    began: OnceLock<()>,
}

impl Listening {
    /// Takes the place of the stream before, which hears that by its sender being dropped. Gives
    /// what this one hears it by.
    fn taken(&self) -> oneshot::Receiver<()> {
        let (goes_on, ends) = oneshot::channel();
        let mut now = self.now.lock().unwrap_or_else(PoisonError::into_inner);
        *now = Some(goes_on);
        drop(now);
        self.began.get_or_init(|| ());
        ends
    }

    /// Whether there was ever one.
    pub(super) fn was_there(&self) -> bool {
        self.began.get().is_some()
    }

    /// Says what `following` gives, until it ends, the phone goes, or another stream comes.
    pub(super) async fn listens(
        &self,
        answering: Answering,
        following: Following,
        limits: &RequestLimits,
    ) {
        let ends = self.taken();
        tokio::select! {
            biased;
            _ = ends => {}
            () = streamed(answering, following, limits) => {}
        }
    }
}

async fn streamed(mut answering: Answering, following: Following, limits: &RequestLimits) {
    answering.goes_first();
    let mut head = head(StatusCode::OK, "application/x-ndjson");
    let kept = ("Cache-Control".to_owned(), "no-store".to_owned());
    head.headers.extend([kept]);
    let Ok(head) = head.framed() else { return };
    if answering.says(&head, limits.events_silence).await.is_none() {
        return;
    }
    let (lines, mut waiting) = mpsc::channel::<Bytes>(limits.lines);
    let said = async {
        while let Some(line) = waiting.recv().await {
            answering.says(&line, limits.events_silence).await?;
        }
        Some(())
    };
    let followed = async {
        follows(following, lines).await;
        // What waits still is said first.
        std::future::pending::<()>().await;
    };
    let whole = tokio::select! {
        said = said => said,
        () = followed => None,
    };
    if whole.is_some() {
        answering.all_said();
    }
}

/// Puts each line of `following` where it waits for the phone, until there are no more.
async fn follows(mut following: Following, lines: mpsc::Sender<Bytes>) {
    while let Some(line) = following.next().await {
        if lines.send(encoded(&line)).await.is_err() {
            return;
        }
    }
}
