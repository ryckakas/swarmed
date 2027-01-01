//! The process an agent runs as: what it prints, a line at a time, and how it ended.
//!
//! **Its end is the process's, not its output's.** Whatever an agent starts, such as a dev server,
//! has the agent's stdout and stderr unless it was given others, and holds them open for as long as
//! it runs, which can be long after the agent has gone. So the process is watched beside its output.
//! Once it has ended, what it printed is still read: until the output ends, as it does at once where
//! nothing was left behind, until nothing has come for [`Patience::quiet`], or until
//! [`Patience::at_most`] is over, for a child that prints without end.
//!
//! An agent that closes its output and lives on has not ended.
//!
//! **A signal that ended it was not sent by Swarmed,** which ends an agent for certain by letting
//! go of its process, and then nobody hears how that ended. The signal came from the system, as
//! when memory runs low, from another program, or from the agent's own crash, and is passed on with
//! the end. An agent may also go by one after it was asked to end, or along with a Swarmed that
//! quits. Swarmed had begun to end it then, which is not known here: `ended` in `sessions.rs` takes
//! the signal out again.
//!
//! Two signals are left out here ([`FROM_A_TERMINAL`]). An agent is in the process group of the
//! Swarmed that started it, so Ctrl-C in the terminal of `swarmed session send` or `swarmed serve`
//! reaches the agent too, and so does closing that terminal. That is the user ending Swarmed with
//! all it runs, and no error of the agent's.
//!
//! **What an agent that ended by itself left behind is never ended.** It may be a server the user
//! wants. Nobody reads what it prints any more, but a pipe with nobody at its other end ends whoever
//! writes to it, and a full one stops them. So what it still prints is read to its end, and dropped.
//!
//! Not always after a stop: whoever follows the run gives up on it soon after (`GRACE` in
//! `sessions.rs`), and with it on the reading here if that is not over by then. What the agent left
//! behind then ends at the next thing it prints.

use std::os::unix::process::ExitStatusExt;
use std::process::ExitStatus;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout};
use tokio::sync::watch;
use tokio::time::{Instant, sleep_until};

use super::AgentEvent;
use crate::error::{Error, Result};

/// How much of what an agent wrote to stderr is kept for [`AgentEvent::Exited`].
const STDERR_TAIL_CHARS: usize = 2000;

/// How many bytes hold that many characters, however long each is, with one more that the first
/// byte kept may fall into.
const STDERR_KEPT_BYTES: usize = (STDERR_TAIL_CHARS + 1) * 4;

/// How long the output of an agent that has ended is still read where it does not end.
#[derive(Debug, Clone, Copy)]
struct Patience {
    /// While nothing comes.
    quiet: Duration,
    /// After the agent's end, whatever comes.
    at_most: Duration,
}

/// What an agent printed last is there to read when it ends, so this waits for nothing but a
/// machine that is busy.
const PATIENCE: Patience = Patience {
    quiet: Duration::from_secs(1),
    at_most: Duration::from_secs(10),
};

/// The signals a terminal sends to all that runs in it: SIGHUP as it closes, SIGINT for Ctrl-C.
const FROM_A_TERMINAL: [i32; 2] = [1, 2];

/// How and when the process ended.
#[derive(Debug, Clone, Copy)]
struct Ended {
    /// The exit code, if it was not killed by a signal.
    code: Option<i32>,
    /// The signal that killed it, unless it is one of [`FROM_A_TERMINAL`].
    signal: Option<i32>,
    at: Instant,
}

impl Ended {
    fn now(status: std::io::Result<ExitStatus>) -> Self {
        let status = status.ok();
        let signal = status.and_then(|status| status.signal());
        Self {
            code: status.and_then(|status| status.code()),
            signal: signal.filter(|signal| !FROM_A_TERMINAL.contains(signal)),
            at: Instant::now(),
        }
    }
}

/// What came on stderr: the last of it, and when that came.
#[derive(Debug)]
struct Said {
    bytes: Vec<u8>,
    at: Instant,
}

/// An agent's process. It is killed if this goes while it runs.
#[derive(Debug)]
pub(super) struct AgentProcess {
    child: Child,
    lines: Lines<BufReader<ChildStdout>>,
    /// Closed once stderr has ended.
    stderr: watch::Receiver<Said>,
    ended: Option<Ended>,
    patience: Patience,
}

impl AgentProcess {
    /// Follows `child`, which was started with all three of its pipes and to be killed when it is
    /// dropped, and gives its stdin. Must be called from within a tokio runtime.
    pub(super) fn follow(child: Child) -> Result<(Self, ChildStdin)> {
        Self::follow_with(child, PATIENCE)
    }

    fn follow_with(mut child: Child, patience: Patience) -> Result<(Self, ChildStdin)> {
        let stdin = child.stdin.take().ok_or_else(missing_pipe)?;
        let stdout = child.stdout.take().ok_or_else(missing_pipe)?;
        let stderr = child.stderr.take().ok_or_else(missing_pipe)?;
        let (said, heard) = watch::channel(Said {
            bytes: Vec::new(),
            at: Instant::now(),
        });
        // Apart from the lines, so that an agent never waits for room on stderr while Swarmed is
        // busy with a line. It goes on to the end of stderr, also once nobody asks any more.
        tokio::spawn(keep_last(stderr, said));
        let process = Self {
            child,
            lines: BufReader::new(stdout).lines(),
            stderr: heard,
            ended: None,
            patience,
        };
        Ok((process, stdin))
    }

