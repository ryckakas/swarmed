//! Claude Code's models, kept per account: what each account's `/model` picker offers, read
//! from Claude Code itself (`agent/claude/models.rs`, through [`AgentBackend::models`]), so that
//! every model it offers can be chosen, pinned versions such as `claude-fable-5-1` among them, and
//! an organisation's `availableModels` is followed.
//!
//! - **Kept per account** in the `claude_models` table (`store.rs`): the list as JSON
//!   ([`ModelList`]), the Claude Code version that gave it, and when; `''` is the main account.
//!   Nothing of Claude Code's answer but the models and the version reaches the store.
//! - **Until a list is had**, or when asking fails, the four aliases are offered, as before
//!   there were lists (`agents::claude_fallback`). A failure keeps what was kept before.
//! - **Read again** when the user asks (Settings, `swarmed agent models claude`,
//!   [`Core::claude_models_refresh`]), and by itself when a session on a subscription sign-in
//!   reports a Claude Code version other than the one its account's list was read with, or
//!   none was read yet ([`heard`]): in the background, at most once per account and version in
//!   a process, and one at a time per account ([`Asked`]), so that a failure is not tried again
//!   until the next launch. A session on an API key or the inherited environment asks nothing:
//!   what it is offered is not an account's. A new account is not asked when it is added, since
//!   it is signed in only after that (`accounts.rs`): its first session asks instead. Once a day,
//!   and when Claude Code's program changed, every account's are read too (`agent_upkeep.rs`).
//!   With `Settings::agent_updates` off, none of this happens by itself, but for an account whose
//!   models were never read: without them nothing newer than the aliases could be chosen.
//! - **A change is told** with `ConfigChanged { kind: "models" }` on session id 0, so that front
//!   ends read the agents again: when a list read differs from the one kept, and when an
//!   account, and with it its list, is removed (`accounts.rs`). A list another Swarmed on the
//!   same data stored or forgot, such as `swarmed agent models claude` in a terminal, is told
//!   the same way once this one notices it (`elsewhere.rs`).
//! - **Who reads them** ([`Core::models_offered`]), each for the account the session runs on:
//!   the models an agent asks for a session it starts (`peers.rs`), a role's default model
//!   (`roles.rs`), the `/model` and `/effort` questions (`commands.rs`); the role defaults
//!   saved are checked against every account's ([`Core::every_model_offered`], `tasks.rs`).
//!   The agents' list (`Core::agents`) carries the main account's and every named one's.
//! - **Older versions** read past the table and offer the four aliases.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use rusqlite::{OptionalExtension, params};

use crate::account_usage::seconds_now;
use crate::agent::{AgentBackend, AgentEvent, Auth, ModelsOffered};
use crate::agents::{AgentInfo, CLAUDE, ModelList, claude_fallback};
use crate::error::{Error, Result};
use crate::sessions::Live;
use crate::settings::Settings;
use crate::store::Store;
use crate::{Core, lock};

/// What the main account's list is kept under: no name.
const MAIN: &str = "";

/// The kind of [`AgentEvent::ConfigChanged`] that says the models changed.
pub(crate) const MODELS_CHANGED: &str = "models";

/// What `account`'s list is kept under: its name, or [`MAIN`] for the main account.
fn key(account: Option<&str>) -> &str {
    account.unwrap_or(MAIN)
}

/// A list as it is kept, with the Claude Code that gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Kept {
    /// The models.
    pub(crate) list: ModelList,
    /// The version of Claude Code that listed them, if it was known.
    pub(crate) version: Option<String>,
}

