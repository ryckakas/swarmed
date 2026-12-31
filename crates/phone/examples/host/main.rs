//! A stand-in for a host, for trials of the phone app alone: whoever tries the app out pairs it with
//! this, and not with the Swarmed that they work with.
//!
//! ```sh
//! cargo run -p swarmed-phone --example host
//! cargo run -p swarmed-phone --example host -- \
//!     --ui ui/dist --calls crates/phone/examples/host/made-up
//! cargo run -p swarmed-phone --example host -- --name "Second host"
//! ```
//!
//! It shows a code to paste into the app and asks whether the number is on the phone. From then on it
//! keeps the link and says which way it goes. `WORDS` has what it takes on standard input, whose
//! end, or Ctrl-C, ends it.
//!
//! **Started as in the first line it has nothing:** whatever a phone asks for is not there. Started
//! with two folders it has a page (`page.rs`): the UI that `pnpm build` made, and made-up answers to
//! the calls (`made_up.rs`), so that the app can be seen with the real UI. `--next-ui` names another
//! UI, which takes the place of the first as when a host is updated. `--name` says what the app calls
//! it, to tell several of them apart.
//!
//! - **It is no Swarmed, and has nothing of one.** It knows no data directory, no setting, no
//!   session and no store, and has no command that runs anything. What a phone can reach through it
//!   are the files of the folders it was started with, and nothing else of this computer.
//! - **It reads those folders once, as it starts, into memory** (`folder.rs`), and follows no link
//!   in them. No request leads to the disk: a phone asks by names, which are looked up in what was
//!   read. So give it only what any phone paired with it may see.
//! - **What a phone changes is changed in memory,** and is gone as this ends (`life.rs`). So is what
//!   makes a conversation large (`lots.rs`).
//! - **It can be another kind of host** (`moods.rs`), to see what the app says of it: one that is too
//!   old or too new, that refuses every call, that cannot say now, whose answers are huge or late,
//!   that is from before a phone could take itself off the list or get notices, or that sends views
//!   without their list.
//! - **It hands out views, the check and one MCP app** (`views.rs`), with the headers of a real host.
//! - **It says when a phone took itself off the list** (`way_out.rs`), as its user can in the app.
//! - **A phone can register for notices** while its app is closed or locked, end that and ask for a
//!   sample (`pushes.rs`). It hears what a real host would say, and never gets one: nothing goes to
//!   Google from here, and nothing that a phone registered with is shown.
//! - **It says which commands were pressed,** which came again and were not done twice
//!   (`presses.rs`), and how many pictures a message had and how large each was (`pictures.rs`), but
//!   nothing else of what they were called with.
//! - **Its key is made as it starts and is written nowhere.** Once it has ended nobody can answer in
//!   its place, and a phone that is paired with it looks for it in vain.
//! - **It is not careful, as a real host is** (`crates/serve/src/phone`): a code is good until it is
//!   used, nobody's time to answer runs out, and it takes every call and every request it can.
//! - **It goes over the internet,** by the relays that a real host uses unless its user chose others.

mod doors;
mod folder;
mod known;
mod life;
mod lots;
mod made_up;
mod moods;
mod page;
mod pictures;
mod presses;
mod push_door;
mod pushes;
mod reply;
mod starts;
mod talk;
mod ui;
mod views;
mod way_out;

#[cfg(test)]
mod alike;
#[cfg(all(test, feature = "loopback"))]
mod tests;

use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::io::{Write, stderr, stdin, stdout};
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use iroh::defaults::prod;
use iroh::dns::DnsResolver;
use iroh::endpoint::{
    Builder, Connection, Incoming, IncomingAddr, Path, PathListStream, PortmapperConfig, VarInt,
    presets,
};
use iroh::{Endpoint, NetReportConfig, RelayMap, RelayMode, RelayUrl, SecretKey};
use swarmed_protocol::{
    ALPN, Claim, CloseCode, Hello, PairingCode, PairingWord, frame, shown_name,
};
use tokio::sync::{mpsc, watch};
use tokio::time::timeout;

