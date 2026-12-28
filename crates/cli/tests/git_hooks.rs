//! An agent's own git held by the repository's `commit` and `push` hooks, end to end: the git
//! on this machine, run in a task's worktree with the variables its agent was started with, and
//! the real `swarmed` as what git's hooks ask.
//!
//! They pass with whichever git is first on the `PATH`: one before 2.54 is held through
//! `core.hooksPath`, a later one through hooks in its configuration.

use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use swarmed_core::agent::{
    AcpBackend, AgentBackend, AgentEvent, AgentHandle, Auth, FakeBackend, InAuto, SessionSpec,
};
use swarmed_core::{
    AgentInfo, Core, HookRun, HookState, HookStop, NewTaskOptions, Paths, PublishHook, Result,
    SessionOptions, hooks,
};
use tempfile::TempDir;

const SWARMED: &str = env!("CARGO_BIN_EXE_swarmed");

/// An agent that remembers what it was started with.
#[derive(Debug, Default)]
struct Recorder {
    agent: FakeBackend,
    given: Mutex<Vec<SessionSpec>>,
}

impl Recorder {
    fn remember(&self, spec: SessionSpec) {
        self.given.lock().expect("not poisoned").push(spec);
    }
}

impl AgentBackend for Recorder {
    fn start(&self, spec: SessionSpec) -> Result<AgentHandle> {
        self.remember(spec.clone());
        self.agent.start(spec)
    }
}

/// Swarmed on data of its own, with the repository `demo`, which has a remote.
struct Home {
    dir: TempDir,
    core: Arc<Core>,
    agent: Arc<Recorder>,
}

/// How a program ended, and what it printed.
#[derive(Debug)]
struct Ran {
    well: bool,
    /// Its standard error.
    said: String,
    printed: String,
}

/// An agent's shell in a worktree: what it runs has the agent's variables.
#[derive(Clone)]
struct Shell {
    worktree: PathBuf,
    env: Vec<(String, String)>,
}

fn ran(command: &mut Command) -> Ran {
    let ran = command.stdin(Stdio::null()).output().expect("runs");
    Ran {
        well: ran.status.success(),
        said: String::from_utf8_lossy(&ran.stderr).into_owned(),
        printed: String::from_utf8_lossy(&ran.stdout).into_owned(),
    }
}

/// Runs the user's `git <args>` in `dir`, which has to go well, and returns what it printed.
fn git(dir: &Path, args: &[&str]) -> String {
    let ran = ran(Command::new("git").arg("-C").arg(dir).args(args));
    assert!(ran.well, "git {args:?}: {}", ran.said);
    ran.printed.trim().to_string()
}

fn repository(at: &Path) {
    std::fs::create_dir_all(at).expect("test setup");
    git(at, &["init", "--quiet", "-b", "main"]);
    git(at, &["config", "user.name", "Test"]);
    git(at, &["config", "user.email", "test@example.com"]);
    std::fs::write(at.join("README.md"), "one\n").expect("test setup");
    git(at, &["add", "."]);
    git(at, &["commit", "--quiet", "-m", "init"]);
}

/// Puts the script `body` at `path`, to be run. A child process puts it there: one this process
/// held open for writing would be inherited by a process another test starts at that moment,
/// and running it would then fail on Linux with "Text file busy".
fn script(path: &Path, body: &str) {
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("test setup");
    let source = path.with_extension("source");
    std::fs::write(&source, format!("#!/bin/sh\n{body}\n")).expect("test setup");
    let mut install = Command::new("install");
    let put = ran(install.args(["-m", "755"]).arg(&source).arg(path));
    assert!(put.well, "{}", put.said);
    std::fs::remove_file(&source).expect("test setup");
}

