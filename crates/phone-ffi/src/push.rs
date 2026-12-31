//! Notices for a phone whose app is closed or locked (#875): what the app asks a host about them over
//! a [`Kept`] link, and what a push says once the app has decrypted it.
//!
//! - **The types are here and not in `values.rs`,** by the same rules: each is taken apart case by
//!   case and field by field, so that a case that `crates/phone` adds does not compile.
//! - **Keys and secrets cross as text,** in base64url without padding, as the app's push library has
//!   them. None of them, no address and no name is in a `Debug` or an error.

use std::fmt;
use std::sync::Arc;

use crate::calls::{Broken, Held, Place, caught};
use crate::kept::Kept;
use crate::values::AskError;

/// How notices stand on a host for this phone.
#[derive(Clone, PartialEq, Eq, uniffi::Record)]
pub struct PushStanding {
    /// Whether the host's user has turned them on there.
    pub on: bool,
    /// The public half of the key that the host signs its pushes with. None while they are off.
    pub key: Option<String>,
    /// Whether the host has an address of this phone's that still works, as far as it knows.
    pub registered: bool,
}

/// Where and how this phone gets its pushes from one host.
#[derive(Clone, PartialEq, Eq, uniffi::Record)]
pub struct PushRegistration {
    /// Where the host sends them.
    pub address: String,
    /// The host's key that the phone got the address for, as [`PushStanding::key`] had it.
    pub signer: String,
    /// The public half of the key that they are encrypted for: 65 bytes.
    pub key: String,
    /// What the phone made up beside the key: 16 bytes.
    pub secret: String,
    /// The kinds that the user turned off on the phone, and which are not sent.
    pub off: Vec<WaitingKind>,
}

/// What came of a sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PushTried {
    /// Google took it, and will hand it to the phone.
    Sent,
    /// Google does not know the phone's address any more, so the phone needs another.
    Gone,
    /// The host did not reach Google, or that did not take it now.
    NotReached,
    /// An outcome this version does not know: nobody can say whether a sample comes.
    Unknown,
}

/// Why a host did not do what it was asked about notices.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
#[error("{self:?}")]
pub enum PushError {
    /// The host is from before there were notices for a phone whose app is closed or locked.
    TooOld,
    /// The signer, the key or the secret of a [`PushRegistration`] is none. **Not done:** nothing was
    /// sent, and the same would not be sent the next time either. It says neither which of them it is
    /// nor what it was.
    Unreadable,
    /// There is no answer, or the host refused, or the call broke off with a bug.
    Asked {
        /// Which of these, and whether it was done.
        why: AskError,
    },
}

/// Telling the host another push address while the link rests, from [`Kept::push_register_at_rest`].
///
/// It goes on by itself, also while nobody asks what came of it, and ends once Kotlin has let go of
/// this.
#[derive(uniffi::Object)]
pub struct RegisteringAtRest(Held<swarmed_phone::RegisteringAtRest>);

/// What a push says.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum Pushed {
    /// All that waits on the host now, in place of what it said before, also if that is nothing.
    Waits {
        /// Which of two pushes is the newer one: it is higher in each than in the one before.
        number: i64,
        /// The sessions that wait, the most pressing first.
        waits: Vec<Waiting>,
        /// How many more wait than `waits` has.
        more: i64,
    },
    /// The sample that the user asked for.
    Sample,
    /// The host's user has revoked this phone, so it is not paired any more.
    NotPaired,
    /// Something waits, and this version cannot tell what.
    SomethingWaits,
    /// Something that this version knows nothing of, and does nothing for.
    Unknown,
}

/// One session that waits for the user.
#[derive(Clone, PartialEq, Eq, uniffi::Record)]
pub struct Waiting {
    /// The session, by its id on the host.
    pub session: i64,
    /// Its title. It may be empty, as every name here may.
    pub title: String,
    /// The name of its repository. A chat has none.
    pub repository: Option<String>,
    /// The name of its task, or of the chat.
    pub task: String,
    /// Why it waits.
    pub kind: WaitingKind,
    /// When it came to wait in this way, in seconds since 1970.
    pub since: i64,
    /// Whether the user has seen in the app already that it waits.
    pub quiet: bool,
}

