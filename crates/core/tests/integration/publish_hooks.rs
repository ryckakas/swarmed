//! The `commit` and `push` hooks: what they hold, what they are given, and how they are
//! stopped, limited and told. What a proposal of one shows is in `peers.rs`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::json;
use swarmed_core::agent::AgentEvent;
use swarmed_core::{
    Core, Environment, Error, HookRun, HookState, HookStop, NewTaskOptions, PublishHook, Published,
    RemoveOptions, Result, SessionEvent, hooks,
};
use tokio::sync::broadcast::Receiver;

use crate::common::{Fixture, core_with_project, fixture, git, write_config};

const BOTH: [PublishHook; 2] = [PublishHook::Commit, PublishHook::Push];

/// A hook that starts a program of its own and never ends.
const NEVER_ENDS: &str = "echo begun; sleep 300 & echo $! > sleeping.pid; wait";

/// A repository `demo` with a remote, and in it the task `one`, with a file to commit.
struct Work {
    fx: Fixture,
    core: Arc<Core>,
}

/// What git prints for `args` in `dir`.
fn printed(dir: &Path, args: &[&str]) -> String {
    let ran = Command::new("git").arg("-C").arg(dir).args(args).output();
    String::from_utf8_lossy(&ran.expect("test setup").stdout).into_owned()
}

/// A config whose `hook` is `command`.
fn config(hook: PublishHook, command: &str) -> String {
    format!("[hooks]\n{} = '''\n{command}'''\n", hook.as_str())
}

impl Work {
    async fn new(config: &str) -> Self {
        let fx = fixture();
        write_config(&fx, config);
        let root = fx.repo.parent().expect("test setup").to_path_buf();
        let bare = ["init", "--quiet", "--bare", "-b", "main", "remote.git"];
        git(&root, &bare);
        let remote = root.join("remote.git");
        let remote = remote.to_string_lossy();
        git(&fx.repo, &["remote", "add", "origin", &remote]);
        git(&fx.repo, &["push", "--quiet", "-u", "origin", "main"]);
        let core = Arc::new(core_with_project(&fx).await);
        let work = Self { fx, core };
        work.task("one", None).await;
        work
    }

    async fn task(&self, name: &str, environment: Option<&str>) {
        let options = NewTaskOptions {
            environment: environment.map_or_else(Default::default, |name| {
                swarmed_core::EnvironmentChoice::Named(name.to_string())
            }),
            ..NewTaskOptions::default()
        };
        let made = self.core.task_new("demo", name, options, &hooks::discard);
        let task = made.await.expect("test setup");
        std::fs::write(task.worktree_path.join("new.txt"), "new\n").expect("test setup");
    }

    fn worktree(&self, name: &str) -> PathBuf {
        let (_, task) = self.core.task("demo", name).expect("there");
        task.worktree_path
    }

    /// Asks for what `hook` stands before in task `name`, with what it is to push committed.
    async fn publish(
        &self,
        name: &str,
        hook: PublishHook,
        past_hook: bool,
        sink: hooks::OutputSink<'_>,
    ) -> Result<Published> {
        match hook {
            PublishHook::Commit => {
                let commit = self
                    .core
                    .task_commit("demo", name, "feat: new", past_hook, sink);
                commit.await
            }
            PublishHook::Push => {
                let worktree = self.worktree(name);
                git(&worktree, &["add", "new.txt"]);
                git(&worktree, &["commit", "--quiet", "-m", "feat: new"]);
                self.core.task_push("demo", name, past_hook, sink).await
            }
        }
    }

    /// Whether what `hook` stands before was done in task `name`.
    fn done(&self, name: &str, hook: PublishHook) -> bool {
        let worktree = self.worktree(name);
        match hook {
            PublishHook::Commit => {
                printed(&worktree, &["log", "-1", "--format=%s"]).trim() == "feat: new"
            }
            PublishHook::Push => {
                let branch = printed(&worktree, &["branch", "--show-current"]);
                !printed(&worktree, &["ls-remote", "origin", branch.trim()]).is_empty()
            }
        }
    }

