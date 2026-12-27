//! A stand-in for a host, for trials of the phone app alone: whoever tries the app out pairs it with
//! this, and not with the Swarmed that they work with.
//!
//! ```sh
//! cargo run -p swarmed-phone --example host
//! ```
//!
//! It shows a code to paste into the app and asks whether the number is on the phone. From then on it
//! keeps the link and says which way it goes. `WORDS` has what it takes on standard input, whose
//! end, or Ctrl-C, ends it.
//!
//! - **It is no Swarmed, and has nothing of one.** It knows no data directory, no setting and no
//!   store, and whatever a phone asks for is not there. So a phone paired with it reaches nothing of
//!   this computer.
//! - **Its key is made as it starts and is written nowhere.** Once it has ended nobody can answer in
//!   its place, and a phone that is paired with it looks for it in vain.
//! - **It is not careful, as a real host is** (`crates/serve/src/phone`): a code is good until it is
//!   used, nobody's time to answer runs out, and it takes every call it can.
//! - **It goes over the internet,** by the relays that a real host uses unless its user chose others.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::error::Error;
use std::io::{Write, stderr, stdin, stdout};
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use iroh::defaults::prod;
use iroh::dns::DnsResolver;
use iroh::endpoint::{
    Connection, Incoming, IncomingAddr, Path, PathListStream, PortmapperConfig, RecvStream,
    SendStream, VarInt, presets,
};
use iroh::{Endpoint, NetReportConfig, RelayMode, RelayUrl, SecretKey};
use swarmed_protocol::{
    ALPN, Answer, AnswerHead, Claim, CloseCode, Hello, Numbers, PairingCode, PairingWord,
    RequestHead, Welcome, frame,
};
use tokio::sync::{mpsc, watch};
use tokio::time::timeout;

/// What the app calls this host.
const NAME: &str = "Stand-in host";

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What can be typed.
const WORDS: &str = "Type yes or no to a phone that asks, unpair to tell every phone that it is \
                     not paired any more, or code for another code.";

/// How long a relay may take to answer as this starts.
const RELAY_ANSWERS: Duration = Duration::from_secs(30);

/// How long a phone has to take its last word, before the connection is closed behind it.
const FAREWELL: Duration = Duration::from_secs(2);

/// What a phone hears to whatever it asks for, by HTTP's number.
const NOT_THERE: u16 = 404;

/// The public half of a key.
type Key = [u8; 32];

/// How it went with a caller: an error is what its connection is closed with.
type Went<T> = Result<T, CloseCode>;

struct StandIn {
    endpoint: Endpoint,
    known: watch::Sender<Known>,
}

/// What it knows, for as long as it runs.
#[derive(Default)]
struct Known {
    /// The key in the code that nobody has used yet.
    code: Option<Key>,
    /// Those in the codes that were used, each with the phone that did. That phone may use it again,
    /// as when it lost the answer or its user went back.
    used: HashMap<Key, Key>,
    /// The phone that used the last code and has no answer yet.
    asks: Option<Asking>,
    /// The paired phones, by what they call themselves.
    paired: HashMap<Key, String>,
    /// Those that got a no, and hear it again when they ask how it went.
    refused: HashSet<Key>,
    unpaired: HashSet<Key>,
}

#[derive(Clone)]
struct Asking {
    key: Key,
    name: String,
    number: String,
}

/// Whose a key is.
enum Who {
    Paired(String),
    Asks(Asking),
    HasCode,
    Refused,
    Unpaired,
}

/// The stream of the first messages, or one that a request came on.
struct Talk {
    to_phone: SendStream,
    from_phone: RecvStream,
}

fn main() -> ExitCode {
    match stands_in() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // Nobody is left to tell if this cannot be written either.
            let _written = writeln!(stderr(), "It failed: {error}.");
            ExitCode::FAILURE
        }
    }
}

#[tokio::main]
async fn stands_in() -> Result<(), Box<dyn Error>> {
    say("Looking for a relay...");
    let endpoint = opened().await?;
    let online = timeout(RELAY_ANSWERS, endpoint.online()).await;
    online.map_err(|_late| "no relay answers")?;
    let host = Arc::new(StandIn {
        endpoint,
        known: watch::Sender::default(),
    });
    say(WORDS);
    host.shows_a_code();
    tokio::select! {
        () = takes_calls(&host) => {}
        () = takes_words(&host) => {}
    }
    host.endpoint.close().await;
    Ok(())
}

