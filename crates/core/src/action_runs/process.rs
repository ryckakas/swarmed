//! The processes of an action run in the background: how they are started, read and ended
//! (`action_runs.rs`).
//!
//! The user's shell is started interactive, so that it reads what their terminal reads, and an
//! interactive shell wants a terminal of its own: it leads a session with a pseudo-terminal as
//! its controlling terminal, which nobody types into. Its input is nothing, and what it prints
//! comes out of one pipe; what something writes to `/dev/tty` instead, such as a prompt for a
//! password, is read off the terminal into the same output, since unread it would hold up
//! whatever writes it. A prompt there waits for an answer that never comes, until the run is
//! stopped.
//!
//! A shell that speaks the POSIX shell's language or fish's is told to wait, after the command,
//! for whatever the command left running in the background, and to end with the command's own
//! status. Without that, `my-server &` would outlive its shell, in a process group of its own
//! that nothing finds once the shell has gone: neither the group, nor the shell's children, nor
//! its terminal, which a shell's end takes from what is left. With it, the run lasts as long as
//! anything it started does, and its shell can be hung up on, which an interactive shell passes
//! on to its jobs.
//!
//! Ending a run asks its group, everything started from its shell at whatever remove and
//! whatever has its terminal to stop, and hangs up on the shell, which ignores being asked;
//! [`STOP_GRACE`] later, what is still there is killed. Every process is looked up again
//! before it is killed, and one whose number now names a process started since is passed over.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::io::{ErrorKind, PipeReader, Read};
use std::os::fd::{AsFd, OwnedFd};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use crate::error::{Error, Result};
use crate::{stacks, terminal};

/// How long a run asked to stop is given before what is left of it is killed, and then before
/// it counts as ended though something it started still holds its output open.
pub(super) const STOP_GRACE: Duration = Duration::from_secs(5);

/// How often a process asked to stop that is not a run of this one is looked at again.
const STOP_POLL: Duration = Duration::from_millis(50);

/// How much of a run's output is read at once.
const READ_CHUNK: usize = 8 * 1024;

/// The shells, by the name of their program, that speak the POSIX shell's language.
const POSIX_SHELLS: [&str; 12] = [
    "sh", "bash", "zsh", "dash", "ksh", "ksh93", "mksh", "oksh", "loksh", "ash", "yash", "posh",
];

/// A run as it was started.
#[derive(Debug)]
pub(super) struct Started {
    /// The user's shell, which leads it.
    pub(super) child: Child,
    /// Where what it prints comes out.
    pub(super) output: PipeReader,
    /// The terminal it leads.
    pub(super) terminal: Terminal,
}

/// The terminal a run leads: its side for reading, and a hold on the run's side, so that it
/// reads as open before anything of the run has opened it.
pub(super) struct Terminal {
    pub(super) master: pty_process::blocking::Pty,
    pub(super) slave: OwnedFd,
}

impl std::fmt::Debug for Terminal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Terminal").finish_non_exhaustive()
    }
}

/// `command` as the user's shell `shell` is given it: followed, in a shell whose language is
/// known, by waiting for what it left running in the background, and ending with its status.
fn waiting_for_jobs(shell: &str, command: &str) -> String {
    let name = Path::new(shell).file_name().and_then(OsStr::to_str);
    let name = name.unwrap_or_default();
    if POSIX_SHELLS.contains(&name) {
        format!("{command}\nswarmed_status=$?\nwait\nexit $swarmed_status")
    } else if name == "fish" {
        format!("{command}\nset swarmed_status $status\nwait\nexit $swarmed_status")
    } else {
        command.to_string()
    }
}

