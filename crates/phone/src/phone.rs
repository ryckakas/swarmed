//! Reaching a host: the endpoint, the connection and the first messages.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use iroh::endpoint::{
    ConnectError, ConnectingError, Connection, ConnectionError, ReadError, ReadExactError,
    RecvStream, SendStream, TransportErrorCode,
};
use iroh::{Endpoint, RelayUrl};
use swarmed_protocol::{ALPN, Answer, CloseCode, Hello, Older, SPOKEN, Welcome, frame, older};
use tokio::sync::Mutex;
use tokio::time::timeout;

use crate::earlier::Earlier;
use crate::host::Host;
use crate::key::PhoneKey;
use crate::link::{self, Link};

/// How long each step of reaching a host may take.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    /// Opening the endpoint and connecting. A phone may first have to wake its radio, and a host
    /// that sleeps shows only by this.
    pub(crate) connect: Duration,
    /// The host's first word, once connected.
    pub(crate) first_word: Duration,
    /// The phone's answer, and the end of a connection.
    pub(crate) farewell: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(15),
            first_word: Duration::from_secs(10),
            farewell: Duration::from_secs(2),
        }
    }
}

/// The phone, as one host knows it.
///
/// The app has one for each host, counting all its processes together. A relay passes what comes
/// for a key only to the endpoint that connected with it last, so a second `Phone` with the same
/// key would cut the first off from the relay until the second closes.
pub struct Phone {
    key: PhoneKey,
    version: String,
    limits: Limits,
    opened: Mutex<Option<Opened>>,
    /// What the last call opened. Locked for as long as a call lasts, so that there is one at a
    /// time; [`Phone::close`] does not take it, and so waits for no call.
    earlier: Mutex<Option<Earlier>>,
}

/// The endpoint while it is open, and the relays it was told of.
struct Opened {
    endpoint: Endpoint,
    relays: Vec<RelayUrl>,
}

/// Why a host was not reached.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReachError {
    /// The phone was paired with the host once and is not any more: it was revoked. The app forgets
    /// what it holds of the host. One the host never knew hears [`Unreached::Refused`].
    #[error("the host no longer knows this phone")]
    NotPaired,
    /// The host answered and cannot say now, or said something this version does not know. The
    /// pairing stands.
    #[error("the host cannot answer now")]
    TryAgain,
    /// The two speak no protocol number in common. The pairing stands.
    #[error("this app and the host, Swarmed {host_version}, are too far apart in version")]
    VersionsDoNotFit {
        /// Which of the two has to be updated.
        older: Side,
        /// The Swarmed version of the host.
        host_version: String,
    },
    /// The host did not come to say anything. It may be asleep, offline, on a major version of iroh
    /// this app cannot talk to, or not take this phone. The pairing stands.
    #[error("the host was not reached")]
    NotReached(Unreached),
}

/// One of the two sides of a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The phone app.
    App,
    /// The host.
    Host,
}

/// How far the phone came towards a host it heard no word from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unreached {
    /// The phone could not open a connection of any kind.
    Phone,
    /// No relay led to the host, or nothing answered there.
    NoAnswer,
    /// The host is there and does not take this phone now. It may not know the phone, or have no
    /// room for a moment.
    ///
    /// Nobody has proven anything at that point, and a relay could say it too. So this never counts
    /// as "not paired": the app keeps everything, tries again, and offers to pair again if it stays
    /// that way.
    Refused,
    /// The host connected, and then said nothing.
    Silent,
}

impl Phone {
    /// The phone with this key, in an app of this version. Nothing opens before
    /// [`Phone::reach`].
    #[must_use]
    pub fn new(key: PhoneKey, app_version: impl Into<String>) -> Self {
        Self {
            key,
            version: app_version.into(),
            limits: Limits::default(),
            opened: Mutex::new(None),
            earlier: Mutex::new(None),
        }
    }

