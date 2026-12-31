//! Whether somebody uses this Mac now, for who is about to tell a phone what waits (#876): whoever sits
//! here sees the notice here already.
//!
//! - **In use is a Mac that is not locked and was touched less than [`AWAY_AFTER`] ago.** Both have to
//!   be known. What fails, takes too long or cannot be read counts as nobody there, since a notice too
//!   many is better than one that never comes.
//! - **macOS says it, by its own `ioreg`,** started by its whole path and by no shell. It only reads,
//!   and needs no permission of the user's. No single call gives both values: `IOConsoleLocked` is on
//!   the root of the system's registry, `HIDIdleTime` on its `IOHIDSystem`. On any other system nothing
//!   is asked, and nobody is there.
//! - **It is over within [`ANSWERS_WITHIN`],** both calls together. What still runs then is ended, so
//!   that none is left behind.
//! - **Nothing it prints is logged, kept or put into an error:** the names of the Mac's users are in it.
//!   Two values are read of it, and all that leaves here is when to ask again.
//!
//! What it cannot tell:
//!
//! - **A program that moves the pointer counts as somebody,** as one does that is there to keep the Mac
//!   from going idle. Notices wait then for as long as it does that.
//! - **So does somebody else on this Mac,** with another account in front (fast user switching). To tell
//!   them apart would take reading the list of who is logged in, with their names.
//!
//! In both cases `remote_push_always` has notices go all the same.
//!
//! The oldest macOS that Swarmed runs on is 11, and it was not tried there. By what Apple published of
//! 11.0.1 it is the same:
//!
//! - `IOConsoleLocked` is on the root, also while nobody is logged in, when it says yes: xnu
//!   7195.50.7.100.1, `IOService::updateConsoleUsers`.
//! - `HIDIdleTime` is on `IOHIDSystem`, in nanoseconds: `IOHIDFamily` 1633.40.25,
//!   `_idleTimeSerializerCallback`.
//! - `ioreg` takes `-w`, `-d`, `-n`, `-r` and `-c`, and writes a boolean as `Yes` or `No`: `IOKitTools`
//!   114.40.1, `ioreg.c`.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::shellenv::output_within;
use crate::{Core, lock};

/// macOS's program that lists its registry, by its whole path: never looked for on the `PATH`, where
/// another could stand in its place.
const IOREG: &str = "/usr/sbin/ioreg";

/// What it is asked for: the root by itself, and the one object that knows of the last input.
const ROOT: [&str; 4] = ["-w0", "-d1", "-n", "Root"];
const INPUT: [&str; 4] = ["-w0", "-rd1", "-c", "IOHIDSystem"];

/// How long nobody has to have touched the Mac to count as away.
const AWAY_AFTER: Duration = Duration::from_mins(2);

/// How long after somebody was there it is asked again at the latest: they may have locked it.
const ASKED_AGAIN_AFTER: Duration = Duration::from_secs(15);

/// How long both calls may take together.
const ANSWERS_WITHIN: Duration = Duration::from_secs(2);

/// What says whether somebody uses this Mac.
#[derive(Debug)]
pub(crate) struct AtMac {
    /// The program that says it. None where the system has none, and then nobody ever does.
    program: Option<PathBuf>,
    /// How long both calls may take together.
    within: Duration,
    /// Until when what it said last counts, if that was that somebody does.
    until: Mutex<Option<Instant>>,
}

impl Default for AtMac {
    fn default() -> Self {
        let program = cfg!(target_os = "macos").then(|| PathBuf::from(IOREG));
        Self::asking(program, ANSWERS_WITHIN)
    }
}

impl AtMac {
    const fn asking(program: Option<PathBuf>, within: Duration) -> Self {
        Self {
            program,
            within,
            until: Mutex::new(None),
        }
    }

    /// Until when somebody counts as using this Mac by what was said last, or none if that does not
    /// count any more `now`. They may have left since. Starts nothing.
    pub(super) fn known_until(&self, now: Instant) -> Option<Instant> {
        lock(&self.until).filter(|until| *until > now)
    }

