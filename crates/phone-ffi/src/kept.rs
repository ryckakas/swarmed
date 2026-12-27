//! A link that is kept up, how it stands, and what is asked over it.

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use crate::calls::{Broken, Held, Place, Runs};
use crate::values::{self, Answer, AskError, CameOf, CameOfError, Press, Request, Standing};

/// A link to a host that is kept up by itself, from [`Phone::keep`](crate::Phone::keep) to
/// [`Kept::end`], or until the same phone is asked for something else. It ends too once Kotlin has
/// let go of this and of its [`Standings`].
///
/// What is asked after that still gets its answer: [`AskError::NotSent`].
#[derive(uniffi::Object)]
pub struct Kept(Held<swarmed_phone::Kept>);

/// How a [`Kept`] link stands, from [`Kept::standings`] on.
#[derive(uniffi::Object)]
pub struct Standings {
    kept: Held<swarmed_phone::Kept>,
    /// What was told last. None before the first.
    told: Mutex<Option<Told>>,
}

/// What was told, or where that broke off.
type Told = Result<swarmed_phone::Standing, Place>;

/// What happens on a host, line by line, from [`Kept::events`].
#[derive(uniffi::Object)]
pub struct Events(Held<tokio::sync::Mutex<swarmed_phone::Events>>);

impl Kept {
    pub(crate) fn new(runs: Runs, kept: swarmed_phone::Kept) -> Self {
        Self(Held::new(runs, Arc::new(kept)))
    }
}

#[uniffi::export]
impl Kept {
    /// How the link stands, from now on.
    #[must_use]
    pub fn standings(&self) -> Arc<Standings> {
        Arc::new(Standings {
            kept: Held::new(self.0.runs.clone(), Arc::clone(self.0.it())),
            told: Mutex::new(None),
        })
    }

    /// Asks the host for something, under the name of the `press` that made it if there is one. A
    /// refusal is an [`Answer`] too, whose status says so.
    ///
    /// What only reads waits up to half a minute for a link. A call is [`AskError::NotSent`] at once
    /// without one, so that nothing is done late. If a call that names a press gets no answer, this
    /// asks after it for up to a minute.
    pub async fn ask(&self, request: Request, press: Option<Press>) -> Result<Answer, AskError> {
        let request = request.with(press);
        let answer = self.0.call(async move |kept| kept.ask(&request).await);
        Ok(answer.await??.into())
    }

    /// Listens to what happens on the host, until the link is lost.
    ///
    /// A host has one such stream for each phone: a second one ends the first.
    pub async fn events(&self) -> Result<Arc<Events>, AskError> {
        let runs = self.0.runs.clone();
        let events = self.0.call(async move |kept| {
            let events = kept.events().await;
            events.map(|events| Events(Held::new(runs, Arc::new(events.into()))))
        });
        Ok(Arc::new(events.await??))
    }

    /// Asks what came of `press`, however long ago it was. That never starts it.
    pub async fn came_of(&self, press: Press) -> Result<CameOf, CameOfError> {
        let press = press.into();
        let came = self.0.call(async move |kept| kept.came_of(&press).await);
        values::came_of(came.await?)
    }

    /// Has the phone look at its link now. The app calls it when the network changed and when it
    /// comes back to the front: a link that is down is tried at once, and one that is up has to
    /// answer.
    ///
    /// That it broke is for the app's log.
    pub fn try_now(&self) -> Result<(), Broken> {
        self.0.tells(swarmed_phone::Kept::try_now)
    }

    /// Ends the link and keeps none up any more. That it broke is for the app's log.
    pub fn end(&self) -> Result<(), Broken> {
        self.0.tells(swarmed_phone::Kept::end)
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

impl fmt::Debug for Events {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Events").finish_non_exhaustive()
    }
}