use self::doors::Doors;
use self::known::{Asking, Known, Who};
use self::moods::Mood;
use self::page::{Page, USAGE, Visit};
use self::talk::Talk;

/// What the app calls this host, unless `--name` says otherwise.
const NAME: &str = "Stand-in host";

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What can be typed.
const WORDS: &str = "Type yes or no to a phone that asks, unpair to tell every phone that it is \
                     not paired any more, or code for another code. To see what the app says of \
                     another kind of host, type older or newer for one whose version does not fit, \
                     ahead for one that works but leaves the app behind at its next break, \
                     refuse for one that takes no call, later for one that cannot say now, or \
                     keep for one that is too old to let a phone take itself off the list, or to \
                     know of notices. Type usual to end that.";

/// What can be typed for the notices of a phone whose app is closed or locked.
const WORDS_OF_NOTICES: &str = "For notices on a locked phone, of which none is ever sent from here, \
                                type off or on to switch them off or on, rekey to have them \
                                signed with another key, so that every phone needs another \
                                address, gone to have Google know the address of no phone any \
                                more, or nosample to have the next sample not get to Google. A \
                                phone hears of each as it next asks.";

/// What can be typed too where there is a page.
const WORDS_OF_A_PAGE: &str = "For the page, type ask to have a session ask for permission, update \
                               to go over to the other UI, drop to end every link, so that the \
                               phones come again, or early to do so as a phone next asks for the \
                               overview. Type large to give the first conversation a past of \
                               several megabytes, or many to have a thousand texts come to it at \
                               once. Type huge to have every call and one file of the UI come to \
                               just under 64 MB, slow to have what is pressed done at once and \
                               answered 20 seconds later, or nolist to have views and MCP apps come \
                               without the list of what they may connect to, until you type usual.";

/// How long a relay may take to answer as this starts.
const RELAY_ANSWERS: Duration = Duration::from_secs(30);

/// The public half of a key.
type Key = [u8; 32];

/// How it went with a caller: an error is what its connection is closed with.
type Went<T> = Result<T, CloseCode>;

struct StandIn {
    name: String,
    endpoint: Endpoint,
    /// Where a phone finds it.
    relays: RelayMap,
    known: watch::Sender<Known>,
    mood: watch::Sender<Mood>,
    page: Option<Arc<Page>>,
}

fn main() -> ExitCode {
    match asked_for(env::args_os().skip(1)).and_then(stands_in) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // Nobody is left to tell if this cannot be written either.
            let _written = writeln!(stderr(), "It failed: {error}.");
            ExitCode::FAILURE
        }
    }
}

/// What this is called and what it shows, as `arguments` say.
fn asked_for(
    arguments: impl Iterator<Item = OsString>,
) -> Result<(String, Option<Page>), Box<dyn Error>> {
    let (name, others) = named(arguments)?;
    Ok((name, Page::asked_for(others.into_iter())?))
}

/// The name among `arguments`, and the others of them.
fn named(
    mut arguments: impl Iterator<Item = OsString>,
) -> Result<(String, Vec<OsString>), &'static str> {
    let (mut name, mut others) = (NAME.to_owned(), Vec::new());
    while let Some(argument) = arguments.next() {
        if argument == "--name" {
            let given = arguments.next().ok_or(USAGE)?;
            // As the app shows it, so that nobody looks for another there.
            name = shown_name(&given.to_string_lossy());
        } else {
            others.push(argument);
        }
    }
    Ok((name, others))
}

