//! The `account` commands: sign-ins of Claude Code's other than your own, chosen per
//! repository, task and session.
//!
//! An account is a name and a directory Claude Code is started with (`CLAUDE_CONFIG_DIR`),
//! never a credential: the user signs it in once in a terminal. `main` is Claude Code's own
//! sign-in, which needs no account, and stands for it wherever an account is named.

use std::path::{Path, PathBuf};

use anyhow::Result;
use clap::Subcommand;
use swarmed_core::{Account, AccountChoice, CLAUDE, Core, MAIN_ACCOUNT};

use crate::say;

#[derive(Debug, Subcommand)]
pub(crate) enum AccountCommand {
    /// List the accounts, one line each: name, agent and directory.
    List,
    /// Add an account: a sign-in of Claude Code's of its own, kept in DIR. Nothing is written
    /// there: sign it in once in a terminal with the command this prints, then `/login`.
    Add {
        /// What it is chosen by: lower-case letters, digits and dashes; not `main`.
        name: String,
        /// The directory Claude Code keeps the account's sign-in, settings and conversations
        /// in, its `CLAUDE_CONFIG_DIR`, such as `~/.claude-work`. It need not be there yet.
        #[arg(long)]
        dir: PathBuf,
        /// The agent it is for; only Claude Code has accounts for now.
        #[arg(long, default_value = CLAUDE)]
        agent: String,
    },
    /// Remove an account. Refused while a task or a session that is not removed runs on it, and
    /// while a Send later schedule's new task is to run on it; repositories whose default it is
    /// go back to the main account. Its directory stays.
    Remove { name: String },
    /// Show the account new tasks of PROJECT run on when none is chosen, or set it: an
    /// account's name, or `main` for Claude Code's own sign-in. Tasks already made keep theirs.
    Default {
        project: String,
        /// The account, or `main`.
        account: Option<String>,
    },
}

/// The account a flag names: `main` for Claude Code's own sign-in, any other word an account's
/// name, and no flag the default (the repository's, or the task's for a session).
pub(crate) fn account_choice(flag: Option<String>) -> AccountChoice {
    match flag {
        None => AccountChoice::Default,
        Some(name) if name == MAIN_ACCOUNT => AccountChoice::Main,
        Some(name) => AccountChoice::Named(name),
    }
}

/// The account a word names, `None` for `main`.
pub(crate) fn account_named(word: &str) -> Option<&str> {
    (word != MAIN_ACCOUNT).then_some(word)
}

/// How an account is written where one is named: its name, or `main`.
pub(crate) fn account_word(account: Option<&str>) -> &str {
    account.unwrap_or(MAIN_ACCOUNT)
}

/// The directory `--dir` names, in full. One given from here is taken from here, as the core
/// keeps it whole; one that starts with `~` is refused, as the core refuses one that is not
/// whole: a shell that left it as it is, quoted, would have it taken for a folder called `~`.
fn dir_given(dir: &Path) -> Result<PathBuf> {
    if dir.to_string_lossy().starts_with('~') {
        anyhow::bail!(
            "an account's directory is given in full, from `/`: `{}` is not",
            dir.display()
        );
    }
    Ok(std::path::absolute(dir)?)
}

/// One line for an account: its name, its agent and its directory.
fn line(account: &Account) -> String {
    format!(
        "{}\t{}\t{}",
        account.name,
        account.agent,
        account.dir.display()
    )
}

/// What is said of an account just added: where it is, and how to sign it in.
fn added(account: &Account) -> String {
    format!(
        "added account `{}` for {} at {}\n\
         Its directory starts empty: none of your settings, plugins, skills or MCP servers, and \
         Swarmed writes nothing into it. Sign it in once in a terminal, then type /login there:\n\
         \x20 {}",
        account.name,
        account.agent,
        account.dir.display(),
        account.sign_in
    )
}

pub(crate) fn run(core: &Core, command: AccountCommand) -> Result<()> {
    match command {
        AccountCommand::List => core
            .accounts()?
            .iter()
            .for_each(|account| say(&line(account))),
        AccountCommand::Add { name, dir, agent } => {
            say(&added(&core.account_add(
                &name,
                &agent,
                &dir_given(&dir)?,
            )?));
        }
        AccountCommand::Remove { name } => {
            core.account_remove(&name)?;
            say(&format!(
                "removed account `{name}`; its directory is left as it is"
            ));
        }
        AccountCommand::Default { project, account } => {
            if let Some(account) = &account {
                core.account_set_default(&project, account_named(account))?;
            }
            let default = core.account_default(&project)?;
            say(account_word(default.as_deref()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_directory_is_taken_from_here_but_one_from_home_is_refused() {
        let refused = dir_given(Path::new("~/.claude-work")).expect_err("refused");
        assert_eq!(
            refused.to_string(),
            "an account's directory is given in full, from `/`: `~/.claude-work` is not"
        );
        assert!(dir_given(Path::new("~")).is_err());
        let whole = Path::new("/Users/me/.claude-work");
        assert_eq!(dir_given(whole).expect("taken"), whole);
        let here = std::env::current_dir().expect("a folder");
        let relative = dir_given(Path::new("claude-work")).expect("taken");
        assert_eq!(relative, here.join("claude-work"));
    }

    #[test]
    fn main_is_claude_codes_own_sign_in_and_no_flag_the_default() {
        assert_eq!(account_choice(None), AccountChoice::Default);
        assert_eq!(account_choice(Some("main".into())), AccountChoice::Main);
        assert_eq!(
            account_choice(Some("work".into())),
            AccountChoice::Named("work".into())
        );
        assert_eq!(account_named("main"), None);
        assert_eq!(account_named("work"), Some("work"));
        assert_eq!(account_word(None), "main");
        assert_eq!(account_word(Some("work")), "work");
    }

    #[test]
    fn an_account_is_listed_on_one_line_and_added_with_how_to_sign_it_in() {
        let account = Account {
            name: "work".into(),
            agent: CLAUDE.into(),
            dir: Path::new("/Users/me/.claude-work").to_path_buf(),
            sign_in: "CLAUDE_CONFIG_DIR=/Users/me/.claude-work claude".into(),
        };
        assert_eq!(line(&account), "work\tclaude\t/Users/me/.claude-work");
        let said = added(&account);
        assert!(said.starts_with("added account `work` for claude at /Users/me/.claude-work\n"));
        assert!(said.contains("starts empty"), "{said}");
        assert!(
            said.ends_with("\n  CLAUDE_CONFIG_DIR=/Users/me/.claude-work claude"),
            "{said}"
        );
    }
}
