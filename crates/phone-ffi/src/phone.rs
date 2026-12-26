//! The phone as one host knows it, and pairing with that host.

use std::fmt;
use std::sync::Arc;

use swarmed_phone::Names;

use crate::calls::{Held, Runs};
use crate::kept::Kept;
use crate::lookup::{ByKotlin, Lookup};
use crate::places::{Code, Host, PhoneKey};
use crate::values::PairError;

/// The phone, as one host knows it, from [`Engine::phone`](crate::Engine::phone).
///
/// It does one thing at a time: pairing, keeping a link or nothing. Each call of [`Phone::pair`]
/// and [`Phone::keep`] ends what the one before it began.
#[derive(uniffi::Object)]
pub struct Phone {
    phone: Held<swarmed_phone::Phone>,
    names: Arc<ByKotlin>,
}

/// What came of [`Phone::pair`].
#[derive(Debug, uniffi::Enum)]
pub enum Pair {
    /// The host knows the phone already, and nobody has to be asked. The app keeps the code's
    /// [`Host`] in place of the one it had, for the relays it names, and calls [`Phone::keep`].
    Known,
    /// The host's user is being asked.
    Asked {
        /// What waits for the answer.
        pairing: Arc<Pairing>,
    },
}

/// A pairing that waits for the yes of the host's user, while both sides show the same number.
///
/// It waits and calls again by itself, also while nobody asks for its answer.
#[derive(uniffi::Object)]
pub struct Pairing(Held<swarmed_phone::Pairing>);

impl Phone {
    pub(crate) fn new(
        runs: Runs,
        key: &PhoneKey,
        app_version: String,
        lookup: Arc<dyn Lookup>,
    ) -> Self {
        let names = Arc::new(ByKotlin::new(lookup));
        let asked: Arc<dyn Names> = Arc::<ByKotlin>::clone(&names);
        let phone = swarmed_phone::Phone::with_names(key.0.clone(), app_version, asked);
        Self {
            phone: Held::new(runs, Arc::new(phone)),
            names,
        }
    }
}

#[uniffi::export]
impl Phone {
    /// Pairs with the host that shows `code`, under `name`: up to where its user is asked, or
    /// through if the host knows the phone already.
    pub async fn pair(&self, code: &Code, name: String) -> Result<Pair, PairError> {
        if self.names.has_ended() {
            return Err(PairError::Stopped);
        }
        let (runs, code) = (self.phone.runs.clone(), code.0.clone());
        let paired = self.phone.call(async move |phone| {
            let paired = phone.pair(&code, &name).await;
            // In here, since a link that is dropped ends its connection.
            paired.map(|pair| Pair::of(runs, pair))
        });
        Ok(paired.await??)
    }

    /// Keeps a link to `host` up from now on.
    #[must_use]
    pub fn keep(&self, host: &Host) -> Arc<Kept> {
        let runs = &self.phone.runs;
        let kept = runs.within(|| self.phone.it().keep(&host.0));
        if self.names.has_ended() {
            kept.end();
        }
        Arc::new(Kept::new(runs.clone(), kept))
    }

    /// Ends the connection for good, and waits until the host has heard of it or a moment is over.
    /// The phone lets go of what looks up names for it. From then on [`Phone::pair`] gives
    /// [`PairError::Stopped`], and what [`Phone::keep`] gives stands as stopped.
    ///
    /// Not `close`, since every object in Kotlin has a `close` that only lets go of it.
    pub async fn shut(&self) {
        self.names.ends();
        let closed = self.phone.call(async |phone| phone.close().await);
        // Whatever broke, there is nothing the app could do about a connection it is done with.
        let _nothing_to_tell = closed.await;
    }
}

impl Pair {
    fn of(runs: Runs, pair: swarmed_phone::Pair) -> Self {
        match pair {
            swarmed_phone::Pair::Known(_link) => Self::Known,
            swarmed_phone::Pair::Asked(pairing) => Self::Asked {
                pairing: Arc::new(Pairing(Held::new(runs, Arc::new(pairing)))),
            },
        }
    }
}

#[uniffi::export]
impl Pairing {
    /// The number to show. The user says yes on the host only if it shows the same.
    #[must_use]
    pub fn number(&self) -> String {
        self.0.it().number().into()
    }

    /// What the host is called. It may be empty.
    #[must_use]
    pub fn host_name(&self) -> String {
        self.0.it().host_name().into()
    }

    /// Waits until the host's user has said yes, and the phone is paired. The app then keeps the
    /// code's [`Host`] and the phone's key, and calls [`Phone::keep`].
    ///
    /// It may be given up and asked again: the answer stays.
    pub async fn answered(&self) -> Result<(), PairError> {
        let answered = self.0.call(async |pairing| pairing.answered().await);
        Ok(answered.await??)
    }

    /// Ends the wait. Whoever waits for the answer hears [`PairError::Stopped`], unless it had come.
    pub fn end(&self) {
        self.0.tells(swarmed_phone::Pairing::end);
    }
}

impl fmt::Debug for Phone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Phone").finish_non_exhaustive()
    }
}

/// Without the number and the host's name, which `crates/phone` shows and a log of the app's need
/// not have.
impl fmt::Debug for Pairing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pairing").finish_non_exhaustive()
    }
}
