//! Keeping this Mac awake: one that sleeps runs no agents, and no phone reaches it. Three settings
//! of the user's ask for it, all off by default, and one process does it for whichever are on.
//!
//! - **`keep_awake`: for as long as Swarmed runs,** on battery too, whether or not an agent works.
//!   It asks for nothing else to be on.
//! - **`keep_awake_while_working`: while something works, and for an hour after** ([`AFTER_WORK`]),
//!   on battery too. A window offers it and `keep_awake` as one choice. With both on in the file,
//!   `keep_awake` counts, which holds whenever this one does.
//! - **`remote_keep_awake`: for the phone app** (#862), on the power adapter alone, while a phone
//!   is paired and `remote_access` and `remote_phone` are on too, without which no phone gets in. A
//!   pairing code that waits is not enough, unlike for the endpoint
//!   (`Core::phone_endpoint_wanted`): whoever pairs is at the Mac.
//!
//! While there is work:
//!
//! - **What works** is for `Core::anything_works` to say (`inbox.rs`): an agent, a sub-agent that
//!   one left in the background, a task's setup, and a `commit` or `push` hook. What does not
//!   count: a session that waits for the user, also through an architect that does, a task's
//!   stack, browser and devices, which are left running for days, and what the user runs in a
//!   terminal, of which Swarmed does not know whether it works.
//! - **A command left in the background does not hold it by itself,** nor does an action run there:
//!   they have the hour after the last agent (the user's choice). Nothing tells a server from a
//!   test suite, and one forgotten server would keep the Mac awake for good, on battery until that
//!   is empty. So a test suite that runs for longer than the hour can be cut off by sleep.
//! - **What is due at a time is no work until it runs:** a schedule, a watch, a session that goes
//!   on as its usage limit resets. A Mac that sleeps by then does not run it on time, which only
//!   `keep_awake` sees to.
//! - **The hour is Swarmed's own to count,** since the system's timer does not begin as the work
//!   ends. By Apple's published source (`getTimeToIdleSleep` in xnu's `IOPMrootDomain.cpp`) it
//!   counts from the user's last input: a Mac that nobody touched for longer than that timer goes
//!   to sleep as soon as nothing keeps it awake.
//! - **It counts from the last look that found something at work,** and each such look begins it
//!   anew. What begins and ends between two looks, which are two seconds apart, is not seen: work
//!   that short hardly matters, and looking at an agent's every event would be many more looks.
//!   While the hour lasts, that the store cannot be read changes nothing: the Mac is to be awake
//!   whatever the answer would be.
//! - **It is counted by a clock that stands still while the Mac sleeps** ([`Instant`]). One put to
//!   sleep within the hour, as by its lid, has the rest of it once it is awake again.
//! - **It is in memory alone.** A Swarmed that starts anew, or that has the setting turned on,
//!   knows of no work before that, and keeps the Mac awake from the first that it finds. Starting
//!   it is input of the user's, from which the system's timer counts.
//! - **It outlasts a change of the house.** Every Swarmed that stays looks at what works, also one
//!   that does not keep house, and so knows when that last was should it take the house.
//!
//! How it is done:
//!
//! - **macOS does it, with its own `caffeinate`,** started as
//!   `caffeinate <flag> -w <our process id>` and ended here. Nothing of the user's energy settings
//!   is changed, so nothing has to be put back. On any other system nothing ever runs.
//! - **One process for all of Swarmed,** never one for each session: sessions come and go, and this
//!   is to hold while none works. The process has to keep house (`presence.rs`), so that one runs
//!   for a data directory.
//! - **`-s` for the phone app, `-is` for the other two** ([`Power`]). `-s` counts only on the power
//!   adapter: macOS ignores it on battery, and heeds it again once the adapter is back, so nothing
//!   of ours watches the adapter. `-i` holds on battery too. `-is` holds all that `-s` does, so
//!   with several settings on it is enough by itself. Neither touches the display's sleep, as `-d`
//!   and `-u` would.
//! - **With the lid closed** a Mac on battery goes to sleep: `-s` does not count there, and `-i`
//!   holds off idle sleep alone. On its power adapter it may go on running with its display off, in
//!   what macOS calls dark wake: by Apple's published source `-s` keeps the kernel from going
//!   further. Nobody has tried that yet, so what the user is told says no more than "may".
//! - **One that is to hold otherwise from now on is replaced,** the new one started before the old
//!   one ends: a Mac that has been idle for long could fall asleep between the two.
//! - **It ends with Swarmed, however that ends.** [`Core::leave`] ends it first, and no look starts
//!   it again after that. For a Swarmed that crashes or is killed there is `-w`: `caffeinate` goes
//!   as soon as the process it names has.
//! - **Settings that cannot be read are off.**
//! - **It is looked at, not told** ([`Core::keep_awake_look`]): saving the settings publishes no
//!   event, and another process may revoke the last phone. `swarmed-serve` looks as often as it
//!   does for the ways in, every two seconds and at an event that may change it.
//! - **A store or a host key that cannot be read is no answer** to whether a phone is paired, which
//!   only `remote_keep_awake` asks, or to whether something works. It starts nothing. What runs is
//!   kept for a minute ([`PATIENCE`]), since a store that is busy for a moment must not let an idle
//!   Mac fall asleep, and is ended then, since one that stays broken must not keep it awake for
//!   good.
//! - **One that fails is tried again after a minute,** and not at each look, so that it is not
//!   started every two seconds: it could not be started, or ended within a minute of its start. One
//!   that had run for longer was ended from outside, as by `killall caffeinate`, and is started
//!   again at the look that finds it gone: an idle Mac could fall asleep within a minute.
//! - **Not reachable through `configure`,** none of the three, not even as a proposal
//!   (`configure.rs`).

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::error::Result;
use crate::settings::Settings;
use crate::{Core, lock};

