//! The phone app as Settings shows it, in the window (#860): how it stands, and pairing one in a
//! dialog. What pairing is, and all that decides about it, is in `phone_pairing.rs`; what is said
//! is in `phone_words.rs`, one wording for the window and the command.
//!
//! - **How it stands** ([`Core::phone_status`]) is what Settings shows beside the switch: whether
//!   anything is shown at all, which [`Core::phone_app_shown`] alone decides, how the way in
//!   stands, and that in words. With it goes the list of relays as it is in use
//!   (`phone_relays.rs`), with a mark at the one this Swarmed is at. That one may be missing in it:
//!   after a change this Mac stays where it is until a new one answers, which the words say.
//! - **A pairing belongs to the window that opened it** ([`Core::phone_pairing_open`]). The code
//!   goes to it in the one reply and nowhere else: what is kept here is the pairing's id. How the
//!   pairing goes is told to that window's sink alone, each time it changes, and never with the
//!   code. Only that window answers it or ends it, by the id it was given, so that a call that
//!   comes late, for an earlier pairing, does nothing to a newer one.
//! - **It is looked at here and not by the page.** A pairing that nobody looks at is over after
//!   half a minute, and a page's timers sleep while its window is hidden. So a thread looks every
//!   second ([`PhonePairingTimes::look_every`]), as the command does.
//! - **Two threads of its own, both plain ones:** a command that is not `async` runs with no Tokio
//!   runtime. One looks, and hands what is new to the other, which tells the window. So a window
//!   that takes long to hear something costs the pairing no look.
//! - **No relay is nothing to speak of for the first seconds** ([`PhonePairingTimes::patience`]):
//!   until then it is only connecting, and a code that was shown stays as it is. What does not pass
//!   by itself in a moment is said at once: a relay that refuses this version, a switch that is
//!   off, and that no Swarmed answers phones. All of it is looked at again all the same, since it
//!   may be set right meanwhile.
//! - **A yes that paired nobody is told why,** by a look right after it
//!   ([`Core::phone_pairing_answer_from`]). An answer is looked at at once by the thread too, so
//!   that nobody waits a second to see what came of it.
//! - **It ends with what showed the code:** when the window ends it
//!   ([`Core::phone_pairing_close`]), starts another, is put away or goes, and when Swarmed quits
//!   ([`Core::leave`]). The code is void from then on. The window hears that it is over, since one
//!   that was put away still shows the dialog when it comes back, and hears nothing of that pairing
//!   afterwards. One that was killed with Swarmed ends by itself, since nobody looks at it.
//! - **A window that goes during its own start takes that pairing with it,** though nothing was
//!   there to end as it went. So a start asks at its end whether its window is still there. A
//!   window is away before it says so ([`Core::phone_pairing_window_gone`]), and a start is counted
//!   before it asks: whichever of the two comes last ends the pairing. Else the thread here would
//!   keep it open behind a window that is gone, and without a relay for as long as Swarmed runs,
//!   since its five minutes begin only with one.
//! - **The app's main thread waits for it only to quit.** A start asks the system for the computer's
//!   name and writes the store, and both can take long. So a window that goes, or is put away, has
//!   its pairing ended on a thread of its own ([`Core::phone_pairing_window_gone`]). That thread
//!   waits for a start under way, and leaves alone what the window started afterwards, as one shown
//!   again may have.
//!
//! [`PhonePairingTimes::look_every`]: crate::PhonePairingTimes::look_every
//! [`PhonePairingTimes::patience`]: crate::PhonePairingTimes::patience

use std::fmt;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use serde::Serialize;

use crate::account_usage::seconds_now;
use crate::error::Result;
use crate::phone_words::{self as words, window};
use crate::{Core, PhoneConnection, PhonePairing, PhonePairingStage as Stage, PhoneUnserved, lock};

/// How the phone app stands, for Settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PhoneStatus {
    /// Whether anything of the phone app is shown ([`Core::phone_app_shown`]).
    pub shown: bool,
    /// How the way in for phones stands, as its endpoint last said.
    pub connection: PhoneConnection,
    /// How it stands, in words for the user.
    pub said: String,
    /// The relays phones look for this Mac at, in the user's order. Empty when the user names some
    /// and none can be used, or when the settings cannot be read.
    pub relays: Vec<PhoneRelay>,
    /// Whether the user named them (`remote_relays`), or they are the default ones.
    pub relays_named: bool,
    /// The file they are changed in.
    pub settings_file: String,
}

/// A relay phones look for this Mac at, as Settings lists it.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct PhoneRelay {
    /// Its address.
    pub address: String,
    /// Whether this Swarmed is connected to it now, so that phones find this Mac there.
    pub in_use: bool,
}

/// Without the address, which may be of the user's own network.
impl fmt::Debug for PhoneRelay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PhoneRelay")
            .field("in_use", &self.in_use)
            .finish_non_exhaustive()
    }
}

