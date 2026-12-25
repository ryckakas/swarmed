//! The `hooks` kind of `configure`: the repository's own `commit` and `push` hooks, and how many
//! of them may run at once (`publish_hooks.rs`). What a proposal for an environment says of its
//! own three is here too.
//!
//! Listing them is done at once. Setting one is proposed, never made at once: Swarmed runs it by
//! itself before every commit or push, the agents' own among them. Clearing one is proposed for
//! another reason: a hook holds what agents commit and push, and an agent must not loosen what
//! holds it. So a proposal shows, for each it changes, what holds now and what will: one cleared
//! is said to be, and where an environment's takes the place of the repository's own, or gives
//! it back, the repository's is named. In the repository's own, an environment that has its own
//! in its place is named, since its tasks keep that.
//!
//! Only what differs from what is set is proposed, and only that is written, into the
//! repository's config file as it is by then (`config/edit.rs`). The other hooks and settings
//! of that file are not reachable: an environment covers them for an agent.

use std::collections::BTreeMap;

use super::{Asked, Change, line, refused};
use crate::config::{HooksChange, ProjectConfig};
use crate::environments::Environment;
use crate::{Core, Result};

/// What an agent has to know to write a hook, sent with the list.
const HOOKS_GUIDE: &str = "How they work: `commit` runs before each commit in a task's worktree \
    and `push` before each push from it, the user's and the agents' own alike, and one that \
    fails stops it. Each runs with `sh -c` in the task's worktree, with the same `{{name}}` and \
    SWARMED_* variables as the other hooks (list kind environment for them), and may have several \
    lines. A `commit` hook that makes git repositories of its own, as a test suite can, begins \
    with `unset GIT_INDEX_FILE`, or it writes into the commit. `max_hooks` is how many of them \
    may run at once in this repository; the others wait. A hook has no time limit, but a slow \
    one can outlast the time your own command is given: keep what is quick in `commit` and the \
    rest in `push`. A repository's first hook reaches an agent from its next start; a changed \
    one holds at once. Save any of `commit`, `push` and `max_hooks`: what you do not name stays, \
    an empty text clears a hook, and 0 takes the limit away. It is only proposed to the user, \
    always.";

/// Said to `remove`, which has no one thing to take away.
const NO_REMOVE: &str = "hooks are cleared with op save: give `commit` or `push` as an empty \
    text, or `max_hooks` as 0";

/// Said to a save that names nothing of these.
const NOTHING_NAMED: &str = "give any of `commit`, `push` and `max_hooks`; what you do not name \
    stays as it is";

/// Said to a save of what is set already.
const NOTHING_CHANGES: &str = "this repository's own hooks are like that already: there is \
    nothing to change";

/// Said to a call from a chat.
const IN_A_CHAT: &str = "hooks belong to a repository, and a chat has none: ask from a session \
    of a repository's task";

/// Said to a call from a group's task, whose repositories each have their own.
const IN_A_GROUP: &str = "hooks belong to one repository, and a group has none of its own: ask \
    from a session of one of its repositories' tasks";

/// Said for a limit that is none.
const BAD_LIMIT: &str = "`max_hooks` is a whole number: how many may run at once, 0 for no limit";

/// Given as an environment's limit, takes it away, and the repository's holds again: 0, which
/// clears the others, is no limit.
const LIMIT_OF_REPOSITORY: i64 = -1;

/// What a proposal says holds where a limit does not.
const NO_LIMIT: &str = "no limit";

/// One of the settings of these hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Commit,
    Push,
    Limit,
}

/// What a change makes of one of them.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Becomes {
    /// What it is: the change leaves it alone.
    Same,
    /// Nothing.
    Cleared,
    /// This, in words.
    Set(String),
}

impl From<Option<String>> for Becomes {
    fn from(then: Option<String>) -> Self {
        then.map_or(Self::Cleared, Self::Set)
    }
}

/// How many may run at once, in words.
fn limit_said(limit: u32) -> String {
    if limit == 0 {
        NO_LIMIT.to_string()
    } else {
        format!("{limit} at once")
    }
}

impl Part {
    const ALL: [Self; 3] = [Self::Commit, Self::Push, Self::Limit];

