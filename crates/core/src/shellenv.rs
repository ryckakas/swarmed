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
//!
//! In the same question the shell is asked for the variables that turn an agent's own updates off
//! ([`updates_off`]), and for no others: a shell's start-up file is where most people set those,
//! and Swarmed leaves such an agent's program alone too (`agent_upkeep.rs`). They are not given to
//! what is started. Until the shell has answered or was given up, nobody knows ([`Shell::is_asked`]).

use std::ffi::{OsStr, OsString};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, ExitStatus, Output, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};

use crate::Paths;
use crate::agent_setup::updates_off;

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
/// The most that a program may print: far more than any that is asked here has to say, and little
/// enough to keep, should one print without end.
const MOST_PRINTED: usize = 8 * 1024 * 1024;
/// How much of it is read at once.
const READ_AT_ONCE: usize = 16 * 1024;
/// The file in the data directory that says when the shell was late.
const LOG: &str = "run/shell-path.log";

/// The user's own shell.
pub(crate) static SHELL: Shell = Shell::new();

/// What a shell said when it was asked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Said {
    pub(crate) path: String,
    /// Of the variables it was asked for, those that are set, with their values.
    pub(crate) vars: Vec<(String, String)>,
}

/// What is known of a shell's environment: the `PATH` to give, and the variables asked for.
#[derive(Debug)]
pub(crate) struct Shell {
    /// The shell's, then this process's: there once the shell answered.
    learned: OnceLock<OsString>,
    /// What stands in for it, there once Swarmed's start went on without an answer.
    meanwhile: OnceLock<OsString>,
    /// [`Said::vars`], there once the shell answered.
    vars: OnceLock<Vec<(String, String)>>,
    /// Whether it is being asked now.
    asked: AtomicBool,
}

impl Shell {
    pub(crate) const fn new() -> Self {
        Self {
            learned: OnceLock::new(),
            meanwhile: OnceLock::new(),
            vars: OnceLock::new(),
            asked: AtomicBool::new(false),
        }
    }

    /// Whether the shell was asked, and has neither answered yet nor been given up.
    pub(crate) fn is_asked(&self) -> bool {
        self.asked.load(Ordering::Acquire)
    }

    /// What variable `name` is set to in the shell, if the shell was asked for it and said so.
    pub(crate) fn var(&self, name: &str) -> Option<&str> {
        let vars = self.vars.get()?;
        let var = vars.iter().find(|(said, _)| said == name);
        var.map(|(_, value)| value.as_str())
    }

    /// The best there is now, or `None` if the shell was never asked.
    fn path(&self) -> Option<&OsString> {
        self.learned.get().or_else(|| self.meanwhile.get())
    }

    /// Keeps what the shell `said`, its `PATH` ahead of `own`. Whether it said anything. The
    /// asking is over then either way.
    fn keep(&self, said: Option<Said>, own: &OsStr) -> bool {
        let kept = said.is_some_and(|said| {
            self.vars.set(said.vars).ok();
            let path = joined(OsStr::new(&said.path), own);
            self.learned.set(path).is_ok()
        });
        self.asked.store(false, Ordering::Release);
        kept
    }

