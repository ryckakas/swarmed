//! The `PATH` the user's own terminal has, for what Swarmed starts on their behalf.
//!
//! An app started from the Finder or the Dock is given the system's bare `PATH`, without what
//! the user's shell adds to it: Homebrew, Nix, version managers. A setup command, a stack or
//! an agent's tools would then not find programs that work in any terminal. So a front end
//! started that way asks the user's shell, and everything started afterwards is given what it
//! said, ahead of the process's own.
//!
//! The shell can be slow: a Mac that opens Swarmed as the user logs in starts everything else at
//! the same moment. So Swarmed's start waits for the answer only so long, and the asking goes on
//! beside it. What is started before the answer gets the process's own `PATH` and the folders
//! installers use ([`usual_dirs`]), and what is started after it the shell's. An answer that is
//! late or never comes is written down in `run/shell-path.log`, since an app opened from the
//! Dock has no terminal to say it in.

use std::ffi::{OsStr, OsString};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use crate::Paths;

/// What the shell's answer stands between, since a shell's start-up files may print too.
const MARK: &str = "__SWARMED_PATH__";
/// How long Swarmed's start waits for the shell: its start-up files are the user's, and can be
/// slow.
const START_WAITS: Duration = Duration::from_secs(8);
/// How long one shell may take before it counts as stuck.
const SHELL_TIMEOUT: Duration = Duration::from_secs(60);
/// How many shells are asked, one after the other: one may be stuck on what the next is not.
const SHELLS_ASKED: usize = 3;
const POLL: Duration = Duration::from_millis(20);
/// The file in the data directory that says when the shell was late.
const LOG: &str = "run/shell-path.log";

static KNOWN: Known = Known::new();

/// What is known of the `PATH` to give.
#[derive(Debug)]
struct Known {
    /// The shell's, then this process's: there once the shell answered.
    learned: OnceLock<OsString>,
    /// What stands in for it, there once Swarmed's start went on without an answer.
    meanwhile: OnceLock<OsString>,
}

impl Known {
    const fn new() -> Self {
        Self {
            learned: OnceLock::new(),
            meanwhile: OnceLock::new(),
        }
    }

    /// The best there is now, or `None` if the shell was never asked.
    fn path(&self) -> Option<&OsString> {
        self.learned.get().or_else(|| self.meanwhile.get())
    }

    /// Keeps what the shell `said`, ahead of `own`. Whether it said anything.
    fn keep(&self, said: Option<String>, own: &OsStr) -> bool {
        let path = said.map(|said| joined(OsStr::new(&said), own));
        path.is_some_and(|path| self.learned.set(path).is_ok())
    }

    /// Has `ask` say the shell's `PATH` on a thread of its own, and waits for that at most
    /// `patience`. What `ask` says later still counts. `log` is told what the user may wonder at.
    fn learn(
        &'static self,
        own: &OsStr,
        patience: Duration,
        ask: impl FnOnce() -> Option<String> + Send + 'static,
        log: impl Fn(&str) + Clone + Send + 'static,
    ) {
        let (tell, told) = channel();
        let before = own.to_os_string();
        let log_after = log.clone();
        // Counted from here and not from when the thread runs: an answer this start did not wait
        // for is then always one that took longer than `patience`.
        let since = Instant::now();
        let asking = move || {
            let answered = self.keep(ask(), &before);
            tell.send(answered).ok();
            outcome(answered, since.elapsed(), patience).inspect(|line| log_after(line));
        };
        let thread = std::thread::Builder::new().name("shell path".to_string());
        let answer = match thread.spawn(asking) {
            Ok(_) => told.recv_timeout(patience),
            Err(_) => Ok(false),
        };
        if answer == Ok(true) {
            return;
        }
        let usual = std::env::join_paths(usual_dirs()).unwrap_or_default();
        self.meanwhile.set(joined(own, &usual)).ok();
        if answer == Err(RecvTimeoutError::Timeout) {
            log(&format!(
                "the shell has not said its PATH within {} s: starting without it, and still asking",
                patience.as_secs()
            ));
        }
    }
}

