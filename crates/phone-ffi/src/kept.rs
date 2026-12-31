//! A link that is kept up, how it stands, and what is asked over it.

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crate::calls::{Broken, Held, Place, Runs};
use crate::places::Host;
use crate::values::{self, Answer, AskError, CameOf, CameOfError, Press, Request, Standing};

/// A link to a host that is kept up by itself, from [`Phone::keep`](crate::Phone::keep) to
/// [`Kept::end`], or until the same phone is asked for something else.
///
/// It ends too once Kotlin has let go of this, of its [`Standings`] and of its [`Relays`].
///
/// What is asked after that still gets its answer: [`AskError::NotSent`].
#[derive(uniffi::Object)]
pub struct Kept {
    pub(crate) link: Held<swarmed_phone::Kept>,
    /// The host as [`Phone::keep`](crate::Phone::keep) was given it.
    given: swarmed_phone::Host,
    /// Whether any [`Relays`] of this link has told a change. From then on the app may know the host
    /// as it was given, or as any of them told it: nobody here can say which.
    changed: Arc<AtomicBool>,
}

/// How a [`Kept`] link stands, from [`Kept::standings`] on.
#[derive(uniffi::Object)]
pub struct Standings {
    kept: Held<swarmed_phone::Kept>,
    /// What was told last. None before the first.
    told: Mutex<Option<Told>>,
}

/// What was told, or where that broke off.
type Told = Result<swarmed_phone::Standing, Place>;

/// Where the host of a [`Kept`] link is found, each time it says so, from [`Kept::relays`] on.
#[derive(uniffi::Object)]
pub struct Relays {
    kept: Held<swarmed_phone::Kept>,
    changed: Arc<AtomicBool>,
    known: Mutex<Known>,
}

/// The host as the app knows it from one [`Relays`].
#[derive(Clone)]
enum Known {
    /// As it was given. This one has told nothing yet.
    Given(swarmed_phone::Host),
    /// As this one told it last.
    Told(swarmed_phone::Host),
    /// Nothing more comes.
    Over,
}

/// What [`Relays`] tells.
#[derive(Debug, uniffi::Enum)]
pub enum RelaysTold {
    /// The host is found at other relays from now on. The app keeps this [`Host`] in place of the one
    /// it had. The link goes by it already, from its next try on.
    Changed {
        /// The same host, with the relays it named.
        host: Arc<Host>,
    },
    /// A bug has ended the link, or finding out where the host is broke off with one. Nothing comes
    /// after this.
    Broke {
        /// The file and the line, such as `kept.rs:88`. The file alone if it was the link: that is
        /// kept up by itself, with no call to note the line.
        place: String,
    },
}

/// What happens on a host, line by line, from [`Kept::events`].
#[derive(uniffi::Object)]
pub struct Events(Held<tokio::sync::Mutex<swarmed_phone::Events>>);

impl Kept {
    pub(crate) fn new(runs: Runs, kept: swarmed_phone::Kept, given: swarmed_phone::Host) -> Self {
        Self {
            link: Held::new(runs, Arc::new(kept)),
            given,
            changed: Arc::default(),
        }
    }

    /// A share in the link for something that tells of it.
    fn share(&self) -> Held<swarmed_phone::Kept> {
        Held::new(self.link.runs.clone(), Arc::clone(self.link.it()))
    }
}

#[uniffi::export]
impl Kept {
    /// How the link stands, from now on.
    #[must_use]
    pub fn standings(&self) -> Arc<Standings> {
        Arc::new(Standings {
            kept: self.share(),
            told: Mutex::new(None),
        })
    }

    /// Where the host is found, whenever that is elsewhere than [`Phone::keep`](crate::Phone::keep)
    /// was told.
    ///
    /// Each of these begins anew. Once one of them has told a change, a new one first tells where
    /// the host is now, whatever the app may know already: the one before may have been given up
    /// before the app had kept what it told.
    #[must_use]
    pub fn relays(&self) -> Arc<Relays> {
        Arc::new(Relays {
            kept: self.share(),
            changed: Arc::clone(&self.changed),
            known: Mutex::new(Known::Given(self.given.clone())),
        })
    }

    /// Asks the host for something, under the name of the `press` that made it if there is one. A
    /// refusal is an [`Answer`] too, whose status says so.
    ///
    /// What only reads waits up to half a minute for a link. A call is [`AskError::NotSent`] at once
    /// without one, so that nothing is done late. If a call that names a press gets no answer, this
    /// asks after it for up to a minute.
    ///
    /// An answer of more than `at_most` bytes, unpacked, is [`AskError::TooLarge`]. Without a number
    /// it may have as many as a phone has room for beside the others that arrive, and never more.
    pub async fn ask(
        &self,
        request: Request,
        press: Option<Press>,
        at_most: Option<u64>,
    ) -> Result<Answer, AskError> {
        let request = request.with(press, at_most);
        let answer = self.link.call(async move |kept| kept.ask(&request).await);
        Ok(answer.await??.into())
    }

    /// Listens to what happens on the host, until the link is lost. Without a link it waits for one
    /// up to half a minute, and is no wish for a try: only [`Kept::try_now`] is.
    ///
    /// A host has one such stream for each phone: a second one ends the first.
    pub async fn events(&self) -> Result<Arc<Events>, AskError> {
        let runs = self.link.runs.clone();
        let events = self.link.call(async move |kept| {
            let events = kept.events().await;
            events.map(|events| Events(Held::new(runs, Arc::new(events.into()))))
        });
        Ok(Arc::new(events.await??))
    }