    /// Asks whether somebody uses this Mac `now`, and says until when that counts, or none if nobody
    /// does. That nobody does counts for this once.
    ///
    /// Blocks until the program has answered. No lock is held meanwhile, and none may be by who asks.
    pub(super) fn asked(&self, now: Instant) -> Option<Instant> {
        let until = self.used().map(|after| now + after);
        *lock(&self.until) = until;
        until
    }

    /// After how long to ask again, if somebody uses this Mac now, or none if nobody does.
    fn used(&self) -> Option<Duration> {
        let until = Instant::now() + self.within;
        let untouched = untouched_for(&self.printed(INPUT, until)?)?;
        // The shorter of the two calls came first, and is enough once it says that nobody is there.
        let away_in = AWAY_AFTER
            .checked_sub(untouched)
            .filter(|left| !left.is_zero())?;
        let locked = locked(&self.printed(ROOT, until)?)?;
        (!locked).then(|| away_in.min(ASKED_AGAIN_AFTER))
    }

    /// What the program prints when it is asked for `what`, unless it fails or is not done by `until`.
    fn printed(&self, what: [&str; 4], until: Instant) -> Option<String> {
        let program = self.program.as_ref()?;
        let left = until.checked_duration_since(Instant::now())?;
        let output = output_within(Command::new(program).args(what), left)?;
        let printed = output.status.success().then_some(output.stdout)?;
        Some(String::from_utf8_lossy(&printed).into_owned())
    }
}

/// Whether the Mac is locked, by what stands on the registry's root.
fn locked(root: &str) -> Option<bool> {
    match value(root, "IOConsoleLocked")? {
        "Yes" => Some(true),
        "No" => Some(false),
        _ => None,
    }
}

/// For how long nobody has touched the Mac, by what stands on its `IOHIDSystem`.
fn untouched_for(input: &str) -> Option<Duration> {
    let nanos = value(input, "HIDIdleTime")?.parse().ok()?;
    Some(Duration::from_nanos(nanos))
}

/// The value of the property `name` in what `ioreg` printed. It has a line of its own, and nothing is
/// taken where two could be it: a person's name is somewhere in there too, as they wrote it.
fn value<'a>(printed: &'a str, name: &str) -> Option<&'a str> {
    let mut found = printed.lines().filter_map(|line| {
        let rest = line.trim().strip_prefix('"')?.strip_prefix(name)?;
        rest.strip_prefix("\" = ")
    });
    found.next().filter(|_| found.next().is_none())
}

