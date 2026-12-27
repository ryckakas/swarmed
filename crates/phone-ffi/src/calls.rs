//! What every call runs on, and what becomes of one that breaks.
//!
//! - **There is one Tokio runtime for the whole process,** with two threads: iroh needs one, and
//!   Kotlin's coroutines have none.
//! - **A call that waits is a task of that runtime,** and what Kotlin waits for owns the task. So
//!   the work ends when Kotlin gives the call up, and it ends on a thread of the runtime, not on the
//!   one Kotlin happened to be on.
//! - **A panic is caught at the very poll it happens in,** on its own thread. That is where the
//!   panic hook has just noted the place, and nothing can come in between.
//! - **The hook prints nothing and keeps no text.** iroh panics once on purpose when it finds no
//!   context of Android's, and catches that itself. The hook notes that place too, and nobody ever
//!   reads it.

use std::any::Any;
use std::cell::Cell;
use std::fmt;
use std::io;
use std::panic::{self, AssertUnwindSafe, Location, catch_unwind};
use std::pin::Pin;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Once, PoisonError};
use std::task::{Context, Poll};

use tokio::runtime::{Builder, Handle, Runtime};
use tokio::task::JoinSet;

use crate::lookup::{FIRST_ANSWER, Lookup, one_answer};
use crate::phone::Phone;
use crate::places::PhoneKey;

/// What the threads of the runtime are called.
const THREAD: &str = "swarmed";

/// Never dropped: that would wait for all that still runs on it.
static RUNTIME: Mutex<Option<Runtime>> = Mutex::new(None);

thread_local! {
    /// Where the last panic on this thread was.
    static LAST: Cell<Option<Place>> = const { Cell::new(None) };
}

/// What all the rest runs on. The app makes one as it loads the library.
#[derive(uniffi::Object)]
pub struct Engine {
    runs: Runs,
}

/// Why the Rust side cannot run. Nothing else in here can be called then.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
#[error("{self:?}")]
pub enum StartError {
    /// The system gives it no threads or no way to wait for the network.
    Refused {
        /// What the system said.
        why: String,
    },
    /// It broke off with a bug.
    Broke {
        /// The file and the line, such as `calls.rs:88`.
        place: String,
    },
}

/// A bug, where a call has no other way to go wrong.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
#[error("{self:?}")]
pub enum Broken {
    /// The call broke off.
    Broke {
        /// The file and the line, such as `calls.rs:88`.
        place: String,
    },
}

/// What [`Engine::tries`] is to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Trial {
    /// Panic, with a text that must not come out.
    Panics,
    /// Wait until it is given up.
    Waits,
}

#[uniffi::export]
impl Engine {
    /// Starts what everything here runs on, or finds it running.
    #[uniffi::constructor]
    pub fn start() -> Result<Arc<Self>, StartError> {
        let on = caught(running)??;
        Ok(Arc::new(Self { runs: Runs::on(on) }))
    }

    /// Has `lookup` answer once, and blocks until it has, for 5 seconds at most. Says whether it did
    /// in that time. The app calls this as it loads the library, before it makes a phone, with a
    /// lookup that answers at once.
    ///
    /// Whoever calls it meanwhile waits for their turn, so that no two of these meet either.
    ///
    /// It is there for JNA alone, which goes wrong where two first answers meet: `lookup.rs` says
    /// how. An answer of another kind, from another async method that Kotlin implements, needs a
    /// first one of its own.
    ///
    /// It can go once the app has a JNA with the fix: from 5.20.0 on, if it holds the fix for 1752.
    pub fn first_answer(&self, lookup: Arc<dyn Lookup>) -> Result<bool, Broken> {
        static ALONE: Mutex<()> = Mutex::new(());
        let answered = one_answer(lookup, FIRST_ANSWER);
        Ok(caught(|| {
            let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
            self.runs.on.block_on(answered)
        })?)
    }

    /// The phone, as the one host knows it that has `key`, in an app of this version. Nothing opens
    /// before it pairs or keeps.
    ///
    /// Two with the same key cut each other off from the relay, so there is one at a time.
    #[must_use]
    pub fn phone(
        &self,
        key: &PhoneKey,
        app_version: String,
        lookup: Arc<dyn Lookup>,
    ) -> Arc<Phone> {
        Arc::new(Phone::new(self.runs.clone(), key, app_version, lookup))
    }

    /// **For tests alone:** a call that goes wrong or never ends, so that a test on a device can
    /// see what comes of one.
    pub async fn tries(&self, trial: Trial) -> Result<(), Broken> {
        let tried = async move {
            match trial {
                Trial::Panics => panics(),
                Trial::Waits => std::future::pending().await,
            }
        };
        Ok(self.runs.call(tried).await?)
    }

    /// **For tests alone:** how many calls go on at the moment.
    #[must_use]
    pub fn open_calls(&self) -> u32 {
        self.runs.open.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
impl Engine {
    pub(crate) const fn runs(&self) -> &Runs {
        &self.runs
    }
}

impl fmt::Debug for Engine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Engine").finish_non_exhaustive()
    }
}

/// What [`Trial::Panics`] does.
fn panics() {
    panic!("this text must not leave Rust");
}

/// The one runtime, which starts with the first who asks.
fn running() -> io::Result<Handle> {
    let mut runtime = RUNTIME.lock().unwrap_or_else(PoisonError::into_inner);
    let running = match &mut *runtime {
        Some(running) => running,
        none => none.insert(runtime_of_two()?),
    };
    Ok(running.handle().clone())
}

fn runtime_of_two() -> io::Result<Runtime> {
    Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name(THREAD)
        .enable_all()
        .build()
}