    /// The same phone with other time limits, so that a test need not wait for the real ones.
    #[cfg(all(test, feature = "loopback"))]
    pub(crate) const fn with_limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// Reaches `host`, and is through once it said welcome and the two agreed on a number.
    ///
    /// **Calling again ends what was there.** A phone has one connection at a time, and a
    /// connection begins at a relay: beside an open one, which may have become direct, a new call
    /// would not start there. So the [`Link`] of an earlier call ends first, as by [`Link::end`],
    /// and this holds also when the new call then fails.
    ///
    /// **Of two calls at the same time, the later waits** for the earlier to have its answer, and
    /// then ends the [`Link`] that one got. An app that no longer wants the earlier call drops it,
    /// and the later goes on at once.
    pub async fn reach(&self, host: &Host) -> Result<Link, ReachError> {
        let mut earlier = self.earlier.lock().await;
        if let Some(earlier) = earlier.as_mut() {
            earlier.end(self.limits.farewell).await;
        }
        let connection = self.connect(host).await?;
        // Before the host's word: this call may be dropped while it waits for that.
        *earlier = Some(Earlier::of(&connection));
        let (to_host, hello) = self.first_word(&connection).await?;
        match hello {
            Hello::Welcome(welcome) => self.answer(connection, to_host, welcome).await,
            Hello::NotPaired => Err(ReachError::NotPaired),
            // A phone whose pairing still waits for the user's yes is not in yet.
            Hello::Pair(_) | Hello::TryAgain => Err(ReachError::TryAgain),
        }
    }

    /// Ends the connection and closes the endpoint. Reaching a host opens a new one, and so does a
    /// call of [`Phone::reach`] that was waiting for another.
    pub async fn close(&self) {
        let opened = self.opened.lock().await.take();
        if let Some(opened) = opened {
            // What is still under way after this ends by itself, on the host's side too.
            let _closed = timeout(self.limits.farewell, opened.endpoint.close()).await;
        }
    }

    async fn connect(&self, host: &Host) -> Result<Connection, ReachError> {
        let connecting = async {
            let endpoint = self
                .endpoint(host.relays())
                .await
                .ok_or(ReachError::NotReached(Unreached::Phone))?;
            endpoint
                .connect(host.address(), ALPN)
                .await
                .map_err(|error| refused(connection_error(&error), Unreached::NoAnswer))
        };
        timeout(self.limits.connect, connecting)
            .await
            .unwrap_or(Err(ReachError::NotReached(Unreached::NoAnswer)))
    }

    /// The endpoint, opened if it is not, with exactly `relays`.
    async fn endpoint(&self, relays: &[RelayUrl]) -> Option<Endpoint> {
        let mut opened = self.opened.lock().await;
        if let Some(opened) = opened.as_mut() {
            opened.use_relays(relays).await;
            return Some(opened.endpoint.clone());
        }
        let endpoint = crate::endpoint::open(&self.key, relays).await?;
        *opened = Some(Opened {
            endpoint: endpoint.clone(),
            relays: relays.to_vec(),
        });
        Some(endpoint)
    }

    /// The host's hello, with the way to answer it.
    async fn first_word(&self, connection: &Connection) -> Result<(SendStream, Hello), ReachError> {
        let heard = async {
            let (to_host, mut from_host) = connection.accept_bi().await?;
            let hello = read_hello(&mut from_host).await?;
            Ok::<_, ReadError>((to_host, hello))
        };
        match timeout(self.limits.first_word, heard).await {
            Ok(Ok(heard)) => Ok(heard),
            Ok(Err(ReadError::ConnectionLost(error))) => {
                Err(refused(Some(&error), Unreached::Silent))
            }
            Ok(Err(_)) => Err(ReachError::TryAgain),
            Err(_) => Err(ReachError::NotReached(Unreached::Silent)),
        }
    }

