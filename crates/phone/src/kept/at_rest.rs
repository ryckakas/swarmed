//! The one thing that a link does while it rests: telling the host another push address (#876).
//!
//! Google may give the phone another address while the app is closed or locked. A host that does
//! not hear of that sends its notices to one that is gone, until the user opens the app again. So a
//! job of the system's has the link tell the host, once ([`Kept::push_register_at_rest`]).
//!
//! - **The task that keeps the link does it,** since while the link rests that alone opens an
//!   endpoint and lets go of it. Two with one key would take the relay from each other.
//! - **The link rests on.** Nobody is told of the connection, nothing else is asked over it, and what
//!   waits for a link goes on waiting, with its time standing still. What the host says over it is not
//!   heard either: it names its relays to every phone that comes in, so none is lost.
//! - **Whatever else is wanted comes first:** the app's wish for a try, its end, something else that
//!   the phone is to do, or that the app ends this ([`RegisteringAtRest::end`]), as when the system
//!   stops its job. Each ends this at once, and the endpoint is gone before another opens.
//! - **What is not known is said.** Until the request has gone out whole, the host was told nothing,
//!   and the job may come again. If this ends after that without an answer, nobody knows.
//! - **The app hears what came of it only once nothing is open any more.** Its job is over then, and
//!   the system may stop the app at once. The goodbye would never go out, and the host would take the
//!   phone for one that is connected, which gets no notices, until the connection has run out.
//! - **Where it was ended, the app hears at once,** and the goodbye goes out behind that if it still
//!   can. The system gives a job that it stops a moment and no more, and whether the host was told
//!   matters longer than for how long it takes the phone for connected.

use std::convert::Infallible;
use std::fmt;
use std::future::pending;
use std::pin::pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use swarmed_protocol::PushRegistration;
use tokio::runtime::Handle;
use tokio::sync::{Mutex as OneAtATime, Notify, OwnedMutexGuard, watch};
use tokio::time::{Instant, sleep, sleep_until};

use super::{Keeping, Kept};
use crate::asking::AskError;
use crate::call::Caller;
use crate::link::{Ended, Link};
use crate::phone::ReachError;
use crate::push::PushError;

type Came = Result<(), PushError>;

/// Telling the host another push address while the link rests, from [`Kept::push_register_at_rest`].
///
/// It goes on by itself, also while nobody asks what came of it. Dropping it ends it, and so does
/// [`RegisteringAtRest::end`].
pub struct RegisteringAtRest {
    came: watch::Receiver<Option<Came>>,
    off: watch::Sender<bool>,
    errands: Arc<Errands>,
}

/// What the app has a link at rest do. Dropping it tells the app what came of it, so that nobody
/// waits in vain, whatever ends it.
pub(super) struct Errand {
    to: PushRegistration,
    until: Instant,
    came: Came,
    /// Whether the app has ended it, or let go of what could.
    off: watch::Receiver<bool>,
    /// Who hears what came of it, until they have.
    hears: Option<Hears>,
}

struct Hears {
    came: watch::Sender<Option<Came>>,
    only_one: OwnedMutexGuard<()>,
}

/// Where an errand waits until the link has come to rest.
#[derive(Default)]
pub(super) struct Errands {
    one: Arc<OneAtATime<()>>,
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
    /// ([`Kept::rest`]). It is for a job that runs while the app is closed or locked.
    ///
    /// It begins at once, is over within about twenty seconds, and is not tried again. While a link
    /// is wanted, and beside another of these, it is [`AskError::NotSent`] from the start. If
    /// [`RegisteringAtRest::end`], [`Kept::try_now`] or anything else ends it, it is
    /// [`AskError::NotSent`] as long as the request had not gone out whole, and else
    /// [`AskError::NoAnswer`].
    ///
    /// The link stands and rests as before whatever comes of it, [`AskError::NotPaired`] included:
    /// the next try finds that out by itself.
    #[must_use = "dropping it ends it"]
    pub fn push_register_at_rest(&self, to: &PushRegistration) -> RegisteringAtRest {
        let (off, is_off) = watch::channel(false);
        let came = self.keeping.takes_on(to, is_off);
        RegisteringAtRest {
            came: came.unwrap_or_else(|error| watch::channel(Some(Err(error.into()))).1),
            off,
            errands: Arc::clone(&self.keeping.errands),
        }
    }
}

impl RegisteringAtRest {
    /// Waits until it is over, and says what came of it. By then nothing of it is open any more,
    /// unless something ended it: this then says so at once.
    ///
    /// It may be dropped and asked again: the answer stays.
    pub async fn answered(&self) -> Result<(), PushError> {
        let mut came = self.came.clone();
        let came = came.wait_for(Option::is_some).await;
        let came = came.ok().and_then(|came| came.clone());
        came.unwrap_or_else(|| Err(AskError::NoAnswer.into()))
    }

    /// Ends it, and nothing else: not the link, nor its rest, nor another of these. Whoever waits for
    /// the answer hears at once whether the request had gone out. Once it is over, this does nothing.
    pub fn end(&self) {
        // In this order: one that is taken up meanwhile finds that it was ended.
        self.off.send_replace(true);
        self.errands.gives_up_ended();
    }
}

