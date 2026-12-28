//! Keeping a link to a host up, and asking over whichever is up.
//!
//! - **It reaches again by itself,** after a second, then after twice as long each time, up to half
//!   a minute. A link that lasted longer than the pause before it starts that over. Only the host's
//!   "not paired" and versions that do not fit end it, or the app itself.
//! - **A host that says it is going is tried again at once,** and the pauses start over: another
//!   Swarmed on its data may take over. That one can answer only once the first has gone, which may
//!   take some seconds, so a try that fails then waits as after any other. A link that lasted no
//!   longer than the first pause gives no such reason: a host that lets the phone in only to go, over
//!   and over, would otherwise be called without end.
//! - **A link can look open long after it died:** about 30 seconds, and longer when the system had
//!   put the app to sleep, since its clock stood still then. So an app that comes back to the front,
//!   or whose network changed, says so ([`Kept::try_now`]). A link that then does not answer at once
//!   is given up.
//! - **Nothing is sent late, and nothing twice, that does anything.** While there is no link, what
//!   only reads waits for one. Anything else is [`AskError::NotSent`] at once, so that the user
//!   decides whether it is still wanted. Only what reads is asked again when a link was lost under
//!   it, and only once.
//! - **A press that got no answer is asked after,** which never starts it, as soon as a link is up
//!   again. So the user hears what came of it, if only that it was done and its answer is gone.
//!   Only where even that cannot be found out in a minute do they hear that nobody knows.
//! - **It says which way the link goes,** directly or through a relay (`way.rs`). A change of that
//!   alone is told, and touches nothing else: what is being asked goes on.
//! - **It hears the host's words** (`words.rs`), as part of staying with a link: so what ends the one
//!   ends the other, and a mistake in it is told as any other in here. Relays the host names are
//!   used from the next try on, whether or not the app has kept them by then. The link that is up
//!   stays as it is, on the relay it began at, and so does what is being asked over it.

use std::convert::Infallible;
use std::fmt;
use std::future::pending;
use std::pin::pin;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use swarmed_protocol::{CameOf, HostWord, Press, Welcome};
use tokio::sync::{Notify, watch};
use tokio::task::AbortHandle;
use tokio::time::{Instant, sleep, timeout};

use crate::answer::Answer;
use crate::asking::AskError;
use crate::call::Caller;
use crate::events::Events;
use crate::host::Host;
use crate::link::{Ended, Link};
use crate::phone::{Phone, ReachError};
use crate::request::Request;
use crate::way::{self, Way};
use crate::words::Words;

/// The status with which a host says that it cannot tell now who is asking.
const CANNOT_TELL: u16 = 503;

/// A link to a host that is kept up, from [`Phone::keep`].
///
/// It goes on by itself. Dropping it ends it, and so does [`Kept::end`]. So does whatever else the
/// app has the same [`Phone`] do: reach, pair, keep again, or close.
pub struct Kept {
    keeping: Arc<Keeping>,
    task: AbortHandle,
}

/// How a [`Kept`] link stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// There is no link, and the phone tries to reach the host. With why the last try failed, or
    /// none before the first has, or when a link was just lost.
    Reaching(Option<ReachError>),
    /// The host is reached.
    ///
    /// This says how the link stands, and not that one was made: one that was lost and quickly made
    /// again, to a host that says the same of itself, may stand as it did all along, and then nobody
    /// is told. That a link is another one shows by the [`Events`], which end with each.
    Up {
        /// What the host said of itself.
        welcome: Welcome,
        /// Which way the link goes. The first counts at once, another once it held for a moment.
        way: Way,
    },
    /// The phone tries no more: it is not paired any more, or the versions do not fit.
    Over(ReachError),
    /// The app itself has ended it.
    Stopped,
    /// A mistake in here has ended it. The app may keep one again.
    Broke,
}

/// The same as [`Standing`], with the link.
#[derive(Clone)]
enum State {
    Reaching(Option<ReachError>),
    Up(Arc<Link>, Way),
    Over(ReachError),
    Stopped,
    Broke,
}