/// What a window is told of the pairing it has open, each time that changes.
///
/// Never the code: the window has it from the reply to its start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PhonePairingSeen {
    /// Which pairing.
    pub id: i64,
    /// Where it stands.
    #[serde(flatten)]
    pub stage: PhonePairingShown,
    /// What is said of that, in words for the user.
    pub said: String,
}

/// Where a pairing stands, as the window shows it.
///
/// The last two are its end, and the last thing the window is told of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "stage", rename_all = "snake_case")]
pub enum PhonePairingShown {
    /// No relay has answered yet, which is nothing to speak of.
    Connecting,
    /// No phone can reach this host now.
    NoWayIn,
    /// The code can be used.
    Waits {
        /// Until when, in seconds since 1970.
        until: i64,
    },
    /// A phone used the code up, and its number comes in a moment.
    Scanned {
        /// What the phone calls itself, fit to show in one line.
        name: String,
        /// Until when the user can say yes, in seconds since 1970.
        until: i64,
    },
    /// A phone asks to be paired: the user has to compare the number and answer.
    Asks {
        /// What the phone calls itself, fit to show in one line.
        name: String,
        /// The four digits the phone shows too.
        number: String,
        /// Until when the user can say yes, in seconds since 1970.
        until: i64,
    },
    /// The phone is on the list of paired devices.
    Paired {
        /// What it is called there.
        name: String,
    },
    /// It has ended without a phone.
    Over,
}

/// Where a window is told how its pairing goes, one thing at a time, on a thread of the pairing's
/// own, or as the pairing is ended on the thread that ends it.
pub type PhonePairingSink = Box<dyn FnMut(PhonePairingSeen) + Send>;

/// A window's sink, until the pairing was ended.
struct Hearer(PhonePairingSink);

impl fmt::Debug for Hearer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Hearer")
    }
}

/// The sink, shared by the thread that tells it and whoever ends the pairing.
type Told = Arc<Mutex<Option<Hearer>>>;

/// The pairing a window has open.
#[derive(Debug)]
pub(crate) struct Watched {
    id: i64,
    /// The how-manieth start of this Swarmed's windows it came from.
    start: u64,
    /// Who opened it: for the app, the label of the window that shows the code.
    owner: String,
    told: Told,
    /// Has the pairing looked at now. The looking ends as this goes.
    looks: Sender<()>,
}

/// Hands each thing said to the sink, in order, until there is no more or the pairing was ended.
fn tell(said: &Receiver<PhonePairingSeen>, told: &Told) {
    for seen in said {
        // Held while the window is told, so that it hears nothing after the end.
        if let Some(hearer) = lock(told).as_mut() {
            (hearer.0)(seen);
        }
    }
}

/// Looks at the pairing of `dialogue` so often until it has ended or was ended, and hands on what
/// is new.
fn watch(
    core: &Weak<Core>,
    mut dialogue: Dialogue,
    every: Duration,
    looks: &Receiver<()>,
    say: &Sender<PhonePairingSeen>,
) {
    // Not held while waiting: the core goes when its front end does.
    while let Some(core) = core.upgrade() {
        let goes_on = look(&core, &mut dialogue, say);
        drop(core);
        if !goes_on || looks.recv_timeout(every) == Err(RecvTimeoutError::Disconnected) {
            return;
        }
    }
}

/// Looks at the pairing of `dialogue` once and hands on what is new. Says whether it goes on.
fn look(core: &Core, dialogue: &mut Dialogue, say: &Sender<PhonePairingSeen>) -> bool {
    let id = dialogue.id;
    let Some(seen) = dialogue.at(core.phone_pairing_look(id), seconds_now()) else {
        return true;
    };
    let over = seen.stage.is_end();
    // Whoever ended it meanwhile says so itself.
    if !over || core.phone_pairing_unwatched(id) {
        say.send(seen).ok();
    }
    !over
}

impl PhonePairingShown {
    const fn is_end(&self) -> bool {
        matches!(self, Self::Paired { .. } | Self::Over)
    }

    /// Whether the window shows a code or a phone, which a short loss of the relay leaves there.
    const fn stays(&self) -> bool {
        matches!(
            self,
            Self::Waits { .. } | Self::Scanned { .. } | Self::Asks { .. }
        )
    }
}

/// What was in the window before no phone could reach this host any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Before {
    /// No code yet, or a phone that has shown no number.
    Nothing,
    /// The code.
    Code,
    /// The question.
    Question,
}

/// What a window was told of its pairing so far, and so what is new at a look.
#[derive(Debug)]
struct Dialogue {
    id: i64,
    /// For how many seconds no relay is nothing to speak of.
    patience: i64,
    /// Since when there is none, in seconds since 1970.
    without_since: Option<i64>,
    before: Before,
    last: Option<PhonePairingSeen>,
}

