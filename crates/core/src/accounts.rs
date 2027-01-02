//! Accounts: more than one sign-in for an agent, such as a personal and a work subscription of
//! Claude Code, chosen per repository and task.
//!
//! - **What an account is.** A row with a name, the agent it is for and a directory, never a
//!   credential: Swarmed only shapes the agent's environment, and the user signs each account
//!   in. For Claude Code the directory is its `CLAUDE_CONFIG_DIR`, under which it keeps its
//!   settings, skills, plugins, conversations and its login (on macOS a keychain entry of the
//!   directory's own). Only Claude Code has accounts for now: one for any other agent is
//!   refused, and each names its agent so that others can follow.
//! - **The main account** is Claude Code's own sign-in in `~/.claude`, which everything ran on
//!   before there were accounts. It has no row, is `None` (NULL in every column) and spelled
//!   [`MAIN_ACCOUNT`] where a name is typed, so no account may be called that. Nothing changes
//!   for anyone who adds none.
//! - **A new account's directory starts empty**: no settings, plugins, skills or MCP servers of
//!   the main account's, and Swarmed writes nothing into it. The user signs in once in a
//!   terminal, with [`Account::sign_in`], then `/login`.
//! - **Choosing one** ([`AccountChoice`], as [`crate::EnvironmentChoice`] chooses an
//!   environment). A repository may have a default account, kept in the database
//!   ([`Core::account_set_default`]); a default naming an account that is gone counts as none.
//!   A task takes the account chosen for it, or else the repository's default, when it is
//!   made, and keeps it: changing the default later leaves tasks already made alone. A session
//!   takes the account chosen for it when it is made, or else its task's, but only when that
//!   is for the session's agent, or else none. Putting it on another agent before it has begun
//!   ([`Core::session_set_agent`]) chooses it again, as a new session's there; nothing else
//!   changes it. Once begun, a session keeps its account, through rewinds too: its
//!   conversation is kept in that account's directory, where `--resume` finds it.
//! - **Who gets which.** A fork on the same agent takes its source's account, except the one a
//!   switch after a usage limit makes, on the account it chose (`switching.rs`); one on another
//!   agent is chosen as a new session is. A session taken in from outside Swarmed gets the main
//!   account, since its transcript is in `~/.claude` (`outside.rs`). Sessions another session's
//!   agent spawns, those a schedule or a watch makes, and tasks an agent starts take the
//!   default. Chats have no repository and so no default: their sessions get the main account.
//! - **How it is run** ([`crate::agent::Auth::ConfigDir`]). `Core::spec_for` turns the
//!   subscription asked for into the session's account's directory; `apply_auth` in
//!   `agent/claude.rs` still takes every inherited `CLAUDE*` and `ANTHROPIC_*` variable away,
//!   then sets `CLAUDE_CONFIG_DIR`. An API key or the inherited environment (`--auth` on the
//!   command line) is left as it was asked for, with no directory set, and the start then reads
//!   `~/.claude`'s files, as the Claude Code it starts does (`Paths::claude_dirs_started`); a
//!   conversation such a first start begins is kept there, where a later start on the account
//!   does not find it. A session whose account was removed is refused
//!   ([`Error::NoSuchAccount`]), never put on the main account, where its conversation is not.
//!   Claude Code opened on one of its screens, an interactive helper run in the session's
//!   terminal, and a Claude Code cloud session (`cloud.rs`) run on the account too: the
//!   delegating session's, else the task's, else the repository's default.
//! - **What Swarmed reads of Claude Code's files** ([`crate::paths::ClaudeDirs`]) is read from
//!   the directory of the account it is for: a session's MCP servers, skills, plugins, the
//!   copy of its usage and its browser servers from its account's, a repository's memories
//!   from its default account's. What no session asks for (the lists of every skill and
//!   server, the built-in servers' view), conversations started outside Swarmed and their
//!   transcripts, and what sessions of other agents take of Claude Code's servers through the
//!   pool stay on the main account's. A session whose account is gone is read as the main
//!   account's: it is refused before it runs on it.
//! - **Usage is kept per account** (`account_usage.rs`): each account's figures are its
//!   sessions' reports alone, a usage limit holds back only the continuations of its own
//!   sessions (`continuation.rs`), a switch after a limit skips the accounts known to be at one
//!   (`switching.rs`), and asking for the figures reads that account's copy.
//! - **What Swarmed asks Claude Code by itself** (titles, commit messages, pull request text,
//!   guides, side questions, cloud sessions) runs on the account of the session or task it is
//!   for: a title and a side question on the session's, a commit message and a pull request's
//!   text on the task's, a guide on the task's when the pull request is a task's, a cloud
//!   session on the delegating session's or else the task's. A guide with no task behind it
//!   runs on the main account. A new task is named on the account it is to be made on, and a
//!   cloud session with no task is started on the repository's default.
//! - **A repository's memory folder** (`memories.rs`) is guessed in its default account's
//!   directory, and kept only as a session on that account says it on its `/memory` screen.
//! - **Removing one** is refused while a task or a session that is not removed names it
//!   ([`Error::AccountInUse`]): their conversations are in its directory. So is it while a
//!   schedule's new task is to run on it (`schedules.rs`), which would fail at its run.
//!   Repository defaults that name it are cleared, as removing an environment clears them, and
//!   its figures as last heard and the models Claude Code offered it (`claude_models.rs`) are
//!   forgotten, so that an account added again under its name starts from what its own
//!   sessions report. The directory is left as it is.
//! - **Each has its own models** (`claude_models.rs`): what Claude Code's `/model` picker
//!   offers it, read from Claude Code when a session on it reports a new version, or when the
//!   user asks; never when it is added, before it is signed in.
//! - **Several Swarmeds on one data directory**: adding and removing each check and write in
//!   one transaction that holds the database's write lock, so that two at once cannot both pass
//!   the checks; a name another took meanwhile is refused as taken ([`Error::AccountExists`]).
//! - **Agents cannot reach it**: an account decides whose subscription pays, as `role_defaults`
//!   decides what agents cost, so `configure` has no way to add, remove or choose one, and
//!   `start_task` takes none (`configure.rs`).
//! - **Older versions.** An older Swarmed knows none of the columns, and starts an account's
//!   session on the main sign-in, where its `--resume` finds no conversation: that costs only
//!   that session, in that version.

