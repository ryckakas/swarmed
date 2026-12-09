//! The `action` commands: the buttons of the user's own.

use std::fmt;
use std::time::Duration;

use anyhow::Result;
use clap::Subcommand;
use swarmed_core::agent::BackgroundState;
use swarmed_core::{Action, ActionRun, Core};
use tokio::signal::unix::{SignalKind, signal};

use crate::say;

/// How often a run started from here is looked at for what it printed and whether it ended.
const LOOK_EVERY: Duration = Duration::from_millis(200);

#[derive(Debug, Subcommand)]
pub(crate) enum ActionCommand {
    /// List the actions offered in a project, or those for every repository.
    List {
        /// The project whose actions to list, its own and the general ones.
        #[arg(long)]
        project: Option<String>,
    },
    /// Keep an action, in place of the one of that name. Give it `--prompt` or `--command`.
    Save {
        /// What the button says.
        name: String,
        /// Sent to the agent of the session on screen.
        #[arg(long, conflicts_with = "command")]
        prompt: Option<String>,
        /// Typed into the terminal of the session on screen, in the task's worktree.
        #[arg(long)]
        command: Option<String>,
        /// Start the command out of sight instead, with no input: what it prints is listed
        /// with the task's background work.
        #[arg(long, requires = "command")]
        background: bool,
        /// A sign shown before the name, such as an emoji.
        #[arg(long, default_value = "")]
        icon: String,
        /// Keep it for this project alone; without it, for every repository.
        #[arg(long)]
        project: Option<String>,
    },
    /// Move an action among the others: its button is shown where it is kept.
    Move {
        name: String,
        /// How many places: negative for earlier, as in `--by=-1`.
        #[arg(long, allow_hyphen_values = true)]
        by: i32,
        /// Move it among this project's own; without it, among those for every repository.
        #[arg(long)]
        project: Option<String>,
    },
    /// Drop an action.
    Remove {
        name: String,
        /// Drop it from this project's own; without it, from those for every repository.
        #[arg(long)]
        project: Option<String>,
    },
    /// Run an action that runs in the background, in a session's task, as its button does:
    /// print what it prints, and end with its exit code. Ctrl-C stops it, and so do its session
    /// being closed and its task removed, here or in the app: what it started does not outlive
    /// them, nor this command.
    Run {
        /// The session it runs in.
        session: i64,
        /// The action's name.
        name: String,
    },
}

/// One line per action: where it belongs, its name, and what it does.
fn list(actions: &[Action]) {
    for action in actions {
        let scope = if action.of_project { "project" } else { "all" };
        let (kind, text) = if action.command.is_empty() {
            ("prompt", &action.prompt)
        } else if action.background {
            ("background", &action.command)
        } else {
            ("command", &action.command)
        };
        let first = text.lines().next().unwrap_or_default();
        say(&format!(
            "{scope}\t{}\t{}\t{kind}\t{first}",
            action.icon, action.name
        ));
    }
}

pub(crate) async fn run(core: &Core, command: ActionCommand) -> Result<()> {
    let offered = match command {
        ActionCommand::Run { session, name } => return run_here(core, session, &name).await,
        ActionCommand::List { project } => core.actions(project.as_deref())?,
        ActionCommand::Save {
            name,
            prompt,
            command,
            background,
            icon,
            project,
        } => {
            let action = Action {
                name,
                icon,
                prompt: prompt.unwrap_or_default(),
                command: command.unwrap_or_default(),
                background,
                ..Action::default()
            };
            core.action_save(project.as_deref(), &action)?
        }
        ActionCommand::Remove { name, project } => core.action_remove(project.as_deref(), &name)?,
        ActionCommand::Move { name, by, project } => {
            core.action_move(project.as_deref(), &name, by)?
        }
    };
    list(&offered);
    Ok(())
}

/// How a run's start or end is said.
pub(crate) const fn run_state(state: BackgroundState) -> &'static str {
    match state {
        BackgroundState::Running => "started",
        BackgroundState::Completed => "completed",
        BackgroundState::Failed => "failed",
        BackgroundState::Stopped => "stopped",
    }
}

/// A run started from here that did not end well: the command ends with its code.
#[derive(Debug)]
pub(crate) struct Ended {
    /// What the command ends with.
    pub(crate) code: i32,
    /// What is said of it.
    said: String,
}

impl fmt::Display for Ended {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.said)
    }
}

impl std::error::Error for Ended {}

/// What a run started from here ended with: nothing for one that ended well.
fn ended(name: &str, end: ActionRun) -> Result<()> {
    let (code, said) = match (end.state, end.code) {
        (BackgroundState::Completed | BackgroundState::Running, _) => return Ok(()),
        (BackgroundState::Stopped, _) => (130, format!("`{name}` was stopped")),
        (BackgroundState::Failed, Some(code)) => (code, format!("`{name}` ended with code {code}")),
        (BackgroundState::Failed, None) => (1, format!("`{name}` was ended by a signal")),
    };
    Err(Ended { code, said }.into())
}

/// What a run printed, said line by line as it comes: a line still being written waits for
/// its end.
#[derive(Debug, Default)]
struct Printing {
    /// Where to read on from.
    from: Option<u64>,
    /// The start of a line not ended yet.
    pending: String,
}

impl Printing {
    fn read_on(&mut self, core: &Core, run: i64) -> Result<()> {
        let Some(output) = core.action_run_output(run, self.from)? else {
            return Ok(());
        };
        if self.from.is_some_and(|from| from != output.start) {
            say("(what it printed before this was left out)");
            self.pending.clear();
        }
        self.from = Some(output.end);
        self.pending.push_str(&output.text);
        if let Some(at) = self.pending.rfind('\n') {
            let rest = self.pending.split_off(at + 1);
            self.pending.lines().for_each(say);
            self.pending = rest;
        }
        Ok(())
    }

    fn finish(self) {
        if !self.pending.is_empty() {
            say(&self.pending);
        }
    }
}

/// Runs the action called `name` in session `session`, prints what it prints until it ends,
/// and stops it on Ctrl-C.
async fn run_here(core: &Core, session: i64, name: &str) -> Result<()> {
    let mut interrupted = signal(SignalKind::interrupt())?;
    let run = core.action_run(session, name)?.id;
    let mut printing = Printing::default();
    let mut looks = tokio::time::interval(LOOK_EVERY);
    let mut stopping = false;
    let end = loop {
        // The end is recorded once all it printed was taken in: read after it, nothing is left.
        let now = core.action_run_state(run)?;
        printing.read_on(core, run)?;
        if now.state != BackgroundState::Running {
            break now;
        }
        // Its session closed or its task removed elsewhere, as in the app, it stops.
        core.action_runs_end_where_gone();
        tokio::select! {
            _ = looks.tick() => {}
            _ = interrupted.recv(), if !stopping => {
                core.action_run_stop(run)?;
                stopping = true;
            }
        }
    };
    printing.finish();
    ended(name, end)
}