/// The endpoint, without what iroh does by default and a real host's leaves out too.
async fn opened() -> Result<Endpoint, &'static str> {
    let mut report = NetReportConfig::default();
    report.captive_portal_check = false;
    let names = DnsResolver::builder().with_system_defaults();
    let builder = Endpoint::builder(presets::Minimal)
        .secret_key(SecretKey::generate())
        .alpns(vec![ALPN.to_vec()])
        .relay_mode(RelayMode::Custom(prod::default_relay_map()))
        .dns_resolver(names.disable_fallback().build())
        .portmapper_config(PortmapperConfig::Disabled)
        .net_report_config(report);
    #[expect(clippy::disallowed_methods, reason = "a host of its own, for trials")]
    let bound = builder.bind().await;
    // Without what iroh says of it, which may name addresses.
    bound.map_err(|_| "no network port could be opened")
}

async fn takes_calls(host: &Arc<StandIn>) {
    while let Some(incoming) = host.endpoint.accept().await {
        tokio::spawn(Arc::clone(host).takes(incoming));
    }
}

async fn takes_words(host: &StandIn) {
    let mut typed = typed();
    while let Some(word) = typed.recv().await {
        host.hears(&word);
    }
}

/// What is typed, line by line. On a thread of its own, since reading a terminal cannot be broken
/// off, and would keep tokio from ending.
fn typed() -> mpsc::UnboundedReceiver<String> {
    let (typed, words) = mpsc::unbounded_channel();
    thread::spawn(move || {
        let mut lines = stdin().lines().map_while(Result::ok);
        // Until nobody takes the words any more.
        lines.try_for_each(|line| typed.send(line.trim().to_lowercase()))
    });
    words
}

impl StandIn {
    fn hears(&self, word: &str) {
        match word {
            "" => {}
            "yes" => self.answers(true),
            "no" => self.answers(false),
            "unpair" => self.unpairs(),
            "code" => self.shows_a_code(),
            _ => say(WORDS),
        }
    }

    /// Makes a code, which takes the place of the one before.
    fn shows_a_code(&self) {
        let secret = SecretKey::generate();
        let relays: Vec<RelayUrl> = prod::default_relay_map().urls();
        let code = PairingCode {
            host: *self.endpoint.id().as_bytes(),
            secret: secret.to_bytes(),
            relays: relays.iter().map(ToString::to_string).collect(),
        };
        let key = *secret.public().as_bytes();
        self.known.send_modify(|known| known.code = Some(key));
        say(&format!("Paste this into the app:\n\n{}\n", code.written()));
    }

    /// Gives the phone that asks its answer.
    fn answers(&self, yes: bool) {
        let answered = self.known.send_if_modified(|known| known.answered(yes));
        if !answered {
            say("No phone asks.");
        }
    }

    fn unpairs(&self) {
        self.known.send_modify(|known| {
            let phones = known.paired.drain().map(|(key, _name)| key);
            known.unpaired.extend(phones);
        });
        say("No phone is paired any more. One that is away hears it when it calls.");
    }

    /// Meets whoever calls, and stays until the connection has ended.
    async fn takes(self: Arc<Self>, incoming: Incoming) {
        let IncomingAddr::Relay { endpoint_id, .. } = incoming.remote_addr() else {
            // Not refused, which would end the call of a phone that calls by every way at once.
            incoming.ignore();
            return;
        };
        if self.known.borrow().who(endpoint_id.as_bytes()).is_none() {
            incoming.refuse();
            return;
        }
        let Ok(connection) = incoming.await else {
            return;
        };
        let went = self.meets(&connection).await;
        let code = went.err().unwrap_or(CloseCode::Done);
        connection.close(VarInt::from_u32(code.number()), b"");
    }

    async fn meets(&self, connection: &Connection) -> Went<()> {
        // By the key that the connection has proven, whatever the relay said.
        let key = *connection.remote_id().as_bytes();
        let who = self.known.borrow().who(&key);
        match who.ok_or(CloseCode::TryAgain)? {
            Who::Paired(name) => self.stays_with(connection, &key, &name).await,
            Who::Asks(asking) => self.asks(connection, &asking).await,
            Who::HasCode => self.claimed(connection, &key).await,
            Who::Refused => {
                let mut talk = Talk::fitting(connection, &pairs()).await?;
                talk.says(PairingWord::Refused.framed()).await?;
                talk.ends(connection).await;
                Ok(())
            }
            Who::Unpaired => {
                let talk = Talk::begun(connection, &Hello::NotPaired).await?;
                talk.ends(connection).await;
                Err(CloseCode::NotPaired)
            }
        }
    }