use std::path::{Path, PathBuf};

use rusqlite::{OptionalExtension, Row, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};

use crate::agents::CLAUDE;
use crate::error::{Error, Result};
use crate::paths::{ClaudeDirs, Paths};
use crate::sessions::Session;
use crate::store::{Project, Store, Task};
use crate::{Core, paths};

/// How the main account is written where an account is named: Claude Code's own sign-in, which
/// no account may be called.
pub const MAIN_ACCOUNT: &str = "main";

/// The variable Claude Code reads its configuration directory from.
pub(crate) const CONFIG_DIR_ENV: &str = "CLAUDE_CONFIG_DIR";

/// One account: a sign-in of an agent's other than its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Account {
    /// The name it is chosen by.
    pub name: String,
    /// The agent it is for; only Claude Code for now.
    pub agent: String,
    /// The directory the agent is started with: Claude Code's `CLAUDE_CONFIG_DIR`.
    pub dir: PathBuf,
    /// What the user runs in a terminal to sign it in, followed by `/login` there.
    pub sign_in: String,
}

/// Which account something new runs on: `"default"`, `"main"` or `{"named": "work"}`.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountChoice {
    /// For a task, its repository's default account; for a session, its task's account where
    /// that is for its agent. Else the main account.
    #[default]
    Default,
    /// The main account, Claude Code's own sign-in, whatever any default says.
    Main,
    /// The account of this name, which must be there.
    Named(String),
}

impl AccountChoice {
    /// The choice that comes to `account`, as it was worked out: by its name, or the main one.
    pub(crate) fn resolved(account: Option<String>) -> Self {
        account.map_or(Self::Main, Self::Named)
    }

    /// The account's name, if one is named.
    pub(crate) fn named(&self) -> Option<&str> {
        match self {
            Self::Named(name) => Some(name),
            Self::Default | Self::Main => None,
        }
    }
}

/// The command that signs an account of Claude Code's in, with `dir` as it would be typed.
fn sign_in(dir: &Path) -> String {
    let dir = shell_word(&dir.to_string_lossy());
    format!("{CONFIG_DIR_ENV}={dir} claude")
}