/// What goes on beside the app.
struct Keeping {
    caller: Arc<Caller>,
    /// Where the next try looks for the host: as the app knew it, until the host says otherwise.
    host: watch::Sender<Host>,
    /// What the app asked for as this began: once it asks for anything else, this ends.
    turn: u64,
    state: watch::Sender<State>,
    /// That a try is wanted now: the app says so, or the last link gave a reason to.
    wanted: Notify,
    /// Whether the app has it rest.
    rests: watch::Sender<bool>,
}

/// What the task that keeps the link holds.
///
/// If that ended without a word, as by a panic, the app would see the link stand as it did for
/// ever, and wait for it.
struct Keeps(Arc<Keeping>);

impl Drop for Keeps {
    fn drop(&mut self) {
        // A panic drops the task as it passes through. One that was ended is dropped by the
        // runtime, on a thread where nothing panics.
        let end = if thread::panicking() {
            State::Broke
        } else {
            State::Stopped
        };
        self.0.state.send_if_modified(|state| state.ends(end));
    }
}

impl Phone {
    /// Keeps a link to `host` up from now on, and asks over it.
    ///
    /// As [`Phone::reach`] does, it ends what this phone had open. It is called within a Tokio
    /// runtime.
    #[must_use]
    pub fn keep(&self, host: &Host) -> Kept {
        let keeping = Arc::new(Keeping {
            caller: Arc::clone(&self.caller),
            host: watch::Sender::new(host.clone()),
            turn: self.caller.next_turn(),
            state: watch::Sender::new(State::Reaching(None)),
            wanted: Notify::new(),
            rests: watch::Sender::new(false),
        });
        let keeps = Keeps(Arc::clone(&keeping));
        let task = tokio::spawn(async move { keeps.0.keep().await });
        Kept {
            keeping,
            task: task.abort_handle(),
        }
    }
}

impl Kept {
    /// How it stands now.
    #[must_use]
    pub fn standing(&self) -> Standing {
        self.keeping.state.borrow().standing()
    }

    /// Waits until it stands in another way than `known`, and says how.
    pub async fn standing_after(&self, known: &Standing) -> Standing {
        let mut state = self.keeping.state.subscribe();
        let other = state.wait_for(|state| state.standing() != *known).await;
        other.map_or(Standing::Stopped, |state| state.standing())
    }

    /// Where the host is found now: as the app gave it to [`Phone::keep`], or as it said last.
    #[must_use]
    pub fn host(&self) -> Host {
        self.keeping.host.borrow().clone()
    }

    /// Waits until the host is found elsewhere than `known` says, and gives where: it is the same
    /// host, with the relays it named over a link of this one. None once this link is over and there
    /// is nothing else to give, since nothing comes after that.
    ///
    /// The app keeps what it gets in place of what it had. It begins with the host it gave to
    /// [`Phone::keep`], and goes on with what it was given last. An app that asks late misses
    /// nothing: it gets at once what the host said last.
    pub async fn host_after(&self, known: &Host) -> Option<Host> {
        let mut host = self.keeping.host.subscribe();
        let mut state = self.keeping.state.subscribe();
        let other = tokio::select! {
            other = host.wait_for(|host| host != known) => other.ok().map(|host| host.clone()),
            _over = state.wait_for(State::is_over) => None,
        };
        // The host's last word may have come in the same moment as the end.
        other.or_else(|| {
            let last = host.borrow();
            (*last != *known).then(|| last.clone())
        })
    }

    /// Has the phone look at its link now, for when the app comes back to the front or the network
    /// changed: one that is down is tried at once, and one that is up has to answer. It ends a
    /// [`Kept::rest`] too, and nothing else does.
    pub fn try_now(&self) {
        self.keeping.rests.send_replace(false);
        self.keeping.wanted.notify_one();
    }

    /// Ends the link and tries nothing, until [`Kept::try_now`]: for when the app leaves the front.
    ///
    /// It stands as [`Standing::Reaching`] without a reason then.
    pub fn rest(&self) {
        self.keeping.rests.send_replace(true);
    }

