//! The one thing that a link does while it rests: telling the host another push address (#876).
//!
//! Google may give the phone another address while the app is closed. A host that does not hear of
//! that sends its notices to one that is gone, until the user opens the app again. So a job of the
//! system's has the link tell the host, once ([`Kept::push_register_at_rest`]).
//!
//! - **The task that keeps the link does it,** since while the link rests that alone opens an
//!   endpoint and lets go of it. Two with one key would take the relay from each other.
//! - **The link rests on.** Nobody is told of the connection, nothing else is asked over it, and what
//!   waits for a link goes on waiting, with its time standing still. What the host says over it is not
//!   heard either: it names its relays to every phone that comes in, so none is lost.
//! - **Whatever else is wanted comes first:** the app's wish for a try, its end, something else that
//!   the phone is to do, or a job that is given up. Each ends this at once, and the endpoint is gone
//!   before another opens.
//! - **What is not known is said.** Until the host has let the phone in, it was told nothing. If this
//!   ends after that without an answer, nobody knows.
//! - **The app hears what came of it only once nothing is open any more.** Its job is over then, and
//!   the system may stop the app at once. The goodbye would never go out, and the host would take the
//!   phone for one that is connected, which gets no notices, until the connection has run out.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use swarmed_protocol::PushRegistration;
use tokio::runtime::Handle;
use tokio::sync::{Mutex as OneAtATime, Notify, oneshot};
use tokio::time::{Instant, sleep, sleep_until};

use super::{Keeping, Kept};
use crate::asking::AskError;
use crate::call::Caller;
use crate::link::Link;
use crate::phone::ReachError;
use crate::push::PushError;

type Came = Result<(), PushError>;

/// What the app has a link at rest do. Dropping it tells the app what came of it, so that nobody
/// waits in vain, whatever ends it.
pub(super) struct Errand {
    to: PushRegistration,
    until: Instant,
    came: Came,
    tells: Option<oneshot::Sender<Came>>,
}

/// Where an errand waits until the link has come to rest.
#[derive(Default)]
pub(super) struct Errands {
    one: OneAtATime<()>,
    waits: Mutex<Option<Errand>>,
    comes: Notify,
}

/// Lets go of the endpoint where an errand ends together with its task, as by [`Kept::end`]. Nobody
/// else would, since a link at rest has none.
struct LetsGo {
    caller: Arc<Caller>,
    turn: u64,
    is_gone: bool,
}

impl Kept {
    /// Tells the host where and how this phone gets its pushes, as [`Kept::push_register`] does, but
    /// over a connection of its own that ends with it, and only while the link rests
    /// ([`Kept::rest`]). It is for a job that runs while the app is closed.
    ///
    /// It is over within about twenty seconds, and is not tried again. While a link is wanted, and
    /// beside another of these, it is [`AskError::NotSent`] at once. So it is if [`Kept::try_now`]
    /// or anything else ends it before the host has let the phone in. If it ends after that without
    /// an answer, it is [`AskError::NoAnswer`].
    ///
    /// The link stands and rests as before whatever comes of it, [`AskError::NotPaired`] included:
    /// the next try finds that out by itself.
    ///
    /// Dropping it gives it up. The host may have done it by then.
    pub async fn push_register_at_rest(&self, to: &PushRegistration) -> Result<(), PushError> {
        let Ok(_the_only_one) = self.keeping.errands.one.try_lock() else {
            return Err(AskError::NotSent.into());
        };
        let came = self.keeping.takes_on(to)?.await;
        came.unwrap_or_else(|_| Err(AskError::NotSent.into()))
    }
}

