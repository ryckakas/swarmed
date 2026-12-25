//! An agent's own git, made to go through the repository's `commit` and `push` hooks.
//!
//! Swarmed runs those hooks itself when the user commits or pushes with it
//! (`publish_hooks.rs`). An agent commits and pushes with its own git, so its git is told to ask
//! Swarmed first, by configuration in the agent's environment alone: nothing is written into the
//! repository, and the user's git in the task's terminal goes on as it was.
//!
//! - **Which agents.** Those of a task whose repository, or for a group's task a repository of
//!   one of its members, has a hook set as the agent starts, or whose configuration cannot be
//!   read. A first hook so reaches an agent from its next start; one that is changed, or set
//!   beside another, holds at once, since each run reads the configuration again.
//! - **How git is told.** With pairs of `GIT_CONFIG_KEY_n` and `GIT_CONFIG_VALUE_n` after any the
//!   agent would have anyway (`publish_hooks/environment.rs`). From git 2.54 on they name two
//!   hooks of Swarmed's own, which git runs before the repository's. An older git reads past
//!   those, so it is given a `core.hooksPath` in their place: a folder that stands in for the
//!   repository's hooks, every one of which goes on to the repository's own
//!   (`git_hooks/scripts.rs`). Which git it is, is asked of the one first on the `PATH` the agent
//!   is started with, the repository's variables and its environment's among the rest. Never both
//!   ways at once, or a later git would run each hook twice: so an agent that runs another git,
//!   older than 2.54, while that one is newer, is not held.
//! - **What is held.** What git runs `pre-commit` for, which is a commit, an amend and a merge
//!   concluded by hand, and a push that sends something, tags too. Git runs `pre-push` also when
//!   there is nothing to send or a branch is only deleted: both are passed over. So is every
//!   other repository, which a shell finds out before anything of Swarmed's starts: a test suite
//!   can commit in hundreds of them.
//! - **How it is asked.** Git's hook becomes a client of Swarmed's (`git_hooks/client.rs`), which
//!   asks this process over a socket of its own. That is not the one of the session tools, which
//!   is kept out of what an agent's commands can find: this one answers nothing but "run this
//!   hook for this worktree". The worktree is looked up among those of the session's task, and
//!   no command, path or name is taken on the client's word, but for the index of a commit git
//!   is making there. A client has little time and room to ask, so that one that says nothing,
//!   or no end of it, holds nothing here. The hook then runs here, as one the user's commit
//!   runs, and what it prints goes back as it comes. A client that goes, as when the agent's
//!   command is killed, takes its hook with it.
//! - **When in doubt, it holds.** If Swarmed cannot be asked, or no longer knows the worktree, the
//!   commit or push is refused, and says why. It is no lock all the same: `--no-verify` goes past
//!   it, as git means it to. Agents are told not to use it.

pub(crate) mod client;
mod scripts;

use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::net::unix::OwnedWriteHalf;
use tokio::sync::mpsc::unbounded_channel;

use crate::config::ProjectConfig;
use crate::error::Result;
use crate::hooks::{Inherited, OutputSink};
use crate::publish_hooks::environment::{config_added, config_set_back};
use crate::publish_hooks::{HookAsked, HookRun, HookState, HookStop, PublishHook};
use crate::secrets::SecretEnv;
use crate::sessions::Session;
use crate::store::{Project, Task};
use crate::{Core, git, lock};

use scripts::{Scripts, Way};

/// The variable that makes Swarmed's executable the client of one of git's hooks rather than
/// serve tools: which hook of the repository's to run. Set by the script git runs, for that
/// process alone.
pub(crate) const GIT_HOOK_ENV: &str = "SWARMED_GIT_HOOK";
/// The variable that says where the core answers that client.
const GIT_SOCKET_ENV: &str = "SWARMED_GIT_SOCKET";

/// The first git that runs hooks named in its configuration.
const HOOKS_IN_CONFIG: (u32, u32) = (2, 54);

/// How much a client may ask with, in bytes: far more than a session, a hook and two paths take.
const ASKED_AT_MOST: u64 = 64 * 1024;
/// How long a client may take to ask. Swarmed's own does at once.
const ASKED_WITHIN: Duration = Duration::from_secs(10);

/// What the client asks, on one line.
#[derive(Debug, Serialize, Deserialize)]
struct Asked {
    session: i64,
    hook: PublishHook,
    /// The folder git runs the hook in, only ever compared with the worktrees of the session's
    /// task.
    worktree: PathBuf,
    /// The index git commits from.
    index: Option<PathBuf>,
}

/// What it is answered, each on a line.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Said {
    /// A line the hook printed.
    Line(String),
    /// It is over: why git must not go on, if it must not.
    Over(Option<String>),
}

