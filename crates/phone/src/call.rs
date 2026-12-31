//! One call to a host, as reaching it and pairing with it both make it: the endpoint, the
//! connection, the host's first word, and the app's answer.

use std::sync::Arc;
#[cfg(all(test, feature = "loopback"))]
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use iroh::endpoint::{
    ConnectError, ConnectingError, Connection, ConnectionError, ReadError, ReadExactError,
    RecvStream, SendStream, TransportErrorCode,
};
use iroh::{Endpoint, RelayUrl, Watcher};
use swarmed_protocol::{
    ALPN, Answer, CloseCode, Hello, Numbers, PairingWord, SPOKEN, Welcome, frame, noted, older,
};
use tokio::sync::{Mutex, MutexGuard, watch};
use tokio::time::timeout;

use crate::answer::Room;
use crate::earlier::Earlier;
use crate::host::Host;
use crate::key::PhoneKey;
use crate::link::{self, Link};
use crate::names::LooksUp;
use crate::phone::{ReachError, Unreached};
use crate::relay::Relay;
use crate::words::Words;

/// How long each step may take, and how much an answer may hold.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    /// Opening the endpoint and connecting. A phone may first have to wake its radio, and a host
    /// that sleeps shows only by this.
    pub(crate) connect: Duration,
    /// Until iroh names a relay, if there is one that answers. Shorter than `connect`, or a phone
    /// without a network would never hear that it has none.
    pub(crate) named: Duration,
    /// A word of the host's that needs nobody's yes.
    pub(crate) word: Duration,
    /// What the phone says, and the end of a connection.
    pub(crate) farewell: Duration,
    /// The yes of the host's user, connections made again included. The host gives them five
    /// minutes and says when those are over, so this is longer.
    pub(crate) yes: Duration,
    /// Before a connection that was lost is made again, while the phone waits for the yes or keeps
    /// a link up. For the latter it doubles with each try, up to `longest_pause`.
    pub(crate) pause: Duration,
    pub(crate) longest_pause: Duration,
    /// Without a byte of an answer that has begun, or of one that only has to be read. The events
    /// have a ping every 15 seconds, so two of those have to be missing.
    pub(crate) silence: Duration,
    /// For a link, by what only reads, while there is none.
    pub(crate) link: Duration,
    /// For any answer on a link that may be dead, which is given up without one. A host on the other
    /// side of the world answers within half a second.
    pub(crate) doubt: Duration,
    /// For the answer to what was asked, before the link itself is looked at.
    pub(crate) unanswered: Duration,
    /// For how long the app's wish for a try leaves alone what has just begun (`wanted.rs`).
    pub(crate) young: Duration,
    /// Finding out by itself what came of a press.
    pub(crate) found_out: Duration,
    /// Reaching a host and having it take the phone off its list. With the farewell behind it that
    /// makes ten seconds: the user waits for it, and forgets the host whatever comes of it.
    pub(crate) unpair: Duration,
    /// Reaching a host while the link rests, and telling it another push address. With the farewell
    /// behind it that makes twenty seconds: the system gives a job of an app that is closed no long
    /// time.
    pub(crate) at_rest: Duration,
    /// Going another way, directly or through a relay, before that counts.
    pub(crate) way_holds: Duration,
    /// How many bytes an answer's body may have, unpacked, and how many all that arrive at the same
    /// time may have together: many times the longest conversation, and what a phone still has room
    /// for.
    pub(crate) body: usize,
    /// How many bytes a line of the events may have: twice the longest message a device may send,
    /// which comes back as an event and is longer in JSON.
    pub(crate) line: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(15),
            named: Duration::from_secs(8),
            word: Duration::from_secs(10),
            farewell: Duration::from_secs(2),
            yes: Duration::from_secs(5 * 60 + 30),
            pause: Duration::from_secs(1),
            longest_pause: Duration::from_secs(30),
            silence: Duration::from_secs(30),
            link: Duration::from_secs(30),
            doubt: Duration::from_secs(2),
            unanswered: Duration::from_secs(5),
            young: Duration::from_secs(2),
            found_out: Duration::from_secs(60),
            unpair: Duration::from_secs(8),
            at_rest: Duration::from_secs(18),
            way_holds: Duration::from_secs(2),
            body: 64 * 1024 * 1024,
            line: 16 * 1024 * 1024,
        }
    }
}