    /// Its key, in the files and in a call.
    const fn key(self) -> &'static str {
        match self {
            Self::Commit => "commit",
            Self::Push => "push",
            Self::Limit => "max_hooks",
        }
    }

    /// What holds where nothing is set.
    const fn none(self) -> &'static str {
        match self {
            Self::Commit => "nothing runs before a commit",
            Self::Push => "nothing runs before a push",
            Self::Limit => NO_LIMIT,
        }
    }

    /// What the repository itself has set of it, if anything.
    fn of_repository(self, config: &ProjectConfig) -> Option<String> {
        match self {
            Self::Commit => command(&config.hooks.commit),
            Self::Push => command(&config.hooks.push),
            Self::Limit => (config.max_hooks > 0).then(|| limit_said(config.max_hooks)),
        }
    }

    /// What `environment` has of its own of it, if anything.
    fn of_environment(self, environment: &Environment) -> Option<String> {
        match self {
            Self::Commit => command(&environment.commit),
            Self::Push => command(&environment.push),
            Self::Limit => environment.max_hooks.map(limit_said),
        }
    }

    /// Has `environment` have of it what `other` has.
    fn taken_from(self, other: &Environment, environment: &mut Environment) {
        match self {
            Self::Commit => environment.commit.clone_from(&other.commit),
            Self::Push => environment.push.clone_from(&other.push),
            Self::Limit => environment.max_hooks = other.max_hooks,
        }
    }

    /// What `change` makes of the repository's own of it.
    fn changed_by(self, change: &HooksChange) -> Becomes {
        let then = match self {
            Self::Commit => change.commit.as_deref().map(command),
            Self::Push => change.push.as_deref().map(command),
            Self::Limit => change.max_hooks.map(|limit| {
                let some = limit > 0;
                some.then(|| limit_said(limit))
            }),
        };
        then.map_or(Becomes::Same, Becomes::from)
    }
}

/// `text` as a command, unless it is blank.
fn command(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// The two lines that say what holds of `part` now and what will.
fn now_and_then(part: Part, now: &str, then: &str) -> [String; 2] {
    let key = part.key();
    [format!("{key} now: {now}"), format!("{key} then: {then}")]
}

/// What a proposal says of the hooks of an environment that is `was` now, and `will` be, or
/// goes: a line for one it keeps, two for one that changes. `config` is the repository's own.
pub(super) fn environment_lines(
    config: &ProjectConfig,
    was: &Environment,
    will: Option<&Environment>,
) -> Vec<String> {
    let cleared = if will.is_some() {
        "cleared"
    } else {
        "gone with it"
    };
    let mut lines = Vec::new();
    for part in Part::ALL {
        let now = part.of_environment(was);
        let then = will.and_then(|will| part.of_environment(will));
        if now == then {
            lines.extend(now.and_then(|now| line(part.key(), &now)));
            continue;
        }
        let without = part.of_repository(config).map_or_else(
            || part.none().to_string(),
            |own| format!("the repository's own: {own}"),
        );
        let then = then.unwrap_or_else(|| format!("{cleared}; {without}"));
        lines.extend(now_and_then(part, &now.unwrap_or(without), &then));
    }
    lines
}

/// `environment` as it was proposed, with only what the call `named` of these hooks changed: the
/// others are as the environment has them `now`.
pub(super) fn with_named(
    environment: &Environment,
    named: &[Part],
    now: &Environment,
) -> Environment {
    let mut environment = environment.clone();
    for part in Part::ALL.into_iter().filter(|part| !named.contains(part)) {
        part.taken_from(now, &mut environment);
    }
    environment
}

/// A change of a repository's own hooks, as the user is asked to agree to it: only what
/// differs from what is set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OwnHooks {
    pub(super) project: String,
    pub(super) change: HooksChange,
    detail: String,
}

impl OwnHooks {
    /// What the user is asked, in a line: above all, whether Swarmed is to run something by
    /// itself from then on.
    pub(super) fn title(&self) -> String {
        let project = &self.project;
        let set = self.moments(|becomes| matches!(becomes, Becomes::Set(_)));
        let cleared = self.moments(|becomes| *becomes == Becomes::Cleared);
        match (set.as_str(), cleared.as_str()) {
            ("", "") => format!("Change how many hooks of {project} may run at once?"),
            ("", cleared) => format!("Stop running a command before {cleared} in {project}?"),
            (set, "") => {
                format!("Let Swarmed run a command by itself before {set} in {project}?")
            }
            (set, cleared) => format!(
                "Let Swarmed run a command by itself before {set} in {project}, and stop running \
                 one before {cleared}?"
            ),
        }
    }

    /// What the hooks stand before that `are` so once changed: "each commit and each push".
    fn moments(&self, are: impl Fn(&Becomes) -> bool) -> String {
        let hooks = [Part::Commit, Part::Push].into_iter();
        let named = hooks.filter(|part| are(&part.changed_by(&self.change)));
        let named: Vec<String> = named.map(|part| format!("each {}", part.key())).collect();
        named.join(" and ")
    }

    pub(super) fn detail(&self) -> String {
        self.detail.clone()
    }
}