/// Why a session waits for the user, the most pressing first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum WaitingKind {
    /// It asks for a decision.
    NeedsYou,
    /// Its agent stopped with an error.
    Failed,
    /// Its agent has finished, and nobody has looked at the answer yet.
    Finished,
}

#[uniffi::export]
impl Kept {
    /// How notices stand for this phone, and with which key the host signs them. It waits up to half
    /// a minute for a link, and the other three do not.
    pub async fn push_standing(&self) -> Result<PushStanding, PushError> {
        let standing = self.link.call(async |kept| kept.push_standing().await);
        Ok(standing.await??.into())
    }

    /// Tells the host where and how this phone gets its pushes, in place of what it said before.
    ///
    /// Refused with `409` if notices stand otherwise by now than [`Kept::push_standing`] said.
    pub async fn push_register(&self, to: PushRegistration) -> Result<(), PushError> {
        let registered = self.link.call(async move |kept| {
            let to = to.read().ok_or(PushError::Unreadable)?;
            Ok(kept.push_register(&to).await?)
        });
        registered.await?
    }

    /// The same while the link rests ([`Kept::rest`]), for a job that runs while the app is closed
    /// or locked: over a connection of its own, of which nobody else hears, and which ends with
    /// this. It begins at once, is over within about twenty seconds, and is not tried again.
    ///
    /// While the link does not rest, and beside another of these, it is [`AskError::NotSent`] from
    /// the start. The link rests on whatever comes of it, also after [`AskError::NotPaired`].
    ///
    /// What this itself throws is [`PushError::Unreadable`] or [`AskError::Broke`], and nothing has
    /// begun then.
    pub fn push_register_at_rest(
        &self,
        to: PushRegistration,
    ) -> Result<Arc<RegisteringAtRest>, PushError> {
        let to = to.read().ok_or(PushError::Unreadable)?;
        let (runs, kept) = (self.link.runs.clone(), self.link.it());
        let begun = caught(|| runs.within(|| kept.push_register_at_rest(&to)))?;
        Ok(Arc::new(RegisteringAtRest(Held::new(
            runs,
            Arc::new(begun),
        ))))
    }

    /// Has the host forget where this phone gets its pushes, and send it none.
    pub async fn push_end(&self) -> Result<(), PushError> {
        let ended = self.link.call(async |kept| kept.push_end().await);
        Ok(ended.await??)
    }

    /// Has the host send this phone a sample, which may take half a minute.
    pub async fn push_try(&self) -> Result<PushTried, PushError> {
        let tried = self.link.call(async |kept| kept.push_try().await);
        Ok(tried.await??.into())
    }
}

#[uniffi::export]
impl RegisteringAtRest {
    /// Waits until it is over, and says what came of it. By then nothing of it is open any more,
    /// unless something ended it: this then says so at once.
    ///
    /// It may be given up and asked again: the answer stays. That alone does not end it.
    pub async fn answered(&self) -> Result<(), PushError> {
        let answered = self.0.call(async |begun| begun.answered().await);
        Ok(answered.await??)
    }

    /// Ends it, and nothing else: not the link, nor its rest, nor another of these. Whoever waits for
    /// the answer hears at once: [`AskError::NotSent`] as long as the request had not gone out whole,
    /// and [`AskError::NoAnswer`] from then on. [`Kept::try_now`] ends it in the same way.
    ///
    /// Once it is over, this does nothing. That it broke is for the app's log.
    pub fn end(&self) -> Result<(), Broken> {
        self.0.tells(swarmed_phone::RegisteringAtRest::end)
    }
}

/// Reads a push once it is decrypted. One that cannot be read is [`Pushed::SomethingWaits`].
///
/// That it broke is for the app's log. The app then does as after [`Pushed::SomethingWaits`].
#[uniffi::export]
pub fn read_push(decrypted: Vec<u8>) -> Result<Pushed, Broken> {
    Ok(caught(move || {
        swarmed_phone::Pushed::read(&decrypted).into()
    })?)
}