impl Keeping {
    /// Leaves an errand for the task that keeps the link, and gives where to hear what came of it.
    fn takes_on(
        &self,
        to: &PushRegistration,
        off: watch::Receiver<bool>,
    ) -> Result<watch::Receiver<Option<Came>>, AskError> {
        let only_one = Arc::clone(&self.errands.one).try_lock_owned();
        let only_one = only_one.map_err(|_another| AskError::NotSent)?;
        // Whoever ends the rest or the link empties this after that. So either they find what is
        // left here, or it is seen here that it is too late.
        let mut waits = self.errands.waits();
        let state = self.state.borrow();
        if state.is_over() || !*self.rests.borrow() {
            return Err(state.link().err().unwrap_or(AskError::NotSent));
        }
        let (tells, came) = watch::channel(None);
        *waits = Some(Errand {
            to: to.clone(),
            until: Instant::now() + self.caller.limits.at_rest,
            came: Err(AskError::NotSent.into()),
            off,
            hears: Some(Hears {
                came: tells,
                only_one,
            }),
        });
        self.errands.comes.notify_one();
        Ok(came)
    }

    /// Does the next errand while the link rests, and lets go of all that it opened. The app hears
    /// what came of it after that, or at once where the errand was called off.
    pub(super) async fn runs(&self, errand: Option<Errand>) {
        let Some(mut errand) = errand else {
            return;
        };
        let mut endpoint = LetsGo {
            caller: Arc::clone(&self.caller),
            turn: self.turn,
            is_gone: false,
        };
        let is_there = self.tells_the_host(&mut errand).await;
        tokio::select! {
            biased;
            () = self.lets_go(is_there) => {}
            never = self.tells_once_called_off(&mut errand) => match never {},
        }
        endpoint.is_gone = true;
    }

    /// Ends what an errand has opened, with a goodbye if there may be somebody to hear it.
    async fn lets_go(&self, is_there: bool) {
        if is_there {
            let earlier = self.takes_earlier().await;
            self.ends(earlier).await;
        }
        // What is not this one's to let go of is seen by who waits for the next.
        let _still_ours = self.caller.begins_anew(self.turn).await;
    }

    /// Has the app hear what came of `errand` as soon as that is called off.
    async fn tells_once_called_off(&self, errand: &mut Errand) -> Infallible {
        self.is_called_off(&mut errand.off).await;
        errand.tells();
        pending().await
    }

    /// Reaches the host and tells it, unless something ends that before. Says whether there may be
    /// somebody to say goodbye to: not where the phone was not let in, or the host has ended it.
    async fn tells_the_host(&self, errand: &mut Errand) -> bool {
        let Errand {
            to,
            until,
            came,
            off,
            ..
        } = errand;
        let mut has_to_end = pin!(self.has_to_end(*until, off));
        let link = tokio::select! {
            // The end first: what is only looked at has begun, and may open something.
            biased;
            () = &mut has_to_end => return true,
            link = self.is_let_in(came) => link,
        };
        let Some(link) = link else {
            return false;
        };
        // For where all of this ends with its task, and nobody can say how far it got.
        *came = Err(AskError::NoAnswer.into());
        let mut told = pin!(link.push_register(to));
        *came = tokio::select! {
            biased;
            () = &mut has_to_end => {
                // It then says at once whether all of it had gone out.
                link.end();
                told.await
            }
            came = &mut told => came,
        };
        matches!(link.has_ended(), None | Some(Ended::ByPhone))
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

    /// Waits until an errand is not to go on: it is called off, or its time is over.
    async fn has_to_end(&self, until: Instant, off: &mut watch::Receiver<bool>) {
        tokio::select! {
            () = self.is_called_off(off) => {}
            () = sleep_until(until) => {}
        }
    }

    /// Waits until something else is wanted than an errand, or the app has ended it.
    async fn is_called_off(&self, off: &mut watch::Receiver<bool>) {
        tokio::select! {
            () = self.caller.is_past(self.turn) => {}
            () = self.comes_to_rest(false) => {}
            _ended = off.wait_for(|off| *off) => {}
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

    /// Gives up what waits, if the app has ended it.
    fn gives_up_ended(&self) {
        let ended = self.waits().take_if(|errand| *errand.off.borrow());
        drop(ended);
    }
}

impl Errand {
    /// Has the app hear what came of it, unless it has.
    fn tells(&mut self) {
        if let Some(Hears { came, only_one }) = self.hears.take() {
            // First, since whoever hears may have the next one done at once.
            drop(only_one);
            came.send_replace(Some(self.came.clone()));
        }
    }
}

impl Drop for Errand {
    fn drop(&mut self) {
        self.tells();
    }
}

impl Drop for RegisteringAtRest {
    fn drop(&mut self) {
        self.end();
    }
}

/// Without where the phone gets its pushes.
impl fmt::Debug for RegisteringAtRest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RegisteringAtRest").finish_non_exhaustive()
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
