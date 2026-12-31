//! Waiting for a usage reader's answer, for a front end that asks and then prints, as the
//! command does: the window draws the figures as they arrive instead.
//!
//! The question and its answer are the reader's ([`UsageReader::refresh`],
//! [`UsageReader::answer`]); what is the same for every reader is here. The session's events
//! are listened to from before the question is asked. While a question is held back
//! (`UsageAsk::waits_until`), figures heard answer something else and are passed over:
//! Claude Code is asked at every start, and answers that from its copy of a minute ago. An
//! answer in several events is whole once its last one came, or once nothing more of it
//! followed its first: the events of one answer are recorded one after the other, at once, and
//! one whose last part is in a shape not known here has no last event.

use std::time::Duration;

use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;

use super::readers::{self, Answer, UsageReader};
use super::{AccountUsage, millis_now};
use crate::Core;
use crate::agent::{AgentEvent, Auth};
use crate::error::{Error, Result};
use crate::sessions::SessionEvent;

/// How long an answer may take once the question goes: the agent may have to start first.
const ANSWER_WAIT: Duration = Duration::from_secs(30);

/// How long the rest of an answer may take to follow its first part.
const REST_FOLLOWS: Duration = Duration::from_millis(500);

impl Core {
    /// Asks the session's usage reader as [`Core::session_usage_refresh`] does, waits for its
    /// whole answer, and returns the figures of the session's agent and account as they are
    /// then.
    ///
    /// A question held back is waited for, and then its answer. Must be called from within a
    /// tokio runtime.
    ///
    /// # Errors
    ///
    /// Whatever [`Core::session_usage_refresh`] refuses, [`Error::UsageRead`] with the
    /// reader's reason if it could not fetch the figures, and [`Error::UsageNotAnswered`] if
    /// no answer came in time.
    pub async fn session_usage_fresh(&self, id: i64, auth: Auth) -> Result<AccountUsage> {
        let session = self.session(id)?;
        let (agent, account) = (session.agent, session.account);
        let reader = readers::reader(&agent)?;
        let bus = self.subscribe();
        let ask = self.session_usage_refresh(id, auth)?;
        let held_back = ask.waits_until.map_or(0, |until| until - millis_now());
        let wait = Duration::from_millis(u64::try_from(held_back).unwrap_or(0)) + ANSWER_WAIT;
        let gone = move || gone_by(ask.waits_until, millis_now());
        tokio::time::timeout(wait, answered(reader, bus, id, gone))
            .await
            .map_err(|_| Error::UsageNotAnswered(agent.clone()))??;
        self.live.usage.of(&self.store, reader, account.as_deref())
    }
}

/// Whether a question that `waits_until` then has gone by `now`. One that is not held back went at
/// once.
fn gone_by(waits_until: Option<i64>, now: i64) -> bool {
    waits_until.is_none_or(|at| now >= at)
}

/// Waits until session `id` has recorded the reader's whole answer to a question, listening on
/// `bus`. `gone` says whether the question has gone yet.
pub(super) async fn answered(
    reader: &dyn UsageReader,
    mut bus: Receiver<SessionEvent>,
    id: i64,
    gone: impl Fn() -> bool,
) -> Result<()> {
    loop {
        let event = next(&mut bus, id).await;
        if let AgentEvent::UsageReadFailed { error } = event {
            return Err(Error::UsageRead(error));
        }
        // Figures heard before the question went answer something else.
        if !gone() {
            continue;
        }
        match reader.answer(&event) {
            Answer::Nothing => {}
            Answer::Whole => return Ok(()),
            Answer::Part => {
                let rest = rest(reader, &mut bus, id);
                tokio::time::timeout(REST_FOLLOWS, rest).await.ok();
                return Ok(());
            }
        }
    }
}

/// Waits for the last part of an answer whose first part came.
async fn rest(reader: &dyn UsageReader, bus: &mut Receiver<SessionEvent>, id: i64) {
    while reader.answer(&next(bus, id).await) != Answer::Whole {}
}

/// The next event session `id` recorded. Events missed on a stream that ran full are passed
/// over; one that closed gives no more, and the wait runs out.
async fn next(bus: &mut Receiver<SessionEvent>, id: i64) -> AgentEvent {
    loop {
        match bus.recv().await {
            Ok(heard) if heard.session_id == id => return heard.event,
            Ok(_) | Err(RecvError::Lagged(_)) => {}
            Err(RecvError::Closed) => std::future::pending().await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::gone_by;

    #[test]
    fn a_question_has_gone_from_the_moment_it_was_held_back_until() {
        let at = 1_000;
        assert!(!gone_by(Some(at), at - 1));
        assert!(gone_by(Some(at), at));
        assert!(gone_by(Some(at), at + 1));
        assert!(gone_by(None, at), "it was never held back");
    }
}