    /// Lets the phone in, and stays with it until it is gone or not paired any more.
    async fn stays_with(&self, connection: &Connection, key: &Key, name: &str) -> Went<()> {
        let hello = Hello::Welcome(Welcome::new(VERSION, None));
        let _said = Talk::fitting(connection, &hello).await?;
        let went = tokio::select! {
            () = self.comes_to(|known| !known.paired.contains_key(key)) => {
                Err(CloseCode::NotPaired)
            }
            () = has_nothing(connection) => Ok(()),
            () = tells_the_way(connection, name) => Ok(()),
        };
        say(&format!("{name} is gone."));
        went
    }

    /// Hears who uses the code, and has them call with their own key, which proves it.
    async fn claimed(&self, connection: &Connection, code: &Key) -> Went<()> {
        let mut talk = Talk::fitting(connection, &pairs()).await?;
        let body = talk.hears(frame::CLAIM).await?;
        let claim = Claim::read(&body).map_err(|_| CloseCode::NotUnderstood)?;
        let mut its_own = false;
        self.known
            .send_modify(|known| its_own = known.claimed(code, claim));
        let word = if its_own {
            PairingWord::CallAgain
        } else {
            PairingWord::Used
        };
        talk.says(word.framed()).await?;
        talk.ends(connection).await;
        Ok(())
    }

    /// Asks about the phone, and tells it the answer.
    async fn asks(&self, connection: &Connection, asking: &Asking) -> Went<()> {
        let Asking { key, name, number } = asking;
        let mut talk = Talk::fitting(connection, &pairs()).await?;
        let word = PairingWord::Number {
            number: number.clone(),
            host: NAME.into(),
        };
        talk.says(word.framed()).await?;
        say(&format!(
            "{name} asks to be paired. Is {number} on it? Type yes or no."
        ));
        tokio::select! {
            () = self.comes_to(|known| !known.is_asked_by(key)) => {}
            _ = connection.closed() => {
                say(&format!("{name} does not wait for the answer any more."));
                return Ok(());
            }
        }
        let word = if self.known.borrow().paired.contains_key(key) {
            PairingWord::Paired
        } else {
            PairingWord::Refused
        };
        talk.says(word.framed()).await?;
        talk.ends(connection).await;
        Ok(())
    }

    /// Waits until what is known is as `wanted`.
    async fn comes_to(&self, wanted: impl FnMut(&Known) -> bool + Send) {
        let mut known = self.known.subscribe();
        // It cannot fail: the sender is held here.
        let _as_wanted = known.wait_for(wanted).await;
    }
}

impl Known {
    fn who(&self, key: &Key) -> Option<Who> {
        if let Some(name) = self.paired.get(key) {
            return Some(Who::Paired(name.clone()));
        }
        if let Some(asking) = self.asks.as_ref().filter(|asking| asking.key == *key) {
            return Some(Who::Asks(asking.clone()));
        }
        if self.code.as_ref() == Some(key) || self.used.contains_key(key) {
            return Some(Who::HasCode);
        }
        if self.refused.contains(key) {
            return Some(Who::Refused);
        }
        self.unpaired.contains(key).then_some(Who::Unpaired)
    }

    fn is_asked_by(&self, key: &Key) -> bool {
        self.asks.as_ref().is_some_and(|asking| asking.key == *key)
    }

    /// Uses the code up for the phone with this claim. False if another phone was first.
    fn claimed(&mut self, code: &Key, claim: Claim) -> bool {
        if self.code.take_if(|waits| waits == code).is_none() {
            return self.used.get(code) == Some(&claim.key);
        }
        let [high, low, ..] = SecretKey::generate().to_bytes();
        let number = u16::from_be_bytes([high, low]) % 10_000;
        self.used.insert(*code, claim.key);
        self.refused.remove(&claim.key);
        self.asks = Some(Asking {
            key: claim.key,
            name: claim.name,
            number: format!("{number:04}"),
        });
        true
    }

