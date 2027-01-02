//! Where the models offered for an agent come from: one [`ModelSource`] per agent, named in its
//! entry in `KNOWN` (`agent_setup.rs`), which says how they are read, kept and listed. Whoever
//! needs an agent's models asks that, and never which agent it is.
//!
//! - **[`PerAccount`](crate::claude_models::PerAccount):** the agent lists them itself, for each of
//!   its accounts, and each list is kept in the database. So for Claude Code.
//! - **[`ToldByAgent`]:** the agent is asked, and `agents.toml` lists what it said.
//! - **[`Picked`]:** the user picks from what OpenRouter lists, and the agent is never asked.
//! - **[`ByHand`]:** the user wrote them into `agents.toml`, for an agent Swarmed does not know.
//!
//! Only an agent with an entry has a setup to show and can be asked, so what goes with that is a
//! trait of its own, [`KnownSource`], which the last of them is not.
//!
//! **Read by hand and by itself are two ways.** By hand ([`Core::models_refresh`]) somebody is
//! there to see what becomes of it, and the agent's whole entry in `agents.toml` is written as
//! Swarmed sets it up, its command and arguments too. By itself (`agent_upkeep/reading.rs`) the
//! agent is started as its entry says, and nothing of that is written but `models`.
//!
//! **No source is asked under a lock.** Each takes the agents there are or the store for itself,
//! and may be asking a program for most of a minute. So whoever holds either lets go of it first.

use std::collections::HashSet;
use std::path::PathBuf;
use std::pin::Pin;

use crate::Core;
use crate::accounts::without_accounts;
use crate::agent_models;
use crate::agent_setup::{
    KNOWN, Known, Runs, find_program, known, models_listed, put_first, read_config,
};
use crate::agent_upkeep::Unfinished;
use crate::agents::{AgentInfo, ModelList, picks_first};
use crate::config::edit;
use crate::error::{Error, Result};
use crate::whole_file;

/// Models being read: once it is done they are kept, and listed from then on. Or why they could
/// not be read.
pub(crate) type Reading<'a, E> =
    Pin<Box<dyn Future<Output = std::result::Result<(), E>> + Send + 'a>>;

/// Where the models offered for an agent come from, as asked of any agent there is. What a method
/// does by itself holds for most: one list for the agent, in its entry in `agents.toml`.
pub(crate) trait ModelSource: Sync {
    /// Whether each of the agent's accounts has a list of its own.
    fn per_account(&self) -> bool {
        false
    }

    /// Whether a model that only a session of the agent lists has them read again
    /// (`agent_upkeep/reading.rs`).
    fn heard_from_sessions(&self) -> bool {
        false
    }

    /// The models `agent` offers a session on `account`, the main account for `None`, as they were
    /// last read.
    fn offered(&self, core: &Core, agent: &str, _account: Option<&str>) -> ModelList {
        let models = core.agents_now().models(agent).to_vec();
        ModelList {
            default: None,
            models,
        }
    }
}

/// The source of an agent in `KNOWN`, which Swarmed sets up, and so can show, start with models of
/// its choice, and ask.
pub(crate) trait KnownSource: ModelSource {
    /// What a front end is told, to show the right way of choosing (`AgentSetup::model_source`).
    fn told(&self) -> &'static str;

    /// The models to offer before anything is known or chosen.
    fn starting(&self) -> Vec<String> {
        vec![]
    }

    /// Whether a session that leaves the model open is started on the first one listed
    /// (`defaults_to_first_listed`, which is the one to ask).
    fn first_is_default(&self) -> bool {
        false
    }

    /// Reads them because the user asked for it, `account`'s where each has its own.
    fn read_by_hand<'a>(
        &self,
        core: &'a Core,
        agent: &'static Known,
        account: Option<&'a str>,
    ) -> Reading<'a, Error>;

    /// Reads them without being asked to, every account's, by what `runs` starts. `None` where that
    /// never happens.
    fn read_by_itself<'a>(
        &self,
        _core: &'a Core,
        _agent: &'static Known,
        _runs: &'a Runs,
    ) -> Option<Reading<'a, Unfinished>> {
        None
    }
}

/// Where the models of agent `id` come from: [`ByHand`] for one the user set up by hand.
pub(crate) fn models_of(id: &str) -> &'static dyn ModelSource {
    let known = KNOWN.iter().find(|agent| agent.id == id);
    known.map_or(&ByHand, |agent| agent.models)
}

