//! Skills: instructions for a kind of task, kept as a folder with a `SKILL.md` in it.
//!
//! Every agent keeps its own, in its own folder, and knows nothing of the others'. Swarmed
//! reads them all, keeps some of its own, and offers each session the ones its agent does not
//! have by itself: they are named in what the agent is told at the start, and handed over
//! through Swarmed's tool server when the agent asks for one. Nothing is copied into an
//! agent's own folders, and those are never written to.
//!
//! Two more places hold skills. The plugins installed in Claude Code bring their own, which
//! Claude Code reads by itself and other agents are offered. And a repository can keep skills
//! beside its code, in `.claude/skills` or `.agents/skills`: those go with the task, so a
//! session is offered the ones of its own worktree that its agent would not read by itself.
//!
//! An agent starts another session on a skill by naming it in `skill` of `spawn_session` or
//! `start_task`, and Swarmed makes the new session's message call it ([`calling`]). Told in the
//! prompt instead, a skill the user keeps for themselves (`disable-model-invocation`) stopped
//! the new session at its first step: Claude Code refuses its agent such a skill unless the
//! message holds `/name` as a word of its own. That mark is the user's, so one is handed on
//! only from a conversation that names it that way (`Core::skill_to_start`). For a skill used
//! later on, or by a session that already runs, there is only the text: the tools that carry it
//! tell the agent how to write the name (`toolserver.rs`).
//!
//! Claude Code's skills and plugins are read from the files of an account (`accounts.rs`,
//! `ClaudeDirs`): for a session on Claude Code, its own account's, so that a skill in an
//! account directory's `skills` is that account's sessions' alone. Sessions of other agents,
//! and the lists no session asks for ([`Core::skills`], [`Core::skills_offered`]), read the
//! main account's, the user's own sign-in.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::agent::AgentEvent;
use crate::agents::CLAUDE;
use crate::commands::{self, CommandKind};
use crate::error::{Error, Result};
use crate::front_matter::{front_matter, is_set, without_front_matter};
use crate::lenient::{self, Problems};
use crate::naming::command_called;
use crate::own_config::{own_config, own_configs};
use crate::paths::{self, ClaudeDirs, Paths};
use crate::{Core, Session, rewind};

/// The file a skill is written in, inside its folder.
const SKILL_FILE: &str = "SKILL.md";
/// Whose a skill is, for one kept in Swarmed itself.
const OWN: &str = "swarmed";
/// Whose a skill is, for one a plugin installed in Claude Code brought.
pub(crate) const PLUGINS: &str = "plugins";
/// Whose a skill is, for one in the folder several agents share, `~/.agents/skills`.
pub(crate) const AGENTS: &str = "agents";
/// Whose a skill is, for one kept in the task's repository: in the folder Claude Code reads,
/// and in the one the other agents read.
pub(crate) const REPO_CLAUDE: &str = "repo-claude";
pub(crate) const REPO_AGENTS: &str = "repo-agents";
/// What a skill's front matter sets to keep it for the user: Claude Code's own key.
const FOR_THE_USER: &str = "disable-model-invocation";
/// How much of a skill's description goes into what an agent is told at the start.
const TOLD_CHARS: usize = 220;
/// How long a skill of Swarmed's own may be, in bytes.
const MAX_SKILL_BYTES: usize = 100_000;

/// A skill as a front end shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Skill {
    /// What it is called, and asked for by.
    pub name: String,
    /// When to use it, in its own words.
    pub description: String,
    /// Whose it is: `swarmed` for one kept here, the agent it was found with, `agents` for
    /// the folder several agents share, `plugins` for one a Claude Code plugin brought, or
    /// `repo-claude` and `repo-agents` for one kept in the task's repository.
    pub origin: String,
    /// The folder it lives in, with whatever else it needs beside its `SKILL.md`.
    pub folder: PathBuf,
    /// Whether it is offered to sessions whose agent does not have it by itself.
    pub shared: bool,
}

/// Which skills are kept back from other agents, by `origin/name`. A key it does not know is
/// read past and named (`lenient`).
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Sharing {
    hidden: BTreeSet<String>,
}