    /// Takes the answer to the phone that asks. False if none does.
    fn answered(&mut self, yes: bool) -> bool {
        let Some(asking) = self.asks.take() else {
            return false;
        };
        if yes {
            self.unpaired.remove(&asking.key);
            self.paired.insert(asking.key, asking.name);
        } else {
            self.refused.insert(asking.key);
        }
        true
    }
}

impl Talk {
    /// Says `hello` to who is calling, and hears whether the two speak the same protocol.
    async fn fitting(connection: &Connection, hello: &Hello) -> Went<Self> {
        let mut talk = Self::begun(connection, hello).await?;
        let body = talk.hears(frame::FIRST_MESSAGE).await?;
        let answer = Answer::read(&body).map_err(|_| CloseCode::NotUnderstood)?;
        let agreed = answer.agreed().map(|_number| talk);
        agreed.ok_or(CloseCode::VersionsDoNotFit)
    }

    async fn begun(connection: &Connection, hello: &Hello) -> Went<Self> {
        let opened = connection.open_bi().await;
        let (to_phone, from_phone) = opened.map_err(|_| CloseCode::NotUnderstood)?;
        let mut talk = Self {
            to_phone,
            from_phone,
        };
        talk.says(hello.framed()).await?;
        Ok(talk)
    }

    async fn says(&mut self, message: Result<Vec<u8>, frame::TooLong>) -> Went<()> {
        let message = message.map_err(|_| CloseCode::TryAgain)?;
        let said = self.to_phone.write_all(&message).await;
        said.map_err(|_| CloseCode::NotUnderstood)
    }

    /// The body of the phone's next message, of no more bytes than `most`.
    async fn hears(&mut self, most: usize) -> Went<Vec<u8>> {
        let mut prefix = [0; frame::PREFIX];
        let read = self.from_phone.read_exact(&mut prefix).await;
        read.map_err(|_| CloseCode::NotUnderstood)?;
        let length = frame::body_length(prefix, most).map_err(|_| CloseCode::NotUnderstood)?;
        let mut body = vec![0; length];
        let read = self.from_phone.read_exact(&mut body).await;
        read.map_err(|_| CloseCode::NotUnderstood)?;
        Ok(body)
    }

    /// Says no more, and gives the phone time to take the last word and go.
    async fn ends(mut self, connection: &Connection) {
        // An error says that the stream has ended already.
        let _ended = self.to_phone.finish();
        let _gone = timeout(FAREWELL, connection.closed()).await;
    }

    /// Tells the phone that what it asks for is not there.
    async fn refuses(mut self) -> Went<()> {
        let head = self.hears(frame::REQUEST_HEAD).await?;
        RequestHead::read(&head).map_err(|_| CloseCode::NotUnderstood)?;
        let answer = AnswerHead {
            status: NOT_THERE,
            headers: BTreeMap::new(),
            coding: None,
            length: Some(0),
        };
        self.says(answer.framed()).await
    }
}

fn pairs() -> Hello {
    Hello::Pair(Numbers::new(VERSION))
}

/// Answers whatever the phone asks for, until it is gone. It asks too when it only wants to know
/// whether the link still works.
async fn has_nothing(connection: &Connection) {
    while let Ok((to_phone, from_phone)) = connection.accept_bi().await {
        let talk = Talk {
            to_phone,
            from_phone,
        };
        tokio::spawn(talk.refuses());
    }
}

/// Says which way the link goes, each time that changes, until the phone is gone.
async fn tells_the_way(connection: &Connection, name: &str) {
    let mut paths = connection.paths_stream();
    let mut told = None;
    while let Some(way) = goes_other(&mut paths, told).await {
        say(&format!("{name} is connected {way}."));
        told = Some(way);
    }
}

/// The way that is another `than` this one, or none once the connection has ended.
async fn goes_other(
    paths: &mut PathListStream<'_>,
    than: Option<&'static str>,
) -> Option<&'static str> {
    let other = |path: &Path<'_>| goes(path).is_some_and(|way| Some(way) != than);
    goes(&paths.wait_any(other).await?)
}

/// How `path` goes, if it is the one that iroh sends by.
fn goes(path: &Path<'_>) -> Option<&'static str> {
    if !path.is_selected() {
        return None;
    }
    if path.is_ip() {
        return Some("directly");
    }
    path.is_relay().then_some("through a relay")
}

fn say(text: &str) {
    // The terminal may be gone, and then nobody reads this.
    let _written = writeln!(stdout(), "{text}");
}