/// What to write down once the asking is over, or `None` if the answer came in time.
fn outcome(answered: bool, took: Duration, patience: Duration) -> Option<String> {
    let took_s = took.as_secs();
    if !answered {
        return Some(format!(
            "the shell did not say its PATH, given up after {took_s} s: agents get only the usual \
             folders until Swarmed is started again"
        ));
    }
    (took >= patience).then(|| {
        format!(
            "the shell said its PATH after {took_s} s: agents started before that have only the \
             usual folders"
        )
    })
}

/// Adds `line` to the log in the data directory. Not being able to is no reason not to start.
fn write_down(line: &str) {
    if let Ok(paths) = Paths::from_env() {
        add_line(&paths.data_dir.join(LOG), line).ok();
    }
}

/// Adds `line` with the time to `file`. Makes its folder too: the shell is asked before anything
/// else of a first start has made one.
fn add_line(file: &Path, line: &str) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)?;
    let now = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system());
    let now = now.strftime("%Y-%m-%d %H:%M:%S %z");
    file.write_all(format!("{now} {line}\n").as_bytes())
}

/// The `PATH` for whatever Swarmed starts: this process's own if the shell was never asked, else
/// the shell's, or what stands in for it until it answers.
pub(crate) fn path() -> OsString {
    let own = || std::env::var_os("PATH").unwrap_or_default();
    KNOWN.path().cloned().unwrap_or_else(own)
}

/// The `PATH` the shell said, with this process's own after it, once it answered.
pub(crate) fn learned() -> Option<&'static OsStr> {
    KNOWN.learned.get().map(OsString::as_os_str)
}

/// The places installers use that a desktop app's shorter `PATH` often lacks.
pub(crate) fn usual_dirs() -> Vec<PathBuf> {
    let mut dirs = ["/opt/homebrew/bin", "/usr/local/bin"]
        .map(PathBuf::from)
        .to_vec();
    if let Some(home) = std::env::home_dir() {
        dirs.extend([".local/bin", ".opencode/bin", ".grok/bin"].map(|dir| home.join(dir)));
    }
    dirs
}

/// The `PATH` line of what the shell printed, from between the marks.
fn path_in(printed: &str) -> Option<&str> {
    let after = printed.split_once(MARK)?.1;
    let between = after.split_once(MARK)?.0.trim();
    (!between.is_empty()).then_some(between)
}