impl Store {
    /// The list kept for `account`, the main account for `None`, if one was read. One that
    /// cannot be read, as a newer Swarmed may have written it, is none.
    pub(crate) fn claude_models(&self, account: Option<&str>) -> Result<Option<Kept>> {
        let sql = "SELECT models, version FROM claude_models WHERE account = ?1";
        let row: Option<(String, Option<String>)> = self
            .conn
            .query_row(sql, params![key(account)], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()?;
        Ok(row.and_then(|(models, version)| {
            let list = serde_json::from_str(&models).ok()?;
            Some(Kept { list, version })
        }))
    }

    /// Keeps `offered` as `account`'s list, unless it names an account that is gone, and says
    /// whether the models differ from those kept before.
    fn claude_models_keep(&self, account: Option<&str>, offered: &ModelsOffered) -> Result<bool> {
        if let Some(name) = account
            && self.account(name)?.is_none()
        {
            return Ok(false);
        }
        let before = self.claude_models(account)?.map(|kept| kept.list);
        let models = serde_json::to_string(&offered.list)?;
        self.conn.execute(
            "INSERT INTO claude_models (account, version, models, read_at) \
             VALUES (?1, ?2, ?3, ?4) ON CONFLICT (account) DO UPDATE SET \
             version = excluded.version, models = excluded.models, read_at = excluded.read_at",
            params![key(account), offered.version, models, seconds_now()],
        )?;
        Ok(before.as_ref() != Some(&offered.list))
    }
}

/// The list kept for `account`, or the four aliases until one is.
fn claude_list(store: &Store, account: Option<&str>) -> ModelList {
    let kept = store.claude_models(account).ok().flatten();
    kept.map_or_else(claude_fallback, |kept| kept.list)
}

/// The names of Claude Code's accounts.
fn claude_accounts(store: &Store) -> Vec<String> {
    let accounts = store.accounts().unwrap_or_default();
    let claude = accounts
        .into_iter()
        .filter(|account| account.agent == CLAUDE);
    claude.map(|account| account.name).collect()
}

/// Keeps `offered` as `account`'s list and, if its models changed, tells front ends.
fn keep_and_tell(
    store: &Mutex<Store>,
    live: &Live,
    account: Option<&str>,
    offered: &ModelsOffered,
) -> Result<()> {
    let changed = lock(store).claude_models_keep(account, offered)?;
    if changed {
        live.publish_apart(models_changed());
    }
    Ok(())
}

/// What tells front ends that the models changed.
pub(crate) fn models_changed() -> AgentEvent {
    AgentEvent::ConfigChanged {
        kind: MODELS_CHANGED.to_string(),
    }
}

impl Core {
    /// Reads again which models Claude Code offers `account`, the main account for `None`,
    /// keeps them and returns them. Claude Code is started briefly on the account and asked,
    /// without calling a model. Refused for an account that is not there; if Claude Code
    /// cannot be asked, or does not answer, the list kept before stays, and the refusal says
    /// why ([`Error::ModelsUnread`]).
    pub async fn claude_models_refresh(&self, account: Option<&str>) -> Result<ModelList> {
        let list = self.claude_models_read(account).await?;
        self.upkeep_read_by_hand(CLAUDE)?;
        Ok(list)
    }

    /// What [`Core::claude_models_refresh`] does, asked for by hand or not (`agent_upkeep.rs`).
    pub(crate) async fn claude_models_read(&self, account: Option<&str>) -> Result<ModelList> {
        let dir = self.claude_account_dir(account)?;
        // Out of the agents' lock before it is asked, which takes a while.
        let backend = self.agents_now().backend(CLAUDE)?;
        let asking = backend
            .models(dir)
            .ok_or_else(|| Error::ModelsUnread("nothing here can ask Claude Code".to_string()))?;
        let offered = asking.await.map_err(Error::ModelsUnread)?;
        keep_and_tell(&self.store, &self.live, account, &offered)?;
        Ok(offered.list)
    }

    /// The names of Claude Code's accounts besides the main one.
    pub(crate) fn claude_account_names(&self) -> Vec<String> {
        claude_accounts(&self.store())
    }

    /// The directory of Claude Code's account `account`, `None` for the main account; refused
    /// for one that is not there or is another agent's.
    fn claude_account_dir(&self, account: Option<&str>) -> Result<Option<PathBuf>> {
        let Some(name) = account else {
            return Ok(None);
        };
        let found = self.store().account(name)?;
        let found = found.ok_or_else(|| Error::NoSuchAccount(name.to_string()))?;
        if found.agent != CLAUDE {
            return Err(Error::AccountInvalid(format!(
                "account `{name}` is for `{}`, not Claude Code",
                found.agent
            )));
        }
        Ok(Some(found.dir))
    }

    /// The models agent `agent` offers a session on `account`, the main account for `None`:
    /// for Claude Code the account's list as last read, or the four aliases until one is;
    /// for any other agent its own, whatever the account.
    #[must_use]
    pub fn models_offered(&self, agent: &str, account: Option<&str>) -> ModelList {
        if agent != CLAUDE {
            let models = self.agents_now().models(agent).to_vec();
            return ModelList {
                default: None,
                models,
            };
        }
        claude_list(&self.store(), account)
    }

    /// Every model some agent offers on some account, each once by its value: Claude Code's
    /// on the main account, then on each named one, then the other agents', in their order.
    pub(crate) fn every_model_offered(&self) -> Vec<String> {
        let infos = self.agents_now().infos();
        let others = infos.into_iter().filter(|info| info.id != CLAUDE);
        let mut lists: Vec<ModelList> = {
            let store = self.store();
            let named = claude_accounts(&store);
            let mut lists = vec![claude_list(&store, None)];
            lists.extend(named.iter().map(|name| claude_list(&store, Some(name))));
            lists
        };
        lists.extend(others.map(|info| ModelList {
            default: None,
            models: info.models,
        }));
        let mut seen = HashSet::new();
        let values = lists.into_iter().flat_map(|list| list.models);
        values
            .map(|model| model.value)
            .filter(|value| seen.insert(value.clone()))
            .collect()
    }

    /// Fills in Claude Code's models in `info` as they are kept: the main account's, with its
    /// default entry, and every named account's.
    pub(crate) fn with_claude_models(&self, info: &mut AgentInfo) {
        let store = self.store();
        let main = claude_list(&store, None);
        info.models = main.models;
        info.model_default = main.default;
        let named = claude_accounts(&store).into_iter();
        let lists = named.map(|name| {
            let list = claude_list(&store, Some(&name));
            (name, list)
        });
        info.account_models = lists.collect();
    }

