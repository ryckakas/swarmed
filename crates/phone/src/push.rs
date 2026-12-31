//! How the app gets its notices while it is closed or locked (#874): asking a host how they stand,
//! telling it where they go, ending them, asking for a sample, and reading a push once the app has
//! decrypted it. What each holds is in `push.rs` of [`swarmed_protocol`], and none of its secrets is
//! in a `Debug` or an error here.
//!
//! - **A host that is too old is told apart** ([`PushError::TooOld`]). It answers that nothing is here,
//!   and no other host does at these paths. Everything else is an [`AskError`], a refusal with the
//!   host's words among them.
//! - **How they stand only reads,** so over a [`Kept`] link it waits for one and is asked once more. The
//!   others are asked once, as whatever does something is. All of them may be asked again by the app:
//!   the same registration changes nothing, and what has ended is ended.
//! - **Another address reaches the host also while the app is closed or locked,** over a connection
//!   of its own ([`Kept::push_register_at_rest`], `kept/at_rest.rs`).
//! - **A sample may take half a minute,** since the host waits for Google's answer.
//! - **A push that cannot be read says that something waits** ([`Pushed::SomethingWaits`]): the host
//!   sent it for a reason, and nobody can be asked back.

use swarmed_protocol::{
    Door, Method, PUSH_END_PATH, PUSH_TRY_PATH, Push, PushRegistration, PushStanding, PushTried,
    Waits,
};

use crate::answer::Answer;
use crate::asking::{AskError, OK, refused};
use crate::kept::Kept;
use crate::link::Link;
use crate::request::Request;

/// The status with which a host says that it knows nothing of what it was asked for.
const NOTHING_HERE: u16 = 404;

/// Why a host did not do what it was asked about notices.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PushError {
    /// The host is from before there were notices for a phone whose app is closed or locked.
    #[error("Swarmed on this host is too old for notices on a locked phone")]
    TooOld,
    /// There is no answer, or the host refused: [`AskError::Refused`] has its status and its words.
    #[error(transparent)]
    Asked(#[from] AskError),
}

/// What a push says, for the app to act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pushed {
    /// What waits on the host now, in place of all that it said before, also if that is nothing.
    Waits(Waits),
    /// The sample that the user asked for.
    Sample,
    /// The host's user has revoked this phone, so it is not paired any more (#876).
    NotPaired,
    /// Something waits, and this app cannot tell what.
    SomethingWaits,
    /// Something this app knows nothing of, and does nothing for.
    Unknown,
}

impl Pushed {
    /// Reads a push once it is decrypted.
    #[must_use]
    pub fn read(decrypted: &[u8]) -> Self {
        match Push::read(decrypted) {
            Ok(Push::Waits(waits)) => Self::Waits(waits),
            Ok(Push::Sample) => Self::Sample,
            Ok(Push::NotPaired) => Self::NotPaired,
            Ok(Push::Unknown) => Self::Unknown,
            Err(_) => Self::SomethingWaits,
        }
    }
}

impl Link {
    /// How notices stand for this phone, and with which key the host signs them.
    pub async fn push_standing(&self) -> Result<PushStanding, PushError> {
        let body = self.push(Method::Get, "/", Vec::new()).await?;
        PushStanding::read(&body).map_err(|_| AskError::NotUnderstood.into())
    }

    /// Tells the host where and how this phone gets its pushes, in place of what it said before.
    ///
    /// Refused with `409` if notices stand otherwise by now than [`Link::push_standing`] said: they are
    /// off, or the host has another key than the one the address is for. Then that is asked again.
    pub async fn push_register(&self, to: &PushRegistration) -> Result<(), PushError> {
        // Text and lists of it always have a form in JSON.
        let body = serde_json::to_vec(to).unwrap_or_default();
        self.push(Method::Post, "/", body).await.map(drop)
    }

    /// Has the host forget where this phone gets its pushes, and send it none.
    pub async fn push_end(&self) -> Result<(), PushError> {
        let ended = self.push(Method::Post, PUSH_END_PATH, Vec::new()).await;
        ended.map(drop)
    }

    /// Has the host send this phone a sample, and says what came of that.
    pub async fn push_try(&self) -> Result<PushTried, PushError> {
        let tried = self.push(Method::Post, PUSH_TRY_PATH, Vec::new()).await;
        Ok(PushTried::read(&tried?))
    }

    /// Asks at the door for pushes, and gives the body of the answer.
    async fn push(&self, method: Method, path: &str, body: Vec<u8>) -> Result<Vec<u8>, PushError> {
        let request = Request::new(Door::Push, method, path).with_body(body);
        let Answer { status, body, .. } = self.ask(&request).await?;
        match status {
            OK => Ok(body),
            NOTHING_HERE => Err(PushError::TooOld),
            _ => Err(refused(status, &body).into()),
        }
    }
}

impl Kept {
    /// The same as [`Link::push_standing`], once there is a link: it waits for one as whatever only
    /// reads does.
    pub async fn push_standing(&self) -> Result<PushStanding, PushError> {
        self.reads(|link| async move { link.push_standing().await })
            .await
    }

    /// The same as [`Link::push_register`], and not sent without a link.
    pub async fn push_register(&self, to: &PushRegistration) -> Result<(), PushError> {
        self.link_now()?.push_register(to).await
    }

    /// The same as [`Link::push_end`], and not sent without a link.
    pub async fn push_end(&self) -> Result<(), PushError> {
        self.link_now()?.push_end().await
    }

    /// The same as [`Link::push_try`], and not sent without a link.
    pub async fn push_try(&self) -> Result<PushTried, PushError> {
        self.link_now()?.push_try().await
    }
}

#[cfg(test)]
mod tests {
    use swarmed_protocol::{PUSH_LENGTH, SPOKEN};

    use super::*;

    #[test]
    fn a_push_is_one_of_five_things_to_the_app() {
        let number = SPOKEN[0];
        let nothing_waits = Waits {
            number: 7,
            waits: Vec::new(),
            more: 0,
        };
        let written = |push: Push| Pushed::read(&push.written(number));
        assert_eq!(
            written(Push::Waits(nothing_waits.clone())),
            Pushed::Waits(nothing_waits.clone())
        );
        assert_eq!(written(Push::Sample), Pushed::Sample);
        assert_eq!(written(Push::NotPaired), Pushed::NotPaired);
        assert_eq!(written(Push::Unknown), Pushed::Unknown);
        // Nobody is told that something waits by a host that has ended the pairing.
        let of_a_later_one = Push::NotPaired.written(u32::MAX);
        assert_eq!(Pushed::read(&of_a_later_one), Pushed::Unknown);

        let of_a_later_one = Push::Waits(nothing_waits).written(u32::MAX);
        for none in [&of_a_later_one[..], &[b' '; PUSH_LENGTH], b"", b"\xff"] {
            assert_eq!(Pushed::read(none), Pushed::SomethingWaits);
        }
    }
}