    /// Has `ask` say what the shell says on a thread of its own, and waits for that at most
    /// `patience`. What `ask` says later still counts. `log` is told what the user may wonder at.
    pub(crate) fn learn(
        &'static self,
        own: &OsStr,
        patience: Duration,
        ask: impl FnOnce() -> Option<Said> + Send + 'static,
        log: impl Fn(&str) + Clone + Send + 'static,
    ) {
        let (tell, told) = channel();
        let before = own.to_os_string();
        let log_after = log.clone();
        // Counted from here and not from when the thread runs: an answer this start did not wait
        // for is then always one that took longer than `patience`.
        let since = Instant::now();
        self.asked.store(true, Ordering::Release);
        let asking = move || {
            let answered = self.keep(ask(), &before);
            tell.send(answered).ok();
            outcome(answered, since.elapsed(), patience).inspect(|line| log_after(line));
        };
        let thread = std::thread::Builder::new().name("shell path".to_string());
        let answer = match thread.spawn(asking) {
            Ok(_) => told.recv_timeout(patience),
            Err(_) => Ok(self.keep(None, own)),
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
    SHELL.path().cloned().unwrap_or_else(own)
}

/// The `PATH` the shell said, with this process's own after it, once it answered.
pub(crate) fn learned() -> Option<&'static OsStr> {
    SHELL.learned.get().map(OsString::as_os_str)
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

/// What the shell said, from what it printed when it ran [`question`] of the variables `names`.
fn said_in(printed: &str, names: &[&str]) -> Option<Said> {
    let path = path_in(printed)?.to_string();
    let lines: Vec<&str> = printed.lines().map(str::trim).collect();
    // One that is not set prints nothing: its name is followed by the next, or by the mark.
    let is_a_value = |line: &&&str| **line != MARK && !names.contains(line);
    let value = |name: &&str| {
        let at = lines.iter().rposition(|line| line == name)?;
        let value = lines.get(at + 1).filter(is_a_value)?;
        Some(((*name).to_string(), (*value).to_string()))
    };
    let vars = names.iter().filter_map(value).collect();
    Some(Said { path, vars })
}

/// What a shell is asked: its `PATH`, between two marks, then each of the variables `names` after
/// its name, and the mark once more.
fn question(names: &[&str]) -> String {
    // `printenv` and not `$PATH`: not every shell writes that as one colon-separated line.
    let vars = names
        .iter()
        .map(|name| format!("echo {name}; printenv {name}; "));
    let vars: String = vars.collect();
    format!("echo {MARK}; printenv PATH; echo {MARK}; {vars}echo {MARK}")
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

/// What `program` prints and how it ends, or none if it cannot be started, is not done within
/// `limit` or prints more than [`MOST_PRINTED`]: it is killed then. It is given nothing to read.
/// Blocks, and spawns nothing with Tokio.
///
/// What it prints is read while it runs, since a pipe holds only so much, and whoever prints more
/// waits until somebody has read it. It is done once it has ended itself: what it started and left
/// running, as a shell's start-up file may, can have the pipe open for much longer.
pub(crate) fn output_within(program: &mut Command, limit: Duration) -> Option<Output> {
    let until = Instant::now() + limit;
    let mut child = program
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut printed = Printed {
        pipe: child.stdout.take(),
        so_far: Vec::new(),
    };
    let ended = printed.until_ended(&mut child, until);
    if ended.is_none() {
        child.kill().ok();
        child.wait().ok();
    }
    ended.map(|status| Output {
        status,
        stdout: printed.so_far,
        stderr: Vec::new(),
    })
}

/// What a program that runs has printed.
struct Printed {
    /// None once nobody has the other end open any more.
    pipe: Option<ChildStdout>,
    so_far: Vec<u8>,
}

impl Printed {
    /// Reads what `child` prints until it has ended, and says how it did, or none if that is not
    /// before `until`, or it prints too much.
    fn until_ended(&mut self, child: &mut Child, until: Instant) -> Option<ExitStatus> {
        let mut ended = None;
        while ended.is_none() && !self.is_too_much() && Instant::now() < until {
            self.read_if_any(POLL);
            ended = child.try_wait().ok()?;
        }
        let ended = ended?;
        // All that it printed is in the pipe by now.
        while !self.is_too_much() && self.read_if_any(Duration::ZERO) {}
        (!self.is_too_much()).then_some(ended)
    }

    const fn is_too_much(&self) -> bool {
        self.so_far.len() > MOST_PRINTED
    }

    /// Reads some of what is there, or comes within `wait`. Says whether there was any.
    fn read_if_any(&mut self, wait: Duration) -> bool {
        let Some(pipe) = &mut self.pipe else {
            std::thread::sleep(wait);
            return false;
        };
        if !has_some(pipe, wait) {
            return false;
        }
        let mut some = [0; READ_AT_ONCE];
        let read = pipe.read(&mut some).unwrap_or_default();
        if read == 0 {
            self.pipe = None;
        }
        self.so_far.extend(some.iter().take(read));
        read > 0
    }
}

/// Whether reading from `pipe` would not wait, now or within `wait`: something is there, or nobody
/// has the other end open any more.
fn has_some(pipe: &ChildStdout, wait: Duration) -> bool {
    let Ok(wait) = Timespec::try_from(wait) else {
        return false;
    };
    let mut asked = [PollFd::new(pipe, PollFlags::IN)];
    // One that was interrupted is asked again at the next look.
    poll(&mut asked, Some(&wait)).is_ok_and(|ready| ready > 0)
}

/// The user's shell.
fn users_shell() -> OsString {
    std::env::var_os("SHELL").unwrap_or_else(|| "/bin/zsh".into())
}

/// Asks `shell`, started the way a terminal starts it, what its `PATH` is, and what turns agents'
/// own updates off there. `None` if it cannot be started, is not done within `limit` or says
/// nothing usable.
fn ask_shell(shell: &OsStr, limit: Duration) -> Option<Said> {
    let names: Vec<&str> = updates_off().collect();
    let mut asking = Command::new(shell);
    asking.args(["-l", "-i", "-c", &question(&names)]);
    let output = output_within(&mut asking, limit)?;
    said_in(&String::from_utf8_lossy(&output.stdout), &names)
}

/// Learns the `PATH` of the user's shell, for everything started from now on, and which agents'
/// own updates it turns off.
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
    SHELL.learn(&own, START_WAITS, ask, write_down);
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

    /// A shell's answer with this `PATH` and none of the variables set.
    fn said(path: &str) -> Said {
        Said {
            path: path.to_string(),
            vars: vec![],
        }
    }

    fn dirs_of(path: &OsStr) -> Vec<PathBuf> {
        std::env::split_paths(path).collect()
    }

    #[test]
    fn an_answer_in_time_is_what_everything_gets() {
        static SHELL: Shell = Shell::new();
        let (log, lines) = kept_log();
        let ask = || Some(said("/nix/bin:/usr/bin"));
        SHELL.learn(OsStr::new(OWN), LONG, ask, log);
        assert_eq!(
            SHELL.path(),
            Some(&OsString::from("/nix/bin:/usr/bin:/bin"))
        );
        assert_eq!(SHELL.meanwhile.get(), None);
        assert_eq!(lines.iter().collect::<Vec<_>>(), Vec::<String>::new());
    }

    #[test]
    fn a_late_answer_is_done_without_until_it_comes_and_counts_from_then_on() {
        static SHELL: Shell = Shell::new();
        let (log, lines) = kept_log();
        let (answer, answered) = channel::<()>();
        let ask = move || {
            answered.recv().ok()?;
            Some(Said {
                vars: vec![("DISABLE_UPDATES".to_string(), "1".to_string())],
                ..said("/nix/bin:/usr/bin")
            })
        };
        SHELL.learn(OsStr::new(OWN), POLL, ask, log);
        let meanwhile = dirs_of(SHELL.path().expect("something to go on with"));
        assert!(meanwhile.starts_with(&dirs_of(OsStr::new(OWN))));
        assert!(meanwhile.ends_with(&usual_dirs()));
        assert!(SHELL.is_asked());
        assert_eq!(SHELL.var("DISABLE_UPDATES"), None);

        answer.send(()).expect("still asking");
        let said: Vec<String> = lines.iter().collect();
        assert!(!SHELL.is_asked());
        assert_eq!(SHELL.var("DISABLE_UPDATES"), Some("1"));
        assert_eq!(SHELL.var("DISABLE_AUTOUPDATER"), None);
        assert_eq!(
            SHELL.path(),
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
        static SHELL: Shell = Shell::new();
        let (log, lines) = kept_log();
        let since = Instant::now();
        SHELL.learn(OsStr::new(OWN), LONG, || None, log);
        assert!(since.elapsed() < LONG);
        assert_eq!(SHELL.learned.get(), None);
        assert!(!SHELL.is_asked(), "it was given up");
        let path = SHELL.path().expect("something to go on with");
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
        static SHELL: Shell = Shell::new();
        // Run by `sh`, which reads the script, so that no file just written is executed.
        let ask = || {
            let slow = "sleep 1; PATH=/slow/bin:$PATH; echo hello; echo $0; printenv PATH; echo $0";
            let mut shell = Command::new("/bin/sh");
            shell.args(["-c", slow, MARK]);
            let printed = output_within(&mut shell, LONG)?.stdout;
            said_in(&String::from_utf8_lossy(&printed), &[])
        };
        let (log, lines) = kept_log();
        SHELL.learn(OsStr::new(OWN), POLL, ask, log);
        // Until the asking is over.
        lines.iter().for_each(drop);
        let learned = SHELL.learned.get().expect("the answer came");
        assert!(learned.to_string_lossy().starts_with("/slow/bin:"));
    }

    /// `script`, run by a shell.
    fn sh(script: &str) -> Command {
        let mut shell = Command::new("/bin/sh");
        shell.args(["-c", script]);
        shell
    }

    /// Ends process `pid`, if it is there, and says whether it was.
    fn ended(pid: &str) -> bool {
        let told = Command::new("kill")
            .arg(pid.trim())
            .stderr(Stdio::null())
            .status();
        told.expect("kill runs").success()
    }

    #[test]
    fn all_of_an_output_is_read_that_no_pipe_holds() {
        let mut much = sh("head -c 300000 /dev/zero; echo; echo the end; exit 3");
        let output = output_within(&mut much, LONG).expect("ends");
        assert_eq!(output.stdout.len(), 300_000 + "\nthe end\n".len());
        assert!(output.stdout.ends_with(b"\0\nthe end\n"));
        assert_eq!(output.status.code(), Some(3));
    }

    #[test]
    fn a_program_that_does_not_end_is_killed_at_the_limit_and_reaped() {
        let dir = tempfile::tempdir().expect("temp dir");
        let pid = dir.path().join("pid");
        for goes_on in ["exec sleep 60", "exec >&-; exec sleep 60"] {
            let mut stuck = sh(&format!("echo $$ > \"$PID\"; echo hello; {goes_on}"));
            let since = Instant::now();
            let output = output_within(stuck.env("PID", &pid), Duration::from_secs(1));
            assert!(output.is_none(), "{goes_on}");
            assert!(since.elapsed() < Duration::from_secs(30), "{goes_on}");
            // One that was killed and not reaped could still be told to end.
            let pid = std::fs::read_to_string(&pid).expect("it ran");
            assert!(!ended(&pid), "{goes_on}");
        }
    }

    #[test]
    fn what_a_program_started_and_left_running_is_not_waited_for() {
        // It has the pipe open for as long as it runs.
        let since = Instant::now();
        let output = output_within(&mut sh("sleep 60 & echo $!"), LONG).expect("ends");
        assert!(since.elapsed() < Duration::from_secs(30));
        assert!(output.status.success());
        assert!(ended(&String::from_utf8_lossy(&output.stdout)));

        // Nor once the limit is reached.
        let dir = tempfile::tempdir().expect("temp dir");
        let left = dir.path().join("left");
        let mut stuck = sh("sleep 60 & echo $! > \"$LEFT\"; wait");
        let since = Instant::now();
        let output = output_within(stuck.env("LEFT", &left), Duration::from_secs(1));
        assert!(output.is_none());
        assert!(since.elapsed() < Duration::from_secs(30));
        assert!(ended(&std::fs::read_to_string(&left).expect("it ran")));
    }

    #[test]
    fn a_program_that_prints_without_end_is_killed_before_it_fills_the_memory() {
        let since = Instant::now();
        assert!(output_within(&mut sh("exec yes"), LONG).is_none());
        assert!(since.elapsed() < LONG);
    }

    /// A real login shell, whose start-up file prints more than a pipe holds.
    #[test]
    fn a_shell_whose_start_up_files_print_much_says_its_path_all_the_same() {
        let dir = tempfile::tempdir().expect("temp dir");
        let profile = "yes hello | head -c 200000\nPATH=/from/profile/bin:$PATH\nexport PATH\n";
        std::fs::write(dir.path().join(".profile"), profile).expect("written");
        // Written by a child process: one this process held open would be "Text file busy" to a test
        // starting it on Linux.
        let (source, shell) = (dir.path().join("source"), dir.path().join("shell"));
        let home = dir.path().display();
        let script = format!("#!/bin/sh\nHOME='{home}' exec /bin/sh \"$@\"\n");
        std::fs::write(&source, script).expect("written");
        let mut install = Command::new("install");
        install.args(["-m", "755"]).args([&source, &shell]);
        assert!(install.status().expect("installs").success());

        let said = ask_shell(shell.as_os_str(), Duration::from_secs(20)).expect("says it");
        assert!(said.path.starts_with("/from/profile/bin:"), "{}", said.path);
    }

    /// Run by hand (`cargo test -p swarmed-core shell -- --ignored --nocapture`): what this
    /// machine's own shell says, started with the system's bare `PATH`.
    #[test]
    #[ignore = "starts the user's own shell"]
    fn this_machines_shell_says_where_its_programs_are() {
        let found = ask_shell(&users_shell(), SHELL_TIMEOUT).expect("the shell answers");
        let has = |program: &str| {
            std::env::split_paths(&found.path).any(|dir| dir.join(program).is_file())
        };
        eprintln!(
            "devenv: {}, brew: {}, folders: {}, updates turned off by: {:?}",
            has("devenv"),
            has("brew"),
            std::env::split_paths(&found.path).count(),
            found.vars
        );
    }

    #[test]
    fn the_path_is_read_from_between_the_marks_whatever_else_was_printed() {
        let printed = format!("Welcome back!\n{MARK}\n/opt/x/bin:/usr/bin\n{MARK}\nbye\n");
        assert_eq!(path_in(&printed), Some("/opt/x/bin:/usr/bin"));
        assert_eq!(path_in("nothing of the kind"), None);
        assert_eq!(path_in(&format!("{MARK}\n\n{MARK}")), None);
    }

    /// What a real shell answers to the question, with one of the variables set and one not.
    #[test]
    fn a_shell_says_which_of_the_variables_asked_for_are_set() {
        let names = ["SWARMED_TEST_ONE", "SWARMED_TEST_TWO", "SWARMED_TEST_THREE"];
        let answered = |set: &[(&str, &str)]| {
            let mut shell = Command::new("/bin/sh");
            shell.args(["-c", &question(&names)]).env("PATH", OWN);
            shell.envs(set.iter().copied());
            let printed = output_within(&mut shell, LONG).expect("answers").stdout;
            said_in(&String::from_utf8_lossy(&printed), &names)
        };
        assert_eq!(answered(&[]), Some(said(OWN)));
        let some = answered(&[("SWARMED_TEST_TWO", "true"), ("SWARMED_TEST_THREE", "0")]);
        let var = |name: &str, value: &str| (name.to_string(), value.to_string());
        let expected = vec![
            var("SWARMED_TEST_TWO", "true"),
            var("SWARMED_TEST_THREE", "0"),
        ];
        assert_eq!(some.expect("answers").vars, expected);
        // Those that turn an agent's own updates off are what the user's shell is asked for.
        assert!(updates_off().any(|name| name == "DISABLE_AUTOUPDATER"));
    }

    #[test]
    fn the_shells_folders_come_first_and_none_twice() {
        let both = joined(OsStr::new("/nix/bin:/usr/bin"), OsStr::new("/usr/bin:/bin"));
        assert_eq!(both, OsString::from("/nix/bin:/usr/bin:/bin"));
    }
}