/// `word` as a shell takes it as one word: as it is when nothing in it means anything to a
/// shell, else in single quotes.
fn shell_word(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-+,:@%".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        return word.to_string();
    }
    format!("'{}'", word.replace('\'', r"'\''"))
}

fn account_from_row(row: &Row<'_>) -> rusqlite::Result<Account> {
    let dir = PathBuf::from(row.get::<_, String>(2)?);
    Ok(Account {
        name: row.get(0)?,
        agent: row.get(1)?,
        sign_in: sign_in(&dir),
        dir,
    })
}

const ACCOUNT_SELECT: &str = "SELECT name, agent, dir FROM accounts";

impl Store {
    pub(crate) fn accounts(&self) -> Result<Vec<Account>> {
        let mut statement = self
            .conn
            .prepare(&format!("{ACCOUNT_SELECT} ORDER BY name"))?;
        let rows = statement.query_map([], account_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn account(&self, name: &str) -> Result<Option<Account>> {
        let sql = format!("{ACCOUNT_SELECT} WHERE name = ?1");
        let found = self.conn.query_row(&sql, params![name], account_from_row);
        Ok(found.optional()?)
    }

    /// Writes account `name` down unless its name or its directory is taken: checked and
    /// written in one transaction that holds the database's write lock, so that two Swarmeds
    /// adding at once cannot both pass the checks.
    fn account_insert(&self, name: &str, agent: &str, dir: &Path) -> Result<()> {
        let held = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        if self.account(name)?.is_some() {
            return Err(Error::AccountExists(name.to_string()));
        }
        if let Some(other) = self.accounts()?.into_iter().find(|other| other.dir == dir) {
            return Err(invalid(format!(
                "account `{}` has that directory already, and with it the same sign-in",
                other.name
            )));
        }
        let inserted = held.execute(
            "INSERT INTO accounts (name, agent, dir) VALUES (?1, ?2, ?3)",
            params![name, agent, dir.to_string_lossy()],
        );
        match inserted {
            // The name was taken after all: by a writer that went before the lock.
            Err(rusqlite::Error::SqliteFailure(failure, _))
                if failure.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                return Err(Error::AccountExists(name.to_string()));
            }
            inserted => inserted?,
        };
        held.commit()?;
        Ok(())
    }

    /// The tasks and sessions not removed that name account `name`, and the schedules whose
    /// new task does, said for the user: tasks as `repository/task`, then the sessions of other
    /// tasks by number, then the schedules by number. A schedule's new task is kept as JSON
    /// (`schedules/rows.rs`); one that is not JSON names none.
    fn account_users(&self, name: &str) -> Result<Vec<String>> {
        let tasks = "SELECT p.name || '/' || t.name FROM tasks t JOIN projects p \
                     ON p.id = t.project_id WHERE t.account = ?1 AND t.archived_at IS NULL \
                     ORDER BY p.name, t.name";
        let sessions = "SELECT 'session ' || s.id FROM sessions s JOIN tasks t \
                        ON t.id = s.task_id WHERE s.account = ?1 AND t.archived_at IS NULL \
                        AND t.account IS NOT ?1 ORDER BY s.id";
        let schedules = "SELECT 'schedule ' || id FROM schedules WHERE CASE \
                         WHEN json_valid(new_task) THEN \
                         json_extract(new_task, '$.task.account.named') END = ?1 ORDER BY id";
        let mut users = Vec::new();
        for sql in [tasks, sessions, schedules] {
            let mut statement = self.conn.prepare(sql)?;
            let rows = statement.query_map(params![name], |row| row.get::<_, String>(0))?;
            users.extend(rows.collect::<rusqlite::Result<Vec<_>>>()?);
        }
        Ok(users)
    }

    /// Takes account `name` out, and every repository default that names it, unless it is not
    /// there or something still runs on it: checked and written in one transaction that holds
    /// the database's write lock, so that what another Swarmed writes meanwhile waits for it.
    fn account_delete(&self, name: &str) -> Result<()> {
        let held = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        self.account(name)?
            .ok_or_else(|| Error::NoSuchAccount(name.to_string()))?;
        let users = self.account_users(name)?;
        if !users.is_empty() {
            return Err(Error::AccountInUse {
                account: name.to_string(),
                users: users.join(", "),
            });
        }
        held.execute("DELETE FROM accounts WHERE name = ?1", params![name])?;
        held.execute(
            "UPDATE projects SET account = NULL WHERE account = ?1",
            params![name],
        )?;
        // Its models go with it: one added again under its name reads its own.
        held.execute(
            "DELETE FROM claude_models WHERE account = ?1",
            params![name],
        )?;
        held.commit()?;
        Ok(())
    }

    /// The name a repository's default account was last given, whether or not it is still
    /// there.
    fn project_account(&self, id: i64) -> Result<Option<String>> {
        let sql = "SELECT account FROM projects WHERE id = ?1";
        let found: Option<Option<String>> = self
            .conn
            .query_row(sql, params![id], |row| row.get(0))
            .optional()?;
        Ok(found.flatten())
    }

    /// The default account of project `id`, by name, if it names one that is there; `None`
    /// for the main account.
    pub(crate) fn project_default_account(&self, id: i64) -> Result<Option<String>> {
        let Some(name) = self.project_account(id)? else {
            return Ok(None);
        };
        Ok(self.account(&name)?.map(|account| account.name))
    }

    fn project_set_account(&self, id: i64, name: Option<&str>) -> Result<()> {
        self.conn.execute(
            "UPDATE projects SET account = ?2 WHERE id = ?1",
            params![id, name],
        )?;
        Ok(())
    }

    pub(crate) fn session_set_account(&self, id: i64, name: Option<&str>) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET account = ?2 WHERE id = ?1",
            params![id, name],
        )?;
        Ok(())
    }
}

