//! The client's side: what one of git's hooks becomes in a worktree whose hooks Swarmed runs.
//!
//! Swarmed's executable, started as the tool server is, but with [`GIT_HOOK_ENV`] set
//! (`toolserver.rs`). It asks the core that runs the agent to run the hook, writes what the hook
//! prints to standard error, where git's own hooks speak to whoever runs git, and exits as git
//! is to take it: well, and git goes on.

use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Error, Read, Result, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::ExitCode;

use super::{Asked, GIT_SOCKET_ENV, Said};
use crate::publish_hooks::PublishHook;
use crate::toolserver::SESSION_ENV;

/// Has the hook `named` run, `input` being what git hands it, and says how it ended.
pub(crate) fn run(named: &OsStr, input: impl Read) -> ExitCode {
    let hooks = [PublishHook::Commit, PublishHook::Push];
    let Some(hook) = hooks.into_iter().find(|hook| *named == *hook.as_str()) else {
        say("Swarmed was asked for a hook it does not know");
        return ExitCode::FAILURE;
    };
    if hook == PublishHook::Push && !sends(input) {
        return ExitCode::SUCCESS;
    }
    let held = asked(hook).unwrap_or_else(|error| {
        let (name, undone) = match hook {
            PublishHook::Commit => ("commit", "committed"),
            PublishHook::Push => ("push", "pushed"),
        };
        Some(format!(
            "It could not be asked to run the `{name}` hook, so nothing was {undone}: {error}."
        ))
    });
    let Some(why) = held else {
        return ExitCode::SUCCESS;
    };
    say(&format!("Swarmed: {why}"));
    ExitCode::FAILURE
}

fn say(line: &str) {
    // Nobody may be there to read it, which changes nothing.
    writeln!(std::io::stderr(), "{line}").ok();
}

/// Whether a push sends anything, from what git tells a `pre-push` hook: a line for each ref,
/// with the commit to send second, all zeroes for a ref to delete. No line when everything is
/// up to date.
fn sends(mut input: impl Read) -> bool {
    let mut refs = vec![];
    // What cannot be read may well send something.
    if input.read_to_end(&mut refs).is_err() {
        return true;
    }
    let refs = String::from_utf8_lossy(&refs);
    let mut commits = refs.lines().filter_map(|line| line.split(' ').nth(1));
    commits.any(|commit| commit.chars().any(|digit| digit != '0'))
}

/// Asks the core to run `hook` here, and passes on what it prints. Returns why git must not go
/// on, if it must not.
fn asked(hook: PublishHook) -> Result<Option<String>> {
    let variable = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    let worktree = std::env::current_dir()?;
    let session = variable(SESSION_ENV);
    let asked = Asked {
        session: session
            .and_then(|id| id.to_str()?.parse().ok())
            .ok_or_else(|| Error::other("no session is named"))?,
        hook,
        // Git can name it from the worktree.
        index: variable("GIT_INDEX_FILE").map(|index| worktree.join(index)),
        worktree,
    };
    let socket = variable(GIT_SOCKET_ENV).map(PathBuf::from);
    let socket = socket.ok_or_else(|| Error::other("it does not run hooks for agents here"))?;
    let mut core = UnixStream::connect(socket)?;
    let mut line = serde_json::to_vec(&asked)?;
    line.push(b'\n');
    core.write_all(&line)?;
    heard(BufReader::new(core))
}

/// Passes on what the core says until the hook is over.
fn heard(core: impl BufRead) -> Result<Option<String>> {
    for line in core.lines() {
        match serde_json::from_str(&line?)? {
            Said::Line(line) => say(&line),
            Said::Over(held) => return Ok(held),
        }
    }
    Err(Error::other("it went away before the hook ended"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_push_that_sends_something_is_held() {
        let sent = "3f2a9c1be0";
        let gone = "0000000000";
        let line = |local: &str| format!("refs/heads/one {local} refs/heads/one {gone}\n");
        assert!(sends(line(sent).as_bytes()));
        // Up to date, or a branch deleted, which git says as `(delete)` with no commit.
        assert!(!sends("".as_bytes()));
        let deleted = format!("(delete) {gone} refs/heads/one {sent}\n");
        assert!(!sends(deleted.as_bytes()));
        assert!(sends((deleted + &line(sent)).as_bytes()));
    }

    #[test]
    fn a_core_that_goes_away_has_not_let_git_go_on() {
        let said = |said: &str| heard(said.as_bytes()).map_err(|error| error.to_string());
        let gone = Err("it went away before the hook ended".to_string());
        assert_eq!(said(""), gone);
        assert_eq!(said("{\"line\":\"looking\"}\n"), gone);
        assert_eq!(said("{\"line\":\"looking\"}\n{\"over\":null}\n"), Ok(None));
        let held = Ok(Some("no".to_string()));
        assert_eq!(said("{\"over\":\"no\"}\n"), held);
        assert!(said("what\n").is_err());
    }
}
