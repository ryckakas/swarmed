//! Taking the phone off a host's list of paired devices, as its user asks for in the app (#869).
//!
//! - **It asks once, and says what it knows** ([`Unpaired`]). The app forgets the host either way, so
//!   all that matters is whether the user still has to take the phone off the list there.
//! - **Only the host's word counts as off the list:** its answer, or a definite "not paired", which
//!   it also ends the connection with, for a phone whose answer was lost. A host from before this
//!   request answers that nothing is here, and that takes no phone off any list.
//! - **It begins with an endpoint of its own making,** as a try that the app wants does (`kept.rs`):
//!   the user waits for it, and an old one may be waiting to dial its relay again.
//! - **It acts for this phone alone.** The key that its connection proves says who goes, and the
//!   request names nobody. A phone paired anew with the same host has another key, and so an
//!   endpoint and a [`Phone`] of its own, which nothing here touches.

use tokio::time::timeout;

use crate::asking::{AskError, OK};
use crate::call::Caller;
use crate::host::Host;
use crate::phone::{Phone, ReachError};
use crate::request::Request;

/// What came of [`Phone::unpair`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unpaired {
    /// The phone is not on the host's list of paired devices any more: the host said so.
    OffTheList,
    /// Nobody knows. The host was not reached, did not answer, cannot tell now, or is too old to be
    /// asked. The phone may still be on its list, where the user can take it off.
    NotConfirmed,
}

impl Phone {
    /// Has `host` take this phone off its list of paired devices, and closes the endpoint. It is
    /// over within about ten seconds.
    ///
    /// As [`Phone::reach`] does, it ends what this phone had open, and waits for a call that is
    /// under way. If the app has this phone do something else meanwhile, that goes on, and this is
    /// [`Unpaired::NotConfirmed`] unless the host has answered by then.
    ///
    /// Dropping it gives it up. The host may have done it by then.
    pub async fn unpair(&self, host: &Host) -> Unpaired {
        let turn = self.caller.next_turn();
        let within = self.caller.limits.unpair;
        let unpaired = timeout(within, self.caller.unpairs(turn, host)).await;
        self.caller.close_after(turn).await;
        unpaired.ok().flatten().unwrap_or(Unpaired::NotConfirmed)
    }
}

impl Caller {
    /// Reaches `host` and has it take the phone off its list. None once the app has asked for
    /// something else than what goes by `turn`.
    async fn unpairs(&self, turn: u64, host: &Host) -> Option<Unpaired> {
        // Where that is not for this to do any more, nothing below is either.
        let _still_ours = self.begins_anew(turn).await;
        let mut earlier = self.held(turn).await?;
        let link = match self.reach(turn, &mut earlier, host).await {
            Ok(link) => link,
            Err(ReachError::NotPaired) => return Some(Unpaired::OffTheList),
            Err(
                ReachError::TryAgain
                | ReachError::VersionsDoNotFit { .. }
                | ReachError::NotReached(_),
            ) => return Some(Unpaired::NotConfirmed),
        };
        let answer = link.ask(&Request::leave()).await;
        let off = match answer {
            Ok(answer) => answer.status == OK,
            Err(error) => error == AskError::NotPaired,
        };
        Some(if off {
            Unpaired::OffTheList
        } else {
            Unpaired::NotConfirmed
        })
    }
}