impl Core {
    /// Every account, by name. The main account is none of them.
    pub fn accounts(&self) -> Result<Vec<Account>> {
        self.store().accounts()
    }

    /// The names of `agent`'s accounts besides the main one, in their order.
    pub(crate) fn account_names(&self, agent: &str) -> Vec<String> {
        let accounts = self.accounts().unwrap_or_default().into_iter();
        let its = accounts.filter(|account| account.agent == agent);
        its.map(|account| account.name).collect()
    }

    /// Adds an account called `name` of `agent`, run with `dir`, and returns it. Nothing is
    /// written into `dir`, which need not be there yet: the user signs the account in with its
    /// [`Account::sign_in`]. Refused for a name that is not a plain one or is [`MAIN_ACCOUNT`],
    /// one taken, any agent but Claude Code, a directory that is not absolute, the main
    /// account's own, `~/.claude`, and one another account has, either of which would be the
    /// same sign-in under two names.
    pub fn account_add(&self, name: &str, agent: &str, dir: &Path) -> Result<Account> {
        paths::validate_name(name)?;
        if name.eq_ignore_ascii_case(MAIN_ACCOUNT) {
            return Err(invalid(format!(
                "`{MAIN_ACCOUNT}` is Claude Code's own sign-in, which needs no account: choose \
                 another name"
            )));
        }
        if agent != CLAUDE {
            return Err(without_accounts(agent));
        }
        if !dir.is_absolute() {
            return Err(invalid(format!(
                "an account's directory is given in full, from `/`: `{}` is not",
                dir.display()
            )));
        }
        if dir == self.paths.claude_home() {
            return Err(invalid(format!(
                "`{}` is the main account's own directory, Claude Code's own sign-in, which                  needs no account: choose another directory",
                dir.display()
            )));
        }
        let store = self.store();
        store.account_insert(name, agent, dir)?;
        store
            .account(name)?
            .ok_or_else(|| Error::NoSuchAccount(name.to_string()))
    }

    /// Removes account `name`, and takes it out of every repository's default; its directory
    /// is left as it is. Refused while a task or a session that is not removed runs on it,
    /// whose conversations are kept in its directory, and while a schedule's new task is to
    /// run on it.
    pub fn account_remove(&self, name: &str) -> Result<()> {
        self.store().account_delete(name)?;
        // An account added again under this name starts from its own sessions' reports.
        self.live.usage.forget_account(name);
        // Its list of models went with it (`claude_models.rs`).
        self.live
            .publish_apart(crate::claude_models::models_changed());
        Ok(())
    }

