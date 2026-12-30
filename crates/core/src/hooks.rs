//! Running a project's hook commands.

use std::fs::File;
use std::io::{Read, Seek};
use std::path::Path;
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, ChildStderr, ChildStdout, Command};

use crate::error::{Error, Result};

/// Receives hook output line by line, so a front end can show it while the hook runs.
pub type OutputSink<'a> = &'a (dyn Fn(&str) + Send + Sync);

/// An [`OutputSink`] that drops everything.
pub fn discard(_line: &str) {}

/// A change to the environment a program inherits from this process: a variable's value, or
/// `None` to take it out.
pub(crate) type Inherited = (String, Option<String>);

/// Runs `command` with `sh -c` in `cwd`. Stdout and stderr are forwarded to `sink` as they
/// arrive. An empty command is a no-op. A non-zero exit is an error.
pub(crate) async fn run(
    hook: &'static str,
    command: &str,
    cwd: &Path,
    env: &[(String, String)],
    sink: OutputSink<'_>,
) -> Result<()> {
    if command.trim().is_empty() {
        return Ok(());
    }
    let mut child = shell(command, cwd, &[], env).spawn()?;
    follow(hook, &mut child, None, sink).await
}

/// Runs a hook as [`run`] does, in a process group of its own, so that whoever stops it can
/// end everything it started along with it, wherever that works. `started` is told the
/// group's id as soon as the hook runs, and says whether it may go on: one that may not is
/// killed at once, with its group. `inherited` is changed in what it inherits from this
/// process, before the task's own `env` goes on top. `after_exit` is how long something it
/// left running may hold its output open once the hook itself has exited; with `None` that is
/// waited for, however long it takes.
pub(crate) async fn run_in_group(
    hook: &'static str,
    command: &str,
    cwd: &Path,
    (inherited, env): (&[Inherited], &[(String, String)]),
    after_exit: Option<Duration>,
    sink: OutputSink<'_>,
    started: &(dyn Fn(u32) -> bool + Send + Sync),
) -> Result<()> {
    if command.trim().is_empty() {
        return Ok(());
    }
    let mut child = shell(command, cwd, inherited, env)
        .process_group(0)
        .spawn()?;
    if let Some(group) = child.id().filter(|group| !started(*group)) {
        kill_group(group).await;
    }
    follow(hook, &mut child, after_exit, sink).await
}

/// Runs a hook as [`run`] does, for no longer than `limit`: `None` when it took longer. It is
/// then killed, as [`run_until`] says.
pub(crate) async fn run_within(
    limit: Duration,
    hook: &'static str,
    command: &str,
    cwd: &Path,
    env: &[(String, String)],
    sink: OutputSink<'_>,
) -> Option<Result<()>> {
    run_until(tokio::time::sleep(limit), hook, command, cwd, env, sink).await
}

/// Runs a hook as [`run`] does, until `over` is done: `None` when that came first. The hook is
/// then killed with everything it started that is still in its process group, which it is
/// given for that: killing the shell alone leaves what the shell was waiting for.
pub(crate) async fn run_until(
    over: impl Future<Output = ()>,
    hook: &'static str,
    command: &str,
    cwd: &Path,
    env: &[(String, String)],
    sink: OutputSink<'_>,
) -> Option<Result<()>> {
    if command.trim().is_empty() {
        return Some(Ok(()));
    }
    let mut child = match shell(command, cwd, &[], env).process_group(0).spawn() {
        Ok(child) => child,
        Err(error) => return Some(Err(error.into())),
    };
    let group = child.id();
    let ran = tokio::select! {
        ran = follow(hook, &mut child, None, sink) => Some(ran),
        () = over => None,
    };
    if let (None, Some(group)) = (&ran, group) {
        kill_group(group).await;
    }
    ran
}

/// Kills every process in the group `group` leads.
async fn kill_group(group: u32) {
    signal_group("-KILL", group).await;
}