    /// The next line on stdout, or `None` once there is none to wait for: the output has ended, or
    /// the process has and what it left behind holds the output open. Safe to cancel: no line is
    /// lost.
    pub(super) async fn next_line(&mut self) -> Option<String> {
        // Quiet counts from here, not from the last line: whoever took long over that one still
        // gets the next.
        let asked_at = Instant::now();
        loop {
            let (quiet_at, over_at) = self.gives_up_at(asked_at);
            // In this order: a child that prints without end always has a line, and a line that is
            // there goes before giving up on one.
            tokio::select! {
                biased;
                () = sleep_until(over_at), if self.ended.is_some() => return None,
                line = self.lines.next_line() => return line.ok().flatten(),
                status = self.child.wait(), if self.ended.is_none() => {
                    self.ended = Some(Ended::now(status));
                }
                () = sleep_until(quiet_at), if self.ended.is_some() => return None,
            }
        }
    }

    /// Waits until the process has ended, if it has not, and says how, with the last of what it
    /// wrote to stderr: of what has come so far, where something left behind holds stderr open.
    pub(super) async fn exited(mut self) -> AgentEvent {
        let ended = match self.ended {
            Some(ended) => ended,
            None => Ended::now(self.child.wait().await),
        };
        self.ended = Some(ended);
        self.all_of_stderr().await;
        let stderr = tail(&self.stderr.borrow().bytes);
        tokio::spawn(read_on(self.lines.into_inner()));
        AgentEvent::Exited {
            code: ended.code,
            stderr,
            signal: ended.signal,
        }
    }

    /// Waits until stderr has ended, or is given up on as stdout is.
    async fn all_of_stderr(&mut self) {
        loop {
            let last = self.stderr.borrow_and_update().at;
            let (quiet_at, over_at) = self.gives_up_at(last);
            tokio::select! {
                biased;
                () = sleep_until(over_at) => return,
                more = self.stderr.changed() => if more.is_err() { return },
                () = sleep_until(quiet_at) => return,
            }
        }
    }

    /// When output that has been quiet since `since` is given up on: if it stays so, and whatever
    /// comes. Says nothing before the process has ended.
    fn gives_up_at(&self, since: Instant) -> (Instant, Instant) {
        let ended = self.ended.map_or(since, |ended| ended.at);
        let quiet_at = since.max(ended) + self.patience.quiet;
        (quiet_at, ended + self.patience.at_most)
    }
}

fn missing_pipe() -> Error {
    Error::Io(std::io::Error::other("the agent's pipes are missing"))
}

/// Reads `stderr` to its end, and keeps the last of it in `said`.
async fn keep_last(mut stderr: impl AsyncRead + Unpin, said: watch::Sender<Said>) {
    let mut chunk = vec![0; 8 * 1024];
    while let Ok(read @ 1..) = stderr.read(&mut chunk).await {
        said.send_modify(|said| {
            said.bytes.extend_from_slice(&chunk[..read]);
            let more = said.bytes.len().saturating_sub(STDERR_KEPT_BYTES);
            said.bytes.drain(..more);
            said.at = Instant::now();
        });
    }
}

/// Reads `output` to its end, for nobody.
async fn read_on(mut output: impl AsyncRead + Unpin) {
    tokio::io::copy(&mut output, &mut tokio::io::sink())
        .await
        .ok();
}