    /// Asks the host for something, as [`Link::ask`] does.
    ///
    /// What only reads waits up to half a minute for a link, and is asked once more if that is lost
    /// under it. Anything else is [`AskError::NotSent`] at once without a link. If it got no answer
    /// and names a press, this finds out what came of that, for up to a minute: the answer is then
    /// the press's own, [`AskError::NotDone`] or [`AskError::AnswerGone`], each of which is certain.
    pub async fn ask(&self, request: &Request) -> Result<Answer, AskError> {
        let on = |link: Arc<Link>| async move { link.ask(request).await };
        if request.only_reads() {
            return self.reads(on).await;
        }
        let link = self.keeping.state.borrow().link()?;
        match (link.ask(request).await, request.press()) {
            (Err(AskError::NoAnswer), Some(press)) => {
                drop(link);
                let found = timeout(self.limits().found_out, self.find_out(press)).await;
                found.unwrap_or(Err(AskError::NoAnswer))
            }
            (answer, _) => answer,
        }
    }

    /// Listens to what happens on the host, as [`Link::events`] does, once there is a link. It
    /// waits for one up to half a minute.
    pub async fn events(&self) -> Result<Events, AskError> {
        let link = self.keeping.link(self.limits().link).await?;
        link.events().await
    }

    /// Asks what came of `press`, as [`Link::came_of`] does, however long ago it was. Since that
    /// starts nothing, it waits for a link and is asked once more, as what only reads.
    pub async fn came_of(&self, press: &Press) -> Result<CameOf, AskError> {
        self.reads(|link| async move { link.came_of(press).await })
            .await
    }

    /// Ends the link and keeps none up any more.
    pub fn end(&self) {
        self.task.abort();
        let state = &self.keeping.state;
        state.send_if_modified(|state| state.ends(State::Stopped));
    }

    fn limits(&self) -> &crate::call::Limits {
        &self.keeping.caller.limits
    }

    /// What `ask` comes to, on the link after this one too if this one is lost under it.
    ///
    /// It gets the link itself, since of a borrow the compiler cannot tell that the whole stays
    /// [`Send`], as a call of the app has to be.
    async fn reads<T, F>(&self, ask: impl Fn(Arc<Link>) -> F) -> Result<T, AskError>
    where
        F: Future<Output = Result<T, AskError>>,
    {
        let link = self.keeping.link(self.limits().link).await?;
        let answer = ask(Arc::clone(&link)).await;
        let unanswered = matches!(answer, Err(AskError::NotSent | AskError::NoAnswer));
        if !unanswered || link.has_ended().is_none() {
            return answer;
        }
        drop(link);
        let next = self.keeping.link(self.limits().link).await?;
        ask(next).await
    }

    /// The answer `press` got, asked for on one link after the other until a host says.
    async fn find_out(&self, press: &Press) -> Result<Answer, AskError> {
        loop {
            let link = self.keeping.link(self.limits().found_out).await;
            let link = link.map_err(|error| unknown(&error))?;
            match link.came_of(press).await {
                Ok(came_of) => return outcome(came_of),
                Err(
                    AskError::NotSent
                    | AskError::NoAnswer
                    | AskError::Refused {
                        status: CANNOT_TELL,
                        ..
                    },
                ) => sleep(self.limits().pause).await,
                Err(error) => return Err(unknown(&error)),
            }
        }
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        self.end();
    }
}

impl fmt::Debug for Kept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Kept")
            .field("standing", &self.standing())
            .finish_non_exhaustive()
    }
}

/// What the app hears of a press that was asked after. Only that the host cannot say is no answer.
fn outcome(came_of: CameOf) -> Result<Answer, AskError> {
    match came_of {
        CameOf::Done { status, answer } => Ok(Answer::kept(status, &answer)),
        CameOf::NotDone => Err(AskError::NotDone),
        CameOf::AnswerGone => Err(AskError::AnswerGone),
        CameOf::AnotherRun => Err(AskError::NoAnswer),
    }
}

