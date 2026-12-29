//! What crosses by value: the types of `crates/phone` once more, in a form UniFFI can carry.
//!
//! **Each is taken apart case by case and field by field,** without a `_` or a `..` for the rest.
//! So a case that `crates/phone` adds does not compile here, and nobody finds out from the app that
//! two things were told as one.
//!
//! UniFFI wants a text of every error and hands it to nobody, so that is what `Debug` gives.

use std::collections::HashMap;
use std::fmt;

use crate::calls::Place;

/// What the app asks of a host.
///
/// It has none of the headers of the page that wanted it, and no way to give it any.
#[derive(Clone, PartialEq, Eq, uniffi::Enum)]
pub enum Request {
    /// For one of the files of the host's UI.
    File {
        /// Where it is. It begins with a slash.
        path: String,
    },
    /// For a document of an agent's.
    View {
        /// The path of its address.
        path: String,
    },
    /// For what the host serves: its commands, its run and where agents' documents are.
    Listing,
    /// For a command to be run.
    Call {
        /// Its name.
        command: String,
        /// Its arguments, in JSON.
        arguments: Vec<u8>,
    },
}

/// The name of one press, by which it is done only once and can be asked after. It is no secret.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Press {
    /// Made up for this press alone, at random: 16 to 64 of ASCII's letters, digits and signs.
    pub key: String,
    /// The host's run that the press is meant for, as [`Request::Listing`] names it.
    pub run: String,
}

/// What a host answered, unpacked. A refusal is an answer too.
#[derive(Clone, PartialEq, Eq, uniffi::Record)]
pub struct Answer {
    /// How it went, by HTTP's numbers.
    pub status: u16,
    /// The headers the page is to have with it.
    pub headers: HashMap<String, String>,
    /// The body. For a refusal it says why, in words for the user.
    pub body: Vec<u8>,
}

/// Why there is no answer. Each says whether what was asked for is done.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
#[error("{self:?}")]
pub enum AskError {
    /// **Not done:** it was not sent, or not all of it.
    NotSent,
    /// **Done or not:** all of it was sent, and nobody can say what came of it.
    NoAnswer,
    /// **Not done,** and it will not be: the host had not seen the press.
    NotDone,
    /// **Done,** or refused as it was run: the host no longer keeps what it answered.
    AnswerGone,
    /// The phone was revoked. The app forgets what it holds of the host.
    NotPaired,
    /// **Done:** the answer is larger than a phone has room for.
    TooLarge,
    /// **Done or not:** this version cannot read the answer.
    NotUnderstood,
    /// The host refuses to tell its events. Any other refusal is an [`Answer`].
    Refused {
        /// The status, by HTTP's numbers.
        status: u16,
        /// Why, in the host's words for the user.
        error: String,
    },
    /// **Done or not:** the call broke off with a bug.
    Broke {
        /// The file and the line, such as `kept.rs:88`.
        place: String,
    },
}

/// What came of a press.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum CameOf {
    /// It was done, or refused as it was run.
    Done {
        /// What it was answered.
        answer: Answer,
    },
    /// It was not done, and will not be, also if it arrives after all.
    NotDone,
    /// It was done, or refused as it was run: the host no longer keeps what it answered.
    AnswerGone,
    /// Nobody knows, and nobody will: the press was meant for another run of the host.
    AnotherRun,
}

/// Why it is not known what came of a press.
///
/// Apart from [`AskError`], since the same word would mean another thing here: that the question
/// was not sent says nothing of the press.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
#[error("{self:?}")]
pub enum CameOfError {
    /// The question was not sent. The app may ask again.
    NotSent,
    /// The question got no answer. The app may ask again.
    NoAnswer,
    /// The phone was revoked. The app forgets what it holds of the host.
    NotPaired,
    /// The press **was done,** and what it was answered is larger than a phone has room for.
    TooLarge,
    /// This version cannot read the answer.
    NotUnderstood,
    /// The host refuses to say. With the status 503 it cannot now, and the app may ask again.
    Refused {
        /// The status, by HTTP's numbers.
        status: u16,
        /// Why, in the host's words for the user.
        error: String,
    },
    /// The question broke off with a bug.
    Broke {
        /// The file and the line, such as `kept.rs:88`.
        place: String,
    },
}