/// macOS's program that keeps it awake, by its whole path: never looked for on the `PATH`, where
/// another could stand in its place.
const CAFFEINATE: &str = "/usr/bin/caffeinate";

/// For how long one that runs is kept while it cannot be told whether it is wanted. Also how long
/// one has to have run not to have failed, and how long after one that failed the next is started.
const PATIENCE: Duration = Duration::from_secs(60);

/// For how long the Mac is kept awake once nothing works any more, for what may start again (the
/// user's choice).
const AFTER_WORK: Duration = Duration::from_hours(1);

/// Whether this Mac is to be kept awake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wanted {
    /// It may go to sleep.
    No,
    /// It is to stay awake while it has this power.
    On(Power),
}

/// The power on which the Mac is kept awake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Power {
    /// Its power adapter alone.
    Adapter,
    /// Any, its battery too.
    Any,
}

impl Power {
    /// What `caffeinate` is told for it (see the module's doc).
    const fn flag(self) -> &'static str {
        match self {
            Self::Adapter => "-s",
            Self::Any => "-is",
        }
    }
}

/// What keeps this Mac awake, while anything does.
#[derive(Debug)]
pub(crate) struct KeepAwake {
    /// The program that does it. None where the system has none, and then nothing ever runs.
    program: Option<PathBuf>,
    state: Mutex<State>,
    /// When something was last found at work, while `keep_awake_while_working` is on.
    worked: Mutex<Option<Instant>>,
}

impl Default for KeepAwake {
    fn default() -> Self {
        Self {
            program: cfg!(target_os = "macos").then(|| PathBuf::from(CAFFEINATE)),
            state: Mutex::default(),
            worked: Mutex::default(),
        }
    }
}

/// How it stands, by the looks so far.
#[derive(Debug, Default)]
enum State {
    /// Nothing runs, and at the next look something may.
    #[default]
    Idle,
    /// The Mac is kept awake.
    Running {
        process: Process,
        /// Since when it cannot be told whether it is still wanted.
        unclear_since: Option<Instant>,
    },
    /// It was wanted, and could not be started, or was found to have ended too soon, at this time.
    Failed(Instant),
    /// Swarmed quits: nothing is started any more.
    Left,
}

/// The process that runs. Ended and reaped as this is dropped, so it never outlives its holder.
#[derive(Debug)]
struct Process {
    child: Child,
    /// On which power it keeps the Mac awake.
    power: Power,
    /// When it was started.
    since: Instant,
}

