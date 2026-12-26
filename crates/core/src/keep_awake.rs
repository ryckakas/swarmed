//! Keeping this Mac awake for the phone app (#862): a Mac that sleeps is reached by no phone, and
//! its agents stop. While the user has it on (`remote_keep_awake`), a phone is paired and the Mac
//! is on its power adapter, it does not go to sleep by itself.
//!
//! - **macOS does it, with its own `caffeinate`,** started as `caffeinate -s -w <our process id>`
//!   and ended here. Nothing of the user's energy settings is changed, so nothing has to be put
//!   back. On any other system nothing ever runs.
//! - **`-s` and nothing else.** It holds off the system's sleep and leaves the display's alone.
//!   `-i` would hold on battery too, and `-d` and `-u` keep the display on.
//! - **Nothing of ours watches the power adapter.** `-s` counts only on it: macOS ignores it on
//!   battery, and heeds it again once the adapter is back. So the process may stay meanwhile.
//! - **It ends with Swarmed, however that ends.** [`Core::leave`] ends it first, and no look starts
//!   it again after that. For a Swarmed that crashes or is killed there is `-w`: `caffeinate` goes
//!   as soon as the process it names has.
//! - **Off by default, and three settings have to be on:** `remote_access` and `remote_phone` too,
//!   without which no phone gets in. This process has to keep house (`presence.rs`), so that one
//!   runs for a data directory, and a phone has to be paired. A pairing code that waits is not
//!   enough, unlike for the endpoint (`Core::phone_endpoint_wanted`): whoever pairs is at the Mac.
//!   Settings that cannot be read are off.
//! - **It is looked at, not told** ([`Core::keep_awake_look`]): saving the settings publishes no
//!   event, and another process may revoke the last phone. `swarmed-serve` looks as often as it
//!   does for the ways in, every two seconds and at an event that may change it.
//! - **A store or a host key that cannot be read is no answer.** It starts nothing. What runs is
//!   kept for a minute ([`PATIENCE`]), since a store that is busy for a moment must not let an idle
//!   Mac fall asleep, and is ended then, since one that stays broken must not keep it awake for
//!   good.
//! - **One that fails is tried again after a minute,** and not at each look, so that it is not
//!   started every two seconds: it could not be started, or ended within a minute of its start. One
//!   that had run for longer was ended from outside, as by `killall caffeinate`, and is started
//!   again at the look that finds it gone: an idle Mac could fall asleep within a minute.
//! - **Not reachable through `configure`,** not even as a proposal (`configure.rs`).

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::error::Result;
use crate::{Core, Settings, lock};

/// macOS's program that keeps it awake, by its whole path: never looked for on the `PATH`, where
/// another could stand in its place.
const CAFFEINATE: &str = "/usr/bin/caffeinate";

/// For how long one that runs is kept while it cannot be told whether it is wanted. Also how long
/// one has to have run not to have failed, and how long after one that failed the next is started.
const PATIENCE: Duration = Duration::from_secs(60);

/// What keeps this Mac awake, while anything does.
#[derive(Debug)]
pub(crate) struct KeepAwake {
    /// The program that does it. None where the system has none, and then nothing ever runs.
    program: Option<PathBuf>,
    state: Mutex<State>,
}