/// Why the phone was not paired.
///
/// None of these makes the app forget a host that it is paired with, or its key for it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
#[error("{self:?}")]
pub enum PairError {
    /// Another phone has used the code. Only a new code pairs.
    Used,
    /// The code's time was over before the phone used it. Only a new code pairs.
    Expired,
    /// The number was shown, and nobody said yes or no in time. Only a new code pairs.
    Unanswered,
    /// The host's user said no.
    Refused,
    /// The pairing was ended on the host, as when a new code was made there.
    Ended,
    /// The host refused the call: it does not know the code, or has no room for a moment.
    NotKnown,
    /// One side has to be updated first. The same code pairs after that, if it is still valid.
    VersionsDoNotFit {
        /// Which of the two has to be updated.
        older: Side,
        /// The Swarmed version of the host, as `0.4.41`, or empty if it said none.
        host_version: String,
    },
    /// The host said nothing. After the number was shown its user may have said yes all the same,
    /// which pairing with the same code finds out.
    NotReached {
        /// How far the phone came.
        how: Unreached,
    },
    /// The host cannot say now. The same code may be tried again, and finds out as above.
    TryAgain,
    /// The app itself ended it.
    Stopped,
    /// The call or the wait for the yes broke off with a bug. The same code may be tried again, and
    /// finds out as above.
    Broke {
        /// The file and the line, such as `pairing.rs:88`. The file alone if it was the wait: that
        /// goes on by itself, with no call to note the line.
        place: String,
    },
}

/// How a link that is kept stands.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum Standing {
    /// There is no link, and the phone tries to reach the host.
    Reaching {
        /// Why the last try failed. None before the first has, and when a link was just lost.
        why: Option<ReachError>,
    },
    /// The host is reached. This says how the link stands, and not that one was made: that a link is
    /// another one shows by the [`Events`](crate::Events), which end with each.
    Up {
        /// What it said of itself.
        welcome: Welcome,
        /// Which way the link goes. The first counts at once, another once it held for a moment.
        way: Way,
    },
    /// The phone tries no more: it is not paired any more, or the versions do not fit.
    Over {
        /// Which of the two.
        why: ReachError,
    },
    /// The app itself has ended it.
    Stopped,
    /// A bug has ended it, or finding out how it stands broke off with one. The app may keep a link
    /// again.
    Broke {
        /// The file and the line, such as `kept.rs:88`. The file alone if it was the link: that is
        /// kept up by itself, with no call to note the line.
        place: String,
    },
}

/// Which way a link to a host goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Way {
    /// Straight to the host, over whatever network leads there.
    Direct,
    /// Through one of the host's relays, which cannot read what it passes on.
    Relay,
}

/// What a host says of itself once it is reached.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Welcome {
    /// The host's Swarmed version, as `0.4.41`, or empty if it said none.
    pub version: String,
    /// The protocol numbers that the host speaks, for the app to keep ([`fit`](crate::fit)).
    pub speaks: Vec<u32>,
    /// The fingerprint of the host's UI: 64 hexadecimal digits in small letters, or none.
    pub ui: Option<String>,
}

/// Why a host was not reached.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ReachError {
    /// The phone was paired and was revoked. The app forgets what it holds of the host.
    NotPaired,
    /// The host cannot say now.
    TryAgain,
    /// One side has to be updated.
    VersionsDoNotFit {
        /// Which of the two has to be updated.
        older: Side,
        /// The Swarmed version of the host, as `0.4.41`, or empty if it said none.
        host_version: String,
        /// The protocol numbers that the host speaks, for the app to keep ([`fit`](crate::fit)).
        host_speaks: Vec<u32>,
    },
    /// The host said nothing.
    NotReached {
        /// How far the phone came.
        how: Unreached,
    },
}

/// What came of [`Phone::unpair`](crate::Phone::unpair).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Unpaired {
    /// The phone is not on the host's list of paired devices any more: the host said so.
    OffTheList,
    /// Nobody knows: the host was not reached, did not answer, cannot tell now, or is too old to be
    /// asked. The phone may still be on its list, where the user can take it off.
    NotConfirmed,
}

/// One of the two sides of a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Side {
    /// The phone app.
    App,
    /// The host.
    Host,
}

/// How this app and a host fit together by the protocol numbers they speak.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum Fit {
    /// Neither has to be updated.
    Fits,
    /// The two work together, and stop once the other side is updated often enough: so this one has
    /// to be updated in time.
    Behind {
        /// Which of the two.
        older: Side,
    },
    /// The two do not work together before this side is updated.
    Apart {
        /// Which of the two.
        older: Side,
    },
    /// Finding out broke off with a bug.
    Broke {
        /// The file and the line, such as `fits.rs:88`.
        place: String,
    },
}

/// How far the phone came towards a host that it heard no word from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Unreached {
    /// The phone could not open a connection of any kind.
    Phone,
    /// No relay was reached, or none was found for some seconds, so nothing is known of the host.
    NoRelay,
    /// A relay does not take this app's version of iroh. That says nothing of the host.
    RelayRefuses,
    /// Nothing answered where the host should be. As long as it is not known whether a relay was
    /// reached, it is this too.
    NoAnswer,
    /// The host is there and does not take this phone now. That is not "not paired", since a relay
    /// could say it too.
    Refused,
    /// The host connected, and then said nothing.
    Silent,
}