impl Dialogue {
    const fn of(id: i64, patience: i64) -> Self {
        Self {
            id,
            patience,
            without_since: None,
            before: Before::Nothing,
            last: None,
        }
    }

    /// What is new now that a look at the pairing gave `looked`.
    fn at(&mut self, looked: Result<Stage>, now: i64) -> Option<PhonePairingSeen> {
        let (stage, said) = match looked {
            Ok(Stage::NotServed(why)) => self.not_served(why),
            Ok(Stage::NoRelay(stands)) => self.no_relay(&stands, now)?,
            Ok(Stage::Unheard) => self.without(words::UNHEARD, now)?,
            Err(error) => self.without(&words::unread(&error), now)?,
            Ok(open_or_over) => {
                self.without_since = None;
                self.reached(open_or_over)
            }
        };
        let seen = PhonePairingSeen {
            id: self.id,
            stage,
            said,
        };
        if self.last.as_ref() == Some(&seen) {
            return None;
        }
        self.last = Some(seen.clone());
        Some(seen)
    }

    /// Where it stands while a phone can reach this host, or once it is over.
    fn reached(&mut self, stage: Stage) -> (PhonePairingShown, String) {
        match stage {
            Stage::Waits { until } => {
                self.before = Before::Code;
                (PhonePairingShown::Waits { until }, window::waits())
            }
            Stage::Scanned { name, until } => {
                self.before = Before::Nothing;
                let scanned = PhonePairingShown::Scanned { name, until };
                (scanned, words::SCANNED.to_string())
            }
            Stage::Asks {
                name,
                number,
                until,
            } => {
                self.before = Before::Question;
                let asks = PhonePairingShown::Asks {
                    name,
                    number,
                    until,
                };
                (asks, window::asks())
            }
            ended => at_the_end(ended),
        }
    }

    /// Nobody answers phones, which is said at once: it does not pass by itself in a moment.
    fn not_served(&mut self, why: PhoneUnserved) -> (PhonePairingShown, String) {
        // Once somebody does, a relay has its first seconds again.
        self.without_since = None;
        self.no_way_in(&window::no_answer(why))
    }

    /// No phone can call, as the way in stands.
    fn no_relay(
        &mut self,
        stands: &PhoneConnection,
        now: i64,
    ) -> Option<(PhonePairingShown, String)> {
        let why = words::no_way_in(stands).unwrap_or_else(|| words::CONNECTING.to_string());
        if matches!(stands, PhoneConnection::RelayRefuses { .. }) {
            self.without_since.get_or_insert(now);
            return Some(self.no_way_in(&why));
        }
        self.without(&why, now)
    }

    /// There is no relay, or nobody can say that there is one, for the reason `why`: nothing to
    /// speak of until it has lasted for a while. A code or a question that is shown stays until
    /// then.
    fn without(&mut self, why: &str, now: i64) -> Option<(PhonePairingShown, String)> {
        let since = *self.without_since.get_or_insert(now);
        if now - since >= self.patience {
            return Some(self.no_way_in(why));
        }
        let stays = self.last.as_ref().is_some_and(|last| last.stage.stays());
        (!stays).then(|| (PhonePairingShown::Connecting, window::connecting()))
    }

    /// No phone can reach this host because of `why`, and what of what was shown.
    fn no_way_in(&self, why: &str) -> (PhonePairingShown, String) {
        let said = match self.before {
            Before::Nothing => why.to_string(),
            Before::Code => format!("{why} {}", words::TIME_GOES_ON),
            Before::Question => format!("{why} {}", window::ASKED_AGAIN),
        };
        (PhonePairingShown::NoWayIn, said)
    }
}

/// How a pairing ended that is over, or paired its phone.
fn at_the_end(ended: Stage) -> (PhonePairingShown, String) {
    match ended {
        Stage::Paired(device) => (
            PhonePairingShown::Paired { name: device.name },
            window::PAIRED.to_string(),
        ),
        ended => (PhonePairingShown::Over, window::over(&ended)),
    }
}

/// Why an answer did not do what it was to, by where the pairing stands right after it. None if it
/// did.
fn uncounted(yes: bool, stage: &Stage) -> Option<String> {
    match stage {
        Stage::Paired(_) => (!yes).then(|| window::PAIRED_ALREADY.to_string()),
        // Whatever it stands at, nobody was paired, which is what was asked for.
        _ if !yes => None,
        Stage::NotServed(why) => Some(format!("{} {}", window::no_answer(*why), words::YES_WAITS)),
        Stage::Asks { .. } => Some(words::YES_ASKED_AGAIN.to_string()),
        Stage::Unheard | Stage::NoRelay(_) | Stage::Waits { .. } | Stage::Scanned { .. } => {
            Some(window::NO_NUMBER.to_string())
        }
        ended => Some(window::too_late(ended)),
    }
}

