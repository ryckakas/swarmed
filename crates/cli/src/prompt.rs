//! The `prompt` commands: the prompts the user keeps to send again.

use anyhow::Result;
use clap::Subcommand;
use swarmed_core::{Core, Template};

use crate::say;

#[derive(Debug, Subcommand)]
pub(crate) enum PromptCommand {
    /// List the saved prompts, in their order: New task offers the first few as chips.
    List,
    /// Keep a prompt, in place of the one of that name, where it stands; a new one goes last.
    Save {
        /// What it is called, and sent by after a `/`: lower-case letters, digits and dashes.
        name: String,
        /// What goes into the message box. `{{something}}` marks a place to fill in.
        text: String,
        /// A few words New task's chip shows it by in place of `/name`. Without it, the one it
        /// has stays; an empty one takes it away.
        #[arg(long)]
        label: Option<String>,
    },
    /// Move a prompt among the others.
    Move {
        name: String,
        /// How many places: negative for earlier, as in `--by=-1`.
        #[arg(long, allow_hyphen_values = true)]
        by: i32,
    },
    /// Drop a prompt.
    Remove { name: String },
}

/// One line per prompt: its name, its label, and the first line of its text.
fn list(templates: &[Template]) {
    for template in templates {
        let first = template.text.lines().next().unwrap_or_default();
        say(&format!("{}\t{}\t{first}", template.name, template.label));
    }
}

pub(crate) fn run(core: &Core, command: PromptCommand) -> Result<()> {
    let kept = match command {
        PromptCommand::List => core.templates()?,
        PromptCommand::Save { name, text, label } => {
            core.template_save(&name, &text, label.as_deref())?
        }
        PromptCommand::Move { name, by } => core.template_move(&name, by)?,
        PromptCommand::Remove { name } => core.template_remove(&name)?,
    };
    list(&kept);
    Ok(())
}