    fn runs(&self, name: &str) -> Vec<HookRun> {
        self.core.task_hook_runs("demo", name).expect("reads")
    }

    /// The latest of them.
    fn run(&self, name: &str) -> Option<HookRun> {
        self.runs(name).pop()
    }

    /// Starts a commit in task `one` whose hook never ends by itself. Returns the number of the
    /// program the hook started, too.
    async fn begun(&self) -> (tokio::task::JoinHandle<Result<Published>>, String) {
        let core = Arc::clone(&self.core);
        let committing = tokio::spawn(async move {
            let commit = core.task_commit("demo", "one", "feat: new", false, &hooks::discard);
            commit.await
        });
        let pid = written_soon(&self.worktree("one").join("sleeping.pid")).await;
        (committing, pid)
    }
}

/// The run that held what was asked for.
fn held(published: Result<Published>) -> HookRun {
    match published.expect("an answer") {
        Published::Held { run } => run,
        Published::Done => panic!("nothing held it"),
    }
}

fn stopped(run: &HookRun) -> Option<HookStop> {
    match run.state {
        HookState::Stopped { why, .. } => Some(why),
        _ => None,
    }
}

/// Waits until `check` holds, for as long as a hook may take to get there on a slow machine.
async fn soon(mut check: impl FnMut() -> bool) {
    for _ in 0..400 {
        if check() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("it never came to pass");
}

/// What `file` holds once something wrote a line into it.
async fn written_soon(file: &Path) -> String {
    let read = || std::fs::read_to_string(file).unwrap_or_default();
    soon(|| read().ends_with('\n')).await;
    read().trim().to_string()
}

fn alive(pid: &str) -> bool {
    let asked = Command::new("kill").args(["-0", pid]).output();
    asked.is_ok_and(|asked| asked.status.success())
}

/// The reports of hooks published so far.
fn reports(bus: &mut Receiver<SessionEvent>) -> Vec<HookRun> {
    let mut reports = vec![];
    while let Ok(published) = bus.try_recv() {
        if let AgentEvent::PublishHook { progress } = published.event {
            assert_eq!(
                published.session_id, 0,
                "it is of no session's conversation"
            );
            reports.push(progress);
        }
    }
    reports
}

#[tokio::test]
async fn one_that_fails_holds_what_it_stands_before_and_hands_back_what_it_printed() {
    for hook in BOTH {
        let work = Work::new(&config(
            hook,
            "echo looking; echo 'it is wrong' >&2; exit 3",
        ))
        .await;
        let lines = Mutex::new(vec![]);
        let sink = |line: &str| lines.lock().expect("not poisoned").push(line.to_string());
        let run = held(work.publish("one", hook, false, &sink).await);
        assert!(!work.done("one", hook), "{hook:?}");
        let reason = format!("`{}` failed: it exited with status 3.", hook.as_str());
        assert_eq!(run.state, HookState::Failed { reason });
        assert_eq!((run.hook, run.session), (hook, None));
        assert!(run.took.is_some());
        // Its two streams are read side by side, in no order between them.
        let mut said: Vec<&str> = run.output.lines().collect();
        said.sort_unstable();
        assert_eq!(said, ["it is wrong", "looking"]);
        lines.lock().expect("not poisoned").sort_unstable();
        assert_eq!(*lines.lock().expect("not poisoned"), said);
        // It is kept for a window that opens later, and is no work any more.
        assert_eq!(work.run("one"), Some(run));
        assert_eq!(mark(&work.core, "one"), None);
    }
}

#[tokio::test]
async fn one_that_passes_lets_it_go_on() {
    for hook in BOTH {
        // It sees what is about to be committed, as git's own would.
        let command = "git diff --cached --name-only; git log -1 --format=%s";
        let work = Work::new(&config(hook, command)).await;
        let published = work.publish("one", hook, false, &hooks::discard).await;
        assert_eq!(published.expect("goes on"), Published::Done);
        assert!(work.done("one", hook), "{hook:?}");
        let run = work.run("one").expect("it ran");
        assert_eq!(run.state, HookState::Passed);
        let seen = match hook {
            PublishHook::Commit => "new.txt\ninit\n",
            PublishHook::Push => "feat: new\n",
        };
        assert_eq!(run.output, seen);
    }
}

#[tokio::test]
async fn an_environments_own_runs_in_place_of_the_one_of_the_repository() {
    for hook in BOTH {
        let work = Work::new(&config(hook, "echo repository; exit 1")).await;
        let mut own = Environment::default();
        match hook {
            PublishHook::Commit => own.commit = "echo environment".to_string(),
            PublishHook::Push => own.push = "echo environment".to_string(),
        }
        let save = |own: &Environment| work.core.environment_save("demo", "local", own);
        save(&own).expect("test setup");
        work.task("two", Some("local")).await;
        let published = work.publish("two", hook, false, &hooks::discard).await;
        assert_eq!(published.expect("goes on"), Published::Done);
        assert_eq!(work.run("two").expect("ran").output, "environment\n");
        // One without its own leaves the repository's, from the very next time.
        save(&Environment::default()).expect("test setup");
        std::fs::write(work.worktree("two").join("new.txt"), "newer\n").expect("test setup");
        let run = held(work.publish("two", hook, false, &hooks::discard).await);
        assert_eq!(run.output, "repository\n");
    }
}

#[tokio::test]
async fn one_of_several_lines_is_one_script() {
    for hook in BOTH {
        let script = "set -e\nseen=yes\nfor step in one two; do\n  echo \"$step $seen\"\ndone\n\
                      false\necho never\n";
        let work = Work::new(&config(hook, script)).await;
        let run = held(work.publish("one", hook, false, &hooks::discard).await);
        assert_eq!(run.output, "one yes\ntwo yes\n");
    }
}

async fn push_past(core: &Core) -> Result<Published> {
    let push = core.task_push("demo", "one", true, &hooks::discard);
    push.await
}

#[tokio::test]
async fn past_the_hook_only_swarmeds_own_is_skipped() {
    for hook in BOTH {
        let work = Work::new(&config(hook, "exit 1")).await;
        // The repository's own, which git runs.
        let (own, ran) = match hook {
            PublishHook::Commit => ("pre-commit", "ran-commit"),
            PublishHook::Push => ("pre-push", "ran-push"),
        };
        let mark = work.fx.repo.with_file_name(ran);
        let script = format!("#!/bin/sh\necho ran > '{}'\n", mark.display());
        crate::common::executable(&work.fx.repo.join(".git/hooks").join(own), &script);
        held(work.publish("one", hook, false, &hooks::discard).await);
        assert!(!mark.exists());
        // With what a push is to send committed already.
        let past = match hook {
            PublishHook::Commit => work.publish("one", hook, true, &hooks::discard).await,
            PublishHook::Push => push_past(&work.core).await,
        };
        assert_eq!(past.expect("goes on"), Published::Done);
        assert!(work.done("one", hook), "{hook:?}");
        assert!(mark.exists(), "the repository's own {own} still runs");
        // A window opened later is not told that anything is held.
        assert_eq!(work.runs("one"), []);
    }
}

#[tokio::test]
async fn every_one_under_way_is_told_of_and_the_last_that_ended() {
    let waits = "until [ -e ../go ]; do sleep 0.02; done";
    let hooks = format!("[hooks]\npush = \"{waits}\"\ncommit = \"exit 1\"\n");
    let work = Work::new(&hooks).await;
    let told = || {
        let runs = work.runs("one").into_iter();
        runs.map(|run| (run.hook, run.state.over()))
            .collect::<Vec<_>>()
    };
    assert_eq!(told(), []);
    let push = work.core.task_push("demo", "one", false, &hooks::discard);
    let beside = async {
        soon(|| told() == [(PublishHook::Push, false)]).await;
        let both = [(PublishHook::Push, false), (PublishHook::Commit, true)];
        let commit = || work.publish("one", PublishHook::Commit, false, &hooks::discard);
        held(commit().await);
        assert_eq!(told(), both);
        held(commit().await);
        assert_eq!(told(), both);
        let numbers: Vec<u64> = work.runs("one").iter().map(|run| run.id).collect();
        assert_eq!(numbers, [1, 3]);
        std::fs::write(work.worktree("one").with_file_name("go"), "").expect("writes");
    };
    let (pushed, ()) = tokio::join!(push, beside);
    assert_eq!(pushed.expect("goes on"), Published::Done);
    // By when it ended, not by when it began.
    assert_eq!(told(), [(PublishHook::Push, true)]);
}

#[tokio::test]
async fn one_that_leaves_something_running_lets_it_go_on_as_git_does() {
    let hook = "sleep 300 & echo $! > ../left; echo looked";
    let work = Work::new(&config(PublishHook::Commit, hook)).await;
    let committing = work.publish("one", PublishHook::Commit, false, &hooks::discard);
    let committed = tokio::time::timeout(Duration::from_secs(60), committing).await;
    let committed = committed.expect("does not wait for what it left");
    assert_eq!(committed.expect("goes on"), Published::Done);
    assert_eq!(work.run("one").expect("ran").output, "looked\n");
    let left = written_soon(&work.worktree("one").with_file_name("left")).await;
    assert!(alive(&left), "process {left} was ended");
    Command::new("kill").arg(&left).status().expect("ends");
}

#[tokio::test]
async fn a_push_whose_branch_moved_under_its_hook_is_refused_until_the_hook_saw_it() {
    // It commits itself the first time it runs, as an agent beside it can.
    let script = "[ -e ../moved ] && exit 0\necho > ../moved\n\
                  git commit --quiet --allow-empty -m 'chore: unseen'\n";
    let work = Work::new(&config(PublishHook::Push, script)).await;
    let refused = work
        .publish("one", PublishHook::Push, false, &hooks::discard)
        .await;
    let Err(Error::Pull(why)) = refused else {
        panic!("{refused:?}");
    };
    let branch = printed(&work.worktree("one"), &["branch", "--show-current"]);
    let said = "got new commits while its push hook ran, which it did not check: push again";
    assert_eq!(why, format!("`{}` {said}", branch.trim()));
    assert_eq!(work.run("one").expect("ran").state, HookState::Passed);
    assert!(!work.done("one", PublishHook::Push));

    let again = work.core.task_push("demo", "one", false, &hooks::discard);
    assert_eq!(again.await.expect("goes on"), Published::Done);
    assert!(work.done("one", PublishHook::Push));
}

#[tokio::test]
async fn with_none_set_nothing_runs() {
    for hook in BOTH {
        // A blank one is none.
        let work = Work::new(&config(hook, "  \n")).await;
        let mut bus = work.core.subscribe();
        let published = work.publish("one", hook, false, &hooks::discard).await;
        assert_eq!(published.expect("goes on"), Published::Done);
        assert!(work.done("one", hook), "{hook:?}");
        assert_eq!(work.run("one"), None);
        assert_eq!(reports(&mut bus), []);
    }
}

#[tokio::test]
async fn what_can_be_refused_at_once_is_before_the_hook_runs() {
    let work = Work::new(&config(PublishHook::Commit, "echo ran")).await;
    let commit = |message| {
        let core = &work.core;
        core.task_commit("demo", "one", message, false, &hooks::discard)
    };
    assert!(commit(" ").await.is_err(), "it has no message");
    assert_eq!(work.run("one"), None);
    commit("feat: new").await.expect("commits");
    let first = work.run("one").expect("ran").id;
    assert!(commit("feat: more").await.is_err(), "there is nothing left");
    assert_eq!(work.run("one").map(|run| run.id), Some(first));
}

#[tokio::test]
async fn one_that_cannot_be_run_holds_too() {
    let work = Work::new(&config(PublishHook::Commit, "echo {{nothing}}")).await;
    let run = held(
        work.publish("one", PublishHook::Commit, false, &hooks::discard)
            .await,
    );
    let HookState::Failed { reason } = run.state else {
        panic!("it cannot have run");
    };
    assert!(reason.starts_with("`commit` could not run: "), "{reason}");
    assert!(!work.done("one", PublishHook::Commit));
}

#[tokio::test]
async fn an_unknown_key_beside_them_is_read_past() {
    let work = Work::new("max_later = 3\n[hooks]\ncommit = \"exit 1\"\nlater = \"x\"\n").await;
    held(
        work.publish("one", PublishHook::Commit, false, &hooks::discard)
            .await,
    );
    let said = work.core.config_problems().expect("reads").join("\n");
    assert!(said.contains("`hooks.later`"), "{said}");
}

#[tokio::test]
async fn one_is_given_the_tasks_variables_and_none_of_gits_own() {
    let config = "[ports]\nweb = 3000\n[env]\nOWN = \"{{task}}\"\n[hooks]\n\
                  push = \"env; pwd; echo {{branch}} {{port.web}}\"\n";
    let work = Work::new(config).await;
    let published = work
        .publish("one", PublishHook::Push, false, &hooks::discard)
        .await;
    assert_eq!(published.expect("goes on"), Published::Done);
    let output = work.run("one").expect("ran").output;
    let lines: Vec<&str> = output.lines().collect();
    let worktree = work.worktree("one");
    let branch = printed(&worktree, &["branch", "--show-current"]);
    for line in [
        "SWARMED_PROJECT=demo",
        "SWARMED_TASK=one",
        "SWARMED_PORT_WEB=3100",
        "OWN=one",
        &format!("SWARMED_WORKTREE={}", worktree.display()),
        &worktree.display().to_string(),
        &format!("{} 3100", branch.trim()),
    ] {
        assert!(lines.contains(&line), "{line} is missing");
    }
    let of_gits = |line: &&&str| {
        let gits = ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX"];
        gits.iter().any(|name| line.starts_with(name))
    };
    assert_eq!(lines.iter().find(of_gits), None);
    // Of the pairs the shell of an agent of Swarmed's has, those from before Swarmed's stay.
    let count = |line: &&str| line.strip_prefix("GIT_CONFIG_COUNT=").map(str::to_string);
    let before = std::env::var("SWARMED_GIT_CONFIG_BEFORE").ok();
    assert_eq!(lines.iter().find_map(count), before);
}

#[tokio::test]
async fn the_user_stops_one_with_everything_it_started() {
    let work = Work::new(&config(PublishHook::Commit, NEVER_ENDS)).await;
    let (committing, pid) = work.begun().await;
    let run = work.run("one").expect("it runs");
    assert_eq!(run.state, HookState::Running);
    assert_eq!(run.took, None);
    // Another's number stops nothing.
    let stop = |id| work.core.task_hook_stop("demo", "one", id);
    stop(run.id + 1).await.expect("nothing to stop");
    assert!(alive(&pid));

    stop(run.id).await.expect("stops");
    let ended = work.run("one").expect("kept");
    assert_eq!(stopped(&ended), Some(HookStop::User));
    assert!(!alive(&pid), "process {pid} still runs");
    let run = held(committing.await.expect("no panic"));
    assert_eq!(run, ended);
    assert!(run.output.starts_with("begun\n"), "{}", run.output);
    assert!(!work.done("one", PublishHook::Commit));
    stop(run.id).await.expect("it is over already");
}

#[tokio::test]
async fn one_that_ends_well_when_it_is_stopped_holds_all_the_same() {
    let script = "trap 'exit 0' TERM\necho $$ > sleeping.pid\nwhile :; do sleep 0.05; done";
    let work = Work::new(&config(PublishHook::Commit, script)).await;
    let (committing, _) = work.begun().await;
    let run = work.run("one").expect("it runs");
    let stop = work.core.task_hook_stop("demo", "one", run.id);
    stop.await.expect("stops");
    let run = held(committing.await.expect("no panic"));
    assert_eq!(stopped(&run), Some(HookStop::User));
    assert!(!work.done("one", PublishHook::Commit));
}

#[tokio::test]
async fn one_nobody_waits_for_any_more_is_ended() {
    let work = Work::new(&config(PublishHook::Commit, NEVER_ENDS)).await;
    let (committing, pid) = work.begun().await;
    committing.abort();
    soon(|| work.run("one").is_some_and(|run| run.state.over())).await;
    assert!(!alive(&pid), "process {pid} still runs");
    let run = work.run("one").expect("kept");
    assert_eq!(stopped(&run), Some(HookStop::Gone));
    assert!(!work.done("one", PublishHook::Commit));
}

#[tokio::test]
async fn removing_its_task_ends_it_and_forgets_it() {
    let work = Work::new(&config(PublishHook::Commit, NEVER_ENDS)).await;
    let (committing, pid) = work.begun().await;
    let options = RemoveOptions {
        force: true,
        delete_branch: true,
    };
    let removing = work
        .core
        .task_remove("demo", "one", options, &hooks::discard);
    removing.await.expect("removes");
    assert!(!alive(&pid), "process {pid} still runs");
    let run = held(committing.await.expect("no panic"));
    assert_eq!(stopped(&run), Some(HookStop::Removed));
    let gone = work.core.task_hook_runs("demo", "one");
    assert!(matches!(gone, Err(Error::TaskNotFound { .. })), "{gone:?}");
    // A new task of its name starts without it.
    work.task("one", None).await;
    assert_eq!(work.run("one"), None);
}

#[tokio::test]
async fn swarmed_quitting_ends_it_and_none_begins_after() {
    let work = Work::new(&config(PublishHook::Commit, NEVER_ENDS)).await;
    let (committing, pid) = work.begun().await;
    work.core.leave().await;
    assert!(!alive(&pid), "process {pid} still runs");
    let run = held(committing.await.expect("no panic"));
    assert_eq!(stopped(&run), Some(HookStop::Asked));
    let again = work.publish("one", PublishHook::Commit, false, &hooks::discard);
    assert_eq!(stopped(&held(again.await)), Some(HookStop::Asked));
    assert!(!work.done("one", PublishHook::Commit));
}

/// The hook the sidebar marks task `name` with: which, and whether it waits.
fn mark(core: &Core, name: &str) -> Option<(PublishHook, bool)> {
    let overview = core.overview().expect("reads the tree");
    let mut tasks = overview.into_iter().flat_map(|project| project.tasks);
    let task = tasks.find(|overview| overview.task.name == name)?;
    let mark = task.publish_hook?;
    assert!(mark.began > 0);
    Some((mark.hook, mark.waiting))
}

#[tokio::test]
async fn one_over_the_projects_limit_waits_for_a_place_and_says_so() {
    let waits = "echo in; while [ ! -f go ]; do sleep 0.05; done";
    let work = Work::new(&format!(
        "max_hooks = 1\n{}",
        config(PublishHook::Commit, waits)
    ))
    .await;
    work.task("two", None).await;
    let (first, second) = (Mutex::new(vec![]), Mutex::new(vec![]));
    let hear = |lines: &Mutex<Vec<String>>, line: &str| {
        lines.lock().expect("not poisoned").push(line.to_string());
    };
    let (to_first, to_second) = (
        |line: &str| hear(&first, line),
        |line: &str| {
            hear(&second, line);
        },
    );
    let one = work.publish("one", PublishHook::Commit, false, &to_first);
    let two = async {
        soon(|| mark(&work.core, "one") == Some((PublishHook::Commit, false))).await;
        work.publish("two", PublishHook::Commit, false, &to_second)
            .await
    };
    let looked = async {
        soon(|| mark(&work.core, "two") == Some((PublishHook::Commit, true))).await;
        std::fs::write(work.worktree("two").join("go"), "").expect("test setup");
        // Its command has not begun, or it would be done by now: it waits for the first.
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(work.run("two").expect("there").state, HookState::Waiting);
        std::fs::write(work.worktree("one").join("go"), "").expect("test setup");
    };
    let (one, two, ()) = tokio::join!(one, two, looked);
    assert_eq!(one.expect("commits"), Published::Done);
    assert_eq!(two.expect("commits"), Published::Done);
    assert_eq!(*first.lock().expect("not poisoned"), ["in"]);
    let second = second.lock().expect("not poisoned").join("\n");
    let waited = "waiting for a place: as many hooks run as `max_hooks` allows (1 at once)\nin";
    assert_eq!(second, waited);
    assert_eq!(
        (mark(&work.core, "one"), mark(&work.core, "two")),
        (None, None)
    );
}

#[tokio::test]
async fn one_stopped_while_it_waits_never_runs() {
    let work = Work::new(&format!(
        "max_hooks = 1\n{}",
        config(PublishHook::Commit, NEVER_ENDS)
    ))
    .await;
    work.task("two", None).await;
    let (first, pid) = work.begun().await;
    let two = work.publish("two", PublishHook::Commit, false, &hooks::discard);
    let stopping = async {
        soon(|| mark(&work.core, "two").is_some()).await;
        let run = work.run("two").expect("it waits");
        let stop = work.core.task_hook_stop("demo", "two", run.id);
        stop.await.expect("stops");
    };
    let (two, ()) = tokio::join!(two, stopping);
    let two = held(two);
    assert_eq!(
        (stopped(&two), two.output.as_str()),
        (Some(HookStop::User), "")
    );
    assert!(alive(&pid), "the first runs on");
    work.core.publish_hooks_stop_all().await;
    held(first.await.expect("no panic"));
}

#[tokio::test]
async fn front_ends_are_told_what_is_new_and_can_add_it_up() {
    let script = "for n in 1 2 3; do printf '\\033[31mline %s\\033[0m\\n' $n; sleep 0.3; done";
    let work = Work::new(&config(PublishHook::Push, script)).await;
    let mut bus = work.core.subscribe();
    let published = work
        .publish("one", PublishHook::Push, false, &hooks::discard)
        .await;
    assert_eq!(published.expect("goes on"), Published::Done);
    let whole = work.run("one").expect("ran");
    // As plain text, whatever colours it printed.
    assert_eq!(whole.output, "line 1\nline 2\nline 3\n");
    let reports = reports(&mut bus);
    assert!(reports.len() >= 3, "{reports:?}");
    let mut added = String::new();
    for report in &reports {
        assert_eq!(report.id, whole.id);
        assert_eq!(report.from, added.len() as u64);
        added.push_str(&report.output);
        assert_eq!(report.to, added.len() as u64);
    }
    assert_eq!(added, whole.output);
    assert_eq!(reports[0].state, HookState::Running);
    assert_eq!(reports.last().expect("some").state, HookState::Passed);
    // Told, and no more than told: no conversation has it.
    let debug = format!("{reports:?}{whole:?}");
    assert!(!debug.contains("line 1"), "a log never has it: {debug}");
}

/// What the window's TypeScript is written from.
#[tokio::test]
async fn what_front_ends_are_handed_is_written_like_this() {
    let work = Work::new(&config(PublishHook::Commit, "echo no; exit 1")).await;
    let mut bus = work.core.subscribe();
    let published = work
        .publish("one", PublishHook::Commit, false, &hooks::discard)
        .await
        .expect("an answer");
    let run = work.run("one").expect("ran");
    let expected = json!({
        "id": 1,
        "task_id": run.task_id,
        "hook": "commit",
        "session": null,
        "state": "failed",
        "reason": "`commit` failed: it exited with status 1.",
        "began": run.began,
        "took": run.took,
        "output": "no\n",
        "from": 0,
        "to": 3,
    });
    assert_eq!(
        serde_json::to_value(&published).expect("serialises"),
        json!({ "outcome": "held", "run": expected })
    );
    assert_eq!(
        serde_json::to_value(Published::Done).expect("serialises"),
        json!({ "outcome": "done" })
    );
    let progress = reports(&mut bus).remove(0);
    assert_eq!(
        serde_json::to_value(AgentEvent::PublishHook { progress }).expect("serialises"),
        json!({
            "type": "publish_hook",
            "progress": {
                "id": 1,
                "task_id": run.task_id,
                "hook": "commit",
                "session": null,
                "state": "running",
                "began": run.began,
                "took": null,
                "output": "",
                "from": 0,
                "to": 0,
            },
        })
    );
    let stopped = HookState::Stopped {
        why: HookStop::User,
        reason: "Stopped by you.".to_string(),
    };
    assert_eq!(
        serde_json::to_value(stopped).expect("serialises"),
        json!({ "state": "stopped", "why": "user", "reason": "Stopped by you." })
    );
}
