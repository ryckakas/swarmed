//! Going on with a session whose agent stopped with an error (#643).
//!
//! An agent that exits with an error (an overloaded API, a crash) or is ended from outside leaves
//! its session `errored` and the work where it stopped. The user can have it carry on without
//! writing anything: its agent is started again, continuing its conversation, and sent
//! [`CONTINUE_MESSAGE`], as the continuation after a usage limit sends it (`continuation.rs`).
//!
//! - **Never as typed.** The message is recorded with `after_error`
//!   ([`AgentEvent::UserMessage`](crate::agent::AgentEvent::UserMessage)), so it is Swarmed's
//!   and never passes for the user's words: front ends say it was sent when the user chose to
//!   go on.
//! - **The user's act, now.** It goes at once, as a message the user sends does, not through
//!   the queue: what waits there goes after it, once its turn ends well. And as a message the
//!   user writes, it wakes a snoozed session (`snooze.rs`).
//! - **Only from an error.** Refused for a session whose status is not `errored`
//!   ([`Error::NotErrored`]): an idle, working or waiting one has nothing to go on from, and a
//!   second press finds the first one's turn under way. Refused for a closed session
//!   ([`Error::SessionClosed`]), and while another Swarmed runs it ([`Error::RunsElsewhere`]):
//!   the user acts here and now, so nothing is left waiting for that one, as a continuation
//!   is left.
//! - **One at a time.** An agent that ends before it took the message in leaves it waiting, first
//!   in the queue (`sessions/handover.rs`). Going on again sends one in its place, not one more.
//! - **Its own word.** Front ends call it "Go on" in every style, apart from waking a snoozed
//!   session, which is not about an error at all.

use crate::agent::Auth;
use crate::error::{Error, Result};
use crate::sessions::{Origin, SessionStatus};
use crate::{CONTINUE_MESSAGE, Core, queue};

impl Core {
    /// Goes on with a session whose agent stopped with an error: starts its agent again,
    /// continuing its conversation, and sends it [`CONTINUE_MESSAGE`], recorded as sent when
    /// the user chose to go on. Refused unless the session stopped with an error
    /// ([`Error::NotErrored`]), for a closed session, and while another Swarmed runs it
    /// ([`Error::RunsElsewhere`]). Must be called from within a tokio runtime.
    pub fn session_go_on(&self, id: i64, auth: Auth) -> Result<()> {
        let session = self.session(id)?;
        if self.store().session_is_closed(id)? {
            return Err(Error::SessionClosed(id));
        }
        // Its status here says nothing of the run there.
        self.none_run_elsewhere(&[id])?;
        if session.status != SessionStatus::Errored {
            return Err(Error::NotErrored(id));
        }
        let earlier = self.live.queues.take_after_error(id);
        // What was to be told with those is told with this one.
        let along: Vec<String> = earlier.iter().filter_map(|it| it.along.clone()).collect();
        let origin = Origin {
            after_error: true,
            along: (!along.is_empty()).then(|| along.join("\n\n")),
            ..Origin::default()
        };
        let sent = self.send_starting((id, auth), CONTINUE_MESSAGE, &origin);
        if earlier.is_empty() {
            return sent.map(drop);
        }
        // Where this one did not go, they still have to.
        let kept = earlier.into_iter().rev().filter(|_| sent.is_err());
        kept.for_each(|message| self.live.queues.put_back(id, message));
        queue::publish(&self.store, &self.live, id)?;
        sent.map(drop)
    }
}