/// Sends `signal`, as `kill` takes it, to every process in the group `group` leads.
async fn signal_group(signal: &str, group: u32) {
    // The group's id is that of the process that leads it; a minus addresses the group.
    let sending = Command::new("kill")
        .args([signal, "--", &format!("-{group}")])
        .stderr(Stdio::null())
        .status();
    sending.await.ok();
}

/// A command that nothing but [`Outliving::ended`] ends: not this process as it ends, nor
/// dropping this. For one that would leave things half done.
pub(crate) struct Outliving {
    hook: &'static str,
    child: Child,
    /// What it prints: a file and no pipe, which would break, and the command with it, once
    /// nobody reads it any more. It has no name, so nothing of it stays behind.
    printed: File,
}

impl Outliving {
    /// Starts `command`, a single one, with `sh -c` in a process group of its own. It reads
    /// `input`, and has it open for as long as it runs.
    pub(crate) fn start(
        hook: &'static str,
        command: &str,
        cwd: &Path,
        env: &[(String, String)],
        input: File,
    ) -> Result<Self> {
        let printed = tempfile::tempfile()?;
        // In the shell's place: what leads the group and is waited for is the command itself,
        // which may take its time to end once it is interrupted.
        let child = shell(&format!("exec {command}"), cwd, &[], env)
            .process_group(0)
            .stdin(input)
            .stdout(printed.try_clone()?)
            .stderr(printed.try_clone()?)
            .kill_on_drop(false)
            .spawn()?;
        Ok(Self {
            hook,
            child,
            printed,
        })
    }

    /// Waits until it has ended, then hands what it printed to `sink`. `None` when it took
    /// longer than `limit`. It is then interrupted, with all it started, to put right what it
    /// can; what still runs `grace` later is killed.
    pub(crate) async fn ended(
        mut self,
        (limit, grace): (Duration, Duration),
        sink: OutputSink<'_>,
    ) -> Option<Result<()>> {
        let ended = tokio::time::timeout(limit, self.child.wait()).await.ok();
        if ended.is_none() {
            self.interrupted(grace).await;
        }
        let mut printed = Vec::new();
        // What cannot be read says no more of how it went.
        let read = self.printed.rewind();
        read.and_then(|()| self.printed.read_to_end(&mut printed))
            .ok();
        for line in String::from_utf8_lossy(&printed).lines() {
            sink(line);
        }
        Some(
            ended?
                .map_err(Error::from)
                .and_then(|how| well(self.hook, how)),
        )
    }

    /// Interrupts it, and kills what is left of it `grace` later, or once it has gone itself.
    async fn interrupted(&mut self, grace: Duration) {
        let Some(group) = self.child.id() else {
            return;
        };
        signal_group("-INT", group).await;
        tokio::time::timeout(grace, self.child.wait()).await.ok();
        kill_group(group).await;
        self.child.wait().await.ok();
    }
}