#[tokio::main]
async fn stands_in((name, page): (String, Option<Page>)) -> Result<(), Box<dyn Error>> {
    say("Looking for a relay...");
    let relays = prod::default_relay_map();
    let endpoint = bound(endpoint_on(relays.clone())).await?;
    let online = timeout(RELAY_ANSWERS, endpoint.online()).await;
    online.map_err(|_late| "no relay answers")?;
    let host = Arc::new(StandIn::new(name, endpoint, relays, page));
    host.says_its_words();
    host.shows_a_code();
    tokio::select! {
        () = takes_calls(&host) => {}
        () = takes_words(&host) => {}
        () = host.goes_on() => {}
    }
    host.endpoint.close().await;
    Ok(())
}

/// The endpoint, without what iroh does by default and a real host's leaves out too.
fn endpoint_on(relays: RelayMap) -> Builder {
    let mut report = NetReportConfig::default();
    report.captive_portal_check = false;
    let names = DnsResolver::builder().with_system_defaults();
    Endpoint::builder(presets::Minimal)
        .secret_key(SecretKey::generate())
        .alpns(vec![ALPN.to_vec()])
        .relay_mode(RelayMode::Custom(relays))
        .dns_resolver(names.disable_fallback().build())
        .portmapper_config(PortmapperConfig::Disabled)
        .net_report_config(report)
}