impl Keeping {
    /// Leaves an errand for the task that keeps the link, and gives where to hear what came of it.
    fn takes_on(&self, to: &PushRegistration) -> Result<oneshot::Receiver<Came>, AskError> {
        // Whoever ends the rest or the link empties this after that. So either they find what is
        // left here, or it is seen here that it is too late.
        let mut waits = self.errands.waits();
        let state = self.state.borrow();
        if state.is_over() || !*self.rests.borrow() {
            return Err(state.link().err().unwrap_or(AskError::NotSent));
        }
        let (tells, hears) = oneshot::channel();
        *waits = Some(Errand {
            to: to.clone(),
            until: Instant::now() + self.caller.limits.at_rest,
            came: Err(AskError::NotSent.into()),
            tells: Some(tells),
        });
        self.errands.comes.notify_one();
        Ok(hears)
    }

    /// Does the next errand while the link rests, and lets go of all that it opened before the app
    /// hears what came of it.
    pub(super) async fn runs(&self, errand: Option<Errand>) {
        let Some(mut errand) = errand else {
            return;
        };
        let mut endpoint = LetsGo {
            caller: Arc::clone(&self.caller),
            turn: self.turn,
            is_gone: false,
        };
        if self.tells_the_host(&mut errand).await {
            let earlier = self.takes_earlier().await;
            self.ends(earlier).await;
        }
        // What is not this one's to let go of is seen by who waits for the next.
        let _still_ours = self.caller.begins_anew(self.turn).await;
        endpoint.is_gone = true;
    }

    /// Reaches the host and tells it, unless something ends that before. Says whether there may be
    /// somebody to say goodbye to: not where the phone was not let in, or the host has ended it.
    async fn tells_the_host(&self, errand: &mut Errand) -> bool {
        let Errand {
            to,
            until,
            came,
            tells,
        } = errand;
        let told = async {
            let link = self.is_let_in(came).await?;
            *came = Err(AskError::NoAnswer.into());
            *came = link.push_register(to).await;
            Some(link.has_ended().is_none())
        };
        tokio::select! {
            // The end first: what is only looked at has begun, and may open something.
            biased;
            () = self.has_to_end(*until, tells.as_mut()) => true,
            is_there = told => is_there.unwrap_or(false),
        }
    }

    /// The link to the host, or none and in `came` what that is to the app: only a definite "not
    /// paired" is told apart.
    async fn is_let_in(&self, came: &mut Came) -> Option<Link> {
        let reached = self.reaches().await?;
        if matches!(reached, Err(ReachError::NotPaired)) {
            *came = Err(AskError::NotPaired.into());
        }
        reached.ok()
    }

    /// Waits until an errand is not to go on: something else is wanted, its time is over, or nobody
    /// waits for it any more.
    async fn has_to_end(&self, until: Instant, tells: Option<&mut oneshot::Sender<Came>>) {
        let given_up = async {
            tells?.closed().await;
            Some(())
        };
        tokio::select! {
            () = self.caller.is_past(self.turn) => {}
            () = self.comes_to_rest(false) => {}
            () = sleep_until(until) => {}
            _given_up = given_up => {}
        }
    }
}

impl Errands {
    fn waits(&self) -> MutexGuard<'_, Option<Errand>> {
        self.waits.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for the next errand. None for one that was given up by the time it is looked at.
    pub(super) async fn next(&self) -> Option<Errand> {
        self.comes.notified().await;
        self.waits().take()
    }

    /// Gives up what waits, once the link does not rest any more or is over.
    pub(super) fn give_up(&self) {
        let waited = self.waits().take();
        drop(waited);
    }
}

impl Drop for Errand {
    fn drop(&mut self) {
        if let Some(tells) = self.tells.take() {
            // An error says that nobody waits for it any more.
            let _given_up = tells.send(self.came.clone());
        }
    }
}

impl Drop for LetsGo {
    fn drop(&mut self) {
        // Without a runtime all of it is gone already.
        let (false, Ok(on)) = (self.is_gone, Handle::try_current()) else {
            return;
        };
        let (caller, turn) = (Arc::clone(&self.caller), self.turn);
        on.spawn(async move {
            // The connection has ended with the task, and the word of that goes out first.
            sleep(caller.limits.farewell).await;
            let _still_ours = caller.begins_anew(turn).await;
        });
    }
}