/// Whether the user keeps `skill` for themselves. One that cannot be read is taken to be.
fn is_for_the_user(skill: &Skill) -> bool {
    std::fs::read_to_string(skill.folder.join(SKILL_FILE))
        .map_or(true, |text| is_set(&text, FOR_THE_USER))
}

/// `prompt` as a message that calls `skill` with it, or as it is without one. The call leads:
/// there Claude Code starts the skill itself, and Swarmed hands over what one says that the
/// agent does not know by name ([`Paths::skill_called`]).
pub(crate) fn calling(skill: Option<&str>, prompt: &str) -> String {
    skill.map_or_else(|| prompt.to_string(), |skill| format!("/{skill} {prompt}"))
}

fn key(origin: &str, name: &str) -> String {
    format!("{origin}/{name}")
}

/// The skills in `folder`: every folder in it, or link to one, that holds a `SKILL.md`.
fn skills_in(folder: &Path, origin: &str) -> Vec<Skill> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return vec![];
    };
    let skill = |entry: std::fs::DirEntry| {
        let folder = entry.path();
        let text = std::fs::read_to_string(folder.join(SKILL_FILE)).ok()?;
        let (name, description) = front_matter(&text);
        Some(Skill {
            name: name.unwrap_or_else(|| entry.file_name().to_string_lossy().into_owned()),
            description,
            origin: origin.to_string(),
            folder,
            shared: true,
        })
    };
    let mut skills: Vec<Skill> = entries.flatten().filter_map(skill).collect();
    skills.sort_by(|a, b| a.name.cmp(&b.name));
    skills
}

/// The skills the plugins installed in Claude Code bring, each named `plugin:skill` as Claude
/// Code names it. Only plugins installed for the user count: one installed for a single
/// project belongs to that project's sessions, which Claude Code sees to itself.
fn plugin_skills(claude_home: &Path) -> Vec<Skill> {
    let record = claude_home.join("plugins").join("installed_plugins.json");
    let Ok(text) = std::fs::read_to_string(record) else {
        return vec![];
    };
    let record: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    let Some(plugins) = record.get("plugins").and_then(serde_json::Value::as_object) else {
        return vec![];
    };
    let mut skills: Vec<Skill> = plugins
        .iter()
        .flat_map(|(id, installs)| installed_skills(id, installs))
        .collect();
    skills.sort_by(|a, b| a.name.cmp(&b.name));
    skills.dedup_by(|a, b| a.name == b.name);
    skills
}

/// The skills of one plugin, `plugin@marketplace`, from wherever it is installed for the user.
fn installed_skills(id: &str, installs: &serde_json::Value) -> Vec<Skill> {
    let plugin = id.split('@').next().unwrap_or(id);
    let for_user = |install: &&serde_json::Value| {
        install.get("scope").and_then(serde_json::Value::as_str) == Some("user")
    };
    let folder = |install: &serde_json::Value| {
        let path = install.get("installPath")?.as_str()?;
        Some(PathBuf::from(path).join("skills"))
    };
    let installs = installs.as_array().map_or_default(Vec::as_slice);
    let found = installs.iter().filter(for_user).filter_map(folder);
    found
        .flat_map(|folder| skills_in(&folder, PLUGINS))
        .map(|skill| Skill {
            name: format!("{plugin}:{}", skill.name),
            ..skill
        })
        .collect()
}

/// The skills a repository keeps beside its code, as checked out in `worktree`.
fn repo_skills(worktree: &Path) -> Vec<Skill> {
    let claude = worktree.join(".claude").join("skills");
    let agents = worktree.join(".agents").join("skills");
    let mut skills = skills_in(&claude, REPO_CLAUDE);
    skills.extend(skills_in(&agents, REPO_AGENTS));
    skills
}

/// Whether `agent` reads the skills of `origin` by itself, so that it need not be offered them.
/// Claude Code reads its own and its plugins'; another agent, what its `OwnConfig` says, or
/// the rule most follow when Swarmed reads none of its files.
fn reads_itself(agent: &str, origin: &str) -> bool {
    if agent == CLAUDE {
        return matches!(origin, CLAUDE | PLUGINS | REPO_CLAUDE);
    }
    own_config(agent).map_or_else(
        || reads_by_default(agent, origin),
        |config| config.reads_skills(origin),
    )
}