/// `first`, then the folders of `second` that are not in it already.
fn joined(first: &OsStr, second: &OsStr) -> OsString {
    let mut dirs: Vec<PathBuf> = std::env::split_paths(first).collect();
    for dir in std::env::split_paths(second) {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    std::env::join_paths(dirs).unwrap_or_else(|_| first.to_os_string())
}

/// What `program` prints and how it ends, or none if it cannot be started or is not done within
/// `limit`: it is killed then. It is given nothing to read. Blocks, and spawns nothing with Tokio.
pub(crate) fn output_within(program: &mut Command, limit: Duration) -> Option<Output> {
    let mut child = program
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let until = Instant::now() + limit;
    while matches!(child.try_wait(), Ok(None)) {
        if Instant::now() >= until {
            child.kill().ok();
            child.wait().ok();
            return None;
        }
        std::thread::sleep(POLL);
    }
    child.wait_with_output().ok()
}

/// The user's shell.
fn users_shell() -> OsString {
    std::env::var_os("SHELL").unwrap_or_else(|| "/bin/zsh".into())
}

/// Asks `shell`, started the way a terminal starts it, what its `PATH` is. `None` if it cannot
/// be started, is not done within `limit` or says nothing usable.
fn ask_shell(shell: &OsStr, limit: Duration) -> Option<String> {
    // `printenv` and not `$PATH`: not every shell writes that as one colon-separated line.
    let script = format!("echo {MARK}; printenv PATH; echo {MARK}");
    let mut asking = Command::new(shell);
    asking.args(["-l", "-i", "-c", &script]);
    let output = output_within(&mut asking, limit)?;
    let printed = String::from_utf8_lossy(&output.stdout);
    path_in(&printed).map(String::from)
}

/// Learns the `PATH` of the user's shell, for everything started from now on.
///
/// For a front end that was not started from a terminal; one that was already has it. Blocks
/// for as long as the shell takes to start, but for a few seconds at most: a later answer counts
/// from when it comes.
pub fn learn_shell_path() {
    let own = std::env::var_os("PATH").unwrap_or_default();
    let ask = || {
        let shell = users_shell();
        (0..SHELLS_ASKED).find_map(|_| ask_shell(&shell, SHELL_TIMEOUT))
    };
    KNOWN.learn(&own, START_WAITS, ask, write_down);
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::Receiver;

    use super::*;

    const OWN: &str = "/usr/bin:/bin";
    /// Longer than any of these tests takes, for a wait that is to end by itself.
    const LONG: Duration = Duration::from_secs(60);

    /// A log, and what was written to it. The lines end once the asking is over, since nobody
    /// holds the log then: reading all of them waits for that.
    fn kept_log() -> (impl Fn(&str) + Clone + Send + 'static, Receiver<String>) {
        let (write, lines) = channel();
        let log = move |line: &str| {
            write.send(line.to_string()).ok();
        };
        (log, lines)
    }

    fn dirs_of(path: &OsStr) -> Vec<PathBuf> {
        std::env::split_paths(path).collect()
    }

    #[test]
    fn an_answer_in_time_is_what_everything_gets() {
        static KNOWN: Known = Known::new();
        let (log, lines) = kept_log();
        let ask = || Some("/nix/bin:/usr/bin".to_string());
        KNOWN.learn(OsStr::new(OWN), LONG, ask, log);
        assert_eq!(
            KNOWN.path(),
            Some(&OsString::from("/nix/bin:/usr/bin:/bin"))
        );
        assert_eq!(KNOWN.meanwhile.get(), None);
        assert_eq!(lines.iter().collect::<Vec<_>>(), Vec::<String>::new());
    }

    #[test]
    fn a_late_answer_is_done_without_until_it_comes_and_counts_from_then_on() {
        static KNOWN: Known = Known::new();
        let (log, lines) = kept_log();
        let (answer, answered) = channel::<()>();
        let ask = move || {
            answered.recv().ok()?;
            Some("/nix/bin:/usr/bin".to_string())
        };
        KNOWN.learn(OsStr::new(OWN), POLL, ask, log);
        let meanwhile = dirs_of(KNOWN.path().expect("something to go on with"));
        assert!(meanwhile.starts_with(&dirs_of(OsStr::new(OWN))));
        assert!(meanwhile.ends_with(&usual_dirs()));

        answer.send(()).expect("still asking");
        let said: Vec<String> = lines.iter().collect();
        assert_eq!(
            KNOWN.path(),
            Some(&OsString::from("/nix/bin:/usr/bin:/bin"))
        );
        let [first, then] = said.as_slice() else {
            panic!("one line as the start goes on and one with the answer: {said:?}");
        };
        assert!(first.contains("has not said its PATH within"), "{first}");
        assert!(then.contains("said its PATH after"), "{then}");
    }

    #[test]
    fn a_shell_that_cannot_say_leaves_the_usual_folders_and_is_not_waited_for() {
        static KNOWN: Known = Known::new();
        let (log, lines) = kept_log();
        let since = Instant::now();
        KNOWN.learn(OsStr::new(OWN), LONG, || None, log);
        assert!(since.elapsed() < LONG);
        assert_eq!(KNOWN.learned.get(), None);
        let path = KNOWN.path().expect("something to go on with");
        assert!(dirs_of(path).ends_with(&usual_dirs()));
        let said: Vec<String> = lines.iter().collect();
        let [line] = said.as_slice() else {
            panic!("one line, that it was given up: {said:?}");
        };
        assert!(line.contains("did not say its PATH"), "{line}");
    }

    #[test]
    fn only_an_answer_that_is_late_or_missing_is_written_down() {
        let (soon, late) = (Duration::from_secs(2), Duration::from_secs(14));
        assert_eq!(outcome(true, soon, START_WAITS), None);
        let said = outcome(true, late, START_WAITS).expect("late");
        assert!(said.contains("after 14 s"), "{said}");
        let said = outcome(false, soon, START_WAITS).expect("missing");
        assert!(said.contains("given up after 2 s"), "{said}");
    }

    #[test]
    fn the_log_is_written_on_a_first_start_too_and_added_to() {
        let data_dir = tempfile::tempdir().expect("temp dir");
        let file = data_dir.path().join("new").join(LOG);
        add_line(&file, "one").expect("written");
        add_line(&file, "two").expect("written");
        let written = std::fs::read_to_string(&file).expect("reads");
        let lines: Vec<&str> = written.lines().collect();
        assert_eq!(lines.len(), 2, "{written}");
        assert!(
            lines[0].ends_with(" one") && lines[1].ends_with(" two"),
            "{written}"
        );
    }

    /// A shell whose start-up files take longer than Swarmed's start waits, for real.
    #[test]
    fn a_slow_shell_is_heard_all_the_same() {
        static KNOWN: Known = Known::new();
        // Run by `sh`, which reads the script, so that no file just written is executed.
        let ask = || {
            let slow = "sleep 1; PATH=/slow/bin:$PATH; echo hello; echo $0; printenv PATH; echo $0";
            let mut shell = Command::new("/bin/sh");
            shell.args(["-c", slow, MARK]);
            let printed = output_within(&mut shell, LONG)?.stdout;
            path_in(&String::from_utf8_lossy(&printed)).map(String::from)
        };
        let (log, lines) = kept_log();
        KNOWN.learn(OsStr::new(OWN), POLL, ask, log);
        assert_eq!(KNOWN.learned.get(), None);
        // Until the asking is over.
        lines.iter().for_each(drop);
        let learned = KNOWN.learned.get().expect("the answer came");
        assert!(learned.to_string_lossy().starts_with("/slow/bin:"));
    }

    /// Run by hand (`cargo test -p swarmed-core shell -- --ignored --nocapture`): what this
    /// machine's own shell says, started with the system's bare `PATH`.
    #[test]
    #[ignore = "starts the user's own shell"]
    fn this_machines_shell_says_where_its_programs_are() {
        let found = ask_shell(&users_shell(), SHELL_TIMEOUT).expect("the shell answers");
        let has =
            |program: &str| std::env::split_paths(&found).any(|dir| dir.join(program).is_file());
        eprintln!(
            "devenv: {}, brew: {}, folders: {}",
            has("devenv"),
            has("brew"),
            std::env::split_paths(&found).count()
        );
    }

    #[test]
    fn the_path_is_read_from_between_the_marks_whatever_else_was_printed() {
        let printed = format!("Welcome back!\n{MARK}\n/opt/x/bin:/usr/bin\n{MARK}\nbye\n");
        assert_eq!(path_in(&printed), Some("/opt/x/bin:/usr/bin"));
        assert_eq!(path_in("nothing of the kind"), None);
        assert_eq!(path_in(&format!("{MARK}\n\n{MARK}")), None);
    }

    #[test]
    fn the_shells_folders_come_first_and_none_twice() {
        let both = joined(OsStr::new("/nix/bin:/usr/bin"), OsStr::new("/usr/bin:/bin"));
        assert_eq!(both, OsString::from("/nix/bin:/usr/bin:/bin"));
    }
}