impl Core {
    /// Asks `program` in place of macOS's own `ioreg` whether somebody uses this Mac, whatever the
    /// system, and has it answer `within` that long. For tests, for which it must not matter who sits at
    /// the machine they run on, nor how busy that is.
    pub fn set_ioreg_program(&mut self, program: PathBuf, within: Duration) {
        self.at_mac = AtMac::asking(Some(program), within);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// Longer than a script takes on a busy machine: the whole suite runs at once.
    const LONG: Duration = Duration::from_secs(60);

    /// What `ioreg` prints of the root, shortened, with everything that says who or which Mac made up.
    fn root(locked: &str) -> String {
        format!(
            r#"+-o Root  <class IORegistryEntry, id 0x100000100, retain 36>
    {{
      "IOKitBuildVersion" = "Darwin Kernel Version 27.0.0: made up"
      "OS Build Version" = "27A1"
      "OSKernelCPUType" = 16777228
      "IORegistryPlanes" = {{"IOPower"="IOPower","IOService"="IOService"}}
      "IOConsoleLocked" = {locked}
      "IOConsoleUsers" = ({{"kCGSSessionOnConsoleKey"=Yes,"kCGSSessionUserNameKey"="ada","kCGSessionLongUserNameKey"="Ada Example","kCGSSessionUserIDKey"=501,"kCGSessionLoginDoneKey"=Yes}},{{"kCGSSessionOnConsoleKey"=No,"kCGSSessionUserNameKey"="bob","kCGSessionLongUserNameKey"="Bob \"IOConsoleLocked\" = Yes","kCGSSessionUserIDKey"=502}})
      "IOKitDiagnostics" = {{"Instance allocation"=1,"Classes"={{"IOService"=1}}}}
    }}
"#
        )
    }

    /// The same of the input, untouched for this many seconds.
    fn input(seconds: u64) -> String {
        let nanos = seconds * 1_000_000_000;
        format!(
            r#"+-o IOHIDSystem  <class IOHIDSystem, id 0x100000abc, registered, matched, active, busy 0 (1 ms), retain 15>
    {{
      "IOClass" = "IOHIDSystem"
      "HIDScrollCountMax" = 2000
      "HIDParameters" = {{"HIDIdleTime"=1,"HIDClickTime"=500000000}}
      "HIDIdleTime" = {nanos}
      "PrimaryUsage" = 6
    }}
"#
        )
    }

    /// A program in place of `ioreg` that runs `script`, with its files in `dir`. Written by a child
    /// process: one this process held open would be "Text file busy" to a test starting it on Linux.
    fn standing_in(dir: &Path, script: &str) -> AtMac {
        let (source, program) = (dir.join("source"), dir.join("stand-in"));
        let script = format!("#!/bin/sh\ncd '{}' || exit 1\n{script}\n", dir.display());
        std::fs::write(&source, script).expect("written");
        let installed = Command::new("install")
            .args(["-m", "755"])
            .args([&source, &program])
            .status()
            .expect("installs");
        assert!(installed.success());
        AtMac::asking(Some(program), LONG)
    }

    /// Prints the file for what it is asked, and only if it is asked as the real one has to be.
    const PRINTS: &str = "case \"$*\" in\n\
        '-w0 -d1 -n Root') cat root ;;\n\
        '-w0 -rd1 -c IOHIDSystem') cat input ;;\n\
        *) exit 64 ;;\n\
        esac";

    /// One that prints these two.
    fn printing(dir: &Path, root: &str, input: &str) -> AtMac {
        std::fs::write(dir.join("root"), root).expect("written");
        std::fs::write(dir.join("input"), input).expect("written");
        standing_in(dir, PRINTS)
    }

    /// After how many seconds it is asked again with these two printed, if somebody is there.
    fn asked_again(root: &str, input: &str) -> Option<u64> {
        let dir = tempfile::tempdir().expect("temp dir");
        let again = printing(dir.path(), root, input).used();
        again.map(|again| again.as_secs())
    }

    #[test]
    fn a_mac_is_in_use_until_it_is_locked_or_untouched_for_two_minutes() {
        for (untouched, again) in [
            (0, Some(15)),
            (104, Some(15)),
            (106, Some(14)),
            (119, Some(1)),
            (120, None),
            (86_400, None),
        ] {
            let input = input(untouched);
            assert_eq!(asked_again(&root("No"), &input), again, "{untouched}");
            assert_eq!(asked_again(&root("Yes"), &input), None, "{untouched}");
        }
    }

    #[test]
    fn what_cannot_be_read_counts_as_nobody_there() {
        let (unlocked, touched) = (root("No"), input(1));
        assert_eq!(asked_again(&unlocked, &touched), Some(15));
        let twice = |printed: &str| format!("{printed}{printed}");
        let none = [
            (String::new(), touched.clone()),
            (unlocked.clone(), String::new()),
            (root("Maybe"), touched.clone()),
            (root(""), touched.clone()),
            (twice(&unlocked), touched.clone()),
            (unlocked.clone(), twice(&touched)),
            // In another unit than it was, or none at all.
            (unlocked.clone(), touched.replace("1000000000", "\"1 s\"")),
            (unlocked.clone(), touched.replace("1000000000", "-1")),
            // Swapped, neither is where it belongs.
            (touched, unlocked),
        ];
        for (root, input) in none {
            assert_eq!(asked_again(&root, &input), None, "{root}{input}");
        }
    }

    #[test]
    fn more_than_a_pipe_holds_is_read_all_the_same() {
        // The real root is some 96 KB, most of it in the last line.
        let filler = "\"IOService\"=1,".repeat(20_000);
        let long = root("No").replace("\"Classes\"={", &format!("\"Classes\"={{{filler}"));
        assert!(long.len() > 200_000);
        assert_eq!(asked_again(&long, &input(1)), Some(15));
        // And in front of what counts.
        let long = format!("{}\n{}", "x".repeat(200_000), root("No"));
        assert_eq!(asked_again(&long, &input(1)), Some(15));
    }

    #[test]
    fn a_program_that_fails_or_is_not_there_says_that_nobody_is() {
        let dir = tempfile::tempdir().expect("temp dir");
        let dir = dir.path();
        std::fs::write(dir.join("root"), root("No")).expect("written");
        std::fs::write(dir.join("input"), input(1)).expect("written");
        assert!(standing_in(dir, PRINTS).used().is_some());
        // Failing, what it printed before does not count.
        assert_eq!(standing_in(dir, &format!("{PRINTS}\nexit 1")).used(), None);
        for program in [Some(dir.join("nowhere")), None] {
            assert_eq!(AtMac::asking(program, LONG).used(), None);
        }
        // By default only a Mac has one, and it is the system's own.
        let own = cfg!(target_os = "macos").then(|| PathBuf::from("/usr/sbin/ioreg"));
        let default = AtMac::default();
        assert_eq!(
            (default.program, default.within),
            (own, Duration::from_secs(2))
        );
    }

    #[test]
    fn that_somebody_is_there_counts_until_it_is_asked_again_and_that_nobody_is_does_not() {
        let dir = tempfile::tempdir().expect("temp dir");
        let dir = dir.path();
        let now = Instant::now();
        let at = |second| now + Duration::from_secs(second);
        let at_mac = printing(dir, &root("No"), &input(110));
        assert_eq!(at_mac.known_until(now), None, "nobody asked yet");
        assert_eq!(at_mac.asked(now), Some(at(10)));
        // They locked it meanwhile, which nobody asks before.
        std::fs::write(dir.join("root"), root("Yes")).expect("written");
        assert_eq!(at_mac.known_until(at(9)), Some(at(10)));
        assert_eq!(at_mac.known_until(at(10)), None);
        // That nobody is there is asked each time.
        assert_eq!(at_mac.asked(at(9)), None);
        assert_eq!(at_mac.known_until(at(9)), None);
    }

    /// Seen by what comes of it, and not by how long it took, which is another on a busy machine.
    #[test]
    fn both_calls_have_the_time_once_and_not_each() {
        let dir = tempfile::tempdir().expect("temp dir");
        let dir = dir.path();
        std::fs::write(dir.join("root"), root("No")).expect("written");
        std::fs::write(dir.join("input"), input(1)).expect("written");
        let slow = standing_in(dir, &format!("sleep 2\n{PRINTS}"));
        assert!(slow.used().is_some());
        // Enough for either of them, and never for both.
        let within = Duration::from_secs(3);
        assert_eq!(AtMac { within, ..slow }.used(), None);
    }

    #[test]
    fn a_program_that_hangs_is_ended_and_none_is_left() {
        let dir = tempfile::tempdir().expect("temp dir");
        let hanging = AtMac {
            within: Duration::from_secs(3),
            ..standing_in(dir.path(), "echo $$ >> pids\nexec sleep 600")
        };
        let since = Instant::now();
        assert_eq!(hanging.used(), None);
        let took = since.elapsed();
        assert!(took < Duration::from_mins(5), "waited to its end: {took:?}");
        let pids = std::fs::read_to_string(dir.path().join("pids")).expect("it ran");
        for pid in pids.lines() {
            let asked = Command::new("ps").args(["-o", "pid=", "-p", pid]).output();
            assert!(asked.expect("ps runs").stdout.is_empty(), "{pid} is left");
        }
    }

    /// Run by hand (`cargo test -p swarmed-core at_mac -- --ignored --nocapture`): what the real program
    /// says of this Mac as you run it. Of what it prints only the two values are shown.
    #[test]
    #[ignore = "says something else depending on who sits at the machine"]
    fn this_mac_says_whether_it_is_in_use() {
        let at_mac = AtMac::default();
        let since = Instant::now();
        let input = at_mac.printed(INPUT, since + LONG).expect("answers");
        let root = at_mac.printed(ROOT, since + LONG).expect("answers");
        let took = since.elapsed();
        let untouched = untouched_for(&input).expect("is in there");
        let locked = locked(&root).expect("is in there");
        eprintln!("untouched for {untouched:?}, locked: {locked}, both said in {took:?}");
        eprintln!("in use: {}", at_mac.used().is_some());
    }
}