/// Whether `agent`, any but Claude Code, reads the skills of `origin` by itself unless its
/// `OwnConfig` says otherwise: its own, and those of the folders several agents share, the
/// user's and the repository's. Codex and OpenCode do.
pub(crate) fn reads_by_default(agent: &str, origin: &str) -> bool {
    match origin {
        PLUGINS | REPO_CLAUDE => false,
        AGENTS | REPO_AGENTS => true,
        _ => origin == agent,
    }
}

impl Paths {
    /// Where each agent keeps its skills, by whose they are: Claude Code's, in its files in
    /// `claude`, then each of those whose own files Swarmed reads (`own_config.rs`). The
    /// folder several agents read, in the user's home, goes last, by `agents`.
    fn skill_folders(&self, claude: &ClaudeDirs) -> Vec<(&'static str, PathBuf)> {
        let mut folders = vec![(CLAUDE, claude.home.join("skills"))];
        for config in own_configs() {
            let own = config.skill_folders(self).into_iter();
            folders.extend(own.map(|folder| (config.id(), folder)));
        }
        folders.push((AGENTS, self.user_home().join(".agents").join("skills")));
        folders
    }

    fn own_skills_folder(&self) -> PathBuf {
        self.data_dir.join("skills")
    }

    fn sharing(&self) -> Sharing {
        self.sharing_with_problems().0
    }

    /// Which skills are kept back, with what of `skills.toml` could not be understood, said
    /// for the user. A file that cannot be read keeps none back until it is fixed, which is
    /// said rather than passed over: every skill it kept back is offered meanwhile.
    fn sharing_with_problems(&self) -> (Sharing, Problems) {
        let path = self.data_dir.join("skills.toml");
        let text = lenient::read_if_there(&path);
        let Ok(Some(text)) = text else {
            let unread = text
                .err()
                .map(|error| format!("it could not be read: {error}."));
            return (Sharing::default(), unread.into_iter().collect());
        };
        match text.parse::<toml::Table>() {
            Ok(table) => lenient::fields::<Sharing>(table),
            Err(error) => {
                let meanwhile = format!(
                    "Every skill is offered to other agents until it is fixed, and sharing or \
                     keeping back a skill keeps a copy of it as `{}`.",
                    lenient::unreadable_name(&path)
                );
                (
                    Sharing::default(),
                    vec![lenient::not_toml(&text, &error, &meanwhile)],
                )
            }
        }
    }

    /// What of `skills.toml` cannot be understood, said for the user.
    pub(crate) fn sharing_problems(&self) -> Problems {
        self.sharing_with_problems().1
    }

    /// Every skill Swarmed knows of wherever a session runs: its own first, then each agent's
    /// by name, then the ones Claude Code's plugins bring, Claude Code's read from its files
    /// in `claude`; and, where a session works in `worktree`, the ones kept in the repository
    /// checked out there at the end.
    fn skills_with(&self, worktree: Option<&Path>, claude: &ClaudeDirs) -> Vec<Skill> {
        let sharing = self.sharing();
        let mut skills = skills_in(&self.own_skills_folder(), OWN);
        for (origin, folder) in self.skill_folders(claude) {
            skills.extend(skills_in(&folder, origin));
        }
        skills.extend(plugin_skills(&claude.home));
        skills.extend(worktree.map_or_else(Vec::new, repo_skills));
        for skill in &mut skills {
            skill.shared = !sharing.hidden.contains(&key(&skill.origin, &skill.name));
        }
        skills
    }

    /// The skills offered to a session on `agent` that works in `worktree`, if it is known
    /// where it works, with Claude Code's files in `claude`: the shared ones its agent does
    /// not have by itself, each name once, Swarmed's own before the others'.
    fn skills_offered(
        &self,
        agent: &str,
        worktree: Option<&Path>,
        claude: &ClaudeDirs,
    ) -> Vec<Skill> {
        let all = self.skills_with(worktree, claude);
        let native = |skill: &Skill| reads_itself(agent, &skill.origin);
        let has: BTreeSet<&str> = all
            .iter()
            .filter(|skill| native(skill))
            .map(|skill| skill.name.as_str())
            .collect();
        let mut taken: BTreeSet<&str> = has.clone();
        let offered = all
            .iter()
            .filter(|skill| skill.shared && !native(skill))
            // `insert` says whether the name is new: each is offered once.
            .filter(|skill| taken.insert(skill.name.as_str()));
        offered.cloned().collect()
    }