/// What the user is shown of `change`, to the hooks `config` has now: what holds and what will,
/// and which of the `environments` keep their own.
fn own_detail(
    config: &ProjectConfig,
    change: &HooksChange,
    environments: &BTreeMap<String, Environment>,
) -> String {
    let mut lines = Vec::new();
    for part in Part::ALL {
        let then = match part.changed_by(change) {
            Becomes::Same => continue,
            Becomes::Cleared => format!("cleared; {}", part.none()),
            Becomes::Set(then) => then,
        };
        let now = part.of_repository(config);
        let now = now.unwrap_or_else(|| part.none().to_string());
        lines.extend(now_and_then(part, &now, &then));
        lines.extend(kept_by(part, environments));
    }
    super::shown_apart(lines)
}

/// Says which of the `environments` have their own of `part`, if any.
fn kept_by(part: Part, environments: &BTreeMap<String, Environment>) -> Option<String> {
    let own = environments
        .iter()
        .filter(|(_, environment)| part.of_environment(environment).is_some());
    let names: Vec<String> = own.map(|(name, _)| format!("`{name}`")).collect();
    let key = part.key();
    match names.as_slice() {
        [] => None,
        [name] => Some(format!(
            "Tasks in the environment {name} keep its own `{key}`."
        )),
        names => Some(format!(
            "Tasks in the environments {} keep their own `{key}`.",
            names.join(", ")
        )),
    }
}

/// `change` without what `config` has already.
fn differing(change: HooksChange, config: &ProjectConfig) -> HooksChange {
    let other = |given: Option<String>, has: &str| given.filter(|given| given != has.trim());
    HooksChange {
        commit: other(change.commit, &config.hooks.commit),
        push: other(change.push, &config.hooks.push),
        max_hooks: change.max_hooks.filter(|limit| *limit != config.max_hooks),
    }
}

/// What an agent is told the repository and its environments have.
fn hooks_listed(config: &ProjectConfig, environments: &BTreeMap<String, Environment>) -> String {
    let own = Part::ALL.map(|part| {
        let set = part.of_repository(config);
        let set = set.unwrap_or_else(|| part.none().to_string());
        format!("{}: {set}", part.key())
    });
    let mut lines = vec!["The repository's own:".to_string()];
    lines.extend(own);
    for (name, environment) in environments {
        let has: Vec<String> = Part::ALL
            .into_iter()
            .filter_map(|part| line(part.key(), &part.of_environment(environment)?))
            .collect();
        if !has.is_empty() {
            lines.push(format!(
                "In their place, for tasks in environment `{name}`:"
            ));
            lines.extend(has);
        }
    }
    super::shown_apart(lines)
}

impl Asked<'_> {
    /// The command given under `key`, empty for one to clear; none if it is not given.
    fn command(&self, key: &str) -> Result<Option<String>> {
        match self.0.get(key).filter(|given| !given.is_null()) {
            None => Ok(None),
            // Anything else read as no text would clear the hook.
            Some(given) => given
                .as_str()
                .map(|command| Some(command.trim().to_string()))
                .ok_or_else(|| refused(format!("`{key}` is a command, as a text"))),
        }
    }

    /// The limit given; none if it is not.
    fn limit(&self) -> Result<Option<i64>> {
        match self
            .0
            .get(Part::Limit.key())
            .filter(|given| !given.is_null())
        {
            None => Ok(None),
            Some(given) => given.as_i64().map(Some).ok_or_else(|| refused(BAD_LIMIT)),
        }
    }

    /// Puts what the call gives of these hooks into `environment`, and says which it names; the
    /// others stay.
    pub(super) fn hooks_into(&self, environment: &mut Environment) -> Result<Vec<Part>> {
        let mut named = vec![];
        if let Some(command) = self.command("commit")? {
            environment.commit = command;
            named.push(Part::Commit);
        }
        if let Some(command) = self.command("push")? {
            environment.push = command;
            named.push(Part::Push);
        }
        if let Some(limit) = self.limit()? {
            environment.max_hooks = (limit != LIMIT_OF_REPOSITORY)
                .then(|| limit_kept(limit))
                .transpose()?;
            named.push(Part::Limit);
        }
        Ok(named)
    }
}

/// A limit given, as it is kept.
fn limit_kept(limit: i64) -> Result<u32> {
    u32::try_from(limit).map_err(|_| refused(BAD_LIMIT))
}