/// The hooks an agent's own git is to go through.
#[derive(Debug)]
pub(crate) struct GitHooks {
    /// The configuration that has git run them.
    pairs: Vec<(&'static str, String)>,
    /// The repositories of the task, each with the hooks it has.
    repositories: Vec<(String, Vec<PublishHook>)>,
}

impl GitHooks {
    /// Adds to `env`, what the agent is started with, what has its git run them.
    pub(crate) fn add_to(&self, env: &mut SecretEnv) {
        config_added(&mut env.0, &self.pairs);
    }

    /// What the agent is told of them.
    pub(crate) fn guidance(&self) -> String {
        let when = match self.repositories.as_slice() {
            [(_, hooks)] => moments(hooks),
            several => {
                let named = several.iter().filter(|(_, hooks)| !hooks.is_empty());
                let named: Vec<String> = named
                    .map(|(name, hooks)| format!("{} in `{name}`", moments(hooks)))
                    .collect();
                named.join(", and ")
            }
        };
        format!(
            "\
# Checks before a commit or a push

Swarmed runs the repository's own checks by itself before {when}, your own `git commit` and \
`git push` included. One that fails stops it: nothing is committed or pushed, and the command \
prints what the check found. Fix that, then commit or push again. Never go past it with \
`--no-verify` or in any other way: only the user may. A check can take many minutes: give the \
command a long timeout, or run it in the background and look at how it ended."
        )
    }
}

/// What `hooks` stand before, in words.
fn moments(hooks: &[PublishHook]) -> String {
    let each: Vec<String> = hooks
        .iter()
        .map(|hook| format!("each {}", hook.as_str()))
        .collect();
    each.join(" and ")
}

/// The hooks `config` has set; both when it cannot be read, since each then holds what it
/// stands before.
fn hooks_in(config: &Result<ProjectConfig>) -> Vec<PublishHook> {
    let set = |hook: &PublishHook| config.as_ref().map_or(true, |config| hook.set_in(config));
    let mut hooks = vec![PublishHook::Commit, PublishHook::Push];
    hooks.retain(set);
    hooks
}

/// Whether `one` and `other` are the same folder, by whichever path.
fn same_folder(one: &Path, other: &Path) -> bool {
    let id = |path: &Path| {
        let found = std::fs::metadata(path).ok()?;
        Some((found.dev(), found.ino()))
    };
    id(one).is_some_and(|one| Some(one) == id(other))
}

/// The `index` a commit in `worktree` is made from, if git made one of its own for it, as for
/// `git commit -a`: what is about to be committed is only there. The worktree's usual one needs
/// no naming, and any other file is not taken on the client's word.
async fn index_of_its_own(worktree: &Path, index: Option<PathBuf>) -> Option<PathBuf> {
    let index = std::fs::canonicalize(index?).ok()?;
    let folder = git::git(worktree, &["rev-parse", "--absolute-git-dir"]).await;
    let folder = std::fs::canonicalize(folder.ok()?).ok()?;
    let own = index.parent() == Some(&folder) && is_pending(index.file_name()?.to_str()?);
    own.then_some(index)
}

/// Whether git calls an index `name` that it is about to commit: the one it writes for
/// `git commit -a`, or for a commit of named files alone.
fn is_pending(name: &str) -> bool {
    name.strip_suffix(".lock")
        .is_some_and(|name| name == "index" || name.starts_with("next-index-"))
}

/// Which of the stand-ins that cost much ([`scripts::COSTLY`]) take the place of a hook that one
/// of `worktrees` has, as the git of an agent started with `given` finds it.
fn costly_had(
    given: (&[Inherited], &[(String, String)]),
    worktrees: &[&Path],
) -> Vec<&'static str> {
    let folder = |worktree: &&Path| {
        let asked = ["rev-parse", "--git-path", "hooks"];
        Some(worktree.join(git::printed_to(given, worktree, &asked)?))
    };
    let folders: Vec<PathBuf> = worktrees.iter().filter_map(folder).collect();
    let runs = |hook: PathBuf| {
        std::fs::metadata(hook)
            .is_ok_and(|found| found.is_file() && found.permissions().mode() & 0o111 != 0)
    };
    let mut had = scripts::COSTLY.to_vec();
    had.retain(|name| folders.iter().any(|folder| runs(folder.join(name))));
    had
}