    /// The skills a message to `agent` can call as `/name` with Swarmed handing over what
    /// the skill says. Claude Code answers to its own skills by itself, so for it these are
    /// the ones it is offered; no other agent takes a skill by name, so for them they are
    /// their own and the offered ones alike, their own first. Claude Code's files are those in
    /// `claude`.
    pub(crate) fn skills_by_name(
        &self,
        agent: &str,
        worktree: Option<&Path>,
        claude: &ClaudeDirs,
    ) -> Vec<Skill> {
        let offered = self.skills_offered(agent, worktree, claude);
        if agent == CLAUDE {
            return offered;
        }
        let own = self.skills_with(worktree, claude);
        let own = own
            .into_iter()
            .filter(|skill| reads_itself(agent, &skill.origin));
        let mut taken = BTreeSet::new();
        let all = own.chain(offered);
        all.filter(|skill| taken.insert(skill.name.clone()))
            .collect()
    }

    /// What the skill `/name` calls says it is for, only when that is certain: one skill can
    /// answer to the name, or all that can say the same. A name that is also one of Claude
    /// Code's own commands is never certain, nor one no skill has. Names are matched whole, so
    /// a plugin's `plugin:name` is never taken for another skill called `name`. Claude Code's
    /// files are those in `claude`.
    pub(crate) fn skill_description(
        &self,
        (agent, worktree): (Option<&str>, Option<&Path>),
        name: &str,
        claude: &ClaudeDirs,
    ) -> Option<String> {
        let claude_may_answer = agent.is_none_or(|agent| agent == CLAUDE);
        if claude_may_answer && commands::is_claude_command(name) {
            return None;
        }
        let answering = self.answering((agent, worktree), name, claude);
        let said: Vec<&str> = answering
            .iter()
            .map(|skill| skill.description.trim())
            .collect();
        let first = *said.first()?;
        let certain = !first.is_empty() && said.iter().all(|other| *other == first);
        certain.then(|| first.to_string())
    }

    /// The skills that may answer to `/name` on `agent` in `worktree`, or on any agent when
    /// which is not known yet, with Claude Code's files in `claude`.
    fn answering(
        &self,
        (agent, worktree): (Option<&str>, Option<&Path>),
        name: &str,
        claude: &ClaudeDirs,
    ) -> Vec<Skill> {
        let named = || {
            let all = self.skills_with(worktree, claude);
            all.into_iter().filter(|skill| skill.name == name)
        };
        // The one Swarmed hands over in place of the message (`skill_called`): the first.
        let handed = |agent: &str| {
            let callable = self.skills_by_name(agent, worktree, claude);
            let found = callable.into_iter().find(|skill| skill.name == name);
            found.into_iter().collect::<Vec<_>>()
        };
        // Claude Code picks among its own by itself, and is handed the others.
        let own = |agent: &str| -> Vec<Skill> {
            named()
                .filter(|skill| reads_itself(agent, &skill.origin))
                .collect()
        };
        match agent {
            None => named().collect(),
            Some(CLAUDE) => Some(own(CLAUDE))
                .filter(|own| !own.is_empty())
                .unwrap_or_else(|| handed(CLAUDE)),
            Some(agent) => handed(agent),
        }
    }

