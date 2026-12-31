//! The phone app's side of Swarmed (#857): how a phone reaches a host over iroh, from any network,
//! directly or through a relay, and what it asks of it there (#859).
//!
//! - **A [`Phone`] holds one key and one iroh endpoint at a time,** which opens with the first call
//!   and closes at [`Phone::close`]. A link that rests has none, and a try that the app wants begins
//!   with a new one (`kept.rs` says why). Each host knows the phone by a key of its own, so that
//!   neither a relay nor two hosts can tell by it that it is the same phone: the app has a `Phone`
//!   for each host it is paired with, and reaches only the one it shows.
//! - **It pairs by a code** that the host shows ([`Phone::pair`], `pairing.rs`): it claims the code
//!   with a key the code gives it, calls again with its own, and waits for the user's yes.
//! - **It takes itself off a host's list** where the user unpairs it in the app ([`Phone::unpair`],
//!   `unpair.rs`), and says whether the host confirmed it.
//! - **One connection at a time.** Each begins at a relay, which a new one would not beside one
//!   that is open, so calling again ends the earlier first (`earlier.rs`).
//! - **The host's first word decides.** iroh reports a connection about a millisecond before the
//!   host's "not paired" arrives, so [`Phone::reach`] gives a [`Link`] only once the host said
//!   welcome and the two agreed on a protocol number. The host's word can be lost as the connection
//!   closes behind it, so the code it closed with counts where no word came. [`swarmed_protocol`]
//!   has the messages, and why they are as they are.
//! - **Only a definite "not paired" is one** ([`ReachError::NotPaired`], [`Ended::NotPaired`]),
//!   since the app then forgets all it holds of that host. Pairing never says it. Only a phone that
//!   was revoked hears it, and one that has just taken itself off the list. One the host does not know is refused before it is connected
//!   ([`Unreached::Refused`]), where nobody has proven anything yet, so that takes nothing from the
//!   app. Whatever the phone does not understand is "try again".
//! - **What the page asks for crosses as a [`Request`],** which the app makes anew and which holds
//!   none of the page's headers. [`Link::ask`] gives the host's [`Answer`], unpacked (`asking.rs`),
//!   and [`Link::events`] what happens on the host, line by line (`events.rs`).
//! - **Nothing that does something is sent twice or late.** Every [`AskError`] says whether the host
//!   may have done it, and a [`Press`] whose answer was lost can be asked after, which never starts
//!   it.
//! - **It says where its notices go while the app is closed or locked,** and reads those that come
//!   (`push.rs`). The app decrypts them, with a key that this never sees.
//! - **[`Phone::keep`] is what the app uses:** a link that is made again whenever it is lost, and
//!   that asks after a press by itself ([`Kept`], `kept.rs`). It rests while the app is not in front,
//!   and then does no more than tell the host another push address, if the app asks for that.
//! - **A host is not blamed for a network that leads nowhere** ([`Unreached::NoRelay`], `relay.rs`).
//! - **All answers that arrive share one room,** so that no page makes the app run out of memory
//!   (`answer.rs`).
//! - **A host may say where it is found from now on** (`words.rs`). A kept link goes by that from its
//!   next try on, and the app keeps it ([`Kept::host_after`]).
//! - **What leaves the phone:** a connection to the relays the host named, address discovery there,
//!   lookups of their names (`names.rs`), and packets to the host's own addresses. `endpoint.rs`
//!   turns off the rest of what iroh does by itself. Nothing here logs, and iroh's own logging is
//!   compiled out. No error carries an address or a key, and `Debug` shows neither.
//! - **Everything has a time limit** (`Limits`), since a host that is asleep answers nothing. Only a
//!   call that has not begun to answer ends with its link alone, since making a task may take
//!   minutes.
//! - **No type of iroh's is public,** and every type owns what it holds: the app calls this from
//!   Kotlin.

#[cfg(all(feature = "loopback", any(target_os = "android", target_os = "ios")))]
compile_error!(
    "`loopback` is for tests on a computer: it trusts any certificate, so no app may hold it"
);

mod answer;
mod asking;
mod call;
mod earlier;
mod endpoint;
mod events;
mod fits;
mod host;
mod kept;
mod key;
mod link;
mod names;
mod pairing;
mod phone;
mod push;
mod relay;
mod request;
#[cfg(all(test, feature = "loopback"))]
mod tests;
mod unpair;
mod wanted;
mod way;
mod words;

pub use answer::Answer;
pub use asking::AskError;
pub use events::Events;
pub use fits::{Fit, fit};
pub use host::{BadHost, Host};
pub use kept::{Kept, RegisteringAtRest, Standing};
pub use key::PhoneKey;
pub use link::{Ended, Link};
pub use names::{Family, LookUp, Names, NotFound};
pub use pairing::{Code, Pair, PairError, Pairing};
pub use phone::{Phone, ReachError, Side, Unreached};
pub use push::{PushError, Pushed};
pub use request::Request;
pub use swarmed_protocol::{
    BadCode, CameOf, Door, Method, Press, PushAddress, PushKey, PushRegistration, PushSecret,
    PushStanding, PushTried, Waiting, WaitingKind, Waits, Welcome,
};
pub use unpair::Unpaired;
pub use way::Way;