/// Why git must not go on after `run`, in words for the agent whose git it is; `None` when it
/// may.
fn held_by(run: &HookRun) -> Option<String> {
    let hook = run.hook.as_str();
    let (undone, again) = match run.hook {
        PublishHook::Commit => ("Nothing was committed", "commit"),
        PublishHook::Push => ("Nothing was pushed", "push"),
    };
    match &run.state {
        HookState::Passed => None,
        HookState::Stopped {
            why: HookStop::User,
            ..
        } => Some(format!(
            "The user stopped the `{hook}` hook. {undone}: ask them before you try again."
        )),
        HookState::Stopped { reason, .. } => Some(format!("{reason} {undone}.")),
        HookState::Failed { reason } => {
            Some(format!("{reason} {undone}: fix that, then {again} again."))
        }
        // It is over by now, and what is not known to have passed holds.
        HookState::Waiting | HookState::Running => Some(format!("{undone}.")),
    }
}

impl Core {
    /// The hooks the git of the agent of `session`, which works in `task` and is started with
    /// `env`, is to go through, with the files that have it do so written; `None` where none is
    /// set, or where no front end said what serves Swarmed's tools, which is what git asks
    /// through.
    pub(crate) fn git_hooks_for(
        &self,
        (session, task): (&Session, &Task),
        env: &SecretEnv,
    ) -> Result<Option<GitHooks>> {
        let Some(executable) = self.tool_server.as_ref() else {
            return Ok(None);
        };
        let worktrees = self.worktrees_of(task)?;
        let repositories: Vec<(String, Vec<PublishHook>)> = worktrees
            .iter()
            .map(|(project, task)| {
                let config = self.config_in(&project.name, task.environment.as_deref());
                (project.name.clone(), hooks_in(&config))
            })
            .collect();
        if repositories.iter().all(|(_, hooks)| hooks.is_empty()) {
            return Ok(None);
        }
        // Nowhere to ask is said by the client, and refuses the commit, as any other silence.
        let socket = lock(&self.git_hooks)
            .as_ref()
            .map_or_else(PathBuf::new, |served| served.socket.clone());
        // What the user wrote for the agent in agents.toml is given to it last of all.
        let backend = self.agents_now().backend(&session.agent)?;
        let env = [env.0.as_slice(), &backend.account_env().0].concat();
        let inherited = config_set_back();
        let given = (inherited.as_slice(), env.as_slice());
        let version = git::printed_to(given, &task.worktree_path, &["version"]);
        let version = version.and_then(|printed| git::version_in(&printed));
        let paths: Vec<&Path> = worktrees
            .iter()
            .map(|(_, task)| task.worktree_path.as_path())
            .collect();
        let way = if version.is_some_and(|version| version >= HOOKS_IN_CONFIG) {
            Way::Beside
        } else {
            Way::InPlace(costly_had(given, &paths))
        };
        let written = Scripts {
            session: session.id,
            executable,
            socket: &socket,
            worktrees: paths,
        };
        let pairs = written.write(&self.private_dir(session.id).join("git"), &way)?;
        Ok(Some(GitHooks {
            pairs,
            repositories,
        }))
    }

    /// The worktrees an agent of `task` works in, each as its task with its repository: its own,
    /// or for a group's task those of its members. None in a chat.
    fn worktrees_of(&self, task: &Task) -> Result<Vec<(Project, Task)>> {
        let project = self.store().project_by_id(task.project_id)?;
        match project.filter(Project::has_repository) {
            Some(project) => Ok(vec![(project, task.clone())]),
            None => self.members_of(task),
        }
    }

    /// Runs the hook an agent's git asks for, with what it prints sent to `sink`. Returns why git
    /// must not go on, if it must not.
    async fn git_hook_run(&self, asked: Asked, sink: OutputSink<'_>) -> Result<Option<String>> {
        let task = self.task_of(&self.session(asked.session)?)?;
        let mut worktrees = self.worktrees_of(&task)?.into_iter();
        let here = worktrees.find(|(_, task)| same_folder(&task.worktree_path, &asked.worktree));
        let Some((project, task)) = here else {
            return Ok(Some(
                "This is no worktree of the task your session works in.".to_string(),
            ));
        };
        let index = match asked.hook {
            PublishHook::Commit => index_of_its_own(&task.worktree_path, asked.index).await,
            PublishHook::Push => None,
        };
        let hook = HookAsked {
            hook: asked.hook,
            session: Some(asked.session),
            index: index.as_deref(),
        };
        let run = self.publish_hook_run((&project, &task), hook, sink).await;
        Ok(run.as_ref().and_then(held_by))
    }
}

/// Sends the client `said`, on one line.
async fn tell(client: &mut OwnedWriteHalf, said: &Said) -> std::io::Result<()> {
    let mut line = serde_json::to_vec(said)?;
    line.push(b'\n');
    client.write_all(&line).await
}