impl Request {
    /// The same for `crates/phone`, under the name of `press` if there is one, and with an answer of
    /// `at_most` that many bytes if somebody says how many.
    pub(crate) fn with(self, press: Option<Press>, at_most: Option<u64>) -> swarmed_phone::Request {
        let request = match self {
            Self::File { path } => swarmed_phone::Request::file(path),
            Self::View { path } => swarmed_phone::Request::view(path),
            Self::Listing => swarmed_phone::Request::listing(),
            Self::Call { command, arguments } => swarmed_phone::Request::call(&command, arguments),
        };
        let request = match press {
            None => request,
            Some(press) => request.with_press(press.into()),
        };
        match at_most {
            None => request,
            // More than there can be is no limit.
            Some(bytes) => request.at_most(usize::try_from(bytes).unwrap_or(usize::MAX)),
        }
    }
}

impl From<Press> for swarmed_phone::Press {
    fn from(Press { key, run }: Press) -> Self {
        Self { key, run }
    }
}

impl From<swarmed_phone::Answer> for Answer {
    fn from(answer: swarmed_phone::Answer) -> Self {
        let swarmed_phone::Answer {
            status,
            headers,
            body,
        } = answer;
        Self {
            status,
            headers: headers.into_iter().collect(),
            body,
        }
    }
}

impl From<swarmed_phone::AskError> for AskError {
    fn from(error: swarmed_phone::AskError) -> Self {
        match error {
            swarmed_phone::AskError::NotSent => Self::NotSent,
            swarmed_phone::AskError::NoAnswer => Self::NoAnswer,
            swarmed_phone::AskError::NotDone => Self::NotDone,
            swarmed_phone::AskError::AnswerGone => Self::AnswerGone,
            swarmed_phone::AskError::NotPaired => Self::NotPaired,
            swarmed_phone::AskError::TooLarge => Self::TooLarge,
            swarmed_phone::AskError::NotUnderstood => Self::NotUnderstood,
            swarmed_phone::AskError::Refused { status, error } => Self::Refused { status, error },
        }
    }
}

/// What came of a press, or why that is not known.
///
/// Two of the errors `crates/phone` has for every question are answers to this one.
pub(crate) fn came_of(
    came: Result<swarmed_phone::CameOf, swarmed_phone::AskError>,
) -> Result<CameOf, CameOfError> {
    match came {
        Ok(came) => Ok(came.into()),
        Err(swarmed_phone::AskError::NotDone) => Ok(CameOf::NotDone),
        Err(swarmed_phone::AskError::AnswerGone) => Ok(CameOf::AnswerGone),
        Err(swarmed_phone::AskError::NotSent) => Err(CameOfError::NotSent),
        Err(swarmed_phone::AskError::NoAnswer) => Err(CameOfError::NoAnswer),
        Err(swarmed_phone::AskError::NotPaired) => Err(CameOfError::NotPaired),
        Err(swarmed_phone::AskError::TooLarge) => Err(CameOfError::TooLarge),
        Err(swarmed_phone::AskError::NotUnderstood) => Err(CameOfError::NotUnderstood),
        Err(swarmed_phone::AskError::Refused { status, error }) => {
            Err(CameOfError::Refused { status, error })
        }
    }
}

impl From<swarmed_phone::CameOf> for CameOf {
    fn from(came: swarmed_phone::CameOf) -> Self {
        match came {
            swarmed_phone::CameOf::Done { status, answer } => Self::Done {
                answer: swarmed_phone::Answer::kept(status, &answer).into(),
            },
            swarmed_phone::CameOf::NotDone => Self::NotDone,
            swarmed_phone::CameOf::AnswerGone => Self::AnswerGone,
            swarmed_phone::CameOf::AnotherRun => Self::AnotherRun,
        }
    }
}

impl From<swarmed_phone::PairError> for PairError {
    fn from(error: swarmed_phone::PairError) -> Self {
        match error {
            swarmed_phone::PairError::Used => Self::Used,
            swarmed_phone::PairError::Expired => Self::Expired,
            swarmed_phone::PairError::Unanswered => Self::Unanswered,
            swarmed_phone::PairError::Refused => Self::Refused,
            swarmed_phone::PairError::Ended => Self::Ended,
            swarmed_phone::PairError::NotKnown => Self::NotKnown,
            swarmed_phone::PairError::VersionsDoNotFit {
                older,
                host_version,
            } => Self::VersionsDoNotFit {
                older: older.into(),
                host_version,
            },
            swarmed_phone::PairError::NotReached(how) => Self::NotReached { how: how.into() },
            swarmed_phone::PairError::TryAgain => Self::TryAgain,
            swarmed_phone::PairError::Stopped => Self::Stopped,
            swarmed_phone::PairError::Broke => Self::Broke {
                place: "pairing.rs".into(),
            },
        }
    }
}