/// The agent says which models it offers, and is asked.
pub(crate) struct ToldByAgent;

impl ModelSource for ToldByAgent {
    fn heard_from_sessions(&self) -> bool {
        true
    }
}

impl KnownSource for ToldByAgent {
    fn told(&self) -> &'static str {
        "agent"
    }

    fn read_by_hand<'a>(
        &self,
        core: &'a Core,
        agent: &'static Known,
        _account: Option<&'a str>,
    ) -> Reading<'a, Error> {
        Box::pin(core.models_asked(agent))
    }

    fn read_by_itself<'a>(
        &self,
        core: &'a Core,
        agent: &'static Known,
        runs: &'a Runs,
    ) -> Option<Reading<'a, Unfinished>> {
        Some(Box::pin(core.models_reread(agent, runs)))
    }
}

/// The user picks from what OpenRouter lists, starting with these.
pub(crate) struct Picked(pub(crate) &'static [&'static str]);

impl ModelSource for Picked {}

impl KnownSource for Picked {
    fn told(&self) -> &'static str {
        "openrouter"
    }

    fn starting(&self) -> Vec<String> {
        self.0.iter().map(ToString::to_string).collect()
    }

    fn first_is_default(&self) -> bool {
        true
    }

    /// Asks nobody, and sets the agent up again with the models it has.
    fn read_by_hand<'a>(
        &self,
        core: &'a Core,
        agent: &'static Known,
        _account: Option<&'a str>,
    ) -> Reading<'a, Error> {
        Box::pin(async move {
            core.program_of(agent)?;
            core.agent_configure(agent.id, None).map(drop)
        })
    }
}

/// The user lists them in `agents.toml`, for an agent Swarmed does not know. It has no entry in
/// `KNOWN`, and so is no [`KnownSource`].
pub(crate) struct ByHand;

impl ModelSource for ByHand {}

impl Core {
    /// Reads again which models `agent` offers, `account`'s where each account has its own, the
    /// main account's for `None`, and returns what is offered from now on.
    ///
    /// Claude Code is started briefly on the account and asked, without calling a model; if it
    /// cannot be asked, or does not answer, the list kept before stays, and the refusal says why
    /// ([`Error::ModelsUnread`]). An agent that knows its own models is asked with what a session
    /// on it is started with: its own variables and the stored API keys (`key_env`), one of which
    /// may be how the user signed in to it. Its models are then offered in its order, but for the
    /// default the user chose, which stays first while it is offered. One whose models the user
    /// picks keeps them.
    ///
    /// Refused for an agent that cannot be set up from here, for an account of an agent that has
    /// none, and for an account that is not there or is another agent's.
    pub async fn models_refresh(&self, agent: &str, account: Option<&str>) -> Result<ModelList> {
        let agent = known(agent)?;
        if account.is_some() && !agent.models.per_account() {
            return Err(without_accounts(agent.id));
        }
        agent.models.read_by_hand(self, agent, account).await?;
        self.upkeep_read_by_hand(agent.id)?;
        Ok(self.models_offered(agent.id, account))
    }

    /// Whether each account of `agent` is offered models of its own.
    #[must_use]
    pub fn models_per_account(&self, agent: &str) -> bool {
        models_of(agent).per_account()
    }

    /// The models agent `agent` offers a session on `account`, the main account for `None`:
    /// for Claude Code the account's list as last read, or the four aliases until one is;
    /// for any other agent its own, whatever the account.
    #[must_use]
    pub fn models_offered(&self, agent: &str, account: Option<&str>) -> ModelList {
        models_of(agent).offered(self, agent, account)
    }

    /// Every model some agent offers on some account, each once by its value: Claude Code's
    /// on the main account, then on each named one, then the other agents', in their order.
    pub(crate) fn every_model_offered(&self) -> Vec<String> {
        let infos = self.agents_now().infos();
        let lists = infos.iter().flat_map(|info| {
            let (main, named) = self.models_by_account(&info.id);
            std::iter::once(main).chain(named.into_iter().map(|(_, list)| list))
        });
        let mut seen = HashSet::new();
        lists
            .flat_map(|list| list.models)
            .map(|model| model.value)
            .filter(|value| seen.insert(value.clone()))
            .collect()
    }