    /// What the agent is sent in place of a message that calls a skill by name, `/name` and
    /// whatever follows: what the skill says, then the rest of the message. `None` for any
    /// other message, which goes as it is. The message is recorded as it was typed. This is on
    /// `Paths`, not `Core`, so that a queued message, sent from a task without the core, gets
    /// the same. Claude Code's files are those in `claude`, the session's account's.
    pub(crate) fn skill_called(
        &self,
        agent: &str,
        worktree: &Path,
        text: &str,
        claude: &ClaudeDirs,
    ) -> Option<String> {
        let called = text.strip_prefix('/')?;
        let (name, rest) = called
            .split_once(char::is_whitespace)
            .unwrap_or((called, ""));
        let skills = self.skills_by_name(agent, Some(worktree), claude);
        let skill = skills.iter().find(|skill| skill.name == name)?;
        let said = std::fs::read_to_string(skill.folder.join(SKILL_FILE)).ok()?;
        let asked = match rest.trim() {
            "" => "The user gave nothing further: go by what the skill says.".to_string(),
            rest => format!("What the user asks, with it:\n{rest}"),
        };
        Some(format!(
            "The user calls the skill `{name}`. Follow what it says:\n\n<skill name=\"{name}\">\n{}\n\n\
             (This skill's folder is {}. Paths it mentions are relative to that folder.)\n</skill>\n\n{asked}",
            without_front_matter(&said).trim(),
            skill.folder.display()
        ))
    }
}

impl Core {
    /// Every skill Swarmed knows of wherever a session runs: its own first, then each
    /// agent's by name, then the ones Claude Code's plugins bring. Claude Code's are the main
    /// account's: no session asks.
    pub fn skills(&self) -> Vec<Skill> {
        self.paths.skills_with(None, &self.paths.main_claude())
    }

    fn own_skills_folder(&self) -> PathBuf {
        self.paths.own_skills_folder()
    }

    fn sharing(&self) -> Sharing {
        self.paths.sharing()
    }

    /// Says whether a skill is offered to sessions whose agent does not have it by itself.
    pub fn skill_share(&self, origin: &str, name: &str, shared: bool) -> Result<()> {
        let mut sharing = self.sharing();
        if shared {
            sharing.hidden.remove(&key(origin, name));
        } else {
            sharing.hidden.insert(key(origin, name));
        }
        let path = self.paths.data_dir.join("skills.toml");
        let text = toml::to_string(&sharing).map_err(|error| Error::Config {
            path: path.clone(),
            message: error.to_string(),
        })?;
        std::fs::create_dir_all(&self.paths.data_dir)?;
        lenient::keep_if_unreadable(&path)?;
        std::fs::write(path, text)?;
        Ok(())
    }

    /// Adds a skill of Swarmed's own, or replaces the one called `name`: when to use it, and
    /// what it says to do.
    pub fn skill_save(&self, name: &str, description: &str, body: &str) -> Result<()> {
        paths::validate_name(name)?;
        let description = description.split_whitespace().collect::<Vec<_>>().join(" ");
        if description.is_empty() || body.trim().is_empty() {
            return Err(Error::Skill(
                "a skill needs a line on when to use it, and something to say".to_string(),
            ));
        }
        if body.len() > MAX_SKILL_BYTES {
            return Err(Error::Skill(format!(
                "a skill can hold at most {MAX_SKILL_BYTES} bytes"
            )));
        }
        let folder = self.own_skills_folder().join(name);
        std::fs::create_dir_all(&folder)?;
        let quoted = description.replace('"', "'");
        let text = format!(
            "---\nname: {name}\ndescription: \"{quoted}\"\n---\n\n{}\n",
            body.trim()
        );
        std::fs::write(folder.join(SKILL_FILE), text)?;
        Ok(())
    }

    /// What a skill of Swarmed's own says to do, without its front matter, for editing.
    pub fn skill_body(&self, name: &str) -> Result<String> {
        paths::validate_name(name)?;
        let file = self.own_skills_folder().join(name).join(SKILL_FILE);
        let text = std::fs::read_to_string(file).map_err(|_| no_skill(name))?;
        Ok(without_front_matter(&text).trim().to_string())
    }

    /// Removes a skill of Swarmed's own, with everything in its folder.
    pub fn skill_remove(&self, name: &str) -> Result<()> {
        paths::validate_name(name)?;
        let folder = self.own_skills_folder().join(name);
        match std::fs::remove_dir_all(folder) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }

    /// The skills offered to a session on `agent` that works in `worktree`, if it is known
    /// where it works: the shared ones its agent does not have by itself, each name once,
    /// Swarmed's own before the others'. Claude Code's are the main account's: no session
    /// asks.
    pub fn skills_offered(&self, agent: &str, worktree: Option<&Path>) -> Vec<Skill> {
        let claude = self.paths.main_claude();
        self.paths.skills_offered(agent, worktree, &claude)
    }

    /// How many skills a session on `agent` in `worktree` has: its agent's own and the ones it
    /// is offered, with Claude Code's files in `claude`, the session's account's. For agents
    /// that do not count theirs; Claude Code reports its own number.
    pub(crate) fn skills_had(&self, agent: &str, worktree: &Path, claude: &ClaudeDirs) -> usize {
        self.paths
            .skills_by_name(agent, Some(worktree), claude)
            .len()
    }

    /// What a session on `agent` is told about the skills it is offered, with Claude Code's
    /// files in `claude`, the session's account's, or `None` if there are none.
    pub(crate) fn skills_guidance(
        &self,
        agent: &str,
        worktree: &Path,
        claude: &ClaudeDirs,
    ) -> Option<String> {
        let offered = self.paths.skills_offered(agent, Some(worktree), claude);
        if offered.is_empty() {
            return None;
        }
        let line = |skill: &Skill| format!("- `{}`: {}", skill.name, told(&skill.description));
        let list: Vec<String> = offered.iter().map(line).collect();
        Some(format!("{SKILLS_HEADING}\n{}", list.join("\n")))
    }

    /// The skill session `from`'s agent asked to start another session on, by its name without
    /// a slash; `None` if it asked for none, only for `prompt`.
    ///
    /// Refused when nothing answers to the name, so that a slip is told to the agent that made
    /// it rather than leave the new session with nothing to do. A skill the user keeps for
    /// themselves is refused too unless a message in `from`'s own conversation names it as
    /// `/name`, a word of its own, as Claude Code asks of it before its agent may run one: an
    /// agent starts through another session only what it could start itself. So is one Swarmed
    /// has no file of, such as those built into Claude Code: whose it is cannot be told.
    ///
    /// A `prompt` that begins with a call starts a skill as well, so one the user keeps is held
    /// to the same there. Any other call in it goes as the text it is, even one nothing answers
    /// to: it may be no call at all.
    pub(crate) fn skill_to_start(
        &self,
        from: &Session,
        asked: Option<&str>,
        prompt: &str,
    ) -> Result<Option<String>> {
        let name = asked.map_or_default(str::trim);
        let name = name.strip_prefix('/').unwrap_or(name);
        if name.is_empty() {
            return self.may_begin_with(from, prompt).map(|()| None);
        }
        let answering = self.answering_in(from, name)?;
        if answering.is_empty() && !self.has_command(from.id, name)? {
            return Err(Error::Skill(format!(
                "there is no skill called `{name}` here; `skill` takes a skill's name alone, \
                 and anything else belongs in the prompt"
            )));
        }
        if answering.is_empty() || answering.iter().any(is_for_the_user) {
            self.user_called(from.id, name)?;
        }
        Ok(Some(name.to_string()))
    }

    /// Refuses a `prompt` of session `from`'s agent that begins by calling a skill the user keeps
    /// for themselves, unless a message in `from`'s conversation calls it.
    fn may_begin_with(&self, from: &Session, prompt: &str) -> Result<()> {
        let called = command_called(prompt).map_or("", |(name, _)| name);
        if self.answering_in(from, called)?.iter().any(is_for_the_user) {
            self.user_called(from.id, called)?;
        }
        Ok(())
    }

    /// The skills that answer to `/name` where session `from` works, on its agent.
    fn answering_in(&self, from: &Session, name: &str) -> Result<Vec<Skill>> {
        let worktree = self.task_of(from)?.worktree_path;
        let on = (Some(from.agent.as_str()), Some(worktree.as_path()));
        Ok(self.paths.answering(on, name, &self.claude_dirs_of(from)))
    }