/// What it says of a press that asking after it came to `error`. Only a press that was done has an
/// answer that can be too large.
fn unknown(error: &AskError) -> AskError {
    match error {
        AskError::NotPaired => AskError::NotPaired,
        AskError::TooLarge => AskError::TooLarge,
        _ => AskError::NoAnswer,
    }
}

impl State {
    fn standing(&self) -> Standing {
        match self {
            Self::Reaching(why) => Standing::Reaching(why.clone()),
            Self::Up(link, way) => Standing::Up {
                welcome: link.welcome().clone(),
                way: *way,
            },
            Self::Over(why) => Standing::Over(why.clone()),
            Self::Stopped => Standing::Stopped,
            Self::Broke => Standing::Broke,
        }
    }

    /// Becomes `next`, unless it has ended, and says whether it did.
    fn becomes(&mut self, next: Self) -> bool {
        let goes_on = !matches!(self, Self::Stopped | Self::Broke);
        if goes_on {
            *self = next;
        }
        goes_on
    }

    /// Ends what goes on, which then stands as `end`, and says whether that changed anything: what
    /// is over stays as it is.
    fn ends(&mut self, end: Self) -> bool {
        if let Self::Up(link, _) = self {
            link.end();
        }
        let ends = !self.is_over();
        if ends {
            *self = end;
        }
        ends
    }

    /// Whether nothing comes after this.
    const fn is_over(&self) -> bool {
        matches!(self, Self::Over(_) | Self::Stopped | Self::Broke)
    }

    /// The link to ask over, or what a request hears for which there is none.
    fn link(&self) -> Result<Arc<Link>, AskError> {
        match self {
            Self::Up(link, _) => Ok(Arc::clone(link)),
            Self::Over(ReachError::NotPaired) => Err(AskError::NotPaired),
            Self::Reaching(_) | Self::Over(_) | Self::Stopped | Self::Broke => {
                Err(AskError::NotSent)
            }
        }
    }

    /// Whether another link may come before one can be asked over.
    fn may_change(&self) -> bool {
        match self {
            Self::Reaching(_) => true,
            // It ended a moment ago, which is not told yet.
            Self::Up(link, _) => link.has_ended().is_some(),
            Self::Over(_) | Self::Stopped | Self::Broke => false,
        }
    }
}

impl Keeping {
    /// The link that is up, waited for up to `limit`.
    async fn link(&self, limit: Duration) -> Result<Arc<Link>, AskError> {
        let mut state = self.state.subscribe();
        let settled = timeout(limit, state.wait_for(|state| !state.may_change())).await;
        match settled {
            Ok(Ok(state)) => state.link(),
            _ => Err(AskError::NotSent),
        }
    }

    /// Reaches the host again and again, until it is over, and rests in between.
    async fn keep(&self) {
        loop {
            tokio::select! {
                () = self.tries_on() => return,
                () = self.comes_to_rest(true) => {}
            }
            // What went on is dropped by now, and the link with how it stood.
            self.tell(State::Reaching(None));
            self.caller.close().await;
            self.comes_to_rest(false).await;
        }
    }

    /// Waits until the app has this rest, or no longer.
    async fn comes_to_rest(&self, rests: bool) {
        let mut told = self.rests.subscribe();
        // It fails only with what sends it gone, which this holds.
        let _told = told.wait_for(|now| *now == rests).await;
    }

    /// Reaches the host again and again, until it is over.
    async fn tries_on(&self) {
        let mut pause = self.caller.limits.pause;
        while self.tries(&mut pause).await {}
    }

    /// Reaches the host once, stays with the link, and waits for as long as `pause` before the next
    /// try. False once there is to be none.
    async fn tries(&self, pause: &mut Duration) -> bool {
        let reached = self.reached().await;
        let since = Instant::now();
        let state = match reached {
            Some(Ok(link)) => self.stays(link).await,
            Some(Err(error)) => after(error),
            None => State::Stopped,
        };
        // The app asked for something else meanwhile, which may be what ended the link.
        let state = if self.caller.turn() == self.turn {
            state
        } else {
            State::Stopped
        };
        let goes_on = matches!(state, State::Reaching(_));
        self.tell(state);
        if goes_on && since.elapsed() > *pause {
            *pause = self.caller.limits.pause;
        }
        if goes_on {
            *pause = self.waits(*pause).await;
        }
        goes_on
    }

