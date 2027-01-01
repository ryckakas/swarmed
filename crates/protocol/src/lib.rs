//! What a Swarmed host and its phone app say to each other, defined once for both (#857): types
//! and bytes alone, which know nothing of iroh, that carries them. `crates/serve` speaks the
//! host's side, `crates/phone` the app's.
//!
//! - **The host speaks first.** Once a phone is connected, the host opens one two-way stream and
//!   writes its [`Hello`]; the app writes its [`Answer`] back on it. A connection alone says
//!   nothing: iroh reports one to the phone about a millisecond before a "not paired" arrives, so
//!   the app counts as connected only once it has read a welcome. Neither side waits for the other
//!   to end the stream.
//! - **The shape of these two messages never changes.** Fields may be added, and a kind of hello.
//!   So each side always learns the other's version, even when nothing else fits, and [`ALPN`],
//!   the name the connection is asked for by, needs no number.
//! - **One protocol number for the app's whole own part:** pairing, the requests and events over
//!   iroh, and the bridge between the app and the page the host sends. It goes up only at a
//!   **break**, when something old would be misread. A new field, message or request is an
//!   addition: it gets a name and moves no number.
//! - **Each side speaks the newest number and the one before** ([`SPOKEN`]), so a break never cuts
//!   off an app that is one step behind. The app picks the newest that both know ([`picked`]).
//!   Either side can say which of the two has to be updated ([`fit`]): the older one, once they have
//!   no number in common, and already before that, while they still have one but not the same newest.
//! - **What a side cannot read costs only itself.** An unknown field is skipped. A hello the app
//!   does not know counts as [`Hello::TryAgain`], never as [`Hello::NotPaired`], which makes the
//!   app forget all it holds of that host. A request for what the host does not know is refused
//!   alone, and an event of a kind the app does not know is skipped.
//! - **Only a phone that was paired once and revoked hears "not paired",** and nothing more. A
//!   stranger gets no connection at all, and so learns nothing of the host. A phone that takes itself
//!   off the list ([`Door::Leave`]) hears it as its connections end, and is a stranger from then on.
//! - **A phone pairs in two calls,** of which the first is made with a key that its code gives it
//!   ([`PairingCode`]). So a phone that pairs is no stranger, and the host goes on refusing all
//!   others while a code waits. `pairing.rs` has what the two say.
//! - **The host says more on the stream of the first messages** ([`HostWord`]), for as long as the
//!   phone is connected: which relays it is found at from now on. `word.rs` has why it is there.
//! - **Each request has a two-way stream of its own,** which the phone opens once it was welcomed and
//!   the two agreed on a number. The phone writes a head and then the body ([`RequestHead`]), and the
//!   host answers with the same on that stream ([`AnswerHead`]). So one that is slow, refused or cut
//!   off leaves the others as they are.
//! - **The host tells what happens on one such stream too:** the answer to a phone that listens has
//!   no end of its own, and a line for each event ([`EventLine`]).
//! - **A press is done once** ([`Press`]): it has a name, by which the app can ask what came of it.
//!   Browsers name theirs the same way over HTTP, so `crates/serve` takes both by these types.
//!   `press.rs` has the rules.
//! - **A phone that is not connected is told what waits by a push** ([`Push`]), which Google's push
//!   service hands to it and cannot read. Where one goes to, the phone says over its connection
//!   ([`Door::Push`]). `push.rs` has what the two say.
//! - **The connection's end says why too** ([`CloseCode`]): a hello can be lost as the connection
//!   closes behind it, and a host may cut off a phone it welcomed. A host that quits says so by
//!   this alone.
//! - **Every message is a frame** ([`frame`]): its length, then JSON. A length over the limit is
//!   refused before anything is allocated for it. Only what follows the head of a request or an
//!   answer is none: bytes, as many as the head says, or the events' lines.
//! - **Recorded examples** of what crosses are in `recorded/<number>/`, one plain JSON file per
//!   message, for the tests here, the UI's and the app's in Kotlin alike. They are read as they
//!   are, and again with unknown fields and kinds added. **A recorded example is never edited:** it
//!   is what a phone or a host out there says. It goes when its number does.
//! - **What both sides decide by themselves is held together by a table of cases,** in `cases/`, which
//!   the tests of both read. Unlike an example it is no message, and it changes with what they decide.
//!   `origins.json` has the origins that an MCP app may have declared, letter by letter as its
//!   `Connection-Allowlist` names them, and which of these the phone app opens a way to. `most` is how
//!   many one app has at most. `shared-text.json` has what is left of a text that came with a
//!   `swarmed://` link, or that another app shared with the phone app: `most` is its longest in
//!   characters, `line_ends` are what becomes one, and `dropped` are all that nobody would see.

mod address;
mod answer;
mod asking;
mod close;
mod code;
mod events;
mod first;
pub mod frame;
mod numbers;
mod pairing;
mod press;
mod push;
mod shown;
mod word;

pub use address::{PAGE_ADDRESS, VIEWS_ADDRESS};
pub use answer::{AnswerHead, Coding};
pub use asking::{Door, Method, RequestHead};
pub use close::CloseCode;
pub use code::{BadCode, PairingCode};
pub use events::{EventLine, HookLine};
pub use first::{Answer, Hello, Numbers, Unreadable, Welcome};
pub use numbers::{Fit, Older, SPOKEN, fit, noted, older, picked};
pub use pairing::{Claim, PairingWord};
pub use press::{
    CameOf, NotStarted, PRESS_HEADER, PRESS_KEY_LENGTH, PRESS_PATH, Press, RUN_HEADER, Refused,
};
pub use push::{
    HiddenBytes, PUSH_END_PATH, PUSH_LENGTH, PUSH_TRY_PATH, Push, PushAddress, PushKey,
    PushRegistration, PushSecret, PushStanding, PushTried, Waiting, WaitingKind, Waits,
};
pub use shown::{NAME_LENGTH, shown_name};
pub use word::{HostWord, MOST_RELAYS, RELAY_LENGTH};

/// The name a phone asks a host's connection for, and the only one the host answers to.
///
/// It holds no protocol number, since the first messages, which agree on one, never change.
pub const ALPN: &[u8] = b"swarmed-phone";