/// Makes `changes` to the environment `command` inherits.
pub(crate) fn inherit(command: &mut Command, changes: &[Inherited]) {
    for (name, value) in changes {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
}

/// `sh -c command`, with the output piped and the `PATH` of the user's shell.
fn shell(command: &str, cwd: &Path, inherited: &[Inherited], env: &[(String, String)]) -> Command {
    let mut shell = Command::new("sh");
    inherit(&mut shell, inherited);
    shell
        .arg("-c")
        .arg(command)
        .current_dir(cwd)
        // Before the task's own variables, which may set a `PATH` of their own.
        .env("PATH", crate::shellenv::path())
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    shell
}

/// What a hook prints, read line by line.
struct Printing {
    out: BufReader<ChildStdout>,
    err: BufReader<ChildStderr>,
    /// The line each is at, kept over the rounds: a read that was cut short goes on where it
    /// was.
    out_line: Vec<u8>,
    err_line: Vec<u8>,
}

impl Printing {
    fn of(child: &mut Child) -> Option<Self> {
        let (stdout, stderr) = child.stdout.take().zip(child.stderr.take())?;
        Some(Self {
            out: BufReader::new(stdout),
            err: BufReader::new(stderr),
            out_line: Vec::new(),
            err_line: Vec::new(),
        })
    }

    /// Passes on each line until nothing holds the output open any more.
    async fn passed_on(&mut self, sink: OutputSink<'_>) -> Result<()> {
        let (mut out_open, mut err_open) = (true, true);
        while out_open || err_open {
            tokio::select! {
                read = self.out.read_until(b'\n', &mut self.out_line), if out_open => {
                    out_open = passed_on(read?, &mut self.out_line, sink);
                },
                read = self.err.read_until(b'\n', &mut self.err_line), if err_open => {
                    err_open = passed_on(read?, &mut self.err_line, sink);
                },
            }
        }
        Ok(())
    }
}

/// Comes back `after_exit` later than `child` exits; never with `None`.
async fn let_go_of(child: &mut Child, after_exit: Option<Duration>) {
    let Some(after_exit) = after_exit else {
        return std::future::pending().await;
    };
    child.wait().await.ok();
    tokio::time::sleep(after_exit).await;
}

/// Passes on what a started hook prints until its output is closed, then waits for it. With
/// `after_exit`, output still open that long after the hook has exited is read no further:
/// what the hook left running holds it.
async fn follow(
    hook: &'static str,
    child: &mut Child,
    after_exit: Option<Duration>,
    sink: OutputSink<'_>,
) -> Result<()> {
    let mut printing = Printing::of(child).ok_or_else(no_pipes)?;
    tokio::select! {
        read = printing.passed_on(sink) => read?,
        () = let_go_of(child, after_exit) => {
            // A last line without its end.
            passed_on(0, &mut printing.out_line, sink);
            passed_on(0, &mut printing.err_line, sink);
        }
    }
    well(hook, child.wait().await?)
}

/// Nothing if a hook ended well, as `status` says; else that it failed.
fn well(hook: &'static str, status: ExitStatus) -> Result<()> {
    if status.success() {
        Ok(())
    } else {
        Err(Error::HookFailed {
            hook,
            status: status.to_string(),
        })
    }
}

/// Hands a line a hook printed to `sink` and empties it, and says whether more may follow:
/// nothing read means the pipe is closed. A hook may print bytes that are no text, as a
/// build tool does with a file's name or in colours of its own; they are shown as best they
/// can be and are no reason to end the hook.
fn passed_on(read: usize, line: &mut Vec<u8>, sink: OutputSink<'_>) -> bool {
    if !line.is_empty() {
        let text = String::from_utf8_lossy(line);
        let text = text.strip_suffix('\n').unwrap_or(&text);
        sink(text.strip_suffix('\r').unwrap_or(text));
        line.clear();
    }
    read > 0
}

/// The signal that ended a hook, if `status` ([`Error::HookFailed`]) says one did.
pub(crate) fn signal_in(status: &str) -> Option<u32> {
    let rest = status.strip_prefix("signal: ")?;
    rest.split_whitespace().next()?.parse().ok()
}

/// How `hook` failed, from its `status` ([`Error::HookFailed`]), in words a user can act on. A
/// signal is said for what it means: the hook was ended from outside, which this Swarmed did
/// not do, since whatever it stops itself is said to be stopped.
pub(crate) fn failed_said(hook: &str, status: &str) -> String {
    match signal_in(status) {
        Some(9) => format!(
            "`{hook}` was killed (signal 9, SIGKILL) by something outside it: the system, which \
             ends programs like this when memory runs low, or another program, such as another \
             Swarmed removing the task. This Swarmed did not end it."
        ),
        Some(15) => format!(
            "`{hook}` was asked to stop (signal 15, SIGTERM) by something outside it, such as \
             the system shutting down or another program. This Swarmed did not end it."
        ),
        Some(signal) => format!(
            "`{hook}` was ended by signal {signal} from outside it. This Swarmed did not end it."
        ),
        None => {
            let code = status.strip_prefix("exit status: ").unwrap_or(status);
            format!("`{hook}` failed: it exited with status {code}.")
        }
    }
}

fn no_pipes() -> Error {
    Error::Io(std::io::Error::other("the hook's output pipes are missing"))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    #[tokio::test]
    async fn output_that_is_no_text_does_not_end_a_hook() {
        let dir = tempfile::tempdir().expect("temp dir");
        let lines = Mutex::new(Vec::new());
        let sink = |line: &str| lines.lock().expect("lock").push(line.to_string());
        // A byte that is no UTF-8 on each pipe, then the work the hook is there for.
        let command = "printf 'ol\\351\\n'; printf '\\377\\n' >&2; echo done > done.txt; echo last";
        let ran = run("setup", command, dir.path(), &[], &sink).await;
        assert!(ran.is_ok(), "{ran:?}");
        assert!(dir.path().join("done.txt").exists());
        let lines = lines.into_inner().expect("lock");
        assert!(lines.contains(&"ol\u{fffd}".to_string()), "{lines:?}");
        assert!(lines.contains(&"last".to_string()), "{lines:?}");
    }

    #[tokio::test]
    async fn a_hook_that_takes_too_long_is_killed_with_what_it_started() {
        let dir = tempfile::tempdir().expect("temp dir");
        let lines = Mutex::new(Vec::new());
        let sink = |line: &str| lines.lock().expect("lock").push(line.to_string());
        // What the shell started holds the hook's output open and is waited for.
        let command = "sleep 60 & echo $!; wait";
        let limit = Duration::from_millis(500);
        let ran = run_within(limit, "stop", command, dir.path(), &[], &sink).await;
        assert!(ran.is_none(), "{ran:?}");
        let lines = lines.into_inner().expect("lock");
        let started = lines.first().expect("the hook said what it started");
        assert!(gone_soon(started).await, "process {started} still runs");
    }

    /// Whether a process ends within a few seconds.
    async fn gone_soon(pid: &str) -> bool {
        let mut asked = 0;
        while asked < 50 && alive(pid).await {
            tokio::time::sleep(Duration::from_millis(100)).await;
            asked += 1;
        }
        !alive(pid).await
    }

    /// `kill -0` asks whether a process is there without sending it anything.
    async fn alive(pid: &str) -> bool {
        let asked = Command::new("kill")
            .args(["-0", pid])
            .stderr(Stdio::null())
            .status()
            .await;
        asked.is_ok_and(|status| status.success())
    }

    #[tokio::test]
    async fn a_hook_that_leaves_something_running_is_over_once_it_exits_itself_where_asked() {
        let dir = tempfile::tempdir().expect("temp dir");
        let lines = Mutex::new(Vec::new());
        let sink = |line: &str| lines.lock().expect("lock").push(line.to_string());
        // It holds both pipes open, long after what the hook had to say.
        let command = "sleep 60 & echo $!; seq 1 5000; printf unended; exit 3";
        let after_exit = Some(Duration::from_millis(500));
        let given = (&[][..], &[][..]);
        let ran = run_in_group(
            "push",
            command,
            dir.path(),
            given,
            after_exit,
            &sink,
            &|_| true,
        );
        let ran = tokio::time::timeout(Duration::from_secs(30), ran).await;
        let ran = ran.expect("does not wait for what it left running");
        assert!(matches!(ran, Err(Error::HookFailed { .. })), "{ran:?}");
        let lines = lines.into_inner().expect("lock");
        assert_eq!(lines.len(), 5002);
        assert_eq!(lines.last().map(String::as_str), Some("unended"));
        // As git leaves it.
        let left = lines.first().expect("the hook said what it left");
        assert!(alive(left).await, "process {left} was ended");
        Command::new("kill").arg(left).status().await.expect("ends");
    }

    #[tokio::test]
    async fn a_hook_within_its_limit_is_run_as_any_other() {
        let dir = tempfile::tempdir().expect("temp dir");
        let limit = Duration::from_secs(20);
        let ran = run_within(limit, "stop", "exit 3", dir.path(), &[], &discard).await;
        assert!(
            matches!(ran, Some(Err(Error::HookFailed { .. }))),
            "{ran:?}"
        );
        let ran = run_within(limit, "stop", "true", dir.path(), &[], &discard).await;
        assert!(matches!(ran, Some(Ok(()))), "{ran:?}");
    }
}