impl Process {
    /// Whether it still runs. One that cannot be asked counts as gone.
    fn runs(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

impl KeepAwake {
    /// Whether something works at `now` or did within [`AFTER_WORK`] before, by what this look
    /// found: whether something `works`, or an error where that could not be told.
    fn works_or_did(&self, works: Result<bool>, now: Instant) -> Result<bool> {
        let mut worked = lock(&self.worked);
        if matches!(works, Ok(true)) {
            *worked = Some(now);
        }
        if worked.is_some_and(|at| now.duration_since(at) < AFTER_WORK) {
            return Ok(true);
        }
        works
    }

    /// Forgets when something last worked: nobody looks any more, so it would be out of date.
    fn forget_work(&self) {
        *lock(&self.worked) = None;
    }

    /// Goes by one look at `now`: whether it is wanted, or none where that cannot be told.
    fn looked(&self, wanted: Option<Wanted>, now: Instant) {
        let mut state = lock(&self.state);
        let before = std::mem::take(&mut *state);
        *state = match wanted {
            Some(Wanted::On(power)) => self.wanted(before, power, now),
            Some(Wanted::No) => before.unwanted(),
            None => before.unclear(now),
        };
    }

    /// What `before` becomes while it is wanted on `power`.
    fn wanted(&self, before: State, power: Power, now: Instant) -> State {
        match before {
            State::Left => State::Left,
            State::Failed(at) if now.duration_since(at) < PATIENCE => State::Failed(at),
            State::Running { process, .. } => self.still_wanted(process, power, now),
            State::Idle | State::Failed(_) => self.started(power, now),
        }
    }

    /// What it becomes while `process` runs, or did at the last look, and one is wanted still, on
    /// `power`. A process that is replaced is dropped, and so ended, only as this returns.
    fn still_wanted(&self, mut process: Process, power: Power, now: Instant) -> State {
        let runs = process.runs();
        if runs && process.power == power {
            State::kept(process)
        } else if !runs && now.duration_since(process.since) < PATIENCE {
            State::Failed(now)
        } else {
            self.started(power, now)
        }
    }

    /// Starts the program, if there is one. With nothing to read or write, and by no shell.
    fn started(&self, power: Power, now: Instant) -> State {
        let Some(program) = &self.program else {
            return State::Idle;
        };
        let started = Command::new(program)
            .args([power.flag(), "-w", &std::process::id().to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        started.map_or(State::Failed(now), |child| {
            State::kept(Process {
                child,
                power,
                since: now,
            })
        })
    }

    /// Ends what runs, for good: a look that comes later, or was under way, starts nothing.
    pub(crate) fn leave(&self) {
        *lock(&self.state) = State::Left;
    }
}

impl State {
    /// Kept awake by `process`, which is known to be wanted.
    const fn kept(process: Process) -> Self {
        Self::Running {
            process,
            unclear_since: None,
        }
    }

    /// What it becomes once it is not wanted: what runs is ended, and wanted again it starts at
    /// once.
    fn unwanted(self) -> Self {
        match self {
            Self::Left => Self::Left,
            Self::Idle | Self::Running { .. } | Self::Failed(_) => Self::Idle,
        }
    }

    /// What it becomes while it cannot be told: what runs is kept for [`PATIENCE`], and nothing is
    /// started.
    fn unclear(self, now: Instant) -> Self {
        let Self::Running {
            process,
            unclear_since,
        } = self
        else {
            return self;
        };
        let since = unclear_since.unwrap_or(now);
        if now.duration_since(since) >= PATIENCE {
            return Self::Idle;
        }
        Self::Running {
            process,
            unclear_since: Some(since),
        }
    }
}

impl Core {
    /// Looks at whether this Mac is to be kept awake now, and starts or ends what does it. For the
    /// one loop of `swarmed-serve` that looks, every few seconds.
    ///
    /// Blocks on files and the store, and for a moment on the process: call it off an async
    /// runtime's threads.
    pub fn keep_awake_look(&self) {
        self.keep_awake_look_at(Instant::now());
    }

    /// [`Core::keep_awake_look`] as it would be at `now`. For tests, which cannot wait for an hour.
    pub fn keep_awake_look_at(&self, now: Instant) {
        // Asked before anything is locked here, so that the store is free again by the time a
        // process is started, and quitting never waits for a store that is busy.
        let wanted = self.keep_awake_wanted(now).ok();
        self.keep_awake.looked(wanted, now);
    }

    /// Whether this Mac is to be kept awake at `now`, and on which power: the one decision. Whether
    /// it is on its power adapter now is not in it, which macOS sees to (see the module's doc). An
    /// error is for the host key and the store alone, which `keep_awake` does not ask, and is no
    /// yes.
    fn keep_awake_wanted(&self, now: Instant) -> Result<Wanted> {
        let Ok(settings) = self.settings() else {
            return Ok(Wanted::No);
        };
        // Before the house is asked for: whoever takes it later goes by what it saw until then.
        let for_work = self.awake_for_work(&settings, now);
        if !self.house_here() {
            return Ok(Wanted::No);
        }
        if settings.keep_awake || matches!(for_work, Ok(true)) {
            return Ok(Wanted::On(Power::Any));
        }
        let for_phones =
            settings.remote_access && settings.remote_phone && settings.remote_keep_awake;
        if for_phones && self.phone_app_paired()? {
            return Ok(Wanted::On(Power::Adapter));
        }
        for_work.map(|_| Wanted::No)
    }

    /// Whether `keep_awake_while_working` asks for this Mac to be awake at `now`: it is on, and
    /// something works or did within the hour before.
    fn awake_for_work(&self, settings: &Settings, now: Instant) -> Result<bool> {
        if !settings.keep_awake_while_working {
            self.keep_awake.forget_work();
            return Ok(false);
        }
        self.keep_awake.works_or_did(self.anything_works(), now)
    }

    /// Keeps awake with `program` in place of macOS's own, whatever the system. For tests, which
    /// must never keep the machine they run on awake.
    pub fn set_keep_awake_program(&mut self, program: PathBuf) {
        self.keep_awake.program = Some(program);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// Wanted as for the phone app.
    const ON: Option<Wanted> = Some(Wanted::On(Power::Adapter));

    const OFF: Option<Wanted> = Some(Wanted::No);

    /// Runs until it is ended, whatever it is given.
    const STAYS: &str = "exec sleep 60";

    /// Ends at once, as a program that refuses its arguments does.
    const ENDS: &str = "exit 1";

    /// One that runs `script` in place of the real program, written by a child process: one this
    /// process held open would be "Text file busy" to a test starting it on Linux.
    fn standing_in(dir: &Path, script: &str) -> KeepAwake {
        let (source, program) = (dir.join("source"), dir.join("stand-in"));
        std::fs::write(&source, format!("#!/bin/sh\n{script}\n")).expect("written");
        let installed = Command::new("install")
            .args(["-m", "755"])
            .arg(&source)
            .arg(&program)
            .status()
            .expect("installs");
        assert!(installed.success());
        KeepAwake {
            program: Some(program),
            ..KeepAwake::default()
        }
    }

    /// The process that runs, if one does.
    fn pid(awake: &KeepAwake) -> Option<u32> {
        match &*lock(&awake.state) {
            State::Running { process, .. } => Some(process.child.id()),
            State::Idle | State::Failed(_) | State::Left => None,
        }
    }

    /// Whether process `pid` is there, a dead one that nobody reaped among them.
    fn there(pid: u32) -> bool {
        let asked = Command::new("ps")
            .args(["-o", "pid=", "-p", &pid.to_string()])
            .output()
            .expect("ps runs");
        !asked.stdout.is_empty()
    }

    /// Whether the one that was started still runs.
    fn still_runs(awake: &KeepAwake) -> bool {
        match &mut *lock(&awake.state) {
            State::Running { process, .. } => process.runs(),
            other => panic!("none was started: {other:?}"),
        }
    }

    /// Waits until the one that runs has ended by itself, and leaves that for a look to find.
    fn until_it_ended(awake: &KeepAwake) {
        let enough = Instant::now() + Duration::from_secs(10);
        while still_runs(awake) {
            assert!(Instant::now() < enough, "it did not end");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn after(start: Instant, seconds: u64) -> Instant {
        start + Duration::from_secs(seconds)
    }

    #[test]
    fn one_that_cannot_be_told_wanted_is_kept_for_a_minute_and_then_ended() {
        let dir = tempfile::tempdir().expect("temp dir");
        let awake = standing_in(dir.path(), STAYS);
        let start = Instant::now();
        // It is no yes: nothing is started by it.
        awake.looked(None, start);
        assert_eq!(pid(&awake), None);

        awake.looked(ON, start);
        let first = pid(&awake).expect("runs");
        awake.looked(None, after(start, 10));
        awake.looked(None, after(start, 69));
        assert_eq!(pid(&awake), Some(first));
        // Told once in between, the minute begins anew.
        awake.looked(ON, after(start, 69));
        awake.looked(None, after(start, 100));
        awake.looked(None, after(start, 159));
        assert_eq!(pid(&awake), Some(first));
        assert!(there(first));

        awake.looked(None, after(start, 160));
        assert_eq!(pid(&awake), None);
        assert!(!there(first));
        awake.looked(None, after(start, 300));
        assert_eq!(pid(&awake), None);
        // Known to be wanted again, it runs at once.
        awake.looked(ON, after(start, 301));
        assert!(pid(&awake).is_some());
    }

    #[test]
    fn one_that_ended_by_itself_is_started_again_after_a_minute_and_not_before() {
        let dir = tempfile::tempdir().expect("temp dir");
        let awake = standing_in(dir.path(), ENDS);
        let start = Instant::now();
        awake.looked(ON, start);
        until_it_ended(&awake);
        // Found at this look, from which the minute counts.
        awake.looked(ON, after(start, 2));
        for seconds in [2, 4, 61] {
            awake.looked(ON, after(start, seconds));
            assert_eq!(pid(&awake), None, "{seconds}");
        }
        awake.looked(ON, after(start, 62));
        assert!(pid(&awake).is_some());

        // Turned off and on by the user, it does not wait.
        until_it_ended(&awake);
        awake.looked(ON, after(start, 64));
        assert_eq!(pid(&awake), None);
        awake.looked(OFF, after(start, 66));
        awake.looked(ON, after(start, 68));
        assert!(pid(&awake).is_some());
    }

    /// Ends the one that runs as another program would, and gives its process id.
    fn ended_from_outside(awake: &KeepAwake) -> u32 {
        let ended = pid(awake).expect("runs");
        let told = Command::new("kill").arg(ended.to_string()).status();
        assert!(told.expect("kill runs").success());
        until_it_ended(awake);
        ended
    }

    #[test]
    fn one_ended_from_outside_is_started_again_at_once_if_it_had_run_for_a_minute() {
        let dir = tempfile::tempdir().expect("temp dir");
        let awake = standing_in(dir.path(), STAYS);
        let start = Instant::now();
        awake.looked(ON, start);
        let first = ended_from_outside(&awake);
        awake.looked(ON, after(start, 60));
        let second = pid(&awake).expect("runs again at that look");
        assert_ne!(second, first);

        // That one has run since then only, and less than a minute could be a failure.
        ended_from_outside(&awake);
        awake.looked(ON, after(start, 119));
        assert_eq!(pid(&awake), None);
        awake.looked(ON, after(start, 178));
        assert_eq!(pid(&awake), None);
        awake.looked(ON, after(start, 179));
        assert!(pid(&awake).is_some());
    }

    #[test]
    fn one_that_cannot_be_started_is_tried_again_after_a_minute() {
        let dir = tempfile::tempdir().expect("temp dir");
        let mut awake = standing_in(dir.path(), STAYS);
        let program = awake.program.replace(dir.path().join("nowhere"));
        let start = Instant::now();
        awake.looked(ON, start);
        assert_eq!(pid(&awake), None);
        // There now, and looked for again only once the minute is over.
        awake.program = program;
        awake.looked(ON, after(start, 59));
        assert_eq!(pid(&awake), None);
        awake.looked(ON, after(start, 60));
        assert!(pid(&awake).is_some());
    }

    #[test]
    fn one_that_is_to_hold_on_other_power_is_replaced_at_once_and_only_then() {
        let dir = tempfile::tempdir().expect("temp dir");
        let awake = standing_in(dir.path(), STAYS);
        let start = Instant::now();
        let any = Some(Wanted::On(Power::Any));
        let mut before = None;
        for (seconds, wanted) in [(0, ON), (2, any), (4, ON)] {
            awake.looked(wanted, after(start, seconds));
            let now = pid(&awake).expect("runs");
            assert_ne!(before, Some(now));
            assert!(before.is_none_or(|before| !there(before)));
            awake.looked(wanted, after(start, seconds + 1));
            assert_eq!(pid(&awake), Some(now));
            before = Some(now);
        }
        // One that failed does not get another try by it.
        ended_from_outside(&awake);
        awake.looked(any, after(start, 6));
        assert_eq!(pid(&awake), None);
    }

    #[test]
    fn without_a_program_nothing_runs() {
        let awake = KeepAwake {
            program: None,
            ..KeepAwake::default()
        };
        let start = Instant::now();
        for seconds in [0, 2, 120] {
            awake.looked(ON, after(start, seconds));
            assert_eq!(pid(&awake), None);
        }
        // By default only a Mac has one, and it is the system's own.
        let program = KeepAwake::default().program;
        let own = cfg!(target_os = "macos").then(|| PathBuf::from("/usr/bin/caffeinate"));
        assert_eq!(program, own);
    }

    #[test]
    fn it_goes_with_what_holds_it_and_after_leaving_none_is_started() {
        let dir = tempfile::tempdir().expect("temp dir");
        let start = Instant::now();
        let dropped = standing_in(dir.path(), STAYS);
        dropped.looked(ON, start);
        let first = pid(&dropped).expect("runs");
        assert!(there(first));
        drop(dropped);
        assert!(!there(first));

        let left = standing_in(dir.path(), STAYS);
        left.looked(ON, start);
        let second = pid(&left).expect("runs");
        left.leave();
        assert!(!there(second));
        for wanted in [ON, OFF, None, ON] {
            left.looked(wanted, after(start, 120));
            assert_eq!(pid(&left), None);
        }
    }
}