async fn bound(builder: Builder) -> Result<Endpoint, &'static str> {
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
    fn new(name: String, endpoint: Endpoint, relays: RelayMap, page: Option<Page>) -> Self {
        Self {
            name,
            endpoint,
            relays,
            known: watch::Sender::default(),
            mood: watch::Sender::default(),
            page: page.map(Arc::new),
        }
    }

    fn says_its_words(&self) {
        say(WORDS);
        say(WORDS_OF_NOTICES);
        if self.page.is_some() {
            say(WORDS_OF_A_PAGE);
        }
    }

    fn hears(&self, word: &str) {
        match word {
            "" => {}
            "yes" => self.answers(true),
            "no" => self.answers(false),
            "unpair" => self.unpairs(),
            "code" => self.shows_a_code(),
            _ => {
                let said = self.page.as_ref().and_then(|page| page.hears(word));
                let said = said.or_else(|| self.becomes(Mood::of(word)?));
                let said = said.or_else(|| self.has_notices(word));
                said.map_or_else(|| self.says_its_words(), say);
            }
        }
    }

    /// Is as `mood` says from now on, and gives what there is to say of it. Every link ends, so that
    /// the phones come again and find it so.
    fn becomes(&self, mood: Mood) -> Option<&'static str> {
        if mood.needs_a_page() && self.page.is_none() {
            return None;
        }
        self.mood.send_replace(mood);
        Some(mood.said())
    }

    /// Has notices stand as `word` says, if it is one for them, and gives what there is to say of it.
    fn has_notices(&self, word: &str) -> Option<&'static str> {
        let mut said = None;
        self.known.send_if_modified(|known| {
            said = known.pushes.hears(word);
            // No link ends for it, as none does at a real host.
            false
        });
        said
    }

    /// Has go on by itself what does, for as long as this is polled.
    async fn goes_on(&self) {
        match &self.page {
            Some(page) => page.goes_on().await,
            None => std::future::pending().await,
        }
    }

    fn shows_a_code(&self) {
        let code = self.makes_a_code();
        say(&format!("Paste this into the app:\n\n{code}\n"));
    }

    /// Makes a code, which takes the place of the one before.
    fn makes_a_code(&self) -> String {
        let secret = SecretKey::generate();
        let relays: Vec<RelayUrl> = self.relays.urls();
        let code = PairingCode {
            host: *self.endpoint.id().as_bytes(),
            secret: secret.to_bytes(),
            relays: relays.iter().map(ToString::to_string).collect(),
        };
        let key = *secret.public().as_bytes();
        self.known.send_modify(|known| known.code = Some(key));
        code.written()
    }

    /// Gives the phone that asks its answer.
    fn answers(&self, yes: bool) {
        let answered = self.known.send_if_modified(|known| known.answered(yes));
        if !answered {
            say("No phone asks.");
        }
    }

    fn unpairs(&self) {
        self.known.send_modify(Known::unpairs);
        say("No phone is paired any more. One that is away hears it when it calls.");
    }

    /// Meets whoever calls, and stays until the connection has ended.
    async fn takes(self: Arc<Self>, incoming: Incoming) {
        let IncomingAddr::Relay { endpoint_id, .. } = incoming.remote_addr() else {
            // Not refused, which would end the call of a phone that calls by every way at once.
            incoming.ignore();
            return;
        };
        // Followed from here on, so that no other mood in between is missed.
        let mut moods = self.mood.subscribe();
        let mood = *moods.borrow_and_update();
        let is_known = self.known.borrow().who(endpoint_id.as_bytes()).is_some();
        if mood == Mood::Refuses || !is_known {
            incoming.refuse();
            return;
        }
        let Ok(connection) = incoming.await else {
            return;
        };
        let went = tokio::select! {
            went = self.meets(&connection, mood) => went,
            _ = moods.changed() => Err(CloseCode::Going),
        };
        let code = went.err().unwrap_or(CloseCode::Done);
        connection.close(VarInt::from_u32(code.number()), b"");
    }

    async fn meets(&self, connection: &Connection, mood: Mood) -> Went<()> {
        if mood == Mood::Later {
            let talk = Talk::begun(connection, &Hello::TryAgain).await?;
            talk.ends(connection).await;
            return Err(CloseCode::TryAgain);
        }
        // By the key that the connection has proven, whatever the relay said.
        let key = *connection.remote_id().as_bytes();
        let who = self.known.borrow().who(&key);
        match who.ok_or(CloseCode::TryAgain)? {
            Who::Paired(name) => self.stays_with(connection, (&key, &name), mood).await,
            Who::Asks(asking) => self.asks(connection, &asking, mood).await,
            Who::HasCode => self.claimed(connection, &key, mood).await,
            Who::Refused => {
                let mut talk = Talk::fitting(connection, &mood.pairs()).await?;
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
    async fn stays_with(
        &self,
        connection: &Connection,
        (key, name): (&Key, &str),
        mood: Mood,
    ) -> Went<()> {
        let doors = Doors::new(&self.known, *key, mood);
        let visit = self
            .page
            .as_ref()
            .map(|page| page.visited_by(*key, doors.clone(), mood));
        let hello = mood.welcomes(visit.as_ref().map(Visit::fingerprint));
        let _said = Talk::fitting(connection, &hello).await?;
        let went = tokio::select! {
            () = self.comes_to(|known| !known.is_paired(key)) => {
                Err(CloseCode::NotPaired)
            }
            went = serves(connection, visit, &doors) => went,
            () = tells_the_way(connection, name) => Ok(()),
        };
        say(&format!("{name} is gone."));
        went
    }

    /// Hears who uses the code, and has them call with their own key, which proves it.
    async fn claimed(&self, connection: &Connection, code: &Key, mood: Mood) -> Went<()> {
        let mut talk = Talk::fitting(connection, &mood.pairs()).await?;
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
    async fn asks(&self, connection: &Connection, asking: &Asking, mood: Mood) -> Went<()> {
        let Asking { key, name, number } = asking;
        let mut talk = Talk::fitting(connection, &mood.pairs()).await?;
        let word = PairingWord::Number {
            number: number.clone(),
            host: self.name.clone(),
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
        let word = if self.known.borrow().is_paired(key) {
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

/// Answers what the phone asks for, until it is gone or the link is to end.
async fn serves(connection: &Connection, visit: Option<Visit>, doors: &Doors) -> Went<()> {
    if let Some(visit) = visit {
        return visit.serves(connection).await;
    }
    // It asks too when it only wants to know whether the link still works.
    while let Ok(talk) = Talk::asked(connection).await {
        tokio::spawn(doors.clone().serves_alone(talk));
    }
    Ok(())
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