    /// Whether session `id`'s agent said it takes `/name` as a message: a skill, a command of
    /// the user's, or a prompt of the agent's own. One Swarmed shows or does itself is none.
    fn has_command(&self, id: i64, name: &str) -> Result<bool> {
        let mut commands = self.slash_commands(Some(id))?.into_iter();
        Ok(commands.any(|command| command.name == name && command.kind == CommandKind::Prompt))
    }

    /// Refuses the skill `name`, which is the user's to start or may be, unless a message in
    /// session `id`'s conversation calls it.
    fn user_called(&self, id: i64, name: &str) -> Result<()> {
        if self.names_skill(id, name)? {
            return Ok(());
        }
        Err(Error::Skill(format!(
            "the skill `{name}` is the user's to start, or Swarmed cannot tell that it is not, \
             and no message in your conversation calls it; ask them to write /{name} to you, or \
             say in the prompt what is to be done, without the skill"
        )))
    }

    /// Whether a message in session `id`'s conversation, as it counts now, has `/name` in it
    /// as a word of its own.
    fn names_skill(&self, id: i64, name: &str) -> Result<bool> {
        let events = self.session_events(id)?;
        let call = format!("/{name}");
        let named = rewind::counted(&events).any(|event| match event {
            AgentEvent::UserMessage { text, .. } => text.split_whitespace().any(|w| w == call),
            _ => false,
        });
        Ok(named)
    }

    /// A skill as it is handed to the agent of `session`, which works in `worktree` and asked
    /// for it: what it says, and where its other files are. Claude Code's are read from its
    /// files of the session's account.
    pub(crate) fn skill_for_session(
        &self,
        session: &Session,
        worktree: &Path,
        name: &str,
    ) -> Result<String> {
        let claude = self.claude_dirs_of(session);
        let offered = self
            .paths
            .skills_offered(&session.agent, Some(worktree), &claude);
        let skill = offered.iter().find(|skill| skill.name == name);
        let skill = skill.ok_or_else(|| no_skill(name))?;
        let text = std::fs::read_to_string(skill.folder.join(SKILL_FILE))?;
        Ok(format!(
            "{}\n\n(This skill's folder is {}. Paths it mentions are relative to that folder.)",
            without_front_matter(&text).trim(),
            skill.folder.display()
        ))
    }

    /// Adds a skill of Swarmed's own as [`Core::skill_save`] does, and returns every skill as
    /// the list then stands.
    pub fn skills_after_save(
        &self,
        name: &str,
        description: &str,
        body: &str,
    ) -> Result<Vec<Skill>> {
        self.skill_save(name, description, body)?;
        Ok(self.skills())
    }

    /// Removes a skill of Swarmed's own as [`Core::skill_remove`] does, and returns every
    /// skill as the list then stands.
    pub fn skills_after_remove(&self, name: &str) -> Result<Vec<Skill>> {
        self.skill_remove(name)?;
        Ok(self.skills())
    }

    /// Says whether a skill is offered as [`Core::skill_share`] does, and returns every skill
    /// as the list then stands.
    pub fn skills_after_share(&self, origin: &str, name: &str, shared: bool) -> Result<Vec<Skill>> {
        self.skill_share(origin, name, shared)?;
        Ok(self.skills())
    }
}

/// What stands above the list of skills where an agent reads it.
const SKILLS_HEADING: &str = "\
# Skills from Swarmed

Besides any skills of your own, the user has these. Each is a set of instructions for one kind \
of task. Before doing work that one of them covers, call `use_skill` on the `swarmed` tool \
server (in Claude Code: `mcp__swarmed__use_skill`) with its name, and follow what it says:";

fn no_skill(name: &str) -> Error {
    Error::Skill(format!("there is no skill called `{name}`"))
}

/// A description cut to what fits a line of the list an agent is given.
fn told(description: &str) -> String {
    if description.chars().count() <= TOLD_CHARS {
        return description.to_string();
    }
    let mut cut: String = description.chars().take(TOLD_CHARS - 1).collect();
    cut.push('…');
    cut
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_description_is_cut_for_the_list() {
        assert_eq!(told("short"), "short");
        let cut = told(&"x".repeat(500));
        assert_eq!(cut.chars().count(), TOLD_CHARS);
        assert!(cut.ends_with('…'));
    }
}