impl Core {
    /// How the phone app stands, for Settings to show. What cannot be read counts as off, and is
    /// said.
    #[must_use]
    pub fn phone_status(&self) -> PhoneStatus {
        let connection = self.phone_connection();
        let (relays, relays_named) = self.phone_relays_named().unwrap_or_default();
        let listed = |address: String| PhoneRelay {
            in_use: matches!(&connection, PhoneConnection::Relay { relay } if *relay == address),
            address,
        };
        PhoneStatus {
            shown: self.phone_app_shown(),
            said: self.phone_said(),
            relays: relays.into_iter().map(listed).collect(),
            relays_named,
            settings_file: self.paths.settings().display().to_string(),
            connection,
        }
    }

    /// How the phone app stands here, in words.
    fn phone_said(&self) -> String {
        let settings = match self.settings() {
            Ok(settings) => settings,
            Err(error) => {
                return format!(
                    "The settings could not be read, so no phone can reach this Mac: {error}"
                );
            }
        };
        if !settings.remote_access {
            format!("{}.", words::unserved(PhoneUnserved::RemoteAccessOff))
        } else if !settings.remote_phone {
            window::PHONE_APP_OFF.to_string()
        } else if self.house_here() {
            self.phone_way_in_said()
        } else if self.house_kept() {
            window::ELSEWHERE.to_string()
        } else {
            window::HERE_SOON.to_string()
        }
    }

    /// How the way in for phones stands here, in words, while the user has the phone app on and
    /// this process keeps house.
    #[must_use]
    pub fn phone_way_in_said(&self) -> String {
        let stands = self.phone_connection();
        let relays = self.phone_relays();
        if relays.is_empty() {
            return words::no_usable_relay(&stands);
        }
        if let PhoneConnection::Relay { relay } = &stands
            && !relays.contains(relay)
        {
            return words::still_at(relay);
        }
        // Off, it may also be about to open.
        let closed =
            stands == PhoneConnection::Off && matches!(self.phone_endpoint_wanted(), Ok(false));
        if closed {
            words::CLOSED.to_string()
        } else {
            words::way_in(&stands)
        }
    }

    /// Starts pairing a phone app for `owner`, the window that shows the code, as
    /// [`Core::phone_pairing_start`] does, and ends the one a window had open. How it goes is told
    /// to `sink` each time that changes, first right away, so that this may be before the window
    /// has the reply. The last thing told is how it ended. Spawns nothing with Tokio.
    ///
    /// The pairing stays open until it ends by itself, however long nobody asks for it. So a window
    /// that goes, or is put away, has it ended by [`Core::phone_pairing_window_gone`]. That may
    /// have been before this start began: `is_away` says whether the window has gone or was put
    /// away, and the pairing is over before this returns if so. It is asked with nothing held, and
    /// may wait for the app's main thread.
    pub fn phone_pairing_open(
        self: &Arc<Self>,
        owner: &str,
        sink: PhonePairingSink,
        is_away: impl FnOnce() -> bool,
    ) -> Result<PhonePairing> {
        let pairing = self.phone_pairing_begin(owner, sink)?;
        // Not asked any earlier: a window that goes after this finds the pairing in place.
        if is_away() {
            // If its code cannot be voided, it is over within half a minute: nobody looks any more.
            self.phone_pairing_close(owner, Some(pairing.id)).ok();
        }
        Ok(pairing)
    }

    /// Starts a pairing for `owner` in place of the one a window had open.
    fn phone_pairing_begin(
        self: &Arc<Self>,
        owner: &str,
        sink: PhonePairingSink,
    ) -> Result<PhonePairing> {
        // Counted before anything is waited for, so that a window that goes meanwhile ends this
        // one.
        let start = 1 + self.phone_pairing_starts.fetch_add(1, Ordering::SeqCst);
        // Held until the new one is in place: what ends it as its window goes waits here for that.
        let mut open = lock(&self.phone_pairing_watched);
        let pairing = self.phone_pairing_start()?;
        if let Some(before) = open.take() {
            // Over already by the new one's start: this says so to whoever showed it.
            self.phone_pairing_ended_by_us(&before).ok();
        }
        match self.phone_pairing_watch(owner, (pairing.id, start), sink) {
            Ok(watched) => *open = Some(watched),
            Err(error) => {
                self.phone_pairing_end(pairing.id)?;
                return Err(error.into());
            }
        }
        Ok(pairing)
    }

