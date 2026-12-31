//! The phone as one host knows it, and pairing with that host.

use std::fmt;
use std::sync::Arc;

use crate::calls::{Broken, Held, Runs};
use crate::kept::Kept;
use crate::lookup::{ByKotlin, Lookup};
use crate::places::{Code, Host, PhoneKey};
use crate::values::{PairError, Unpaired};

/// The phone, as one host knows it, from [`Engine::phone`](crate::Engine::phone).
///
/// It does one thing at a time: pairing, keeping a link, unpairing or nothing. Each call of
/// [`Phone::pair`], [`Phone::keep`], [`Phone::keep_at_rest`], [`Phone::unpair`] and [`Phone::shut`]
/// ends what the one before it began.
#[derive(uniffi::Object)]
pub struct Phone(Held<swarmed_phone::Phone>);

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
        let names = Arc::new(ByKotlin(lookup));
        let phone = swarmed_phone::Phone::with_names(key.0.clone(), app_version, names);
        Self(Held::new(runs, Arc::new(phone)))
    }

    /// The link that `keeps` begins, within the engine's runtime, as each of them asks for.
    fn begins(
        &self,
        host: &Host,
        keeps: fn(&swarmed_phone::Phone, &swarmed_phone::Host) -> swarmed_phone::Kept,
    ) -> Arc<Kept> {
        let runs = &self.0.runs;
        let kept = runs.within(|| keeps(self.0.it(), &host.0));
        Arc::new(Kept::new(runs.clone(), kept, host.0.clone()))
    }
}

#[uniffi::export]
impl Phone {
    /// Pairs with the host that shows `code`, under `name`: up to where its user is asked, or
    /// through if the host knows the phone already.
    pub async fn pair(&self, code: &Code, name: String) -> Result<Pair, PairError> {
        let (runs, code) = (self.0.runs.clone(), code.0.clone());
        let paired = self.0.call(async move |phone| {
            let paired = phone.pair(&code, &name).await;
            // In here, since a link that is dropped ends its connection.
            paired.map(|pair| Pair::of(runs, pair))
        });
        Ok(paired.await??)
    }

    /// Keeps a link to `host` up from now on.
    #[must_use]
    pub fn keep(&self, host: &Host) -> Arc<Kept> {
        self.begins(host, swarmed_phone::Phone::keep)
    }

    /// The same, for a link that is not wanted yet: it opens nothing and calls nobody before
    /// [`Kept::try_now`]. [`Kept::rest`] told after [`Phone::keep`] may come too late for that.
    #[must_use]
    pub fn keep_at_rest(&self, host: &Host) -> Arc<Kept> {
        self.begins(host, swarmed_phone::Phone::keep_at_rest)
    }

    /// Has `host` take this phone off its list of paired devices, and closes the endpoint. It is over
    /// within about ten seconds, and says whether the host confirmed it. The app forgets the host
    /// either way.
    ///
    /// Given up, it ends here, and the host may have done it by then.
    pub async fn unpair(&self, host: &Host) -> Result<Unpaired, Broken> {
        let host = host.0.clone();
        let unpaired = self.0.call(async move |phone| phone.unpair(&host).await);
        Ok(unpaired.await?.into())
    }

    /// Ends the connection and closes the endpoint, and waits until the host has heard of it or a
    /// moment is over. A link that was kept stands as stopped then. [`Phone::pair`] and
    /// [`Phone::keep`] open a new one.
    ///
    /// That it broke is for the app's log: there is nothing to do about a connection the app is done
    /// with. Not `close`, since every object in Kotlin has a `close` that only lets go of it.
    pub async fn shut(&self) -> Result<(), Broken> {
        let closed = self.0.call(async |phone| phone.close().await);
        Ok(closed.await?)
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

    /// Has the phone call the host again now. The app calls it when the network changed and when it
    /// comes back to the front. That it broke is for the app's log.
    pub fn try_now(&self) -> Result<(), Broken> {
        self.0.tells(swarmed_phone::Pairing::try_now)
    }

    /// Ends the wait. Whoever waits for the answer hears [`PairError::Stopped`], unless it had come.
    /// That it broke is for the app's log.
    pub fn end(&self) -> Result<(), Broken> {
        self.0.tells(swarmed_phone::Pairing::end)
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