/// Starts `command` as a run is started: in the user's login shell, interactive, in
/// `worktree`, leading a terminal of its own.
pub(super) fn spawn(command: &str, worktree: &Path) -> Result<Started> {
    let failed = |error: pty_process::Error| Error::Action(format!("could not start it: {error}"));
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string());
    let (master, pts) = pty_process::blocking::open().map_err(failed)?;
    master
        .resize(pty_process::Size::new(24, 80))
        .map_err(failed)?;
    let slave = pts.as_fd().try_clone_to_owned()?;
    let (output, writer) = std::io::pipe()?;
    let child = pty_process::blocking::Command::new(&shell)
        .args(["-l", "-i", "-c", &waiting_for_jobs(&shell, command)])
        .current_dir(worktree)
        .envs(terminal::SHELL_VARIABLES)
        .env("PATH", crate::shellenv::path())
        .stdin(Stdio::null())
        .stdout(writer.try_clone()?)
        .stderr(writer)
        // Consumed: this process keeps no way to write into the output, which ends with it.
        .spawn(pts)
        .map_err(failed)?;
    Ok(Started {
        child,
        output,
        terminal: Terminal { master, slave },
    })
}

/// Reads `from` until nothing can be read from it any more, handing each piece to `take_in`.
pub(super) fn pump(mut from: impl Read, mut take_in: impl FnMut(&[u8])) {
    let mut chunk = vec![0; READ_CHUNK];
    loop {
        match from.read(&mut chunk) {
            Ok(0) => return,
            Ok(read) => take_in(&chunk[..read]),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

/// The terminal process `pid` has, as `ps` names it; `None` for none.
pub(super) fn terminal_of(pid: u32) -> Option<String> {
    let asked = Command::new("ps")
        .args(["-o", "tty=", "-p", &pid.to_string()])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let name = String::from_utf8_lossy(&asked.stdout).trim().to_string();
    is_terminal(&name).then_some(name)
}

/// Whether `ps` named a terminal, rather than saying a process has none.
fn is_terminal(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('?') && name != "-"
}

/// A process as `ps` lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Listed {
    pid: u32,
    parent: u32,
    terminal: String,
    /// When it started, in `ps`'s words: what tells it from one given its number since.
    started: String,
}

/// Every process now.
fn listing() -> Vec<Listed> {
    // A time is worded alike whatever this process runs in, as in `stacks::started_at`.
    let asked = Command::new("ps")
        .env("LC_ALL", "C")
        .env("TZ", "UTC")
        .args(["-axo", "pid=,ppid=,tty=,lstart="])
        .stderr(Stdio::null())
        .output();
    asked.map_or_else(|_| Vec::new(), |asked| listed_from(&asked.stdout))
}

fn listed_from(text: &[u8]) -> Vec<Listed> {
    let read = |line: &str| {
        let mut words = line.split_whitespace();
        let pid = words.next()?.parse().ok()?;
        let parent = words.next()?.parse().ok()?;
        let terminal = words.next()?.to_string();
        let started = words.collect::<Vec<_>>().join(" ");
        Some(Listed {
            pid,
            parent,
            terminal,
            started,
        })
    };
    String::from_utf8_lossy(text)
        .lines()
        .filter_map(read)
        .collect()
}

/// The processes of the run `leader` leads among `listing`, each with when it started: the
/// leader, what was started from it at whatever remove, and whatever has its terminal, named
/// `terminal` or found on the leader.
fn of_run(listing: &[Listed], leader: u32, terminal: Option<&str>) -> HashMap<u32, String> {
    let parents: Vec<(u32, u32)> = listing.iter().map(|p| (p.pid, p.parent)).collect();
    let below = stacks::below(&parents, leader);
    let of_leader = listing.iter().find(|p| p.pid == leader);
    let terminal = terminal.or_else(|| of_leader.map(|leader| leader.terminal.as_str()));
    let terminal = terminal.filter(|name| is_terminal(name));
    let ours = |p: &&Listed| {
        p.pid == leader || below.contains(&p.pid) || terminal == Some(p.terminal.as_str())
    };
    let ours = listing.iter().filter(ours);
    ours.map(|p| (p.pid, p.started.clone())).collect()
}

/// What a signal to `processes` is sent to: each of them, and the group `leader` leads while
/// the leader is among them.
fn targets(leader: u32, processes: &HashMap<u32, String>) -> Vec<String> {
    // A minus addresses the group: its id is that of the process that leads it.
    let group = processes
        .contains_key(&leader)
        .then(|| format!("-{leader}"));
    let each = processes.keys().map(u32::to_string);
    group.into_iter().chain(each).collect()
}

/// Hangs up on the user's shell that leads a run, as closing its terminal would.
fn hang_up(leader: u32) {
    stacks::signal_now("-HUP", &[leader.to_string()]);
}

/// Ends the run `leader` leads, its terminal named `terminal` if it is known: its group, what
/// was started from it and what has its terminal are asked to stop, and what is still there
/// once `gone` has waited [`STOP_GRACE`] without seeing it go is killed. Says whether `gone`
/// saw it go in the end.
pub(super) fn end_run(
    leader: u32,
    terminal: Option<&str>,
    gone: impl Fn(Duration) -> bool,
) -> bool {
    let seen = of_run(&listing(), leader, terminal);
    hang_up(leader);
    stacks::signal_now("-TERM", &targets(leader, &seen));
    if gone(STOP_GRACE) {
        return true;
    }
    let now = listing();
    let same = |pid: &u32, started: &String| {
        now.iter()
            .any(|process| process.pid == *pid && process.started == *started)
    };
    // Only what is still the process it was: a number may name another by now.
    let mut left = HashMap::new();
    if seen
        .get(&leader)
        .is_some_and(|started| same(&leader, started))
    {
        left = of_run(&now, leader, terminal);
    }
    left.extend(seen.into_iter().filter(|(pid, started)| same(pid, started)));
    stacks::signal_now("-KILL", &targets(leader, &left));
    gone(STOP_GRACE)
}

/// Whether process `pid`, which is not a child of this one, goes within `limit`.
pub(super) fn gone_within(pid: u32, limit: Duration) -> bool {
    let until = Instant::now() + limit;
    while stacks::alive_now(pid) {
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(STOP_POLL);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_that_speaks_a_known_language_waits_for_its_jobs_and_keeps_the_status() {
        let posix = waiting_for_jobs("/bin/zsh", "my-server &");
        assert_eq!(
            posix,
            "my-server &\nswarmed_status=$?\nwait\nexit $swarmed_status"
        );
        assert!(waiting_for_jobs("/usr/local/bin/fish", "x").contains("$status"));
        assert_eq!(waiting_for_jobs("/usr/bin/nu", "x"), "x");
    }

    #[test]
    fn a_runs_processes_are_those_below_its_leader_and_on_its_terminal() {
        let listing = listed_from(
            b"  10     1 ttys005  Wed Dec  9 11:10:00 2026\n\
              11    10 ttys005  Wed Dec  9 11:10:01 2026\n\
              12    11 ??       Wed Dec  9 11:10:02 2026\n\
              13     1 ttys005  Wed Dec  9 11:10:03 2026\n\
              20     1 ttys006  Wed Dec  9 11:10:04 2026\n\
              21     1 ??       Wed Dec  9 11:10:05 2026\n",
        );
        assert_eq!(listing[0].started, "Wed Dec 9 11:10:00 2026");
        let mut found: Vec<u32> = of_run(&listing, 10, None).into_keys().collect();
        found.sort_unstable();
        // 12 set itself apart from the terminal but is below; 13 was left on it by a child
        // that went.
        assert_eq!(found, [10, 11, 12, 13]);
        // Its leader gone, what it left is found on its terminal alone.
        let left = listed_from(
            b"11     1 ttys005  Wed Dec  9 11:10:01 2026\n\
              20     1 ttys006  Wed Dec  9 11:10:04 2026\n",
        );
        let on_terminal: Vec<u32> = of_run(&left, 10, Some("ttys005")).into_keys().collect();
        assert_eq!(on_terminal, [11]);
        assert!(of_run(&left, 10, None).is_empty());
        // The group is signalled only while its leader is there.
        let group = targets(10, &of_run(&listing, 10, None));
        assert!(group.contains(&"-10".to_string()));
        assert_eq!(targets(10, &of_run(&left, 10, Some("ttys005"))), ["11"]);
    }
}