    /// Looks at pairing `id` of that `start` on a thread of its own from now on, and tells `sink`
    /// on another.
    fn phone_pairing_watch(
        self: &Arc<Self>,
        owner: &str,
        (id, start): (i64, u64),
        sink: PhonePairingSink,
    ) -> std::io::Result<Watched> {
        let told: Told = Arc::new(Mutex::new(Some(Hearer(sink))));
        let ((looks, looking), (say, said)) = (channel(), channel());
        let watched = Watched {
            id,
            start,
            owner: owner.to_string(),
            told: Arc::clone(&told),
            looks,
        };
        let named = |name: &str| std::thread::Builder::new().name(name.to_string());
        named("phone pairing told").spawn(move || tell(&said, &told))?;
        let core = Arc::downgrade(self);
        let times = self.phone_pairing_times;
        let dialogue = Dialogue::of(id, times.patience);
        let looks = move || watch(&core, dialogue, times.look_every, &looking, &say);
        named("phone pairing").spawn(looks)?;
        Ok(watched)
    }

    /// The user's answer, given in the window `owner`, to the phone that asks in pairing `id`. None
    /// once it counted, or else in words why not: a yes that paired nobody, or an answer to a
    /// pairing that window does not have open, which changes nothing.
    ///
    /// Whoever calls it with a yes has it from the user, who compared the number on both sides
    /// ([`Core::phone_pairing_answer`]).
    pub fn phone_pairing_answer_from(
        &self,
        owner: &str,
        id: i64,
        yes: bool,
    ) -> Result<Option<String>> {
        if !self.phone_pairing_is_open(owner, id) {
            return Ok(Some(window::NOT_OPEN.to_string()));
        }
        let paired = self.phone_pairing_answer(id, yes)?;
        let why = match paired {
            Some(_) => None,
            None => uncounted(yes, &self.phone_pairing_look(id)?),
        };
        self.phone_pairing_look_now(id);
        Ok(why)
    }

    /// Whether the window `owner` has pairing `id` open.
    fn phone_pairing_is_open(&self, owner: &str, id: i64) -> bool {
        lock(&self.phone_pairing_watched)
            .as_ref()
            .is_some_and(|watched| watched.owner == owner && watched.id == id)
    }

    /// Has the thread that looks at pairing `id` do so now.
    fn phone_pairing_look_now(&self, id: i64) {
        let open = lock(&self.phone_pairing_watched);
        if let Some(watched) = open.as_ref().filter(|watched| watched.id == id) {
            watched.looks.send(()).ok();
        }
    }

    /// Ends the pairing the window `owner` has open, if it is `id`, or whichever it is for none:
    /// its code pairs nobody from now on, and the window hears that it is over. Nothing for a
    /// window that has none open, or another. An error if the code could not be voided: it ends by
    /// itself within half a minute then.
    pub fn phone_pairing_close(&self, owner: &str, id: Option<i64>) -> Result<()> {
        self.phone_pairing_end_if(|watched| {
            watched.owner == owner && id.is_none_or(|id| watched.id == id)
        })
    }

    /// Ends the pairing that the window `owner` has open or is starting, as that window goes or is
    /// put away. One it starts after this stays.
    ///
    /// Returns at once, for the app's main thread: the pairing is ended on a thread of its own,
    /// which waits for a start that is under way. One whose code cannot be voided then is over
    /// within half a minute, since nobody looks at it any more.
    pub fn phone_pairing_window_gone(self: &Arc<Self>, owner: &str) {
        let so_far = self.phone_pairing_starts.load(Ordering::SeqCst);
        if so_far == 0 {
            return;
        }
        let (core, label) = (Arc::clone(self), owner.to_string());
        let ends = move || {
            core.phone_pairing_close_started(&label, so_far).ok();
        };
        let named = std::thread::Builder::new().name("phone pairing ends".to_string());
        if named.spawn(ends).is_err() {
            // Without a thread to spare, a wait is better than a code that stays valid.
            self.phone_pairing_close_started(owner, so_far).ok();
        }
    }

    /// Ends the pairing the window `owner` has open, if it came from one of the first `so_far`
    /// starts.
    fn phone_pairing_close_started(&self, owner: &str, so_far: u64) -> Result<()> {
        self.phone_pairing_end_if(|watched| watched.owner == owner && watched.start <= so_far)
    }

    /// Ends the pairing a window has open, whichever window that is.
    pub(crate) fn phone_pairing_leave(&self) {
        self.phone_pairing_end_if(|_| true).ok();
    }

    /// Ends the pairing that is open if it is one that `ends`.
    fn phone_pairing_end_if(&self, ends: impl Fn(&Watched) -> bool) -> Result<()> {
        // Held until its code is void, so that quitting waits for one that another thread ends.
        let mut open = lock(&self.phone_pairing_watched);
        let watched = open.take_if(|watched| ends(watched));
        watched.map_or(Ok(()), |watched| self.phone_pairing_ended_by_us(&watched))
    }

    /// Takes pairing `id` for one that has ended by itself. Says no if somebody ended it before.
    fn phone_pairing_unwatched(&self, id: i64) -> bool {
        lock(&self.phone_pairing_watched)
            .take_if(|watched| watched.id == id)
            .is_some()
    }