    /// Waits for `pause`, or until the app wants a try, and gives the pause after that one.
    async fn waits(&self, pause: Duration) -> Duration {
        let limits = &self.caller.limits;
        if timeout(pause, self.wanted.notified()).await.is_err() {
            return limits.longest_pause.min(pause * 2);
        }
        self.caller.network_changed().await;
        limits.pause
    }

    /// Says how it stands now, unless the app has ended it: this may still run a moment after that.
    fn tell(&self, state: State) {
        self.state.send_if_modified(|now| now.becomes(state));
    }

    /// What came of reaching the host, or none once the app has asked for something else. If the
    /// app wants a try meanwhile, this one goes on, over the network there is now, and the next
    /// follows it at once.
    async fn reached(&self) -> Option<Result<Link, ReachError>> {
        let mut reaching = pin!(self.reaches());
        tokio::select! {
            reached = &mut reaching => return reached,
            () = self.wanted.notified() => self.caller.network_changed().await,
        }
        let reached = reaching.await;
        if matches!(reached, Some(Err(_))) {
            self.wanted.notify_one();
        }
        reached
    }

    async fn reaches(&self) -> Option<Result<Link, ReachError>> {
        let mut earlier = self.caller.earlier.lock().await;
        if self.caller.turn() != self.turn {
            return None;
        }
        let host = self.host.borrow().clone();
        Some(self.caller.reach(&mut earlier, &host).await)
    }

    /// Stays with `link` until it has ended, and gives how it stands then.
    async fn stays(&self, mut link: Link) -> State {
        let since = Instant::now();
        let words = link.words();
        let link = Arc::new(link);
        tokio::select! {
            () = self.looks_when_wanted(&link) => {}
            never = self.follows(&link) => match never {},
            never = self.hears(words) => match never {},
        }
        let ended = link.ended().await;
        if ended == Ended::Going && since.elapsed() > self.caller.limits.pause {
            self.wanted.notify_one();
        }
        match ended {
            Ended::NotPaired => State::Over(ReachError::NotPaired),
            Ended::Going | Ended::ByHost | Ended::ByPhone | Ended::Lost => State::Reaching(None),
        }
    }

    /// Hears what the host says over its link.
    ///
    /// It never ends by itself, since a host that says no more is still there to be asked.
    async fn hears(&self, words: Option<Words>) -> Infallible {
        if let Some(words) = words {
            self.hears_out(words).await;
        }
        pending().await
    }

    /// Hears `words` to their end, and then lets go of them, which tells the host that nobody
    /// listens.
    async fn hears_out(&self, mut words: Words) {
        while let Some(word) = words.next().await {
            self.heard(&word);
        }
    }

    fn heard(&self, word: &HostWord) {
        match word {
            // For the next try: the link that is up needs no other relay.
            HostWord::Relays { relays } => self.host.send_if_modified(|host| {
                let told = host.told(relays);
                told.map(|told| *host = told).is_some()
            }),
            HostWord::Unknown => false,
        };
    }

    /// Says that `link` is up, and which way it goes, each time that this changed and held.
    ///
    /// It never ends by itself: a link that is lost while the app has it looked at would then not be
    /// made again at once.
    async fn follows(&self, link: &Arc<Link>) -> Infallible {
        let mut paths = link.connection.paths_stream();
        let mut goes = Some(way::now(&link.connection));
        while let Some(way) = goes {
            self.tell(State::Up(Arc::clone(link), way));
            goes = way::next(&mut paths, way, self.caller.limits.way_holds).await;
        }
        pending().await
    }

    /// Looks at `link` each time the app wants it, until it has ended.
    async fn looks_when_wanted(&self, link: &Link) {
        while link.has_ended().is_none() {
            tokio::select! {
                _ended = link.ended() => {}
                () = self.wanted.notified() => self.looks_at(link).await,
            }
        }
    }