    /// What the run of a session on `agent` and `account`, signed in as `auth`, needs to have
    /// its account's models read again when it reports a new Claude Code ([`heard`]): only for
    /// a session on Claude Code on a subscription sign-in, the main one or an account's. Its own
    /// `backend` is asked.
    pub(crate) fn reread_for(
        &self,
        (agent, account): (String, Option<String>),
        backend: &Arc<dyn AgentBackend>,
        auth: &Auth,
    ) -> Option<Reread> {
        if agent != CLAUDE {
            return None;
        }
        let dir = match auth {
            Auth::Subscription => None,
            Auth::ConfigDir(dir) => Some(dir.clone()),
            Auth::ApiKey(_) | Auth::Inherit => return None,
        };
        // An account's sign-in is its directory's: without one, the session is on the main.
        let account = dir.as_ref().and(account);
        Some(Reread {
            backend: Arc::clone(backend),
            account,
            dir,
            settings: self.paths.settings(),
        })
    }
}

/// What a session's run needs to have its account's models read again ([`heard`]).
#[derive(Debug, Clone)]
pub(crate) struct Reread {
    /// The Claude Code the session runs on, which is asked.
    backend: Arc<dyn AgentBackend>,
    /// The account, by name; `None` for the main account.
    account: Option<String>,
    /// Its directory, which Claude Code is started with.
    dir: Option<PathBuf>,
    /// The file with the user's settings, which say whether models are read again by themselves.
    settings: PathBuf,
}

impl Reread {
    /// Whether models that were read once are read again without being asked for.
    fn by_itself(&self) -> bool {
        Settings::load(&self.settings).is_ok_and(|settings| settings.agent_updates)
    }
}

/// Has the models of `reread`'s account read again, in the background, if `event` is the start
/// of a Claude Code whose version is not the one they were read with, or none were read yet:
/// once per account and version in this process, one at a time per account ([`Asked`]). While
/// `Settings::agent_updates` is off, only if none were read yet.
/// Nothing for any other event, or without `reread`. Must be called within a tokio runtime.
pub(crate) fn heard(
    reread: Option<&Reread>,
    event: &AgentEvent,
    store: &Arc<Mutex<Store>>,
    live: &Arc<Live>,
) {
    let Some(reread) = reread else {
        return;
    };
    let AgentEvent::Init {
        agent_version: Some(version),
        ..
    } = event
    else {
        return;
    };
    let account = reread.account.as_deref();
    let kept = lock(store).claude_models(account).ok().flatten();
    let same = |kept: &Kept| kept.version.as_deref() == Some(version.as_str());
    if kept.is_some_and(|kept| same(&kept) || !reread.by_itself()) {
        return;
    }
    if !live.claude_models.claim(key(account), version) {
        return;
    }
    let reading = read_again(reread.clone(), Arc::clone(store), Arc::clone(live));
    drop(tokio::spawn(reading));
}

/// Asks Claude Code for the models of `reread`'s account and keeps them, if it answers; then
/// lets another ask for that account.
async fn read_again(reread: Reread, store: Arc<Mutex<Store>>, live: Arc<Live>) {
    let account = reread.account.as_deref();
    let asked = match reread.backend.models(reread.dir.clone()) {
        Some(asking) => asking.await.ok(),
        None => None,
    };
    if let Some(offered) = asked {
        keep_and_tell(&store, &live, account, &offered).ok();
    }
    live.claude_models.done(key(account));
}

/// Which accounts' models this process has read again by itself ([`heard`]), and which it is
/// reading now.
#[derive(Debug, Default)]
pub(crate) struct Asked {
    /// Each account, by its key, with the Claude Code version it was asked for: never asked
    /// again for that version in this process, even if asking failed.
    tried: Mutex<HashSet<(String, String)>>,
    /// The accounts being asked now. Taken before `tried`, never after.
    asking: Mutex<HashSet<String>>,
}

impl Asked {
    /// Whether `account` is to be asked now for `version`, which then counts as asked: not
    /// while it is being asked, nor once it was for that version.
    fn claim(&self, account: &str, version: &str) -> bool {
        let mut asking = lock(&self.asking);
        if asking.contains(account) {
            return false;
        }
        let first = lock(&self.tried).insert((account.to_string(), version.to_string()));
        if first {
            asking.insert(account.to_string());
        }
        first
    }

    /// Says that asking for `account` is over.
    fn done(&self, account: &str) {
        lock(&self.asking).remove(account);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_is_asked_once_per_version_and_one_at_a_time() {
        let asked = Asked::default();
        assert!(asked.claim("work", "2.1.348"));
        // While it is being asked, not again, whatever the version.
        assert!(!asked.claim("work", "2.1.349"));
        assert!(asked.claim(MAIN, "2.1.348"));
        asked.done("work");
        // Never again for a version it was asked for, even if that failed.
        assert!(!asked.claim("work", "2.1.348"));
        assert!(asked.claim("work", "2.1.349"));
    }
}