/// What a client asks, `reading` being all it sends. One that takes longer than `within`, or says
/// more than [`ASKED_AT_MOST`] before the end of its line, has asked nothing.
async fn asked_by(
    reading: &mut (impl AsyncBufRead + Unpin),
    within: Duration,
) -> std::io::Result<Asked> {
    let mut line = Vec::new();
    let mut first = reading.take(ASKED_AT_MOST);
    tokio::time::timeout(within, first.read_until(b'\n', &mut line)).await??;
    Ok(serde_json::from_slice(&line)?)
}

/// Answers one connection of a client: runs the hook it asks for, and hands it what the hook
/// prints as it comes, then how it ended. A client that goes before that ends its hook, which is
/// stopped as this lets go of it.
pub(crate) async fn answer(core: Arc<Core>, stream: UnixStream) -> std::io::Result<()> {
    let (reading, mut client) = stream.into_split();
    let mut reading = BufReader::new(reading);
    let asked = asked_by(&mut reading, ASKED_WITHIN).await?;
    let (printed, mut lines) = unbounded_channel();
    let sink = |line: &str| {
        printed.send(line.to_string()).ok();
    };
    let mut running = pin!(core.git_hook_run(asked, &sink));
    // It says nothing more: whatever is read now, even nothing, is its going.
    let mut going = pin!(reading.read_u8());
    let ended = loop {
        tokio::select! {
            biased;
            Some(line) = lines.recv() => tell(&mut client, &Said::Line(line)).await?,
            ended = &mut running => break ended,
            _ = &mut going => return Ok(()),
        }
    };
    while let Ok(line) = lines.try_recv() {
        tell(&mut client, &Said::Line(line)).await?;
    }
    let held = ended.unwrap_or_else(|error| Some(error.to_string()));
    tell(&mut client, &Said::Over(held)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hooks(repositories: &[(&str, &[PublishHook])]) -> GitHooks {
        let named = |(name, hooks): &(&str, &[PublishHook])| ((*name).to_string(), hooks.to_vec());
        GitHooks {
            pairs: vec![],
            repositories: repositories.iter().map(named).collect(),
        }
    }

    #[test]
    fn an_agent_is_told_what_is_checked_and_never_to_go_past_it() {
        let both = [PublishHook::Commit, PublishHook::Push];
        let told = hooks(&[("demo", &both)]).guidance();
        assert!(told.contains("before each commit and each push, your own"));
        assert!(told.contains("Never go past it with `--no-verify`"));
        let told = hooks(&[("demo", &[PublishHook::Push])]).guidance();
        assert!(told.contains("before each push, your own"), "{told}");

        // Of a group's, each repository that has one is named.
        let one = [PublishHook::Commit];
        let told = hooks(&[("api", &one), ("docs", &[]), ("web", &both)]).guidance();
        let when = "before each commit in `api`, and each commit and each push in `web`, your";
        assert!(told.contains(when), "{told}");
    }

    #[tokio::test]
    async fn a_client_that_asks_nothing_soon_and_shortly_is_not_waited_for() {
        let asked = r#"{"session":1,"hook":"commit","worktree":"/one","index":null}"#;
        let soon = Duration::from_millis(50);
        let long = Duration::from_secs(30);
        let read = asked_by(&mut asked.as_bytes(), long).await.expect("asked");
        assert_eq!((read.session, read.hook), (1, PublishHook::Commit));
        assert!(asked_by(&mut "what\n".as_bytes(), long).await.is_err());
        assert!(asked_by(&mut "".as_bytes(), long).await.is_err());
        // Without an end, and still coming: no more than its share is read.
        let mut endless = BufReader::new(tokio::io::repeat(b' '));
        assert!(asked_by(&mut endless, long).await.is_err());
        // There, and silent.
        let (_client, silent) = tokio::io::duplex(64);
        let waited = asked_by(&mut BufReader::new(silent), soon).await;
        let error = waited.expect_err("given up on");
        assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    }

    #[test]
    fn only_an_index_git_is_about_to_commit_is_handed_on() {
        assert!(is_pending("index.lock"));
        assert!(is_pending("next-index-4711.lock"));
        for name in ["index", "HEAD", "HEAD.lock", "next-index-4711", "my.lock"] {
            assert!(!is_pending(name), "{name}");
        }
    }

    #[test]
    fn the_client_and_the_core_speak_in_lines_of_json() {
        let said = |said: &Said| serde_json::to_string(said).expect("serialises");
        assert_eq!(said(&Said::Line("a\nb".into())), r#"{"line":"a\nb"}"#);
        assert_eq!(said(&Said::Over(None)), r#"{"over":null}"#);
        let held = Said::Over(Some("no".into()));
        assert_eq!(said(&held), r#"{"over":"no"}"#);
        let read: Said = serde_json::from_str(&said(&held)).expect("reads");
        assert_eq!(read, held);
    }
}