    /// Asks what came of `press`, however long ago it was. That never starts it.
    pub async fn came_of(&self, press: Press) -> Result<CameOf, CameOfError> {
        let press = press.into();
        let came = self.link.call(async move |kept| kept.came_of(&press).await);
        values::came_of(came.await?)
    }

    /// Has the phone look at its link now. The app calls it when the network changed and when it
    /// comes back to the front: a link that is down is tried at once, and one that is up has to
    /// answer. It ends a [`Kept::rest`] too, and nothing else does. What began a moment ago is left
    /// alone, so it may be called for each reason there is.
    ///
    /// That it broke is for the app's log.
    pub fn try_now(&self) -> Result<(), Broken> {
        self.link.tells(swarmed_phone::Kept::try_now)
    }

    /// Ends the link and tries nothing, until [`Kept::try_now`]. The app calls it when it has left
    /// the front. What waits for a link goes on waiting, and the time it rests does not count for
    /// that. That it broke is for the app's log.
    pub fn rest(&self) -> Result<(), Broken> {
        self.link.tells(swarmed_phone::Kept::rest)
    }

    /// Ends the link and keeps none up any more. That it broke is for the app's log.
    pub fn end(&self) -> Result<(), Broken> {
        self.link.tells(swarmed_phone::Kept::end)
    }
}

#[uniffi::export]
impl Standings {
    /// How the link stands now, and from the second time on how it stands once that has changed.
    /// None after [`Standing::Over`], [`Standing::Stopped`] and [`Standing::Broke`], since nothing
    /// comes after those.
    ///
    /// It may be given up and asked again, by one at a time. Of several changes in between only the
    /// last is told.
    pub async fn next(&self) -> Option<Standing> {
        let told = self.told().clone();
        if told.as_ref().is_some_and(is_the_last) {
            return None;
        }
        let known = told.and_then(Result::ok);
        let standing = self.kept.call(async move |kept| match known {
            None => kept.standing(),
            Some(known) => kept.standing_after(&known).await,
        });
        let standing = standing.await;
        *self.told() = Some(standing.clone());
        Some(standing.map_or_else(Standing::from, Standing::from))
    }
}

impl Standings {
    fn told(&self) -> std::sync::MutexGuard<'_, Option<Told>> {
        self.told.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[uniffi::export]
impl Relays {
    /// Waits until the host is found elsewhere than the app knows, and says where: at once if it
    /// said so before anybody asked. None once the link is over, as [`Standings::next`] tells it.
    ///
    /// It may be given up and asked again, by one at a time. Of several changes in between only the
    /// last is told.
    pub async fn next(&self) -> Option<RelaysTold> {
        let known = match self.known().clone() {
            Known::Over => return None,
            Known::Given(_) if self.changed.load(Ordering::SeqCst) => None,
            Known::Given(host) | Known::Told(host) => Some(host),
        };
        let told = self.kept.call(async move |kept| {
            let host = match known {
                None => Some(kept.host()),
                Some(known) => kept.host_after(&known).await,
            };
            host.ok_or_else(|| kept.standing())
        });
        match told.await {
            Ok(Ok(host)) => Some(self.tells(host)),
            Ok(Err(over)) => self.ends(at_the_end(&over)),
            Err(place) => self.ends(Some(place.into())),
        }
    }
}

impl Relays {
    fn tells(&self, host: swarmed_phone::Host) -> RelaysTold {
        // Before the app hears of it, so that whoever begins after that knows.
        self.changed.store(true, Ordering::SeqCst);
        *self.known() = Known::Told(host.clone());
        RelaysTold::Changed {
            host: Arc::new(Host(host)),
        }
    }

    /// Tells `last`, if there is that much left to tell, and nothing after it.
    fn ends(&self, last: Option<RelaysTold>) -> Option<RelaysTold> {
        *self.known() = Known::Over;
        last
    }

    fn known(&self) -> std::sync::MutexGuard<'_, Known> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What is left to tell of the relays of a link that is over.
pub(crate) fn at_the_end(over: &swarmed_phone::Standing) -> Option<RelaysTold> {
    match over {
        swarmed_phone::Standing::Broke => Some(RelaysTold::Broke {
            place: "kept.rs".into(),
        }),
        swarmed_phone::Standing::Reaching(_)
        | swarmed_phone::Standing::Up { .. }
        | swarmed_phone::Standing::Over(_)
        | swarmed_phone::Standing::Stopped => None,
    }
}

impl From<Place> for RelaysTold {
    fn from(Place(place): Place) -> Self {
        Self::Broke { place }
    }
}

/// Whether nothing can come after this.
const fn is_the_last(told: &Told) -> bool {
    match told {
        Ok(swarmed_phone::Standing::Reaching(_) | swarmed_phone::Standing::Up { .. }) => false,
        Ok(
            swarmed_phone::Standing::Over(_)
            | swarmed_phone::Standing::Stopped
            | swarmed_phone::Standing::Broke,
        )
        | Err(_) => true,
    }
}

#[uniffi::export]
impl Events {
    /// The next line, as the host wrote it: an object in JSON. None once the events are over. The
    /// app then listens anew, and has the page read everything again.
    ///
    /// Who gives this up listens anew too: a line that came at that very moment is lost.
    pub async fn next(&self) -> Result<Option<String>, Broken> {
        let next = self.0.call(async |events| events.lock().await.next().await);
        Ok(next.await?)
    }
}

impl fmt::Debug for Kept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Kept").finish_non_exhaustive()
    }
}

impl fmt::Debug for Standings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Standings").finish_non_exhaustive()
    }
}

impl fmt::Debug for Relays {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Relays").finish_non_exhaustive()
    }
}

impl fmt::Debug for Events {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Events").finish_non_exhaustive()
    }
}