/// Who calls: one key, with the one endpoint it has.
pub(crate) struct Caller {
    key: PhoneKey,
    version: String,
    looks_up: LooksUp,
    /// Shared with each [`Link`], which has limits of its own to keep to.
    pub(crate) limits: Arc<Limits>,
    opened: Mutex<Option<Opened>>,
    /// What the last call opened. Locked for as long as a call lasts, so that there is one at a
    /// time; [`Caller::close`] does not take it, and so waits for no call.
    pub(crate) earlier: Mutex<Option<Earlier>>,
    /// What the answers that arrive hold together, over whichever link.
    room: Arc<Room>,
    /// Goes up with everything the app asks for ([`Caller::next_turn`]).
    turn: watch::Sender<u64>,
    /// Goes up with every endpoint opened, however soon it is gone again.
    #[cfg(all(test, feature = "loopback"))]
    endpoints: AtomicUsize,
}

/// The endpoint while it is open, and the relays it was told of.
struct Opened {
    endpoint: Endpoint,
    relays: Vec<RelayUrl>,
}

/// A connection on which the host has said its first word, with the stream it said it on.
pub(crate) struct Call {
    pub(crate) connection: Connection,
    to_host: SendStream,
    from_host: RecvStream,
}

impl Caller {
    pub(crate) fn new(
        key: PhoneKey,
        version: String,
        looks_up: LooksUp,
        limits: Arc<Limits>,
    ) -> Self {
        Self {
            key,
            version,
            looks_up,
            room: Arc::new(Room::of(limits.body)),
            limits,
            opened: Mutex::new(None),
            earlier: Mutex::new(None),
            turn: watch::Sender::new(0),
            #[cfg(all(test, feature = "loopback"))]
            endpoints: AtomicUsize::new(0),
        }
    }

    /// Another caller of the same app, with an endpoint of its own.
    pub(crate) fn with_key(&self, key: PhoneKey) -> Self {
        let limits = Arc::clone(&self.limits);
        Self::new(key, self.version.clone(), self.looks_up.clone(), limits)
    }

    pub(crate) const fn key(&self) -> &PhoneKey {
        &self.key
    }

    pub(crate) fn version(&self) -> &str {
        &self.version
    }

    #[cfg(all(test, feature = "loopback"))]
    pub(crate) const fn looks_up(&self) -> &LooksUp {
        &self.looks_up
    }

    /// Where the endpoint is bound while one is open: each has a port of its own.
    #[cfg(all(test, feature = "loopback"))]
    pub(crate) async fn bound(&self) -> Option<std::net::SocketAddr> {
        let opened = self.opened.lock().await;
        opened.as_ref()?.endpoint.bound_sockets().pop()
    }

    /// What the endpoint says of its relay while one is open, for as long as anything of it runs.
    #[cfg(all(test, feature = "loopback"))]
    pub(crate) async fn relay_status(
        &self,
    ) -> Option<impl Watcher<Value = Vec<iroh::endpoint::RelayStatus>> + use<>> {
        let opened = self.opened.lock().await;
        Some(opened.as_ref()?.endpoint.home_relay_status())
    }

    /// What the answers share that are on their way.
    #[cfg(all(test, feature = "loopback"))]
    pub(crate) fn room(&self) -> &Room {
        &self.room
    }

    /// How many endpoints it has opened so far.
    #[cfg(all(test, feature = "loopback"))]
    pub(crate) fn endpoints(&self) -> usize {
        self.endpoints.load(Ordering::Relaxed)
    }

    /// Begins something the app asked for, and gives the number it goes by. What goes on by itself,
    /// as the wait for a yes does, ends once this is no longer [`Caller::turn`]: it would otherwise
    /// cut off what the app asked for since, or open again what it closed.
    pub(crate) fn next_turn(&self) -> u64 {
        let mut next = 0;
        self.turn.send_modify(|turn| {
            *turn += 1;
            next = *turn;
        });
        next
    }