impl PushRegistration {
    /// The same for `crates/phone`, or none if the signer, the key or the secret is not one.
    ///
    /// Where the address leads is for the host to see: it takes those of Google's push service alone.
    fn read(self) -> Option<swarmed_phone::PushRegistration> {
        let Self {
            address,
            signer,
            key,
            secret,
            off,
        } = self;
        Some(swarmed_phone::PushRegistration {
            address: swarmed_phone::PushAddress::new(address),
            signer: swarmed_phone::PushKey::read(&signer)?,
            key: swarmed_phone::PushKey::read(&key)?,
            secret: swarmed_phone::PushSecret::read(&secret)?,
            off: off.into_iter().map(Into::into).collect(),
        })
    }
}

impl From<swarmed_phone::PushStanding> for PushStanding {
    fn from(standing: swarmed_phone::PushStanding) -> Self {
        let swarmed_phone::PushStanding {
            on,
            key,
            registered,
        } = standing;
        Self {
            on,
            key: key.map(|key| key.written()),
            registered,
        }
    }
}

impl From<swarmed_phone::PushTried> for PushTried {
    fn from(tried: swarmed_phone::PushTried) -> Self {
        match tried {
            swarmed_phone::PushTried::Sent => Self::Sent,
            swarmed_phone::PushTried::Gone => Self::Gone,
            swarmed_phone::PushTried::NotReached => Self::NotReached,
            swarmed_phone::PushTried::Unknown => Self::Unknown,
        }
    }
}

impl From<swarmed_phone::PushError> for PushError {
    fn from(error: swarmed_phone::PushError) -> Self {
        match error {
            swarmed_phone::PushError::TooOld => Self::TooOld,
            swarmed_phone::PushError::Asked(why) => Self::Asked { why: why.into() },
        }
    }
}

impl From<Place> for PushError {
    fn from(place: Place) -> Self {
        Self::Asked { why: place.into() }
    }
}

impl From<swarmed_phone::Pushed> for Pushed {
    fn from(pushed: swarmed_phone::Pushed) -> Self {
        match pushed {
            swarmed_phone::Pushed::Waits(swarmed_phone::Waits {
                number,
                waits,
                more,
            }) => Self::Waits {
                number,
                waits: waits.into_iter().map(Into::into).collect(),
                // Kotlin would read a higher one as less than none.
                more: i64::try_from(more).unwrap_or(i64::MAX),
            },
            swarmed_phone::Pushed::Sample => Self::Sample,
            swarmed_phone::Pushed::NotPaired => Self::NotPaired,
            swarmed_phone::Pushed::SomethingWaits => Self::SomethingWaits,
            swarmed_phone::Pushed::Unknown => Self::Unknown,
        }
    }
}

impl From<swarmed_phone::Waiting> for Waiting {
    fn from(waiting: swarmed_phone::Waiting) -> Self {
        let swarmed_phone::Waiting {
            session,
            title,
            repository,
            task,
            kind,
            since,
            quiet,
        } = waiting;
        Self {
            session,
            title,
            repository,
            task,
            kind: kind.into(),
            since,
            quiet,
        }
    }
}

impl From<swarmed_phone::WaitingKind> for WaitingKind {
    fn from(kind: swarmed_phone::WaitingKind) -> Self {
        match kind {
            swarmed_phone::WaitingKind::NeedsYou => Self::NeedsYou,
            swarmed_phone::WaitingKind::Failed => Self::Failed,
            swarmed_phone::WaitingKind::Finished => Self::Finished,
        }
    }
}

impl From<WaitingKind> for swarmed_phone::WaitingKind {
    fn from(kind: WaitingKind) -> Self {
        match kind {
            WaitingKind::NeedsYou => Self::NeedsYou,
            WaitingKind::Failed => Self::Failed,
            WaitingKind::Finished => Self::Finished,
        }
    }
}

/// Without the host's key.
impl fmt::Debug for PushStanding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PushStanding")
            .field("on", &self.on)
            .field("registered", &self.registered)
            .finish_non_exhaustive()
    }
}

/// Without the address, the keys and the secret, with which others could show notices.
impl fmt::Debug for PushRegistration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PushRegistration").finish_non_exhaustive()
    }
}

/// Without where the phone gets its pushes.
impl fmt::Debug for RegisteringAtRest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RegisteringAtRest").finish_non_exhaustive()
    }
}

/// Without the names, which are the user's or an agent's.
impl fmt::Debug for Waiting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Waiting")
            .field("session", &self.session)
            .field("kind", &self.kind)
            .field("since", &self.since)
            .finish_non_exhaustive()
    }
}
