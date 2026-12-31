//! What the phone app's Kotlin part calls: `crates/phone` through UniFFI (#863), and nothing else.
//!
//! - **Nothing is decided here.** `crates/phone` has the rules and says what each thing means. This
//!   crate hands them over in types that UniFFI can carry, and the module `:rust` of the app is the
//!   only code that sees those.
//! - **Every case stays one of its own** (`values.rs`, and `push.rs` for notices). What `crates/phone`
//!   adds does not compile here before somebody has decided what the app is to hear of it.
//! - **An [`Engine`] is what everything runs on** (`calls.rs`). The app makes it as it loads the
//!   library, so whatever cannot run is known then, and all the rest begins with it.
//! - **A call that Kotlin gives up ends here too,** and so does what Kotlin closes or loses.
//! - **A bug in here breaks one call and never the app.** A panic is caught where it happens and
//!   comes out as `Broke`, with the file and the line. A link or a pairing that goes on by itself
//!   has the file alone, since no call is there to note the line. The text goes nowhere, since it
//!   may hold an address. What Kotlin hears as UniFFI's `InternalException` has such a text, so the
//!   app shows and logs none of those.
//! - **`Debug` and the errors show no key, secret, code, host or address,** nor what a session is
//!   called. The errors have no words for the user either: the app has its own for each case.

#[cfg(panic = "abort")]
compile_error!(
    "the phone app needs `panic = \"unwind\"`: a bug in here would take the whole app down instead \
     of one call, and iroh panics on purpose where Android's context is missing, and catches it"
);

mod calls;
mod kept;
mod lookup;
mod phone;
mod places;
mod push;
#[cfg(test)]
mod tests;
mod values;

pub use calls::{Broken, Engine, StartError, Trial};
pub use kept::{Events, Kept, Relays, RelaysTold, Standings};
pub use lookup::{Family, Lookup, LookupError};
pub use phone::{Pair, Pairing, Phone};
pub use places::{BadCode, BadHost, BadKey, Code, Host, PhoneKey};
pub use push::{
    PushError, PushRegistration, PushStanding, PushTried, Pushed, RegisteringAtRest, Waiting,
    WaitingKind, read_push,
};
pub use values::{
    Answer, AskError, CameOf, CameOfError, Fit, PairError, Press, ReachError, Request, Side,
    Standing, Unpaired, Unreached, Way, Welcome,
};

uniffi::setup_scaffolding!();

/// The version of this crate, which is Swarmed's.
#[uniffi::export]
#[must_use]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").into()
}

/// How a host that speaks these protocol numbers fits this version of the app.
#[uniffi::export]
#[must_use]
pub fn fit(speaks: &[u32]) -> Fit {
    calls::caught(|| swarmed_phone::fit(speaks)).map_or_else(Fit::from, Fit::from)
}
