//! A title request lives only as long as its caller, in an empty working directory.

use std::process::Stdio;
use std::time::Duration;

use tempfile::TempDir;
use tokio::process::{Child, Command};

pub(super) const TIMEOUT: Duration = Duration::from_secs(30);
pub(super) const INSTRUCTIONS: &str = "You name conversations. Reply with a title of three to six \
    words for the request you are given: plain text, no quotes, no full stop, in the language \
    of the request. Never answer the request itself. A request may be a call of a skill or \
    command, given with what it is for: name what the user asks of it.";

// The calling task can have a shorter deadline than the backend. Owning the process group
// here cleans up an adapter's child too, even if the future is dropped mid-request.
pub(super) struct NamingProcess {
    pub(super) child: Child,
    pub(super) directory: TempDir,
    group: u32,
}

impl NamingProcess {
    pub(super) fn start(command: &mut Command) -> Option<Self> {
        let directory = tempfile::tempdir().ok()?;
        // A title never belongs to a live Swarmed session. Drop its control variables after
        // merging the task and adapter environments, including ones inherited from our caller.
        let configured = command.as_std().get_envs().map(|(name, _)| name.to_owned());
        let inherited = std::env::vars_os().map(|(name, _)| name);
        let controls: Vec<_> = configured
            .chain(inherited)
            .filter(|name| name.as_encoded_bytes().starts_with(b"SWARMED_"))
            .collect();
        for name in controls {
            command.env_remove(name);
        }
        let child = command
            .current_dir(directory.path())
            .env("PWD", directory.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .kill_on_drop(true)
            .spawn()
            .ok()?;
        Some(Self {
            group: child.id()?,
            child,
            directory,
        })
    }
}

impl Drop for NamingProcess {
    fn drop(&mut self) {
        std::process::Command::new("/bin/kill")
            .args(["-KILL", "--", &format!("-{}", self.group)])
            .stderr(Stdio::null())
            .status()
            .ok();
    }
}