    /// Ends `link` if the host does not answer on it, and has the next try follow at once.
    async fn looks_at(&self, link: &Link) {
        self.caller.network_changed().await;
        let listing = Request::listing();
        let asked = timeout(self.caller.limits.doubt, link.ask(&listing)).await;
        if matches!(
            asked,
            Err(_) | Ok(Err(AskError::NoAnswer | AskError::NotSent))
        ) {
            link.end();
            self.wanted.notify_one();
        }
    }
}

/// How it stands once a try has failed with `error`.
fn after(error: ReachError) -> State {
    match error {
        ReachError::NotPaired | ReachError::VersionsDoNotFit { .. } => State::Over(error),
        ReachError::TryAgain | ReachError::NotReached(_) => State::Reaching(Some(error)),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use tokio::sync::{Notify, watch};
    use tokio::time::timeout;

    use super::{Keeping, Keeps, Kept, Standing, State};
    use crate::asking::AskError;
    use crate::call::{Caller, Limits};
    use crate::host::Host;
    use crate::key::PhoneKey;
    use crate::names::LooksUp;
    use crate::phone::Phone;
    use crate::request::Request;

    /// Longer than anything here takes, and shorter than a request waits for a link.
    const PATIENCE: Duration = Duration::from_secs(20);

    fn host() -> Host {
        let relays = ["https://127.0.0.1:4433".to_string()];
        Host::new(&PhoneKey::generate().public(), &relays).expect("a host")
    }

    fn keeping(limits: Limits) -> Keeping {
        let (key, limits) = (PhoneKey::generate(), Arc::new(limits));
        let caller = Caller::new(key, "a test".into(), LooksUp::Iroh, limits);
        Keeping {
            host: watch::Sender::new(host()),
            caller: Arc::new(caller),
            turn: 0,
            state: watch::Sender::new(State::Reaching(None)),
            wanted: Notify::new(),
            rests: watch::Sender::new(false),
        }
    }

    #[tokio::test]
    async fn each_pause_is_twice_the_last_up_to_the_longest_until_the_app_wants_a_try() {
        let of = Duration::from_millis;
        let limits = Limits {
            pause: of(1),
            longest_pause: of(5),
            ..Limits::default()
        };
        let keeping = keeping(limits);
        assert_eq!(keeping.waits(of(1)).await, of(2));
        assert_eq!(keeping.waits(of(2)).await, of(4));
        assert_eq!(keeping.waits(of(4)).await, of(5));
        assert_eq!(keeping.waits(of(5)).await, of(5));

        keeping.wanted.notify_one();
        assert_eq!(keeping.waits(Duration::from_secs(3600)).await, of(1));
    }

    /// The task alone, without [`Kept::end`], which would say so itself.
    #[tokio::test]
    async fn a_link_whose_task_was_ended_has_stopped() {
        let kept = Phone::new(PhoneKey::generate(), "a test").keep(&host());
        let before = kept.standing();
        assert_eq!(before, Standing::Reaching(None));
        kept.task.abort();
        let after = timeout(PATIENCE, kept.standing_after(&before)).await;
        assert_eq!(after, Ok(Standing::Stopped));
    }

    async fn breaks(keeps: Keeps) {
        keeps.0.wanted.notified().await;
        panic!("a mistake in here");
    }

    #[tokio::test]
    async fn a_link_whose_task_panics_broke_and_stays_so() {
        let keeping = Arc::new(keeping(Limits::default()));
        let keeps = Keeps(Arc::clone(&keeping));
        let task = tokio::spawn(breaks(keeps));
        let kept = Kept {
            keeping,
            task: task.abort_handle(),
        };
        let before = kept.standing();
        kept.try_now();
        let after = timeout(PATIENCE, kept.standing_after(&before)).await;
        assert_eq!(after, Ok(Standing::Broke));

        let asked = timeout(PATIENCE, kept.ask(&Request::listing())).await;
        assert_eq!(asked, Ok(Err(AskError::NotSent)));
        kept.end();
        assert_eq!(kept.standing(), Standing::Broke);
    }
}