/// Waits until each of the scripts Swarmed itself has just written for the agent of `session`
/// can be run, which on Linux it cannot be while a process another test started holds it open
/// ([`script`]). Once one can be, it stays so. Run here, in no worktree and with no program to
/// find, they do nothing.
fn runnable(root: &Path, session: i64) {
    let folder = paths(root).data_dir.join("run/agents");
    let folder = folder.join(session.to_string()).join("git");
    let files = [folder.join("hooks"), folder].map(|folder| std::fs::read_dir(folder).ok());
    let files = files.into_iter().flatten().flatten();
    let paths = files.map(|file| file.expect("reads").path());
    for script in paths.filter(|path| path.is_file()) {
        let run = || {
            let mut script = Command::new(&script);
            script.current_dir("/").env("PATH", "");
            script.stdin(Stdio::null()).stderr(Stdio::null()).status()
        };
        let busy = |error: &std::io::Error| error.kind() == ErrorKind::ExecutableFileBusy;
        while run().is_err_and(|error| busy(&error)) {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn lines(path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines().map(str::to_string).collect()
}

impl Shell {
    fn command(&self, program: &str, args: &[&str]) -> Command {
        let mut command = Command::new(program);
        let env = self.env.iter().map(|(name, value)| (name, value));
        command.args(args).current_dir(&self.worktree).envs(env);
        command
    }

    /// Runs `git <args>`, with Swarmed answering meanwhile.
    async fn git(&self, args: &[&str]) -> Ran {
        self.run(self.command("git", args)).await
    }

    async fn run(&self, mut command: Command) -> Ran {
        let running = tokio::task::spawn_blocking(move || ran(&mut command));
        running.await.expect("no panic")
    }

    /// Commits a change to a file git knows and one it does not.
    async fn commit(&self, message: &str) -> Ran {
        std::fs::write(self.worktree.join("new.txt"), message).expect("writes");
        let added = self.git(&["add", "."]).await;
        assert!(added.well, "{}", added.said);
        self.git(&["commit", "--quiet", "-m", message]).await
    }

    fn last(&self) -> String {
        git(&self.worktree, &["log", "-1", "--format=%s"])
    }
}

impl Home {
    /// With the configuration `config` of `demo`, and its task `one`.
    async fn new(config: &str) -> Self {
        let dir = TempDir::new().expect("test setup");
        let root = dir.path().canonicalize().expect("test setup");
        let agent = Arc::new(Recorder::default());
        let backend: Arc<dyn AgentBackend> = Arc::<Recorder>::clone(&agent);
        let mut core = Core::with_backend(paths(&root), backend).expect("opens");
        core.set_tool_server(SWARMED.into());
        let core = Arc::new(core);
        core.serve_session_tools().expect("serves");
        let home = Self { dir, core, agent };
        home.repository("demo", config).await;
        home.task("demo", "one").await;
        home
    }

    fn root(&self) -> PathBuf {
        self.dir.path().canonicalize().expect("there")
    }

    fn at(&self, name: &str) -> PathBuf {
        self.root().join(name)
    }

    async fn repository(&self, name: &str, config: &str) {
        let (repository, remote) = (self.at(name), self.at(&format!("{name}.git")));
        repository_with_remote(&repository, &remote);
        self.core
            .project_add(&repository, None)
            .await
            .expect("test setup");
        self.configure(name, config);
    }

    fn configure(&self, name: &str, config: &str) {
        let file = paths(&self.root()).project_config(name);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("test setup");
        std::fs::write(file, config).expect("test setup");
    }

    async fn task(&self, project: &str, name: &str) {
        let made = self
            .core
            .task_new(project, name, NewTaskOptions::default(), &hooks::discard);
        made.await.expect("test setup");
    }

    /// Starts an agent in task `task` of `project`. Returns its session's number and its shell.
    fn agent(&self, project: &str, task: &str) -> (i64, Shell) {
        let session = self
            .core
            .session_new(project, task, &SessionOptions::default())
            .expect("creates");
        self.core
            .session_start(session.id, Auth::Subscription)
            .expect("starts");
        let given = self.agent.given.lock().expect("not poisoned");
        let spec = given.last().expect("started");
        let shell = Shell {
            worktree: spec.cwd.clone(),
            env: spec.env.0.clone(),
        };
        drop(given);
        runnable(&self.root(), session.id);
        (session.id, shell)
    }

    /// The user's own shell in the worktree of `demo`'s task `one`.
    fn users(&self) -> Shell {
        let (_, task) = self.core.task("demo", "one").expect("there");
        Shell {
            worktree: task.worktree_path,
            env: vec![],
        }
    }

    /// The names of the pairs of git's configuration the last agent started was given.
    fn keys(&self) -> Vec<String> {
        let given = self.agent.given.lock().expect("not poisoned");
        let env = given.last().expect("started").env.0.clone();
        drop(given);
        let named =
            |(name, key): (String, String)| name.starts_with("GIT_CONFIG_KEY").then_some(key);
        env.into_iter().filter_map(named).collect()
    }

    /// The latest hook of `demo`'s task `one`.
    fn run(&self) -> Option<HookRun> {
        let mut runs = self.core.task_hook_runs("demo", "one").expect("reads");
        runs.pop()
    }

    /// `swarmed <args>` on this data, in `shell`.
    async fn swarmed(&self, shell: &Shell, args: &[&str]) -> Ran {
        shell.run(self.swarmed_in(shell, args)).await
    }

    fn swarmed_in(&self, shell: &Shell, args: &[&str]) -> Command {
        let root = self.root();
        let mut command = shell.command(SWARMED, args);
        command
            .env("SWARMED_FAKE_AGENT", "1")
            .env("SWARMED_DATA_DIR", root.join("data"))
            .env("SWARMED_WORKTREES_DIR", root.join("worktrees"))
            .env("SWARMED_CLAUDE_CONFIG", root.join("claude.json"))
            .env("SWARMED_CODEX_CONFIG", root.join("codex.toml"))
            .env("SWARMED_OPENCODE_CONFIG_DIR", root.join("opencode"))
            .env("SWARMED_GROK_CONFIG", root.join("grok.toml"))
            .env("SWARMED_CURSOR_MCP", root.join("cursor.json"));
        command
    }
}

fn paths(root: &Path) -> Paths {
    Paths {
        data_dir: root.join("data"),
        worktrees_root: root.join("worktrees"),
        claude_config: root.join("claude.json"),
        codex_config: root.join("codex.toml"),
        opencode_config_dir: root.join("opencode"),
        grok_config: root.join("grok.toml"),
        cursor_mcp: root.join("cursor.json"),
        chrome_caches: None,
    }
}

fn repository_with_remote(at: &Path, remote: &Path) {
    repository(at);
    let remote = remote.to_string_lossy();
    git(at, &["init", "--quiet", "--bare", "-b", "main", &remote]);
    git(at, &["remote", "add", "origin", &remote]);
    git(at, &["push", "--quiet", "-u", "origin", "main"]);
}

/// The names of what `shell`'s branch has on the remote.
fn pushed(shell: &Shell) -> String {
    let branch = git(&shell.worktree, &["branch", "--show-current"]);
    git(&shell.worktree, &["ls-remote", "origin", &branch])
}

/// Waits until `check` holds, for as long as a slow machine may need.
async fn soon(mut check: impl FnMut() -> bool) {
    for _ in 0..400 {
        if check() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("it never came to pass");
}

#[tokio::test]
async fn a_failing_hook_stops_an_agents_commit_and_push_and_says_why() {
    let home = Home::new("[hooks]\ncommit = 'echo not formatted; exit 3'\n").await;
    let (session, shell) = home.agent("demo", "one");
    let held = shell.commit("feat: one").await;
    assert!(!held.well);
    assert!(held.said.starts_with("not formatted\n"), "{}", held.said);
    let why = "Swarmed: `commit` failed: it exited with status 3. Nothing was committed: fix that, \
               then commit again.";
    assert!(held.said.contains(why), "{}", held.said);
    assert_eq!(shell.last(), "init");
    let run = home.run().expect("shown to the user too");
    assert_eq!(
        (run.hook, run.session),
        (PublishHook::Commit, Some(session))
    );
    assert!(matches!(run.state, HookState::Failed { .. }));

    // Changed, it holds as it is now, without the agent starting again.
    let passing = "[hooks]\ncommit = 'git diff --cached --name-only'\npush = 'echo red; exit 1'\n";
    home.configure("demo", passing);
    let passed = shell.commit("feat: one").await;
    assert!(passed.well, "{}", passed.said);
    assert_eq!(passed.said, "new.txt\n");
    assert_eq!(shell.last(), "feat: one");

    let held = shell
        .git(&["push", "--quiet", "-u", "origin", "HEAD"])
        .await;
    assert!(!held.well);
    assert!(
        held.said.starts_with("red\nSwarmed: `push` failed"),
        "{}",
        held.said
    );
    assert_eq!(pushed(&shell), "");
    // A tag is pushed too.
    git(&shell.worktree, &["tag", "v1"]);
    assert!(!shell.git(&["push", "--quiet", "origin", "v1"]).await.well);

    home.configure("demo", "[hooks]\npush = 'git log -1 --format=%s'\n");
    let passed = shell
        .git(&["push", "--quiet", "-u", "origin", "HEAD"])
        .await;
    assert!(passed.well, "{}", passed.said);
    assert_eq!(passed.said, "feat: one\n");
    assert_ne!(pushed(&shell), "");
}

#[tokio::test]
async fn a_push_that_sends_nothing_is_passed_over_and_so_is_another_repository() {
    let home = Home::new("[hooks]\npush = 'exit 1'\ncommit = 'exit 1'\n").await;
    let (_, shell) = home.agent("demo", "one");
    // The user's own git is not held.
    git(
        &shell.worktree,
        &["push", "--quiet", "-u", "origin", "HEAD:old"],
    );
    let up_to_date = shell.git(&["push", "origin", "HEAD:old"]).await;
    assert!(up_to_date.well, "{}", up_to_date.said);
    let deleted = shell.git(&["push", "--quiet", "origin", ":old"]).await;
    assert!(deleted.well, "{}", deleted.said);
    // One that a test suite makes inside the worktree, with a hook of its own.
    let inside = Shell {
        worktree: shell.worktree.join("made"),
        ..shell.clone()
    };
    repository_with_remote(&inside.worktree, &home.at("made.git"));
    let mark = home.at("mark");
    let own = format!("echo ran > '{}'", mark.display());
    script(&inside.worktree.join(".git/hooks/pre-commit"), &own);
    let committed = inside.commit("theirs").await;
    assert!(committed.well, "{}", committed.said);
    assert!(mark.exists());
    let pushed = inside.git(&["push", "--quiet", "origin", "main"]).await;
    assert!(pushed.well, "{}", pushed.said);
    assert_eq!(home.run(), None);
    assert!(!shell.commit("ours").await.well);
}

#[tokio::test]
async fn the_hooks_of_the_repository_run_after_it_wherever_they_are_kept() {
    let home = Home::new("").await;
    let order = home.at("order");
    let note = |what: &str| format!("echo \"{what}\" >> '{}'", order.display());
    let hooks = format!(
        "[hooks]\ncommit = '''{}'''\npush = '''{}'''\n",
        note("commit"),
        note("push")
    );
    home.configure("demo", &hooks);
    let (_, shell) = home.agent("demo", "one");
    let own = |folder: &Path, tag: &str| {
        script(
            &folder.join("pre-commit"),
            &note(&format!("{tag} pre-commit")),
        );
        let message = format!("{tag} commit-msg $(cat \"$1\")");
        script(&folder.join("commit-msg"), &note(&message));
        let refs = format!("{tag} pre-push $1 $(cut -d' ' -f1)");
        script(&folder.join("pre-push"), &note(&refs));
    };
    own(&home.at("demo/.git/hooks"), "git's");
    let config = std::fs::read_to_string(home.at("demo/.git/config")).expect("reads");

    let committed = shell.commit("one").await;
    assert!(committed.well, "{}", committed.said);
    let push = ["push", "--quiet", "origin", "HEAD:refs/heads/sent"];
    let sent = shell.git(&push).await;
    assert!(sent.well, "{}", sent.said);
    let expected = [
        "commit",
        "git's pre-commit",
        "git's commit-msg one",
        "push",
        "git's pre-push origin HEAD",
    ];
    assert_eq!(lines(&order), expected);
    // Nothing of Swarmed's is in the repository.
    let kept = std::fs::read_to_string(home.at("demo/.git/config")).expect("reads");
    assert_eq!(kept, config);

    // In a folder of the repository's own, as hook managers keep them.
    std::fs::remove_file(&order).expect("there");
    own(&shell.worktree.join(".hooks"), "its");
    git(&shell.worktree, &["config", "core.hooksPath", ".hooks"]);
    let committed = shell.commit("two").await;
    assert!(committed.well, "{}", committed.said);
    let sent = shell.git(&push).await;
    assert!(sent.well, "{}", sent.said);
    let expected = expected.map(|line| line.replace("git's", "its").replace("one", "two"));
    assert_eq!(lines(&order), expected);

    // One of the repository's that fails stops it as ever.
    script(&shell.worktree.join(".hooks/pre-commit"), "exit 1");
    assert!(!shell.commit("three").await.well);
    assert_eq!(shell.last(), "two");
}

#[tokio::test]
async fn what_is_about_to_be_committed_is_seen_whichever_way_it_is_committed() {
    let home = Home::new("[hooks]\ncommit = 'git diff --cached --name-only'\n").await;
    let (_, shell) = home.agent("demo", "one");
    assert!(shell.commit("one").await.well);
    let change = |name: &str, text: &str| {
        std::fs::write(shell.worktree.join(name), text).expect("writes");
    };
    // Neither is staged: git has an index of its own for each of these.
    change("README.md", "two\n");
    change("new.txt", "two\n");
    let only = shell
        .git(&["commit", "--quiet", "-m", "two", "README.md"])
        .await;
    assert_eq!((only.well, only.said.as_str()), (true, "README.md\n"));
    let all = shell.git(&["commit", "--quiet", "-am", "three"]).await;
    assert_eq!((all.well, all.said.as_str()), (true, "new.txt\n"));
    // An amend is a commit too, though it differs in nothing from the one it takes the place of.
    let before = home.run().expect("ran").id;
    let amended = shell
        .git(&["commit", "--quiet", "--amend", "-m", "four"])
        .await;
    assert_eq!((amended.well, amended.said.as_str()), (true, ""));
    assert_eq!(home.run().expect("ran").id, before + 1);
}

#[tokio::test]
async fn a_hook_that_makes_a_repository_of_its_own_writes_nothing_into_the_commit() {
    // As a test suite does, once it has let go of the index git commits from.
    let hook = "set -e\nunset GIT_INDEX_FILE\ngit init --quiet ../made\ncd ../made\n\
                echo theirs > theirs.txt\ngit add .\n\
                git -c user.name=Test -c user.email=test@example.com commit --quiet -m theirs";
    let home = Home::new(&format!("[hooks]\ncommit = '''\n{hook}'''\n")).await;
    let (_, shell) = home.agent("demo", "one");
    std::fs::write(shell.worktree.join("README.md"), "two\n").expect("writes");
    let committed = shell.git(&["commit", "--quiet", "-am", "two"]).await;
    assert!(committed.well, "{}", committed.said);
    let of_commit = |dir: &Path| {
        let shown = ["show", "--name-only", "--format=%s", "HEAD"];
        git(dir, &shown)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert_eq!(of_commit(&shell.worktree), "two README.md");
    assert_eq!(git(&shell.worktree, &["status", "--porcelain"]), "");
    let made = shell.worktree.with_file_name("made");
    assert_eq!(of_commit(&made), "theirs theirs.txt");
}

#[tokio::test]
async fn a_hook_git_runs_all_the_time_is_run_where_the_repository_has_one() {
    let home = Home::new("").await;
    // Whichever git is here, the agent's is one that Swarmed stands in for hooks of.
    let path = path_with_git(&home.at("old"), "2.30.2");
    home.configure(
        "demo",
        &format!("[env]\nPATH = '{path}'\n[hooks]\ncommit = 'true'\n"),
    );
    let stands_in = |session: i64, name: &str| {
        let folder = paths(&home.root()).data_dir.join("run/agents");
        let folder = folder.join(session.to_string()).join("git/hooks");
        assert!(folder.join("pre-commit").exists());
        folder.join(name).exists()
    };
    let (session, _) = home.agent("demo", "one");
    assert!(!stands_in(session, "reference-transaction"));
    assert!(!stands_in(session, "post-index-change"));

    let ran = home.at("ran");
    let own = home.at("demo/.git/hooks");
    let note = |what: &str| format!("echo {what} >> '{}'", ran.display());
    script(&own.join("reference-transaction"), &note("moved"));
    script(&own.join("post-index-change"), &note("staged"));
    let (session, shell) = home.agent("demo", "one");
    assert!(stands_in(session, "reference-transaction"));
    assert!(stands_in(session, "post-index-change"));
    let committed = shell.commit("one").await;
    assert!(committed.well, "{}", committed.said);
    let ran = lines(&ran);
    for what in ["moved", "staged"] {
        assert!(ran.iter().any(|line| line == what), "{what}: {ran:?}");
    }
}

#[tokio::test]
async fn swarmed_itself_in_an_agents_shell_runs_each_hook_once() {
    let home = Home::new("").await;
    let ran = home.at("ran");
    let note = |what: &str| format!("echo {what} >> '{}'", ran.display());
    // With a pair of git's configuration that the environment sets for itself.
    let config = format!(
        "[env]\nGIT_CONFIG_COUNT = '1'\nGIT_CONFIG_KEY_0 = 'user.name'\n\
         GIT_CONFIG_VALUE_0 = 'Someone'\n[hooks]\ncommit = '''{}'''\npush = '''{}'''\n",
        note("commit"),
        note("push")
    );
    home.configure("demo", &config);
    let (_, shell) = home.agent("demo", "one");
    let own = home.at("demo/.git/hooks");
    script(&own.join("pre-commit"), &note("own"));
    script(&own.join("pre-push"), &note("own"));

    std::fs::write(shell.worktree.join("new.txt"), "new\n").expect("writes");
    let commit = ["task", "commit", "demo", "one", "-m", "feat: one"];
    let committed = home.swarmed(&shell, &commit).await;
    assert!(committed.well, "{}", committed.said);
    let pushed = home.swarmed(&shell, &["task", "push", "demo", "one"]).await;
    assert!(pushed.well, "{}", pushed.said);
    assert_eq!(lines(&ran), ["commit", "own", "push", "own"]);
    // What the environment sets still holds, there and in the agent's own git.
    let author = || git(&shell.worktree, &["log", "-1", "--format=%an"]);
    assert_eq!(author(), "Someone");
    assert!(shell.commit("feat: two").await.well);
    assert_eq!(author(), "Someone");
    assert_eq!(lines(&ran)[4..], ["commit", "own"]);
}

#[tokio::test]
async fn an_agent_of_a_group_is_held_by_the_hooks_of_each_repository() {
    let home = Home::new("[hooks]\ncommit = 'echo of demo; exit 1'\n").await;
    home.repository("web", "").await;
    let members = ["demo", "web"].map(str::to_string);
    home.core.group_add("shop", &members).expect("groups them");
    home.task("shop", "login").await;
    let (_, shell) = home.agent("shop", "login");
    let (_, task) = home.core.task("shop", "login").expect("there");
    let members = home.core.group_task_members(&task).expect("reads");
    let of = |name: &str| {
        let member = members.iter().find(|member| member.repository == name);
        Shell {
            worktree: member.expect("a member").task.worktree_path.clone(),
            ..shell.clone()
        }
    };
    let held = of("demo").commit("one").await;
    assert!(!held.well);
    assert!(held.said.starts_with("of demo\n"), "{}", held.said);
    let free = of("web").commit("one").await;
    assert!(free.well, "{}", free.said);
    // Set later beside another, it holds too.
    home.configure("web", "[hooks]\ncommit = 'echo of web; exit 1'\n");
    let held = of("web").commit("two").await;
    assert!(held.said.starts_with("of web\n"), "{}", held.said);
}

#[tokio::test]
async fn one_whose_agents_command_is_killed_ends_and_one_the_user_stops_is_said_to_be() {
    let hook = "sleep 300 & echo $! > ../sleeping; wait";
    let home = Home::new(&format!("[hooks]\ncommit = '''{hook}'''\n")).await;
    let (_, shell) = home.agent("demo", "one");
    let sleeping = shell.worktree.with_file_name("sleeping");
    let begun = || !lines(&sleeping).is_empty();

    let commit = ["commit", "--quiet", "--allow-empty", "-m", "one"];
    let mut command = shell.command("git", &commit);
    let mut git = command.process_group(0).spawn().expect("runs");
    soon(begun).await;
    let started = lines(&sleeping).remove(0);
    let kill = |args: &[&str]| ran(Command::new("kill").args(args)).well;
    assert!(kill(&["-9", "--", &format!("-{}", git.id())]));
    git.wait().expect("ends");
    soon(|| home.run().is_some_and(|run| run.state.over())).await;
    let gone = home.run().expect("there").state;
    assert!(
        matches!(
            gone,
            HookState::Stopped {
                why: HookStop::Gone,
                ..
            }
        ),
        "{gone:?}"
    );
    assert!(!kill(&["-0", &started]), "what the hook started runs on");

    std::fs::remove_file(&sleeping).expect("there");
    let stopping = async {
        soon(begun).await;
        let run = home.run().expect("under way");
        let stopped = home.core.task_hook_stop("demo", "one", run.id);
        stopped.await.expect("stops");
    };
    let (held, ()) = tokio::join!(shell.git(&commit), stopping);
    assert!(!held.well);
    assert!(
        held.said.contains("The user stopped the `commit` hook."),
        "{}",
        held.said
    );
    assert_eq!(shell.last(), "init");
}

#[tokio::test]
async fn an_agents_that_failed_is_still_told_of_once_the_user_went_past_their_own() {
    let home = Home::new("[hooks]\ncommit = 'exit 1'\n").await;
    let (session, shell) = home.agent("demo", "one");
    assert!(!shell.commit("one").await.well);
    let past = home
        .core
        .task_commit("demo", "one", "one", true, &hooks::discard);
    past.await.expect("goes on");
    assert_eq!(shell.last(), "one");
    let run = home.run().expect("the agent went past nothing");
    assert_eq!(run.session, Some(session));
}

/// Whether `kill` could do what `args` say.
fn kill(args: &[&str]) -> bool {
    ran(Command::new("kill").args(args)).well
}

/// Sends the process `id` a signal, and a second time while its hook is still ending if so.
async fn signalled(id: &str, signal: &str, twice: bool) {
    assert!(kill(&[signal, id]));
    if twice {
        // Apart, or the two are one to it.
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(kill(&[signal, id]));
    }
}

#[tokio::test]
async fn swarmed_told_to_end_ends_its_hook_with_everything_it_started() {
    let home = Home::new("").await;
    let sleeping = home.at("sleeping");
    // It takes a moment to end, as one that cleans up after itself.
    let hook = format!(
        "trap 'sleep 0.5; exit 1' TERM\nsleep 300 & echo $! > '{}'; wait",
        sleeping.display()
    );
    home.configure("demo", &format!("[hooks]\ncommit = '''\n{hook}'''\n"));
    let shell = home.users();
    std::fs::write(shell.worktree.join("new.txt"), "new\n").expect("writes");
    // The first two can come twice, and are heeded once.
    for (signal, twice) in [("-TERM", true), ("-HUP", true), ("-INT", false)] {
        let mut command = home.swarmed_in(&shell, &["task", "commit", "demo", "one", "-m", "one"]);
        let piped = command.stdin(Stdio::null()).stdout(Stdio::null());
        let running = piped.stderr(Stdio::piped()).spawn().expect("runs");
        soon(|| !lines(&sleeping).is_empty()).await;
        let started = lines(&sleeping).remove(0);
        signalled(&running.id().to_string(), signal, twice).await;
        let ended = tokio::task::spawn_blocking(move || running.wait_with_output());
        let ended = ended.await.expect("no panic").expect("ends");
        let said = String::from_utf8_lossy(&ended.stderr);
        // By itself, having said so, and not by the signal.
        assert_eq!(ended.status.code(), Some(1), "{signal}: {said}");
        assert!(said.contains("Nothing was committed."), "{signal}: {said}");
        assert!(
            !kill(&["-0", &started]),
            "{signal}: what the hook started runs on"
        );
        std::fs::remove_file(&sleeping).expect("there");
    }
    assert_eq!(shell.last(), "init");
}

/// What a client that says `said` is answered at `socket` until it is let go of.
async fn answered(socket: &Path, said: Vec<u8>) -> String {
    let mut client = UnixStream::connect(socket).expect("answers");
    let answering = tokio::task::spawn_blocking(move || {
        let mut answer = vec![];
        let waits = client.set_read_timeout(Some(Duration::from_secs(30)));
        waits.expect("sets");
        // It can be let go of before it has said all of it.
        client.write_all(&said).ok();
        client.read_to_end(&mut answer).ok();
        String::from_utf8_lossy(&answer).into_owned()
    });
    answering.await.expect("no panic")
}

#[tokio::test]
async fn a_client_that_asks_nothing_right_runs_no_hook_and_holds_up_no_other() {
    let home = Home::new("[hooks]\ncommit = 'echo looked'\n").await;
    let (session, shell) = home.agent("demo", "one");
    let hold = format!("data/run/agents/{session}/git/hold");
    let hold = std::fs::read_to_string(home.at(&hold)).expect("reads");
    let socket = hold.split("SWARMED_GIT_SOCKET=").nth(1).expect("named");
    let socket = socket.split_whitespace().next().expect("named");
    let socket = PathBuf::from(socket.trim_matches('\''));

    // One says nothing for as long as it is there.
    let _silent = UnixStream::connect(&socket).expect("answers");
    let endless = vec![b' '; 1024 * 1024];
    for said in [b"what\n".to_vec(), b"{}\n".to_vec(), endless] {
        assert_eq!(answered(&socket, said).await, "");
    }
    assert_eq!(home.run(), None);
    let committed = shell.commit("one").await;
    assert_eq!(
        (committed.well, committed.said.as_str()),
        (true, "looked\n")
    );
}

#[tokio::test]
async fn while_swarmed_cannot_be_asked_nothing_is_committed_but_for_no_verify() {
    let home = Home::new("[hooks]\ncommit = 'true'\n").await;
    let (_, shell) = home.agent("demo", "one");
    home.core.leave().await;
    let held = shell.commit("one").await;
    assert!(!held.well);
    let why = "Swarmed: It could not be asked to run the `commit` hook, so nothing was committed";
    assert!(held.said.contains(why), "{}", held.said);
    // Said plainly in the docs: it ends forgetting, and is no lock.
    let past = ["commit", "--quiet", "--no-verify", "-m", "one"];
    assert!(shell.git(&past).await.well);
}

/// How a git of `version` is told: the names of the pairs it is given.
fn told(version: &str) -> &'static [&'static str] {
    let mut numbers = version.trim_start_matches("git version ").split('.');
    let mut number = || numbers.next().and_then(|number| number.parse::<u32>().ok());
    if (number(), number()) >= (Some(2), Some(54)) {
        &[
            "hook.swarmed-commit.command",
            "hook.swarmed-commit.event",
            "hook.swarmed-push.command",
            "hook.swarmed-push.event",
        ]
    } else {
        &["core.hooksPath"]
    }
}

/// A `PATH` whose first git says it is of `version`, and else is the git here.
fn path_with_git(folder: &Path, version: &str) -> String {
    let here = ran(Command::new("sh").args(["-c", "command -v git"])).printed;
    let here = here.trim();
    let body = format!(
        "[ \"$1\" = version ] && echo 'git version {version}' && exit\nexec '{here}' \"$@\""
    );
    script(&folder.join("git"), &body);
    let path = std::env::var("PATH").expect("set");
    format!("{}:{path}", folder.display())
}

#[tokio::test]
async fn an_agent_is_given_and_told_of_hooks_only_where_there_are_any() {
    let home = Home::new("").await;
    let guidance = || {
        let given = home.agent.given.lock().expect("not poisoned");
        let guidance = given.last().expect("started").append_system_prompt.clone();
        guidance.unwrap_or_default()
    };
    home.agent("demo", "one");
    assert!(home.keys().is_empty(), "{:?}", home.keys());
    assert!(!guidance().contains("--no-verify"), "{}", guidance());

    home.configure("demo", "[hooks]\npush = 'make test'\n");
    home.agent("demo", "one");
    let said = guidance();
    assert!(said.contains("before each push, your own"), "{said}");
    // As the git here takes them.
    assert_eq!(home.keys(), told(&git(&home.root(), &["version"])));
}

#[tokio::test]
async fn it_is_the_git_the_agent_finds_that_decides_how_it_is_told() {
    let home = Home::new("").await;
    for version in ["2.30.2", "2.60.0"] {
        let path = path_with_git(&home.at(version), version);
        let config = format!("[env]\nPATH = '{path}'\n[hooks]\ncommit = 'exit 1'\n");
        home.configure("demo", &config);
        home.agent("demo", "one");
        assert_eq!(home.keys(), told(version), "{version}");
    }
}

/// Swarmed on data in `root`, with an agent started with `env` that speaks the Agent Client
/// Protocol and runs git itself, and a task `one` in `demo`, whose `commit` hook always fails.
async fn with_scripted_agent(root: &Path, env: Vec<(String, String)>) -> Arc<Core> {
    let mut core =
        Core::with_backend(paths(root), Arc::new(FakeBackend::default())).expect("opens");
    core.set_tool_server(SWARMED.into());
    let agent = "../core/tests/fixtures/fake_acp_agent.py";
    let agent = Path::new(env!("CARGO_MANIFEST_DIR")).join(agent);
    let info = AgentInfo {
        id: "scripted".into(),
        name: "Scripted".into(),
        models: vec![],
        model_default: None,
        account_models: std::collections::BTreeMap::new(),
        default_model: None,
        hears_mid_turn: false,
        sends_to_background: false,
        usage: None,
    };
    let backend = AcpBackend {
        program: "python3".into(),
        args: vec![agent.to_string_lossy().into_owned()],
        env,
        default_model: None,
        in_auto: InAuto::AsksNothing,
    };
    core.add_agent(info, Arc::new(backend));
    let core = Arc::new(core);
    core.serve_session_tools().expect("serves");
    let demo = root.join("demo");
    repository(&demo);
    core.project_add(&demo, None).await.expect("test setup");
    let config = paths(root).project_config("demo");
    std::fs::create_dir_all(config.parent().expect("a folder")).expect("test setup");
    std::fs::write(config, "[hooks]\ncommit = 'echo not today; exit 1'\n").expect("test setup");
    let made = core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard);
    made.await.expect("test setup");
    core
}

/// What the scripted agent of `core`, whose data is in `root`, says once it has run
/// `git <args>` in the task.
async fn scripted_git(root: &Path, core: &Core, args: &str) -> String {
    let options = SessionOptions {
        agent: Some("scripted".to_string()),
        ..SessionOptions::default()
    };
    let session = core.session_new("demo", "one", &options).expect("creates");
    let mut bus = core.subscribe();
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    runnable(root, session.id);
    core.session_send(session.id, &format!("git: {args}"))
        .expect("sends");
    let mut heard = Vec::new();
    while !matches!(heard.last(), Some(AgentEvent::TurnDone { .. })) {
        let next = tokio::time::timeout(Duration::from_secs(30), bus.recv());
        heard.push(next.await.expect("answers").expect("published").event);
    }
    let texts = heard.iter().filter_map(|event| match event {
        AgentEvent::Text { text } => Some(text.as_str()),
        _ => None,
    });
    texts.collect()
}

/// Any agent there is: one that speaks the Agent Client Protocol, which runs git itself.
#[tokio::test]
async fn an_agent_on_the_agent_client_protocol_is_held_alike() {
    let dir = TempDir::new().expect("test setup");
    let root = dir.path().canonicalize().expect("test setup");
    let core = with_scripted_agent(&root, vec![]).await;
    let said = scripted_git(&root, &core, "commit --quiet --allow-empty -m one").await;
    assert!(
        said.starts_with("git ended with 1: not today\nSwarmed: `commit` failed"),
        "{said}"
    );
    let (_, task) = core.task("demo", "one").expect("there");
    assert_eq!(
        git(&task.worktree_path, &["log", "-1", "--format=%s"]),
        "init"
    );
}

/// What the user wrote for an agent in `agents.toml` is given to it last of all.
#[tokio::test]
async fn an_agents_own_path_decides_which_git_it_is() {
    for version in ["2.30.2", "2.60.0"] {
        let dir = TempDir::new().expect("test setup");
        let root = dir.path().canonicalize().expect("test setup");
        let path = path_with_git(&root.join("bin"), version);
        let core = with_scripted_agent(&root, vec![("PATH".to_string(), path)]).await;
        let listed = scripted_git(&root, &core, "config --name-only --list").await;
        let given = |key: &&str| listed.contains(&key.to_lowercase());
        let all = [told("2.30"), told("2.60")].concat();
        let given: Vec<&str> = all.into_iter().filter(given).collect();
        assert_eq!(given, told(version), "{listed}");
    }
}