impl From<io::Error> for StartError {
    fn from(error: io::Error) -> Self {
        Self::Refused {
            why: error.to_string(),
        }
    }
}

impl From<Place> for StartError {
    fn from(Place(place): Place) -> Self {
        Self::Broke { place }
    }
}

impl From<Place> for Broken {
    fn from(Place(place): Place) -> Self {
        Self::Broke { place }
    }
}

/// How calls run: on the runtime, and counted.
#[derive(Clone)]
pub(crate) struct Runs {
    on: Handle,
    open: Arc<AtomicU32>,
}

impl Runs {
    fn on(on: Handle) -> Self {
        Self {
            on,
            open: Arc::default(),
        }
    }

    /// Runs `work` to its end, or until nobody waits for this any more.
    pub(crate) async fn call<T: Send + 'static>(
        &self,
        work: impl Future<Output = T> + Send + 'static,
    ) -> Result<T, Place> {
        let call = Call {
            work: Box::pin(work),
            _open: Open::one_of(&self.open),
        };
        // It gives up what is in it once it is dropped.
        let mut calls = JoinSet::new();
        calls.spawn_on(call, &self.on);
        let done = calls.join_next().await;
        // None but this set can end the task, and a panic that got past `Call` was one of dropping.
        done.and_then(Result::ok).unwrap_or(Err(Place::unknown()))
    }

    /// Does what does not wait, where it can start what goes on by itself.
    pub(crate) fn within<T>(&self, work: impl FnOnce() -> T) -> T {
        let _within = self.on.enter();
        work()
    }
}

/// One call as it runs.
struct Call<T> {
    /// Dropped before the count goes back.
    work: Pin<Box<dyn Future<Output = T> + Send>>,
    _open: Open,
}

impl<T> Future for Call<T> {
    type Output = Result<T, Place>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        match caught(|| self.work.as_mut().poll(context)) {
            Ok(polled) => polled.map(Ok),
            Err(place) => Poll::Ready(Err(place)),
        }
    }
}

/// Counts one call for as long as it is there.
struct Open(Arc<AtomicU32>);

impl Open {
    fn one_of(open: &Arc<AtomicU32>) -> Self {
        open.fetch_add(1, Ordering::SeqCst);
        Self(Arc::clone(open))
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Something of `crates/phone`'s that Kotlin holds.
///
/// Kotlin lets go of it on a thread of its own, the cleaner's at the latest. What ends with it
/// belongs to the runtime, so the last of it is dropped there.
pub(crate) struct Held<T> {
    pub(crate) runs: Runs,
    /// For the calls. It goes before the other, which is then the last.
    it: Arc<T>,
    _last: Last,
}

struct Last {
    on: Handle,
    it: Option<Arc<dyn Any + Send + Sync>>,
}

impl<T: Send + Sync + 'static> Held<T> {
    pub(crate) fn new(runs: Runs, it: Arc<T>) -> Self {
        let last = Last {
            on: runs.on.clone(),
            it: Some(Arc::<T>::clone(&it)),
        };
        Self {
            runs,
            it,
            _last: last,
        }
    }

    pub(crate) fn it(&self) -> &Arc<T> {
        &self.it
    }

    /// Runs a call that has a share of its own in what is held, as [`Runs::call`] does.
    pub(crate) fn call<F>(
        &self,
        work: impl FnOnce(Arc<T>) -> F,
    ) -> impl Future<Output = Result<F::Output, Place>> + Send
    where
        F: Future<Output: Send + 'static> + Send + 'static,
    {
        self.runs.call(work(Arc::clone(&self.it)))
    }

    /// Does something that has no answer but where it broke.
    pub(crate) fn tells(&self, work: impl FnOnce(&T)) -> Result<(), Broken> {
        Ok(caught(|| self.runs.within(|| work(&self.it)))?)
    }
}

impl Drop for Last {
    fn drop(&mut self) {
        let last = self.it.take();
        self.on.spawn(async move { drop(last) });
    }
}

/// Where a call broke off: the name of the file and the line, and never a path, which could begin
/// in the home folder of whoever built this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Place(pub(crate) String);

impl Place {
    fn of(location: &Location<'_>) -> Self {
        let path = location.file();
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        Self(format!("{name}:{}", location.line()))
    }

    fn unknown() -> Self {
        Self("unknown".into())
    }
}

/// What `work` comes to, or where it panicked.
pub(crate) fn caught<T>(work: impl FnOnce() -> T) -> Result<T, Place> {
    static HOOK: Once = Once::new();
    HOOK.call_once(notes_places);
    // Not every panic passes the hook, and one that was caught before this left its own place.
    LAST.set(None);
    // What broke is given up as a whole, so nobody sees it half done.
    let caught = catch_unwind(AssertUnwindSafe(work));
    caught.map_err(|_text| LAST.take().unwrap_or_else(Place::unknown))
}

/// Has every panic in this process leave its place on its thread, and nothing else anywhere.
fn notes_places() {
    #[cfg(test)]
    let before = panic::take_hook();
    panic::set_hook(Box::new(move |panic| {
        let place = panic.location().map(Place::of);
        // A thread that is ending has no room for it, and a panic in here would end the process.
        let _ending = LAST.try_with(|last| last.set(place));
        #[cfg(test)]
        tests_say_why_they_fail(&before, panic);
    }));
}

/// A test that fails does so by a panic on a thread of its own.
#[cfg(test)]
fn tests_say_why_they_fail(
    before: &dyn Fn(&panic::PanicHookInfo<'_>),
    panic: &panic::PanicHookInfo<'_>,
) {
    if std::thread::current().name() != Some(THREAD) {
        before(panic);
    }
}