    pub(crate) fn turn(&self) -> u64 {
        *self.turn.borrow()
    }

    /// Waits until the app has asked for something else than what goes by `turn`.
    pub(crate) async fn is_past(&self, turn: u64) {
        let mut now = self.turn.subscribe();
        // It fails only with what sends it gone, which this holds.
        let _past = now.wait_for(|now| *now != turn).await;
    }

    /// What the phone's last call opened, for what the app asked for as `turn` to call again. None
    /// once it has asked for something else, whose connection and endpoint they are by then.
    pub(crate) async fn held(&self, turn: u64) -> Option<MutexGuard<'_, Option<Earlier>>> {
        let earlier = self.earlier.lock().await;
        (self.turn() == turn).then_some(earlier)
    }

    /// Calls `host`, and is through once it said welcome and the two agreed on a number.
    pub(crate) async fn reach(
        &self,
        turn: u64,
        earlier: &mut Option<Earlier>,
        host: &Host,
    ) -> Result<Link, ReachError> {
        let (call, hello) = self.call(turn, earlier, host).await?;
        match hello {
            Hello::Welcome(welcome) => self.welcomed(call, welcome).await,
            Hello::NotPaired => Err(ReachError::NotPaired),
            // A phone whose pairing still waits for the user's yes is not in yet.
            Hello::Pair(_) | Hello::TryAgain => Err(ReachError::TryAgain),
        }
    }

    /// Has iroh look at the network again, which on Android it cannot see change by itself. So a
    /// link may find its way over another network. It does no harm when nothing has changed.
    pub(crate) async fn network_changed(&self) {
        let endpoint = self.opened.try_lock().ok().and_then(|opened| {
            let opened = opened.as_ref();
            opened.map(|opened| opened.endpoint.clone())
        });
        if let Some(endpoint) = endpoint {
            endpoint.network_change().await;
        }
    }

    /// Lets go of the endpoint, so that the next call begins with a new one, and with it goes every
    /// connection. False where that is not for `turn` to do any more ([`Caller::held`]).
    ///
    /// The endpoint is dropped and not closed. Closing waits for the other side, about 3 seconds on
    /// a network that leads nowhere, and iroh cannot break it off. Whoever calls this has dropped
    /// the call under way, so nobody else holds the endpoint.
    pub(crate) async fn begins_anew(&self, turn: u64) -> bool {
        let Some(mut earlier) = self.held(turn).await else {
            return false;
        };
        // An endpoint that is dropped tells nobody who still holds a link of it.
        if let Some(earlier) = earlier.take() {
            earlier.close();
        }
        let opened = self.opened.lock().await.take();
        if let Some(opened) = opened {
            opened.goes(self.limits.farewell).await;
        }
        true
    }

    /// For how long the app's wish leaves alone a call that begins now: not at all where it goes out
    /// over an endpoint that was there before, since that may be waiting to dial its relay again.
    pub(crate) async fn young(&self) -> Duration {
        if self.opened.lock().await.is_some() {
            Duration::ZERO
        } else {
            self.limits.young
        }
    }

    /// Calls `host` and hears its first word, for what goes by `turn`. What the call before opened
    /// ends first.
    pub(crate) async fn call(
        &self,
        turn: u64,
        earlier: &mut Option<Earlier>,
        host: &Host,
    ) -> Result<(Call, Hello), ReachError> {
        if let Some(earlier) = earlier.as_mut() {
            earlier.end(self.limits.farewell).await;
        }
        let connection = self.connect(turn, host).await?;
        // Before the host's word: this call may be dropped while it waits for that.
        *earlier = Some(Earlier::of(&connection));
        self.first_word(connection).await
    }

    /// Closes the endpoint, and with it every connection.
    pub(crate) async fn close(&self) {
        let opened = self.opened.lock().await.take();
        self.closes(opened).await;
    }

    /// The same, unless the app has asked for something else than what goes by `turn`: the endpoint
    /// is that one's by then.
    pub(crate) async fn close_after(&self, turn: u64) {
        let opened = {
            let mut opened = self.opened.lock().await;
            // Only now: whoever comes later finds none here, and opens one.
            let still_ours = self.turn() == turn;
            opened.take_if(|_| still_ours)
        };
        self.closes(opened).await;
    }

    async fn closes(&self, opened: Option<Opened>) {
        if let Some(opened) = opened {
            // What is still under way after this ends by itself, on the host's side too.
            let _closed = timeout(self.limits.farewell, opened.endpoint.close()).await;
        }
    }

    async fn connect(&self, turn: u64, host: &Host) -> Result<Connection, ReachError> {
        let mut relay = Relay::default();
        let connecting = async {
            let endpoint = self
                .endpoint(turn, host.relays())
                .await
                .ok_or(ReachError::NotReached(Unreached::Phone))?;
            let dials = endpoint.connect(host.address(), ALPN);
            let status = (endpoint.home_relay_status(), self.limits.named);
            let dialled = relay.beside(status, dials).await;
            dialled.map_err(|error| refused(connection_error(&error), Unreached::NoAnswer))
        };
        let connected = timeout(self.limits.connect, connecting).await;
        let connected = connected.unwrap_or(Err(ReachError::NotReached(Unreached::NoAnswer)));
        connected.map_err(|error| relay.explains(error))
    }

    /// The endpoint, opened if it is not, with exactly `relays`. None if it cannot be opened, or is
    /// not for `turn` to open any more: the app may have closed the phone since, and nobody would
    /// close what is opened after that.
    async fn endpoint(&self, turn: u64, relays: &[RelayUrl]) -> Option<Endpoint> {
        let mut opened = self.opened.lock().await;
        if let Some(opened) = opened.as_mut() {
            opened.use_relays(relays).await;
            return Some(opened.endpoint.clone());
        }
        // Under the lock: who closes takes a turn first and the lock then, and so finds what is
        // opened here, or is seen here.
        if self.turn() != turn {
            return None;
        }
        // On the heap: it is by far the largest part of a call, and seldom needed. Every future
        // that calls a host would hold the room for it otherwise.
        let opening = crate::endpoint::open(&self.key, relays, &self.looks_up);
        let endpoint = Box::pin(opening).await?;
        #[cfg(all(test, feature = "loopback"))]
        self.endpoints.fetch_add(1, Ordering::Relaxed);
        *opened = Some(Opened {
            endpoint: endpoint.clone(),
            relays: relays.to_vec(),
        });
        Some(endpoint)
    }

    /// The host's hello, with the way to answer it.
    async fn first_word(&self, connection: Connection) -> Result<(Call, Hello), ReachError> {
        let heard = async {
            let (to_host, mut from_host) = connection.accept_bi().await?;
            let hello = body(&mut from_host, frame::FIRST_MESSAGE).await?;
            Ok((to_host, from_host, hello))
        };
        let (to_host, from_host, hello) = self.in_time(heard).await?;
        let call = Call {
            connection,
            to_host,
            from_host,
        };
        Ok((
            call,
            hello.map_or(Hello::TryAgain, |body| Hello::read(&body)),
        ))
    }

    /// The word a host says next to a phone that pairs, one that needs nobody's yes.
    pub(crate) async fn word(&self, call: &mut Call) -> Result<PairingWord, ReachError> {
        self.in_time(call.word()).await
    }

    /// What was `heard`, or how far the phone came if that is nothing or takes too long.
    async fn in_time<T>(
        &self,
        heard: impl Future<Output = Result<T, ReadError>>,
    ) -> Result<T, ReachError> {
        match timeout(self.limits.word, heard).await {
            Ok(Ok(heard)) => Ok(heard),
            Ok(Err(ReadError::ConnectionLost(error))) => {
                Err(refused(Some(&error), Unreached::Silent))
            }
            Ok(Err(_)) => Err(ReachError::TryAgain),
            Err(_) => Err(ReachError::NotReached(Unreached::Silent)),
        }
    }

    /// Writes `frame` to the host.
    pub(crate) async fn say(&self, call: &mut Call, frame: &[u8]) -> Result<(), ReachError> {
        let said = timeout(self.limits.farewell, call.to_host.write_all(frame)).await;
        if matches!(said, Ok(Ok(()))) {
            return Ok(());
        }
        let error = call.connection.close_reason();
        Err(refused(error.as_ref(), Unreached::Silent))
    }

    /// Answers a host that speaks `numbers`, and gives the one the two go by. The host hears the
    /// app's version even when nothing fits, so that it can say which phone app to update.
    pub(crate) async fn agree(&self, call: &mut Call, numbers: Numbers) -> Result<u32, ReachError> {
        let answer = Answer::to(&numbers.speaks, self.version.as_str());
        // An app whose version is longer than a message may be says nothing of itself.
        let frame = answer.framed().map_err(|_| ReachError::TryAgain)?;
        self.say(call, &frame).await?;
        if let Some(number) = answer.picked {
            return Ok(number);
        }
        // The host closes once it has read the answer: closing first could lose it.
        let _closed = timeout(self.limits.farewell, call.connection.closed()).await;
        link::close(&call.connection, CloseCode::VersionsDoNotFit);
        Err(ReachError::VersionsDoNotFit {
            older: older(SPOKEN, &numbers.speaks).into(),
            host_version: numbers.version,
            host_speaks: noted(&numbers.speaks),
        })
    }

    /// Answers a host that said `welcome`, and keeps the connection.
    pub(crate) async fn welcomed(
        &self,
        mut call: Call,
        welcome: Welcome,
    ) -> Result<Link, ReachError> {
        let numbers = Numbers {
            version: welcome.version.clone(),
            speaks: welcome.speaks.clone(),
        };
        let number = self.agree(&mut call, numbers).await?;
        call.all_said();
        let welcome = Welcome {
            speaks: noted(&welcome.speaks),
            ..welcome
        };
        Ok(Link::new(
            call.connection,
            welcome,
            number,
            (Arc::clone(&self.limits), Arc::clone(&self.room)),
            Words::on(call.from_host),
        ))
    }
}