impl Core {
    /// Lists the `commit` and `push` hooks of session `from`'s repository at once, or proposes
    /// a change of them, as a `configure` call asks.
    pub(super) fn configure_hooks(&self, from: i64, op: &str, asked: &Asked<'_>) -> Result<String> {
        let project = self.project_of_session(from)?;
        if project.chats {
            return Err(refused(IN_A_CHAT));
        }
        if project.group {
            return Err(refused(IN_A_GROUP));
        }
        let project = project.name;
        let config = self.project_config(&project)?;
        let environments = self.environments(&project)?;
        match op {
            "list" => {
                let listed = hooks_listed(&config, &environments);
                return Ok(format!("{listed}\n{HOOKS_GUIDE}"));
            }
            "save" => {}
            _ => return Err(refused(NO_REMOVE)),
        }
        let given = HooksChange {
            commit: asked.command("commit")?,
            push: asked.command("push")?,
            max_hooks: asked.limit()?.map(limit_kept).transpose()?,
        };
        if given == HooksChange::default() {
            return Err(refused(NOTHING_NAMED));
        }
        let change = differing(given, &config);
        if change == HooksChange::default() {
            return Err(refused(NOTHING_CHANGES));
        }
        let detail = own_detail(&config, &change, &environments);
        self.propose(
            from,
            Change::HooksSet(OwnHooks {
                project,
                change,
                detail,
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repository(commit: &str, push: &str, max_hooks: u32) -> ProjectConfig {
        let mut config = ProjectConfig {
            max_hooks,
            ..ProjectConfig::default()
        };
        config.hooks.commit = commit.to_string();
        config.hooks.push = push.to_string();
        config
    }

    fn environment(commit: &str, push: &str, max_hooks: Option<u32>) -> Environment {
        Environment {
            commit: commit.to_string(),
            push: push.to_string(),
            max_hooks,
            ..Environment::default()
        }
    }

    #[test]
    fn an_environments_change_names_what_of_the_repository_it_takes_the_place_of() {
        let config = repository("make lint", "", 2);
        let own = environment("make quick", "make test", Some(0));
        // Set for the first time, in place of the repository's own and of nothing.
        assert_eq!(
            environment_lines(&config, &Environment::default(), Some(&own)),
            [
                "commit now: the repository's own: make lint",
                "commit then: make quick",
                "push now: nothing runs before a push",
                "push then: make test",
                "max_hooks now: the repository's own: 2 at once",
                "max_hooks then: no limit",
            ]
        );
        // Cleared, and the repository's own holds again where it has one.
        assert_eq!(
            environment_lines(&config, &own, Some(&Environment::default())),
            [
                "commit now: make quick",
                "commit then: cleared; the repository's own: make lint",
                "push now: make test",
                "push then: cleared; nothing runs before a push",
                "max_hooks now: no limit",
                "max_hooks then: cleared; the repository's own: 2 at once",
            ]
        );
        // Kept, each is one line like the environment's other commands.
        assert_eq!(
            environment_lines(&config, &own, Some(&own)),
            [
                "commit: make quick",
                "push: make test",
                "max_hooks: no limit"
            ]
        );
        // Removed with its environment.
        let gone = environment_lines(&config, &environment("make quick", "", None), None);
        assert_eq!(
            gone,
            [
                "commit now: make quick",
                "commit then: gone with it; the repository's own: make lint",
            ]
        );
    }

    #[test]
    fn a_change_for_the_repository_itself_says_what_it_loosens() {
        let config = repository("make lint", "make test", 1);
        let environments = BTreeMap::from([
            ("ci".to_string(), environment("", "make all", None)),
            ("local".to_string(), environment("", "true", None)),
            ("plain".to_string(), Environment::default()),
        ]);
        let change = HooksChange {
            commit: Some("make lint\nmake types".to_string()),
            push: Some(String::new()),
            max_hooks: Some(0),
        };
        let own = OwnHooks {
            project: "demo".to_string(),
            detail: own_detail(&config, &change, &environments),
            change,
        };
        assert_eq!(
            own.title(),
            "Let Swarmed run a command by itself before each commit in demo, and stop running \
             one before each push?"
        );
        assert_eq!(
            own.detail(),
            "commit now: make lint\n\
             commit then: make lint\n    make types\n\
             push now: make test\n\
             push then: cleared; nothing runs before a push\n\
             Tasks in the environments `ci`, `local` keep their own `push`.\n\
             max_hooks now: 1 at once\n\
             max_hooks then: cleared; no limit"
        );
    }

    #[test]
    fn the_title_says_what_runs_by_itself_from_then_on() {
        let titled = |commit: Option<&str>, push: Option<&str>, max_hooks| {
            let change = HooksChange {
                commit: commit.map(str::to_string),
                push: push.map(str::to_string),
                max_hooks,
            };
            let own = OwnHooks {
                project: "demo".to_string(),
                change,
                detail: String::new(),
            };
            own.title()
        };
        assert_eq!(
            titled(Some("a"), Some("b"), None),
            "Let Swarmed run a command by itself before each commit and each push in demo?"
        );
        assert_eq!(
            titled(None, Some(""), Some(3)),
            "Stop running a command before each push in demo?"
        );
        assert_eq!(
            titled(None, None, Some(3)),
            "Change how many hooks of demo may run at once?"
        );
    }
}