    /// Ends the pairing of `watched`, which nobody has open any more, and tells its window how it
    /// ended. That may be with a phone: a yes may have paired one a moment ago.
    fn phone_pairing_ended_by_us(&self, watched: &Watched) -> Result<()> {
        // Taken first, so that the window hears one end, and nothing after it.
        let hearer = lock(&watched.told).take();
        let ended = self.phone_pairing_end(watched.id);
        let over = |said: String| (PhonePairingShown::Over, said);
        let (stage, said) = match (&ended, self.phone_pairing_look(watched.id)) {
            (Err(_), _) => over(window::NOT_VOIDED.to_string()),
            (Ok(()), Ok(Stage::Ended) | Err(_)) => over(window::stopped()),
            (Ok(()), Ok(stage)) => at_the_end(stage),
        };
        if let Some(Hearer(mut sink)) = hearer {
            let id = watched.id;
            sink(PhonePairingSeen { id, stage, said });
        }
        ended
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;

    /// A moment to look at the pairing at, in seconds since 1970.
    const NOW: i64 = 1_000_000;

    const REFUSES: &str = "https://relay.example./";

    /// A Swarmed on data of its own, with no agent and nothing turned on.
    fn core() -> (tempfile::TempDir, Arc<Core>) {
        let dir = tempfile::tempdir().expect("temp dir");
        let at = dir.path();
        let paths = crate::Paths {
            data_dir: at.join("data"),
            worktrees_root: at.join("worktrees"),
            claude_config: at.join("claude.json"),
            codex_config: at.join("codex.toml"),
            opencode_config_dir: at.join("opencode"),
            grok_config: at.join("grok/config.toml"),
            cursor_mcp: at.join("cursor/mcp.json"),
            chrome_caches: None,
        };
        let backend = Arc::new(crate::agent::FakeBackend::default());
        let core = Core::with_backend(paths, backend).expect("opens");
        (dir, Arc::new(core))
    }

    /// A window that is shown again may start another before the thread that ends the one from
    /// before has come to it.
    #[test]
    fn a_window_that_went_takes_with_it_only_what_it_had_started_by_then() {
        let (_dir, core) = core();
        let open = |owner| {
            let pairing = core.phone_pairing_open(owner, Box::new(|_| ()), || false);
            pairing.expect("opens").id
        };
        let earlier = open("main");
        let later = open("main");
        core.phone_pairing_close_started("main", 1).expect("ends");
        assert!(core.phone_pairing_is_open("main", later), "{earlier}");
        core.phone_pairing_close_started("other", 2).expect("ends");
        assert!(core.phone_pairing_is_open("main", later));
        core.phone_pairing_close_started("main", 2).expect("ends");
        assert!(!core.phone_pairing_is_open("main", later));
        let stage = core.phone_pairing_look(later).expect("looks");
        assert_eq!(stage, Stage::Ended);
    }

    /// Starts a pairing whose window is found gone, with remote access and the phone app on or off,
    /// and waits until neither of its threads is left.
    fn threads_end_with_a_window_that_is_gone(access: bool, phone: bool) {
        let (_dir, core) = core();
        core.arrive().expect("arrives");
        let mut settings = core.settings().expect("reads");
        (settings.remote_access, settings.remote_phone) = (access, phone);
        core.set_settings(&settings).expect("saves");
        let others = Arc::weak_count(&core);
        let told = std::cell::OnceCell::new();
        let is_away = || {
            let open = lock(&core.phone_pairing_watched);
            let watched = open.as_ref().expect("is open");
            told.set(Arc::downgrade(&watched.told)).expect("once");
            true
        };
        let pairing = core.phone_pairing_open("main", Box::new(|_| ()), is_away);
        let id = pairing.expect("opens").id;
        let told = told.into_inner().expect("was asked");
        // One thread holds the core, weakly, and the other what tells the window.
        let threads = || (Arc::weak_count(&core) - others, told.strong_count());
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while threads() != (0, 0) {
            let left = std::time::Instant::now() < deadline;
            assert!(left, "{:?} go on, {access} {phone}", threads());
            std::thread::sleep(Duration::from_millis(10));
        }
        let stage = core.phone_pairing_look(id).expect("looks");
        assert_eq!(stage, Stage::Ended, "{access} {phone}");
    }

    /// The five minutes of such a pairing never begin, so a thread that went on looking at it would
    /// keep it open for as long as Swarmed runs.
    #[test]
    fn a_window_gone_before_its_start_returned_leaves_no_thread_whatever_keeps_phones_out() {
        // No relay, and either switch off.
        for (access, phone) in [(true, true), (false, true), (true, false)] {
            threads_end_with_a_window_that_is_gone(access, phone);
        }
    }

    fn dialogue() -> Dialogue {
        Dialogue::of(7, words::PATIENCE)
    }

    const fn connecting() -> Stage {
        Stage::NoRelay(PhoneConnection::Connecting)
    }

    fn no_relay(why: &str) -> Stage {
        Stage::NoRelay(PhoneConnection::NoRelay {
            since: NOW,
            why: why.to_string(),
        })
    }

    fn refuses() -> Stage {
        Stage::NoRelay(PhoneConnection::RelayRefuses {
            since: NOW,
            relay: REFUSES.to_string(),
        })
    }

    const fn waits() -> Stage {
        Stage::Waits { until: NOW + 300 }
    }

    fn asks() -> Stage {
        Stage::Asks {
            name: "Pixel 9".to_string(),
            number: "0482".to_string(),
            until: NOW + 300,
        }
    }

    impl Dialogue {
        /// What is told at `stage`, `later` seconds from the start, in words, if anything is.
        fn says(&mut self, stage: Stage, later: i64) -> Option<(PhonePairingShown, String)> {
            let seen = self.at(Ok(stage), NOW + later)?;
            assert_eq!(seen.id, 7);
            Some((seen.stage, seen.said))
        }

        /// Why no phone can reach this host, which has to be told.
        fn in_the_way(&mut self, stage: Stage, later: i64) -> String {
            match self.says(stage, later) {
                Some((PhonePairingShown::NoWayIn, said)) => said,
                other => panic!("nothing is in the way: {other:?}"),
            }
        }
    }

    #[test]
    fn no_relay_is_only_connecting_for_ten_seconds_whatever_the_reason() {
        let mut dialogue = dialogue();
        let first = dialogue.says(Stage::Unheard, 0).expect("is told");
        assert_eq!(first, (PhonePairingShown::Connecting, window::connecting()));
        // One stretch of time, though what is known of it changes.
        assert_eq!(dialogue.says(Stage::Unheard, 3), None);
        assert_eq!(dialogue.says(connecting(), 4), None);
        assert_eq!(dialogue.says(no_relay("offline"), 9), None);
        let error = || Err(Error::DeviceNotPaired(3));
        assert_eq!(dialogue.at(error(), NOW + 9), None);

        let said = dialogue.in_the_way(no_relay("offline"), 10);
        assert!(said.starts_with("No relay has answered since "), "{said}");
        assert!(
            said.ends_with(": offline. It is tried again by itself."),
            "{said}"
        );
        // Each reason once, for as long as it stays the one.
        assert_eq!(dialogue.says(no_relay("offline"), 11), None);
        assert_eq!(dialogue.in_the_way(connecting(), 12), words::CONNECTING);
        assert_eq!(dialogue.in_the_way(Stage::Unheard, 13), words::UNHEARD);
        let unread = dialogue.at(error(), NOW + 14).expect("is told");
        assert_eq!(unread.said, words::unread(&Error::DeviceNotPaired(3)));
    }

    #[test]
    fn what_does_not_pass_by_itself_is_said_at_once() {
        let said = dialogue().in_the_way(refuses(), 0);
        assert!(
            said.contains(REFUSES) && said.contains("update Swarmed"),
            "{said}"
        );
        for why in [
            PhoneUnserved::RemoteAccessOff,
            PhoneUnserved::PhoneAppOff,
            PhoneUnserved::NoHouse,
        ] {
            let mut dialogue = dialogue();
            let said = dialogue.in_the_way(Stage::NotServed(why), 0);
            assert_eq!(said, window::no_answer(why));
            assert_eq!(dialogue.says(Stage::NotServed(why), 60), None);
            // Set right, a relay has its ten seconds from then on.
            let (stage, _) = dialogue.says(connecting(), 61).expect("is told");
            assert_eq!(stage, PhonePairingShown::Connecting);
            assert_eq!(dialogue.says(connecting(), 70), None);
            assert_eq!(dialogue.in_the_way(connecting(), 71), words::CONNECTING);
        }
    }

    #[test]
    fn a_code_stays_through_a_short_loss_of_the_relay_and_its_time_goes_on_through_a_long_one() {
        let mut dialogue = dialogue();
        let shown = dialogue.says(waits(), 0).expect("is told");
        assert_eq!(
            shown,
            (
                PhonePairingShown::Waits { until: NOW + 300 },
                window::waits()
            )
        );
        assert_eq!(dialogue.says(no_relay("gone"), 1), None);
        assert_eq!(dialogue.says(waits(), 10), None);
        // Counted anew after it was back.
        assert_eq!(dialogue.says(no_relay("gone"), 11), None);
        assert_eq!(dialogue.says(no_relay("gone"), 20), None);
        let said = dialogue.in_the_way(no_relay("gone"), 21);
        assert!(said.ends_with(words::TIME_GOES_ON), "{said}");
        assert_eq!(dialogue.says(waits(), 22), Some(shown));
        let off = dialogue.in_the_way(Stage::NotServed(PhoneUnserved::PhoneAppOff), 23);
        assert!(off.ends_with(words::TIME_GOES_ON), "{off}");
    }

    #[test]
    fn a_question_says_what_to_go_by_and_comes_again_when_phones_are_answered_again() {
        let mut dialogue = dialogue();
        let scanned = Stage::Scanned {
            name: "Pixel 9".to_string(),
            until: NOW + 300,
        };
        let (stage, _) = dialogue.says(scanned.clone(), 0).expect("is told");
        assert!(matches!(stage, PhonePairingShown::Scanned { .. }));
        assert_eq!(dialogue.says(scanned, 1), None);
        let question = dialogue.says(asks(), 2).expect("is told");
        let (PhonePairingShown::Asks { name, number, .. }, said) = &question else {
            panic!("no question: {question:?}");
        };
        assert_eq!((name.as_str(), number.as_str()), ("Pixel 9", "0482"));
        for part in [
            "Anyone can choose that name",
            "go by the number alone",
            "on your own phone right now",
            "another number, or none, refuse",
        ] {
            assert!(said.contains(part), "{part}: {said}");
        }
        assert_eq!(dialogue.says(asks(), 3), None);
        let said = dialogue.in_the_way(Stage::NotServed(PhoneUnserved::RemoteAccessOff), 4);
        assert!(said.ends_with(window::ASKED_AGAIN), "{said}");
        assert_eq!(dialogue.says(asks(), 5), Some(question));
    }

    #[test]
    fn every_end_is_said_in_a_sentence_of_its_own() {
        let name = || "Pixel 9".to_string();
        let ends = [
            (Stage::Refused, "you said no"),
            (Stage::Expired, "no phone used the code in time"),
            (
                Stage::Unanswered { name: name() },
                "nobody said yes in time",
            ),
            (Stage::Replaced, "only the newest code counts"),
            (Stage::RelaysChanged, "the list of relays was changed"),
            (Stage::Ended, "Swarmed was paused"),
        ];
        for (end, part) in ends {
            let (stage, said) = dialogue().says(end.clone(), 0).expect("is told");
            assert_eq!(stage, PhonePairingShown::Over);
            assert!(said.starts_with("No phone was paired: "), "{said}");
            assert!(said.contains(part) && said.ends_with('.'), "{said}");
            // A yes that came after it hears the same reason, and a no asked for nothing else.
            let late = uncounted(true, &end).expect("did not count");
            assert_eq!(
                late.split_once(": ").expect("has a reason").1,
                said.split_once(": ").expect("has a reason").1
            );
            assert_eq!(uncounted(false, &end), None);
        }
    }

    #[test]
    fn a_yes_that_paired_nobody_is_told_why() {
        let said = |stage: Stage| uncounted(true, &stage).expect("did not count");
        for early in [Stage::Unheard, connecting(), waits()] {
            assert_eq!(said(early), window::NO_NUMBER);
        }
        assert_eq!(said(asks()), words::YES_ASKED_AGAIN);
        let off = said(Stage::NotServed(PhoneUnserved::PhoneAppOff));
        assert!(
            off.starts_with("The phone app was turned off") && off.ends_with(words::YES_WAITS),
            "{off}"
        );
        assert_eq!(uncounted(false, &asks()), None);
    }

    /// The window reads these by name.
    #[test]
    fn what_the_window_is_told_is_written_as_it_reads_it() {
        let name = || "Pixel 9".to_string();
        let written = |stage| {
            let seen = PhonePairingSeen {
                id: 7,
                stage,
                said: "So.".to_string(),
            };
            serde_json::to_string(&seen).expect("writes")
        };
        for (stage, json) in [
            (PhonePairingShown::Connecting, r#""stage":"connecting""#),
            (PhonePairingShown::NoWayIn, r#""stage":"no_way_in""#),
            (
                PhonePairingShown::Waits { until: 5 },
                r#""stage":"waits","until":5"#,
            ),
            (
                PhonePairingShown::Scanned {
                    name: name(),
                    until: 5,
                },
                r#""stage":"scanned","name":"Pixel 9","until":5"#,
            ),
            (
                PhonePairingShown::Asks {
                    name: name(),
                    number: "0482".to_string(),
                    until: 5,
                },
                r#""stage":"asks","name":"Pixel 9","number":"0482","until":5"#,
            ),
            (
                PhonePairingShown::Paired { name: name() },
                r#""stage":"paired","name":"Pixel 9""#,
            ),
            (PhonePairingShown::Over, r#""stage":"over""#),
        ] {
            assert_eq!(written(stage), format!(r#"{{"id":7,{json},"said":"So."}}"#));
        }
    }
}