    /// Answers a welcome. The host hears the app's version even when nothing fits, so that its
    /// list of devices can say which phone app to update.
    async fn answer(
        &self,
        connection: Connection,
        mut to_host: SendStream,
        welcome: Welcome,
    ) -> Result<Link, ReachError> {
        let answer = Answer::to(&welcome.speaks, self.version.as_str());
        // An app whose version is longer than a message may be says nothing of itself.
        let frame = answer.framed().map_err(|_| ReachError::TryAgain)?;
        let said = async {
            to_host.write_all(&frame).await.ok()?;
            to_host.finish().ok()
        };
        let said = timeout(self.limits.farewell, said).await.ok().flatten();
        if said.is_none() {
            let error = connection.close_reason();
            return Err(refused(error.as_ref(), Unreached::Silent));
        }
        if let Some(number) = answer.picked {
            return Ok(Link::new(connection, welcome, number));
        }
        // The host closes once it has read the answer: closing first could lose it.
        let _closed = timeout(self.limits.farewell, connection.closed()).await;
        link::close(&connection, CloseCode::VersionsDoNotFit);
        Err(ReachError::VersionsDoNotFit {
            older: match older(SPOKEN, &welcome.speaks) {
                Older::Ours => Side::App,
                Older::Theirs => Side::Host,
            },
            host_version: welcome.version,
        })
    }
}

impl Opened {
    /// Tells the endpoint of the relays that came, and to leave those that went.
    async fn use_relays(&mut self, relays: &[RelayUrl]) {
        for relay in relays.iter().filter(|relay| !self.relays.contains(relay)) {
            let config = Arc::new(relay.clone().into());
            self.endpoint.insert_relay(relay.clone(), config).await;
        }
        for relay in self.relays.iter().filter(|relay| !relays.contains(relay)) {
            self.endpoint.remove_relay(relay).await;
        }
        self.relays = relays.to_vec();
    }
}

impl fmt::Debug for Phone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Phone")
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}

/// The hello the host wrote. One that is too long, cut short or unknown is "try again".
async fn read_hello(from_host: &mut RecvStream) -> Result<Hello, ReadError> {
    let mut prefix = [0; frame::PREFIX];
    if !filled(from_host, &mut prefix).await? {
        return Ok(Hello::TryAgain);
    }
    let Ok(length) = frame::body_length(prefix, frame::FIRST_MESSAGE) else {
        return Ok(Hello::TryAgain);
    };
    let mut body = vec![0; length];
    if !filled(from_host, &mut body).await? {
        return Ok(Hello::TryAgain);
    }
    Ok(Hello::read(&body))
}

/// Fills `room` from the stream, or says that the stream ended first.
async fn filled(from_host: &mut RecvStream, room: &mut [u8]) -> Result<bool, ReadError> {
    match from_host.read_exact(room).await {
        Ok(()) => Ok(true),
        Err(ReadExactError::FinishedEarly(_)) => Ok(false),
        Err(ReadExactError::ReadError(error)) => Err(error),
    }
}

/// What a connection that ended before the host's word was read says: the host's code if it closed
/// it, that it was refused before it began, or that the phone came as far as `unreached`.
fn refused(error: Option<&ConnectionError>, unreached: Unreached) -> ReachError {
    match error {
        Some(error @ ConnectionError::ApplicationClosed(_)) => match link::closed_with(error) {
            Some(CloseCode::NotPaired) => ReachError::NotPaired,
            _ => ReachError::TryAgain,
        },
        Some(ConnectionError::ConnectionClosed(close))
            if close.error_code == TransportErrorCode::CONNECTION_REFUSED =>
        {
            ReachError::NotReached(Unreached::Refused)
        }
        _ => ReachError::NotReached(unreached),
    }
}

/// How the connection under `error` ended, if there was one.
fn connection_error(error: &ConnectError) -> Option<&ConnectionError> {
    match error {
        ConnectError::Connection { source, .. }
        | ConnectError::Connecting {
            source: ConnectingError::ConnectionError { source, .. },
            ..
        } => Some(source),
        _ => None,
    }
}