    /// The account new tasks of `project` run on when none is chosen, if it has one. One that
    /// was removed since, by an older Swarmed, is none.
    pub fn account_default(&self, project: &str) -> Result<Option<String>> {
        let project = self.project(project)?;
        self.project_default_account(&project)
    }

    /// Makes `name` the account new tasks of `project` run on when none is chosen; `None`
    /// leaves them on the main account. Tasks already made keep theirs. Refused for an
    /// account that is not there, and for the chats, which have no repository.
    pub fn account_set_default(&self, project: &str, name: Option<&str>) -> Result<()> {
        let project = self.project(project)?;
        project.repo()?;
        let store = self.store();
        if let Some(name) = name {
            store
                .account(name)?
                .ok_or_else(|| Error::NoSuchAccount(name.to_string()))?;
        }
        store.project_set_account(project.id, name)
    }

    /// The default account of `project`, if it names one that is there.
    fn project_default_account(&self, project: &Project) -> Result<Option<String>> {
        self.store().project_default_account(project.id)
    }

    /// The account `choice` comes to for a new task of `project`: `None` for the main account.
    /// A named one that is not there is refused.
    pub(crate) fn account_for_task(
        &self,
        project: &Project,
        choice: &AccountChoice,
    ) -> Result<Option<String>> {
        match choice {
            AccountChoice::Default => self.project_default_account(project),
            AccountChoice::Main => Ok(None),
            AccountChoice::Named(name) => {
                let account = self.store().account(name)?;
                let account = account.ok_or_else(|| Error::NoSuchAccount(name.clone()))?;
                Ok(Some(account.name))
            }
        }
    }

    /// The account `choice` comes to for a new session on `agent` in task `task_id`: `None`
    /// for the main account. By default the task's, when it is for `agent`; one the task names
    /// that is not there any more is kept for a session on Claude Code, the only agent with
    /// accounts, so that its start is refused rather than run on the main account. A named
    /// account that is not there, or is for another agent, is refused.
    pub(crate) fn account_for_session(
        &self,
        task_id: i64,
        agent: &str,
        choice: &AccountChoice,
    ) -> Result<Option<String>> {
        let store = self.store();
        match choice {
            AccountChoice::Main => Ok(None),
            AccountChoice::Default => tasks_account_for(&store, task_id, agent),
            AccountChoice::Named(name) => named_account_for(&store, name, agent).map(Some),
        }
    }

    /// The directory account `name` of `agent` runs with: `None` for the main account, or an
    /// account of another agent's. One that is not there any more is refused, so that nothing
    /// meant for it runs on the main account.
    fn account_dir(&self, name: Option<&str>, agent: &str) -> Result<Option<PathBuf>> {
        let Some(name) = name else {
            return Ok(None);
        };
        let account = self.store().account(name)?;
        let account = account.ok_or_else(|| Error::NoSuchAccount(name.to_string()))?;
        Ok((account.agent == agent).then_some(account.dir))
    }

    /// The directory the agent of `session` runs with: its account's, or `None` for the main
    /// account. Refused when its account was removed.
    pub(crate) fn session_account_dir(&self, session: &Session) -> Result<Option<PathBuf>> {
        self.account_dir(session.account.as_deref(), &session.agent)
    }

    /// The directory Claude Code is run with for what is asked of it for `task`: its account's
    /// when that is Claude Code's, or `None` for the main account. Refused when its account was
    /// removed.
    pub(crate) fn task_account_dir(&self, task: &Task) -> Result<Option<PathBuf>> {
        self.account_dir(task.account.as_deref(), CLAUDE)
    }

    /// The account `choice` comes to for a new task of `project`, if it is one of Claude
    /// Code's: what Claude Code is asked for that task by itself runs on, and what its files
    /// are read from. `None` for the main account. A named one that is not there is refused.
    pub(crate) fn claude_account_for_task(
        &self,
        project: &Project,
        choice: &AccountChoice,
    ) -> Result<Option<Account>> {
        let Some(name) = self.account_for_task(project, choice)? else {
            return Ok(None);
        };
        let account = self.store().account(&name)?;
        Ok(account.filter(|account| account.agent == CLAUDE))
    }