/// The last [`STDERR_TAIL_CHARS`] characters of `bytes`.
fn tail(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let count = text.chars().count();
    text.chars()
        .skip(count.saturating_sub(STDERR_TAIL_CHARS))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::process::Stdio;

    use tokio::io::AsyncWriteExt;
    use tokio::process::Command;

    use super::*;

    /// Longer than any test runs: what gives up is the other of the two.
    const NEVER: Duration = Duration::from_secs(600);
    const SOON: Duration = Duration::from_millis(200);

    /// The process of an agent that is `script`, and its stdin.
    fn agent(script: &str, patience: Patience) -> (AgentProcess, ChildStdin) {
        let child = Command::new("sh")
            .args(["-c", script])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn();
        AgentProcess::follow_with(child.expect("starts"), patience).expect("has its pipes")
    }

    /// What an agent left behind, by its process id: ended with this.
    struct Left(String);

    impl Left {
        /// Whether it still runs.
        fn runs(&self) -> bool {
            self.told("-0")
        }

        fn told(&self, signal: &str) -> bool {
            let told = std::process::Command::new("kill")
                .args([signal, &self.0])
                .stderr(Stdio::null())
                .status();
            told.expect("runs").success()
        }
    }

    impl Drop for Left {
        fn drop(&mut self) {
            self.told("-KILL");
        }
    }

    /// Fails a test that would wait for ever.
    async fn in_time<T>(what: impl Future<Output = T>) -> T {
        let what = tokio::time::timeout(Duration::from_secs(20), what).await;
        what.expect("it never came")
    }

    /// What the agent left behind, whose process id is the first line it prints.
    async fn left_by(process: &mut AgentProcess) -> Left {
        Left(in_time(process.next_line()).await.expect("printed"))
    }

    /// The lines still to come.
    async fn rest(process: &mut AgentProcess) -> Vec<String> {
        let mut lines = vec![];
        while let Some(line) = process.next_line().await {
            lines.push(line);
        }
        lines
    }

    /// The code the agent ended with, and what it said on stderr.
    async fn end_of(process: AgentProcess) -> (Option<i32>, String) {
        match in_time(process.exited()).await {
            AgentEvent::Exited { code, stderr, .. } => (code, stderr),
            other => panic!("no end: {other:?}"),
        }
    }

    /// Asks for a line and gives up on it, again and again, while none comes.
    async fn given_up_on(process: &mut AgentProcess) {
        for _ in 0..20 {
            let line = tokio::time::timeout(Duration::from_millis(5), process.next_line()).await;
            assert!(line.is_err(), "{line:?}");
        }
    }

    #[tokio::test]
    async fn all_an_agent_printed_is_read_though_a_child_holds_its_output() {
        let script = "sleep 600 & echo $!; echo why >&2; echo one; echo two; exit 3";
        let quiet = Patience {
            quiet: SOON,
            at_most: NEVER,
        };
        let (mut process, _stdin) = agent(script, quiet);
        let left = left_by(&mut process).await;
        assert_eq!(in_time(rest(&mut process)).await, ["one", "two"]);
        assert_eq!(end_of(process).await, (Some(3), "why\n".to_string()));
        assert!(left.runs());
    }

    #[tokio::test]
    async fn a_child_that_prints_without_end_does_not_keep_the_agents_end_back() {
        let limited = Patience {
            quiet: NEVER,
            at_most: SOON,
        };
        let on_stdout = "yes 2>/dev/null & echo $!; exit 3";
        let (mut process, _stdin) = agent(on_stdout, limited);
        let left = left_by(&mut process).await;
        in_time(rest(&mut process)).await;
        assert_eq!(end_of(process).await, (Some(3), String::new()));
        assert!(left.runs());

        let on_stderr = "yes >&2 & echo $!; exit 3";
        let (mut process, _stdin) = agent(on_stderr, limited);
        let left = left_by(&mut process).await;
        assert_eq!(in_time(process.next_line()).await, None);
        let (code, stderr) = end_of(process).await;
        assert_eq!(code, Some(3));
        assert!(stderr.chars().count() <= STDERR_TAIL_CHARS);
        assert!(left.runs());
    }

    #[tokio::test]
    async fn a_line_is_whole_however_often_waiting_for_it_was_given_up() {
        let script = "printf 'one '; read -r _; echo half; exit 3";
        let (mut process, mut stdin) = agent(script, PATIENCE);
        given_up_on(&mut process).await;
        stdin.write_all(b"go\n").await.expect("writes");
        let line = in_time(process.next_line()).await;
        assert_eq!(line.as_deref(), Some("one half"));
        assert_eq!(in_time(process.next_line()).await, None);
        assert_eq!(end_of(process).await, (Some(3), String::new()));
    }

    /// The code and the signal that an agent which is `script` ends with.
    async fn ended_by(script: &str) -> (Option<i32>, Option<i32>) {
        let (mut process, _stdin) = agent(script, PATIENCE);
        in_time(rest(&mut process)).await;
        match in_time(process.exited()).await {
            AgentEvent::Exited { code, signal, .. } => (code, signal),
            other => panic!("no end: {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_signal_that_ended_an_agent_is_said() {
        assert_eq!(ended_by("kill -KILL $$").await, (None, Some(9)));
        assert_eq!(ended_by("exit 3").await, (Some(3), None));
    }

    #[test]
    fn a_signal_the_terminal_sends_to_all_in_it_is_not_said() {
        // No script ends itself by these: tests run in the background of a script ignore SIGINT,
        // and those run under `nohup` SIGHUP, which all they start takes over.
        for (signal, said) in [(15, Some(15)), (1, None), (2, None)] {
            let ended = Ended::now(Ok(ExitStatus::from_raw(signal)));
            assert_eq!((ended.code, ended.signal), (None, said), "{signal}");
        }
    }

    #[tokio::test]
    async fn the_last_of_stderr_is_kept_in_whole_characters() {
        let (said, heard) = watch::channel(Said {
            bytes: Vec::new(),
            at: Instant::now(),
        });
        // Of three bytes each, so that what is kept starts within one.
        let text = format!("{}the end", "€".repeat(STDERR_KEPT_BYTES));
        keep_last(text.as_bytes(), said).await;
        assert_eq!(heard.borrow().bytes.len(), STDERR_KEPT_BYTES);
        let expected = format!("{}the end", "€".repeat(STDERR_TAIL_CHARS - 7));
        assert_eq!(tail(&heard.borrow().bytes), expected);
    }
}