impl Default for KeepAwake {
    fn default() -> Self {
        Self {
            program: cfg!(target_os = "macos").then(|| PathBuf::from(CAFFEINATE)),
            state: Mutex::default(),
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
    /// Goes by one look at `now`: whether it is wanted, or none where that cannot be told.
    fn looked(&self, wanted: Option<bool>, now: Instant) {
        let mut state = lock(&self.state);
        let before = std::mem::take(&mut *state);
        *state = match wanted {
            Some(true) => self.wanted(before, now),
            Some(false) => before.unwanted(),
            None => before.unclear(now),
        };
    }

    /// What `before` becomes while it is wanted.
    fn wanted(&self, before: State, now: Instant) -> State {
        match before {
            State::Left => State::Left,
            State::Failed(at) if now.duration_since(at) < PATIENCE => State::Failed(at),
            State::Running { process, .. } => self.still_wanted(process, now),
            State::Idle | State::Failed(_) => self.started(now),
        }
    }

    /// What it becomes while `process` runs, or did at the last look, and is wanted still.
    fn still_wanted(&self, mut process: Process, now: Instant) -> State {
        if process.runs() {
            State::kept(process)
        } else if now.duration_since(process.since) < PATIENCE {
            State::Failed(now)
        } else {
            self.started(now)
        }
    }

    /// Starts the program, if there is one. With nothing to read or write, and by no shell.
    fn started(&self, now: Instant) -> State {
        let Some(program) = &self.program else {
            return State::Idle;
        };
        let started = Command::new(program)
            .args(["-s", "-w", &std::process::id().to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        started.map_or(State::Failed(now), |child| {
            State::kept(Process { child, since: now })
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
        // Asked before anything is locked here, so that the store is free again by the time a
        // process is started, and quitting never waits for a store that is busy.
        let wanted = self.keep_awake_wanted().ok();
        self.keep_awake.looked(wanted, Instant::now());
    }

    /// Whether this Mac is to be kept awake: the one decision. The power adapter is not in it,
    /// which macOS sees to (see the module's doc). An error is for the host key and the store
    /// alone, and is no yes.
    fn keep_awake_wanted(&self) -> Result<bool> {
        if !self.house_here() {
            return Ok(false);
        }
        let on = |settings: Settings| {
            settings.remote_access && settings.remote_phone && settings.remote_keep_awake
        };
        if !self.settings().is_ok_and(on) {
            return Ok(false);
        }
        self.phone_app_paired()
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
            state: Mutex::default(),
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

        awake.looked(Some(true), start);
        let first = pid(&awake).expect("runs");
        awake.looked(None, after(start, 10));
        awake.looked(None, after(start, 69));
        assert_eq!(pid(&awake), Some(first));
        // Told once in between, the minute begins anew.
        awake.looked(Some(true), after(start, 69));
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
        awake.looked(Some(true), after(start, 301));
        assert!(pid(&awake).is_some());
    }

    #[test]
    fn one_that_ended_by_itself_is_started_again_after_a_minute_and_not_before() {
        let dir = tempfile::tempdir().expect("temp dir");
        let awake = standing_in(dir.path(), ENDS);
        let start = Instant::now();
        awake.looked(Some(true), start);
        until_it_ended(&awake);
        // Found at this look, from which the minute counts.
        awake.looked(Some(true), after(start, 2));
        for seconds in [2, 4, 61] {
            awake.looked(Some(true), after(start, seconds));
            assert_eq!(pid(&awake), None, "{seconds}");
        }
        awake.looked(Some(true), after(start, 62));
        assert!(pid(&awake).is_some());

        // Turned off and on by the user, it does not wait.
        until_it_ended(&awake);
        awake.looked(Some(true), after(start, 64));
        assert_eq!(pid(&awake), None);
        awake.looked(Some(false), after(start, 66));
        awake.looked(Some(true), after(start, 68));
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
        awake.looked(Some(true), start);
        let first = ended_from_outside(&awake);
        awake.looked(Some(true), after(start, 60));
        let second = pid(&awake).expect("runs again at that look");
        assert_ne!(second, first);

        // That one has run since then only, and less than a minute could be a failure.
        ended_from_outside(&awake);
        awake.looked(Some(true), after(start, 119));
        assert_eq!(pid(&awake), None);
        awake.looked(Some(true), after(start, 178));
        assert_eq!(pid(&awake), None);
        awake.looked(Some(true), after(start, 179));
        assert!(pid(&awake).is_some());
    }

    #[test]
    fn one_that_cannot_be_started_is_tried_again_after_a_minute() {
        let dir = tempfile::tempdir().expect("temp dir");
        let mut awake = standing_in(dir.path(), STAYS);
        let program = awake.program.replace(dir.path().join("nowhere"));
        let start = Instant::now();
        awake.looked(Some(true), start);
        assert_eq!(pid(&awake), None);
        // There now, and looked for again only once the minute is over.
        awake.program = program;
        awake.looked(Some(true), after(start, 59));
        assert_eq!(pid(&awake), None);
        awake.looked(Some(true), after(start, 60));
        assert!(pid(&awake).is_some());
    }

    #[test]
    fn without_a_program_nothing_runs() {
        let awake = KeepAwake {
            program: None,
            state: Mutex::default(),
        };
        let start = Instant::now();
        for seconds in [0, 2, 120] {
            awake.looked(Some(true), after(start, seconds));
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
        dropped.looked(Some(true), start);
        let first = pid(&dropped).expect("runs");
        assert!(there(first));
        drop(dropped);
        assert!(!there(first));

        let left = standing_in(dir.path(), STAYS);
        left.looked(Some(true), start);
        let second = pid(&left).expect("runs");
        left.leave();
        assert!(!there(second));
        for wanted in [Some(true), Some(false), None, Some(true)] {
            left.looked(wanted, after(start, 120));
            assert_eq!(pid(&left), None);
        }
    }
}