    /// `info` with the models its agent offers now: the main account's, with its default entry, and
    /// every named account's.
    pub(crate) fn with_models(&self, info: AgentInfo) -> AgentInfo {
        let (main, named) = self.models_by_account(&info.id);
        AgentInfo {
            models: main.models,
            model_default: main.default,
            account_models: named.into_iter().collect(),
            ..info
        }
    }

    /// The models `agent` offers on the main account, then on each account with a list of its own,
    /// by its name.
    fn models_by_account(&self, agent: &str) -> (ModelList, Vec<(String, ModelList)>) {
        let named = self.accounts_with_models(agent).into_iter();
        let named = named.map(|name| {
            let list = self.models_offered(agent, Some(&name));
            (name, list)
        });
        let named = named.collect();
        (self.models_offered(agent, None), named)
    }

    /// The accounts of `agent` that have a list of their own, besides the main one: none where all
    /// share one.
    pub(crate) fn accounts_with_models(&self, agent: &str) -> Vec<String> {
        if models_of(agent).per_account() {
            self.account_names(agent)
        } else {
            vec![]
        }
    }

    /// Asks `agent` which models it offers, started as Swarmed sets it up, and writes its entry
    /// with them.
    async fn models_asked(&self, agent: &'static Known) -> Result<()> {
        let runs = Runs::set_up(agent, self.program_of(agent)?);
        let models = self.models_said(&runs).await?;
        let models = models.map_err(|reason| Error::Install {
            agent: agent.name.to_string(),
            reason: format!("its models could not be read: {reason}"),
        })?;
        let config = read_config(&self.paths.agents_config())?;
        let models = self.default_kept(agent, &config, models);
        self.agent_configure(agent.id, Some(models)).map(drop)
    }

    /// Asks `agent` which models it offers, started as its sessions are (`runs`), and offers those
    /// from now on. Unlike [`Core::models_asked`], whose user is there to see it, it writes nothing
    /// in `agents.toml` but the entry's `models`, and that only if they changed: a command,
    /// arguments and comments of the user's own stay.
    async fn models_reread(
        &self,
        agent: &'static Known,
        runs: &Runs,
    ) -> std::result::Result<(), Unfinished> {
        let models = self.models_said(runs).await?;
        let models = models.map_err(Unfinished::Failed)?;
        Ok(self.models_rewritten(agent, models)?)
    }

    /// Writes `models`, as `agent` offers them, into its entry in `agents.toml`, if they changed.
    fn models_rewritten(&self, agent: &Known, models: Vec<String>) -> Result<()> {
        // Read only now: the user may have changed it while the agent was asked.
        let path = self.paths.agents_config();
        let config = read_config(&path)?;
        let models = self.default_kept(agent, &config, models);
        if !config.contains_key(agent.id) || models_listed(&config, agent.id) == models {
            return Ok(());
        }
        let unchanged = |message| Error::Config {
            path: path.clone(),
            message,
        };
        let text = std::fs::read_to_string(&path)?;
        let models: toml_edit::Value = models.into_iter().collect();
        let text = edit::with(&text, (Some(agent.id), "models"), models).map_err(unchanged)?;
        whole_file::write(&path, &text)?;
        // What of another entry cannot be read is said where the user sees it, not here.
        self.reload_agents().ok();
        Ok(())
    }

    /// The models an agent offers when it is started as `runs` says, with the stored API keys, or
    /// why they could not be had.
    async fn models_said(&self, runs: &Runs) -> Result<std::result::Result<Vec<String>, String>> {
        let keys = self.key_env()?;
        let env = keys.0.iter().chain(&runs.env);
        let env: Vec<(&str, &str)> = env
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        Ok(agent_models::offered(&runs.program, &runs.args, &env).await)
    }

    /// `models`, as `agent` offers them, with the default the user chose in `config` still first.
    fn default_kept(
        &self,
        agent: &Known,
        config: &toml::Table,
        models: Vec<String>,
    ) -> Vec<String> {
        let chosen = models_listed(config, agent.id).into_iter().next();
        let ours = picks_first(agent.id, &self.paths);
        match chosen.filter(|_| ours) {
            Some(chosen) => put_first(models, &chosen),
            None => models,
        }
    }

    /// Where `agent`'s own program is; refused where it is not installed.
    fn program_of(&self, agent: &Known) -> Result<PathBuf> {
        let found = find_program(agent.program, &self.tool_dirs);
        found.ok_or_else(|| Error::AgentMissing(agent.program.to_string()))
    }
}