impl From<swarmed_phone::Unpaired> for Unpaired {
    fn from(unpaired: swarmed_phone::Unpaired) -> Self {
        match unpaired {
            swarmed_phone::Unpaired::OffTheList => Self::OffTheList,
            swarmed_phone::Unpaired::NotConfirmed => Self::NotConfirmed,
        }
    }
}

impl From<swarmed_phone::Standing> for Standing {
    fn from(standing: swarmed_phone::Standing) -> Self {
        match standing {
            swarmed_phone::Standing::Reaching(why) => Self::Reaching {
                why: why.map(ReachError::from),
            },
            swarmed_phone::Standing::Up { welcome, way } => Self::Up {
                welcome: welcome.into(),
                way: way.into(),
            },
            swarmed_phone::Standing::Over(why) => Self::Over { why: why.into() },
            swarmed_phone::Standing::Stopped => Self::Stopped,
            swarmed_phone::Standing::Broke => Self::Broke {
                place: "kept.rs".into(),
            },
        }
    }
}

impl From<swarmed_phone::Way> for Way {
    fn from(way: swarmed_phone::Way) -> Self {
        match way {
            swarmed_phone::Way::Direct => Self::Direct,
            swarmed_phone::Way::Relay => Self::Relay,
        }
    }
}

impl From<swarmed_phone::Welcome> for Welcome {
    fn from(welcome: swarmed_phone::Welcome) -> Self {
        let swarmed_phone::Welcome {
            version,
            speaks,
            ui,
        } = welcome;
        Self {
            version,
            speaks,
            ui,
        }
    }
}

impl From<swarmed_phone::ReachError> for ReachError {
    fn from(error: swarmed_phone::ReachError) -> Self {
        match error {
            swarmed_phone::ReachError::NotPaired => Self::NotPaired,
            swarmed_phone::ReachError::TryAgain => Self::TryAgain,
            swarmed_phone::ReachError::VersionsDoNotFit {
                older,
                host_version,
                host_speaks,
            } => Self::VersionsDoNotFit {
                older: older.into(),
                host_version,
                host_speaks,
            },
            swarmed_phone::ReachError::NotReached(how) => Self::NotReached { how: how.into() },
        }
    }
}

impl From<swarmed_phone::Side> for Side {
    fn from(side: swarmed_phone::Side) -> Self {
        match side {
            swarmed_phone::Side::App => Self::App,
            swarmed_phone::Side::Host => Self::Host,
        }
    }
}

impl From<swarmed_phone::Fit> for Fit {
    fn from(fit: swarmed_phone::Fit) -> Self {
        match fit {
            swarmed_phone::Fit::Fits => Self::Fits,
            swarmed_phone::Fit::Behind(older) => Self::Behind {
                older: older.into(),
            },
            swarmed_phone::Fit::Apart(older) => Self::Apart {
                older: older.into(),
            },
        }
    }
}

impl From<swarmed_phone::Unreached> for Unreached {
    fn from(how: swarmed_phone::Unreached) -> Self {
        match how {
            swarmed_phone::Unreached::Phone => Self::Phone,
            swarmed_phone::Unreached::NoRelay => Self::NoRelay,
            swarmed_phone::Unreached::RelayRefuses => Self::RelayRefuses,
            swarmed_phone::Unreached::NoAnswer => Self::NoAnswer,
            swarmed_phone::Unreached::Refused => Self::Refused,
            swarmed_phone::Unreached::Silent => Self::Silent,
        }
    }
}

impl From<Place> for AskError {
    fn from(Place(place): Place) -> Self {
        Self::Broke { place }
    }
}

impl From<Place> for CameOfError {
    fn from(Place(place): Place) -> Self {
        Self::Broke { place }
    }
}

impl From<Place> for PairError {
    fn from(Place(place): Place) -> Self {
        Self::Broke { place }
    }
}

impl From<Place> for Fit {
    fn from(Place(place): Place) -> Self {
        Self::Broke { place }
    }
}

impl From<Place> for Standing {
    fn from(Place(place): Place) -> Self {
        Self::Broke { place }
    }
}

/// Without the path, the command and its arguments, which say what the user does.
impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Request").finish_non_exhaustive()
    }
}

/// Without the headers and the body, which are the user's.
impl fmt::Debug for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Answer")
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}
