//! `swarmed group`: groups of repositories already added, for one piece of work across them.
//!
//! The core keeps the groups (`groups.rs` there) and decides what it refuses: a group names at
//! least two repositories, each once, and has no repository of its own. Removing one removes
//! its tasks as removing a repository does; the repositories and their own tasks stay.

use anyhow::Result;
use clap::Subcommand;
use swarmed_core::{Core, Group};

use crate::{hook_line, say};

#[derive(Debug, Subcommand)]
pub(crate) enum GroupCommand {
    /// Add a group of repositories already added, by their names, in the order given: at
    /// least two, each once. Nothing is written into the repositories.
    Add {
        /// The group's name, which no repository or other group may have.
        name: String,
        /// The repositories it names, in order.
        #[arg(required = true)]
        repositories: Vec<String>,
    },
    /// List the groups, one line each: the name, then its repositories in order.
    List,
    /// Take a group out of Swarmed: its tasks go as a repository's do, keeping their branches;
    /// the repositories and their own tasks stay.
    Rm {
        name: String,
        /// Also remove tasks that hold uncommitted or unpushed work.
        #[arg(long)]
        force: bool,
    },
}

/// Runs a `swarmed group` command.
pub(crate) async fn run(core: &Core, command: GroupCommand) -> Result<()> {
    match command {
        GroupCommand::Add { name, repositories } => {
            let group = core.group_add(&name, &repositories)?;
            say(&format!(
                "added group `{}` of {}",
                group.name,
                repositories.join(", ")
            ));
        }
        GroupCommand::List => {
            for group in core.groups()? {
                say(&listed(&group));
            }
        }
        GroupCommand::Rm { name, force } => {
            for note in core.group_remove(&name, force, &hook_line).await? {
                say(&note);
            }
            say(&format!("removed group `{name}`"));
        }
    }
    Ok(())
}

/// A group's line in `swarmed group list`: its name, then its repositories, tab-separated.
fn listed(group: &Group) -> String {
    let mut fields = vec![group.project.name.as_str()];
    fields.extend(group.members.iter().map(String::as_str));
    fields.join("\t")
}