    /// Where Claude Code keeps its files for `session`: its account's directory for a session
    /// on Claude Code with an account, else the main account's (`ClaudeDirs`).
    pub(crate) fn claude_dirs_of(&self, session: &Session) -> ClaudeDirs {
        claude_dirs_in(&self.store(), &self.paths, session)
    }

    /// Where Claude Code keeps its files for a new task of `project`: its default account's,
    /// or the main account's.
    pub(crate) fn project_claude_dirs(&self, project: &Project) -> Result<ClaudeDirs> {
        let account = self.claude_account_for_task(project, &AccountChoice::Default)?;
        Ok(self.paths.claude_dirs(account.as_ref()))
    }

    /// The sign-in a session's agent is started with: `auth`, or for a subscription, the
    /// session's account's directory where it has one. Refused when its account was removed,
    /// whatever `auth` is: a session never goes on without its conversation.
    pub(crate) fn auth_of_session(
        &self,
        session: &Session,
        auth: crate::agent::Auth,
    ) -> Result<crate::agent::Auth> {
        use crate::agent::Auth;
        let dir = self.session_account_dir(session)?;
        Ok(match (auth, dir) {
            (Auth::Subscription, Some(dir)) => Auth::ConfigDir(dir),
            (auth, _) => auth,
        })
    }
}

/// Where Claude Code keeps its files for `session`, read with `store` held: its account's for a
/// session on Claude Code with one, else the main account's. An account that is gone is read
/// as the main one: its session is refused before it runs (`Core::auth_of_session`).
pub(crate) fn claude_dirs_in(store: &Store, paths: &Paths, session: &Session) -> ClaudeDirs {
    let name = session
        .account
        .as_deref()
        .filter(|_| session.agent == CLAUDE);
    let account = name.and_then(|name| store.account(name).ok().flatten());
    paths.claude_dirs(account.as_ref())
}

/// The account of task `task_id` for a session on `agent`: its name when the task has one and
/// it is for `agent`. One that is not there any more is taken to be Claude Code's, the only
/// agent with accounts.
fn tasks_account_for(store: &Store, task_id: i64, agent: &str) -> Result<Option<String>> {
    let task = store.task_by_id(task_id)?;
    let Some(name) = task.and_then(|task| task.account) else {
        return Ok(None);
    };
    let account = store.account(&name)?;
    let for_agent = account.map_or(agent == CLAUDE, |account| account.agent == agent);
    Ok(for_agent.then_some(name))
}

/// Account `name`, by its name, for a session on `agent`: refused when it is not there, or is
/// for another agent.
fn named_account_for(store: &Store, name: &str, agent: &str) -> Result<String> {
    let account = store.account(name)?;
    let account = account.ok_or_else(|| Error::NoSuchAccount(name.to_string()))?;
    if account.agent != agent {
        return Err(invalid(format!(
            "account `{name}` is for `{}`, and this session runs on `{agent}`",
            account.agent
        )));
    }
    Ok(account.name)
}

/// What is said to whoever names an account for `agent`, which has none.
pub(crate) fn without_accounts(agent: &str) -> Error {
    invalid(format!(
        "accounts are for Claude Code only for now, not for `{agent}`"
    ))
}

fn invalid(why: String) -> Error {
    Error::AccountInvalid(why)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sign_in_command_takes_the_directory_as_one_word() {
        assert_eq!(
            sign_in(Path::new("/Users/me/.claude-work")),
            "CLAUDE_CONFIG_DIR=/Users/me/.claude-work claude"
        );
        assert_eq!(
            sign_in(Path::new("/Users/me/Claude Work/it's")),
            r"CLAUDE_CONFIG_DIR='/Users/me/Claude Work/it'\''s' claude"
        );
        assert_eq!(shell_word("a$b"), "'a$b'");
    }

    #[test]
    fn a_choice_is_written_as_an_environment_choice_is() {
        let named = AccountChoice::Named("work".to_string());
        let written = serde_json::to_value(&named).expect("writes");
        assert_eq!(written, serde_json::json!({"named": "work"}));
        let main: AccountChoice = serde_json::from_str("\"main\"").expect("reads");
        assert_eq!(main, AccountChoice::Main);
        assert_eq!(AccountChoice::resolved(None), AccountChoice::Main);
        assert_eq!(named.named(), Some("work"));
        assert_eq!(AccountChoice::Default.named(), None);
    }
}