impl Call {
    /// Tells the host that the phone says no more.
    pub(crate) fn all_said(&mut self) {
        // An error says that the stream has ended already.
        let _ended = self.to_host.finish();
    }

    /// The word a host says next to a phone that pairs, however long it takes. One that is too
    /// long or cut short is "try again".
    pub(crate) async fn word(&mut self) -> Result<PairingWord, ReadError> {
        let body = body(&mut self.from_host, frame::FIRST_MESSAGE).await?;
        Ok(body.map_or(PairingWord::TryAgain, |body| PairingWord::read(&body)))
    }
}

impl Opened {
    /// Drops the endpoint, and waits until nothing of it runs any more: two endpoints with one key
    /// take the relay from each other. That takes some milliseconds, and `within` is for what nobody
    /// foresaw.
    async fn goes(self, within: Duration) {
        let status = self.endpoint.home_relay_status();
        drop(self);
        let _in_time = timeout(within, gone(status)).await;
    }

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

/// Waits until the endpoint is gone whose `status` this is: the tasks that connect it to its relay
/// hold what is watched here.
async fn gone(mut status: impl Watcher) {
    while status.updated().await.is_ok() {}
}

/// The body of the message the host writes next, or none for one that is longer than `limit` or cut
/// short.
pub(crate) async fn body(
    from_host: &mut RecvStream,
    limit: usize,
) -> Result<Option<Vec<u8>>, ReadError> {
    let mut prefix = [0; frame::PREFIX];
    if !filled(from_host, &mut prefix).await? {
        return Ok(None);
    }
    let Ok(length) = frame::body_length(prefix, limit) else {
        return Ok(None);
    };
    let mut body = vec![0; length];
    Ok(filled(from_host, &mut body).await?.then_some(body))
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
