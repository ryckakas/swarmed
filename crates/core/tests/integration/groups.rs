//! Groups of repositories: added, listed and removed, and what each refuses; a group's task
//! made, set up and worked in, with a task of each member side by side in its folder; a
//! group's task removed, put away and brought back with its members, kept by their pins, and
//! shown once by the clean-up and storage; its members' pull requests linking each other,
//! with their news reaching the group's task's sessions; and its sessions' checkpoints,
//! rewinds, line authors and `start_task` across every member.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use swarmed_core::agent::{AgentBackend, AgentEvent, AgentHandle, Auth, FakeBackend, SessionSpec};
use swarmed_core::{
    AccountChoice, Action, Attached, AuthorRun, CHATS, ChangeKind, CleanupKind, Core,
    EnvironmentChoice, Error, FileChange, FileVersion, FirstSession, LineAuthor, LinkOutcome,
    MemberTask, NewTaskOptions, PeerTask, PullChange, RemoveOptions, SESSION_ENV, Session,
    SessionEvent, SessionOptions, Settings, SetupStatus, SetupStop, SiblingLink, Task, TurnRef,
    VersionSide, hooks,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
use tokio::sync::broadcast::Receiver;

use crate::common::{self, core_with_project, fixture, minutes_pass, next, turn};

/// A second repository, `web`, beside the fixture's `demo`, added to `core`.
async fn with_web(core: &Core, fx: &common::Fixture) -> PathBuf {
    let web = fx.repo.with_file_name("web");
    std::fs::create_dir(&web).expect("test setup");
    common::git(&web, &["init", "--quiet", "-b", "main"]);
    std::fs::write(web.join("index.html"), "web\n").expect("test setup");
    common::git(&web, &["add", "."]);
    common::git(&web, &["commit", "--quiet", "-m", "init"]);
    core.project_add(&web, None).await.expect("test setup");
    web
}

fn named(members: &[&str]) -> Vec<String> {
    members.iter().map(ToString::to_string).collect()
}

fn shop(core: &Core) -> swarmed_core::Project {
    let added = core.group_add("shop", &named(&["web", "demo"]));
    added.expect("adds the group")
}

#[tokio::test]
async fn a_group_names_repositories_and_has_none_of_its_own() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    with_web(&core, &fx).await;

    let group = shop(&core);
    assert!(group.group && !group.chats && !group.has_repository());
    assert_eq!(group.repo_path, fx.paths.worktrees_root.join("shop"));
    assert!(matches!(group.repo(), Err(Error::NoRepository)));
    // The row and its members are all of it: no folder, no configuration file.
    assert!(!group.repo_path.exists());
    assert!(!fx.paths.project_config("shop").exists());

    // Listed among the projects, last as added, and on its own with its members in order.
    let projects = core.projects().expect("lists");
    let names: Vec<&str> = projects.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["demo", "web", "shop"]);
    assert_eq!(core.project("shop").expect("finds"), group);
    let groups = core.groups().expect("lists");
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].project, group);
    assert_eq!(groups[0].members, ["web", "demo"]);
    let json = serde_json::to_value(&groups[0]).expect("serialises");
    assert_eq!(json["name"], "shop");
    assert_eq!(json["group"], true);
    assert_eq!(json["members"], serde_json::json!(["web", "demo"]));

    // The sidebar's tree gives a group its members, and nothing else any.
    let overview = core.overview().expect("reads");
    let members = |name: &str| {
        let project = overview.iter().find(|p| p.project.name == name);
        project.expect("listed").members.clone()
    };
    assert_eq!(members("shop"), ["web", "demo"]);
    assert!(members("demo").is_empty() && members("web").is_empty());

    // What only a repository has is refused, as for the chats.
    let refused = core.branch_choices("shop").await;
    assert!(matches!(refused, Err(Error::NoRepository)), "{refused:?}");
}

#[tokio::test]
async fn a_group_takes_no_name_a_project_has() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let web = with_web(&core, &fx).await;
    let members = named(&["web", "demo"]);

    let taken = core.group_add("demo", &members);
    assert!(matches!(taken, Err(Error::ProjectExists(ref name)) if name == "demo"));
    let invalid = core.group_add(CHATS, &members);
    assert!(matches!(invalid, Err(Error::InvalidName(_))), "{invalid:?}");
    let reserved = core.group_add("shop.actions", &members);
    assert!(
        matches!(reserved, Err(Error::ReservedName(_))),
        "{reserved:?}"
    );

    shop(&core);
    let again = core.group_add("shop", &members);
    assert!(matches!(again, Err(Error::ProjectExists(ref name)) if name == "shop"));
    // Nor does a repository take a group's.
    let repository = core.project_add(&web, Some("shop")).await;
    assert!(matches!(repository, Err(Error::ProjectExists(ref name)) if name == "shop"));
    assert_eq!(core.projects().expect("lists").len(), 3);
}

#[tokio::test]
async fn a_group_names_at_least_two_repositories_each_once() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    with_web(&core, &fx).await;

    let one = core.group_add("shop", &named(&["demo"]));
    assert!(matches!(one, Err(Error::GroupTooSmall)), "{one:?}");
    let same = core.group_add("shop", &named(&["demo", "demo"]));
    assert!(matches!(same, Err(Error::GroupTooSmall)), "{same:?}");
    let none = core.group_add("shop", &[]);
    assert!(matches!(none, Err(Error::GroupTooSmall)), "{none:?}");
    let twice = core.group_add("shop", &named(&["demo", "web", "demo"]));
    assert!(matches!(twice, Err(Error::GroupMemberTwice(ref name)) if name == "demo"));
    let unknown = core.group_add("shop", &named(&["demo", "nope"]));
    assert!(matches!(unknown, Err(Error::ProjectNotFound(ref name)) if name == "nope"));
    // None of it was kept.
    assert_eq!(core.groups().expect("lists"), []);
}

#[tokio::test]
async fn only_a_repository_is_in_a_group() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    with_web(&core, &fx).await;

    // The chats, before their home is made and after.
    let chats = named(&[CHATS, "demo"]);
    let refused = core.group_add("shop", &chats);
    assert!(matches!(refused, Err(Error::NotARepository(ref name)) if name == CHATS));
    let options = NewTaskOptions::default();
    core.task_new(CHATS, "hello", options, &hooks::discard)
        .await
        .expect("makes a chat");
    let refused = core.group_add("shop", &chats);
    assert!(matches!(refused, Err(Error::NotARepository(ref name)) if name == CHATS));

    // Nor another group.
    shop(&core);
    let nested = core.group_add("mall", &named(&["shop", "demo"]));
    assert!(matches!(nested, Err(Error::NotARepository(ref name)) if name == "shop"));
    assert_eq!(core.groups().expect("lists").len(), 1);
}

#[tokio::test]
async fn removing_a_group_leaves_its_repositories_and_their_tasks() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    with_web(&core, &fx).await;
    let task = core
        .task_new("demo", "kept", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("makes a task");
    shop(&core);
    core.set_note("shop", None, "for the launch")
        .expect("keeps a note");

    let other = core.group_remove("demo", false, &hooks::discard).await;
    assert!(matches!(other, Err(Error::NotAGroup(ref name)) if name == "demo"));

    let notes = core.project_remove("shop", false, &hooks::discard).await;
    assert_eq!(notes.expect("removes the group"), Vec::<String>::new());
    assert_eq!(core.groups().expect("lists"), []);
    let names: Vec<String> = (core.projects().expect("lists").into_iter())
        .map(|project| project.name)
        .collect();
    assert_eq!(names, ["demo", "web"]);
    assert!(Path::new(&task.worktree_path).exists());
    assert_eq!(core.tasks("demo", false).expect("lists").len(), 1);

    // Its note went with it: a group added again under its name starts without one.
    shop(&core);
    assert_eq!(core.note("shop", None).expect("reads"), "");
    core.group_remove("shop", true, &hooks::discard)
        .await
        .expect("removes the group");
    assert_eq!(core.groups().expect("lists"), []);
}

#[tokio::test]
async fn a_repository_a_group_names_is_kept_until_the_group_goes() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    with_web(&core, &fx).await;
    let task = core
        .task_new("demo", "kept", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("makes a task");
    shop(&core);

    // Even by force, and before any of its tasks is touched.
    let refused = core.project_remove("demo", true, &hooks::discard).await;
    let in_group = matches!(
        refused,
        Err(Error::InGroup { ref project, ref group }) if project == "demo" && group == "shop"
    );
    assert!(in_group, "{refused:?}");
    assert!(task.worktree_path.exists());
    assert_eq!(core.tasks("demo", false).expect("lists").len(), 1);

    core.project_remove("shop", false, &hooks::discard)
        .await
        .expect("removes the group");
    let options = RemoveOptions {
        force: true,
        delete_branch: false,
    };
    core.task_remove("demo", "kept", options, &hooks::discard)
        .await
        .expect("removes the task");
    core.project_remove("demo", false, &hooks::discard)
        .await
        .expect("removes the repository");
    assert_eq!(core.projects().expect("lists").len(), 1);
}

/// Writes `toml` as repository `name`'s configuration.
fn configure(fx: &common::Fixture, name: &str, toml: &str) {
    let path = fx.paths.project_config(name);
    std::fs::create_dir_all(path.parent().expect("test setup")).expect("test setup");
    std::fs::write(path, toml).expect("test setup");
}

/// What `git` prints in `dir` for `args`, trimmed.
fn git_says(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("runs git");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// The local branches of the repository at `repo`.
fn branches_of(repo: &Path) -> Vec<String> {
    let listed = git_says(
        repo,
        &["for-each-ref", "--format=%(refname:short)", "refs/heads"],
    );
    listed.lines().map(String::from).collect()
}

/// How many worktrees the repository at `repo` has, its own among them.
fn worktrees_of(repo: &Path) -> usize {
    let listed = git_says(repo, &["worktree", "list", "--porcelain"]);
    listed
        .lines()
        .filter(|line| line.starts_with("worktree "))
        .count()
}

/// Makes group `shop`'s task `name`, as the command line does.
async fn group_task(core: &Core, name: &str) -> swarmed_core::Result<Task> {
    core.task_new("shop", name, NewTaskOptions::default(), &hooks::discard)
        .await
}

fn members_of(core: &Core, task: &Task) -> Vec<MemberTask> {
    core.group_task_members(task).expect("lists its members")
}

fn first(prompt: &str) -> FirstSession {
    FirstSession {
        options: SessionOptions::default(),
        prompt: prompt.to_string(),
        files: vec![],
        sessions: vec![],
        github: vec![],
        images: vec![],
    }
}

fn said_by_user(events: &[AgentEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| match event {
            AgentEvent::UserMessage { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn a_group_task_is_a_task_in_each_member_side_by_side_in_its_folder_on_one_branch() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let web = with_web(&core, &fx).await;
    // `demo`'s first slot is taken, so each member takes its own repository's free one.
    core.task_new("demo", "kept", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("makes a task");
    shop(&core);

    let task = group_task(&core, "login").await.expect("makes the task");
    let folder = fx.paths.worktrees_root.join("shop").join("login");
    assert_eq!(task.worktree_path, folder);
    assert_eq!((task.branch.as_str(), task.base_ref.as_str()), ("", ""));
    assert_eq!(task.setup, SetupStatus::Ok);
    assert_eq!((task.group_task, task.environment.as_deref()), (None, None));
    assert_eq!(task.account, None);
    // A folder that is no repository, with a worktree of each member in it.
    assert!(folder.is_dir() && !folder.join(".git").exists());

    let members = members_of(&core, &task);
    let repositories: Vec<&str> = members.iter().map(|m| m.repository.as_str()).collect();
    assert_eq!(repositories, ["web", "demo"]);
    for member in &members {
        let worktree = &member.task.worktree_path;
        assert_eq!(member.task.name, "login");
        assert_eq!(member.task.group_task, Some(task.id));
        assert_eq!(*worktree, folder.join(&member.repository));
        assert_eq!(member.task.setup, SetupStatus::Ok);
        assert_eq!(
            git_says(worktree, &["branch", "--show-current"]),
            member.task.branch
        );
    }
    // One branch, by each member's pattern, which by default gives the same.
    assert_eq!(members[0].task.branch, members[1].task.branch);
    assert!(members[0].task.branch.ends_with("/login"));
    assert_eq!((members[0].task.slot, members[1].task.slot), (1, 2));
    assert!(branches_of(&web).contains(&members[0].task.branch));

    // Each is listed under its repository as any task of it is; the group lists its own.
    let (_, in_web) = core.task("web", "login").expect("listed");
    assert_eq!(in_web, members[0].task);
    assert_eq!(members_of(&core, &in_web), []);
    assert_eq!(core.tasks("shop", false).expect("lists"), [task]);
}

#[tokio::test]
async fn a_name_taken_in_one_member_is_taken_in_all() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let web = with_web(&core, &fx).await;
    let kept = core
        .task_new("demo", "login", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("makes a task");
    shop(&core);

    // The user's own name is refused for the member's reason.
    let refused = group_task(&core, "login").await;
    let in_demo = matches!(
        refused,
        Err(Error::TaskExists { ref project, ref task }) if project == "demo" && task == "login"
    );
    assert!(in_demo, "{refused:?}");
    // A branch that only one member has, too.
    let prefix = kept
        .branch
        .strip_suffix("login")
        .expect("the default pattern");
    let pay = format!("{prefix}pay");
    common::git(&web, &["branch", &pay]);
    let refused = group_task(&core, "pay").await;
    assert!(
        matches!(refused, Err(Error::BranchExists(ref branch)) if *branch == pay),
        "{refused:?}"
    );
    assert_eq!(core.tasks("shop", true).expect("lists"), []);

    // A name made up for the user goes on to the first free in all of them.
    let free = NewTaskOptions {
        free_name: true,
        ..NewTaskOptions::default()
    };
    let task = core
        .task_new("shop", "login", free, &hooks::discard)
        .await
        .expect("makes the task");
    assert_eq!(task.name, "login-2");
    let members = members_of(&core, &task);
    assert!(members.iter().all(|member| member.task.name == "login-2"));
    let folder = fx.paths.worktrees_root.join("shop").join("login-2");
    assert_eq!(members[0].task.worktree_path, folder.join("web"));
}

#[tokio::test]
async fn what_a_group_task_cannot_take_yet_is_refused_before_anything_is_made() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let web = with_web(&core, &fx).await;
    shop(&core);

    let asked = [
        (
            NewTaskOptions {
                existing_branch: Some("main"),
                ..NewTaskOptions::default()
            },
            "an existing branch",
        ),
        (
            NewTaskOptions {
                at: Some("HEAD"),
                ..NewTaskOptions::default()
            },
            "a commit to start at",
        ),
        (
            NewTaskOptions {
                pull: Some(1),
                ..NewTaskOptions::default()
            },
            "a pull request",
        ),
        (
            NewTaskOptions {
                issue: Some(3),
                ..NewTaskOptions::default()
            },
            "a GitHub issue",
        ),
        (
            NewTaskOptions {
                environment: EnvironmentChoice::Named("ci".to_string()),
                ..NewTaskOptions::default()
            },
            "an environment by name",
        ),
        (
            NewTaskOptions {
                account: AccountChoice::Named("work".to_string()),
                ..NewTaskOptions::default()
            },
            "an account by name",
        ),
    ];
    for (options, what) in asked {
        let refused = core
            .task_new("shop", "login", options, &hooks::discard)
            .await;
        assert!(
            matches!(refused, Err(Error::NotForGroup(said)) if said == what),
            "{refused:?}"
        );
    }
    for project in ["shop", "web", "demo"] {
        assert_eq!(core.tasks(project, true).expect("lists"), []);
    }
    assert!(!fx.paths.worktrees_root.join("shop").exists());
    assert_eq!(branches_of(&web), ["main"]);
}

#[tokio::test]
async fn a_member_whose_worktree_cannot_be_made_leaves_nothing_behind() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let web = with_web(&core, &fx).await;
    shop(&core);
    // `web` comes first, and its worktree is made before `demo`'s cannot be.
    configure(&fx, "demo", "base_branch = \"nowhere\"\n");

    let refused = group_task(&core, "login").await;
    assert!(matches!(refused, Err(Error::Git { .. })), "{refused:?}");
    for project in ["shop", "web", "demo"] {
        assert_eq!(core.tasks(project, true).expect("lists"), []);
    }
    assert!(!fx.paths.worktrees_root.join("shop").join("login").exists());
    assert_eq!((worktrees_of(&web), worktrees_of(&fx.repo)), (1, 1));
    assert_eq!(branches_of(&web), ["main"]);
    assert_eq!(branches_of(&fx.repo), ["main"]);

    // Nor is the name kept from being taken once it can be made.
    configure(&fx, "demo", "");
    let task = group_task(&core, "login").await.expect("makes the task");
    assert_eq!(task.name, "login");
}

/// What the last setup of `project`'s task `login` printed.
fn setup_log(core: &Core, project: &str) -> String {
    let log = core.task_setup_log(project, "login");
    log.expect("reads the log").text
}

#[tokio::test]
async fn setting_a_group_task_up_again_refused_by_one_member_begins_none() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    with_web(&core, &fx).await;
    shop(&core);
    configure(&fx, "web", "[hooks]\nsetup = \"echo installing; exit 3\"\n");
    configure(&fx, "demo", "[hooks]\nsetup = \"echo preparing; exit 4\"\n");
    group_task(&core, "login")
        .await
        .expect_err("both members failed");
    let logs = |core: &Core| ["shop", "web", "demo"].map(|project| setup_log(core, project));
    let before = logs(&core);
    assert!(before[0].contains("web: installing\n"), "{}", before[0]);
    assert!(before[1].contains("installing"), "{}", before[1]);

    // The second member's configuration cannot be read: the first, which could be set up
    // again, is not begun either, nor is the group's task.
    configure(&fx, "web", "");
    configure(&fx, "demo", "this is [not toml");
    let refused = core
        .task_setup("shop", "login", None, &hooks::discard)
        .await;
    assert!(matches!(refused, Err(Error::Config { .. })), "{refused:?}");
    assert_eq!(logs(&core), before);
    for project in ["shop", "web", "demo"] {
        let (_, task) = core.task(project, "login").expect("kept");
        assert_eq!(task.setup, SetupStatus::Failed, "{project}");
    }
}

#[tokio::test]
async fn a_member_whose_setup_fails_keeps_the_group_task_failed_until_set_up_again() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    with_web(&core, &fx).await;
    shop(&core);
    configure(&fx, "web", "[hooks]\nsetup = \"echo installing; exit 3\"\n");
    configure(&fx, "demo", "[hooks]\nsetup = \"echo ready > ready.txt\"\n");

    let failed = group_task(&core, "login").await;
    let named = matches!(
        failed,
        Err(Error::MembersNotSetUp { ref task, ref reasons })
            if task == "login" && reasons.starts_with("web: ")
    );
    assert!(named, "{failed:?}");
    let (_, task) = core.task("shop", "login").expect("kept");
    assert_eq!(task.setup, SetupStatus::Failed);
    let reason = task.setup_reason.clone().expect("says why");
    assert!(
        reason.starts_with("web: `setup` failed: it exited with status 3"),
        "{reason}"
    );
    assert!(!reason.contains("demo"), "{reason}");
    // The member that failed is kept failed; the other is set up.
    let (_, in_web) = core.task("web", "login").expect("kept");
    assert_eq!(in_web.setup, SetupStatus::Failed);
    let (_, in_demo) = core.task("demo", "login").expect("kept");
    assert_eq!(in_demo.setup, SetupStatus::Ok);
    let ready = in_demo.worktree_path.join("ready.txt");
    assert!(ready.exists());
    // The group's log says each member's lines after its repository's name.
    let log = core.task_setup_log("shop", "login").expect("reads the log");
    assert!(log.text.contains("web: installing\n"), "{}", log.text);
    assert!(log.text.contains("demo: set up\n"), "{}", log.text);

    // Set up again, only the member that failed runs again.
    std::fs::remove_file(&ready).expect("test setup");
    configure(&fx, "web", "[hooks]\nsetup = \"echo fixed\"\n");
    let task = core
        .task_setup("shop", "login", None, &hooks::discard)
        .await
        .expect("sets it up");
    assert_eq!((task.setup, task.setup_reason), (SetupStatus::Ok, None));
    assert!(!ready.exists());
    let (_, in_web) = core.task("web", "login").expect("kept");
    assert_eq!(in_web.setup, SetupStatus::Ok);
    let (_, task) = core.task("shop", "login").expect("kept");
    assert_eq!(task.setup, SetupStatus::Ok);
    let log = core.task_setup_log("shop", "login").expect("reads the log");
    assert!(log.text.contains("web: fixed\n"), "{}", log.text);
    assert!(!log.text.contains("demo:"), "{}", log.text);
}

#[tokio::test]
async fn a_group_task_started_sends_its_prompt_once_every_member_is_set_up() {
    let fx = fixture();
    let core = Arc::new(core_with_project(&fx).await);
    with_web(&core, &fx).await;
    shop(&core);
    configure(&fx, "web", "[hooks]\nsetup = \"exit 3\"\n");
    let mut bus = core.subscribe();

    let (started, going) = core
        .task_start(
            "shop",
            "login",
            NewTaskOptions::default(),
            first("fix the login"),
            Auth::default(),
            &hooks::discard,
        )
        .await
        .expect("starts");
    let session = started.session.id;
    assert_eq!(started.session.task_id, started.task.id);
    assert_eq!(
        started.task.worktree_path,
        fx.paths.worktrees_root.join("shop").join("login")
    );
    let failed = going.finished().await;
    assert!(
        matches!(failed, Err(Error::MembersNotSetUp { .. })),
        "{failed:?}"
    );
    // One member set up is not enough: the prompt still waits.
    assert!(core.session(session).expect("reads").waits_for_setup);
    let said = said_by_user(&core.session_events(session).expect("reads"));
    assert_eq!(said, Vec::<String>::new());

    configure(&fx, "web", "");
    core.task_setup("shop", "login", Some(Auth::default()), &hooks::discard)
        .await
        .expect("sets it up");
    let events = turn(&mut bus, session).await;
    assert_eq!(said_by_user(&events), ["fix the login"]);
    assert!(!core.session(session).expect("reads").waits_for_setup);
}

#[tokio::test]
async fn a_prompt_waiting_for_a_group_task_can_be_sent_anyway() {
    let fx = fixture();
    let core = Arc::new(core_with_project(&fx).await);
    with_web(&core, &fx).await;
    shop(&core);
    configure(&fx, "demo", "[hooks]\nsetup = \"exit 3\"\n");
    let mut bus = core.subscribe();

    let (started, going) = core
        .task_start(
            "shop",
            "login",
            NewTaskOptions::default(),
            first("look around"),
            Auth::default(),
            &hooks::discard,
        )
        .await
        .expect("starts");
    going.finished().await.expect_err("a member failed");
    let session = started.session.id;
    let sent = core.task_start_anyway("shop", "login", &Auth::default());
    assert_eq!(sent.expect("sends it"), [session]);
    let events = turn(&mut bus, session).await;
    assert_eq!(said_by_user(&events), ["look around"]);
    // Stopping a setup that is over stops nothing.
    core.task_setup_stop("shop", "login")
        .await
        .expect("nothing to stop");
}

/// Waits until `path` is there, for as long as a setup may take to make it on a slow machine.
async fn until_there(path: &Path) {
    for _ in 0..500 {
        if path.exists() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("{} is not there", path.display());
}

#[tokio::test]
async fn stopping_a_group_tasks_setup_stops_its_members_and_ends_it_stopped() {
    let fx = fixture();
    let core = Arc::new(core_with_project(&fx).await);
    with_web(&core, &fx).await;
    shop(&core);
    let waits = "[hooks]\nsetup = \"touch started; while [ ! -f go ]; do sleep 0.05; done\"\n";
    configure(&fx, "web", waits);
    configure(&fx, "demo", waits);
    let (started, going) = core
        .task_start(
            "shop",
            "login",
            NewTaskOptions::default(),
            first("fix the login"),
            Auth::default(),
            &hooks::discard,
        )
        .await
        .expect("starts");
    for member in members_of(&core, &started.task) {
        until_there(&member.task.worktree_path.join("started")).await;
    }

    core.task_setup_stop("shop", "login").await.expect("stops");
    let stopped = going.finished().await;
    let as_stopped = matches!(
        stopped,
        Err(Error::SetupStopped {
            why: SetupStop::User,
            ..
        })
    );
    assert!(as_stopped, "{stopped:?}");
    // The group's task ends as stopped, not as failed by its members; each member too.
    for project in ["shop", "web", "demo"] {
        let (_, task) = core.task(project, "login").expect("kept");
        let said = (task.setup, task.setup_reason.as_deref());
        assert_eq!(
            said,
            (SetupStatus::Failed, Some("Stopped by you.")),
            "{project}"
        );
    }
    assert!(
        core.session(started.session.id)
            .expect("reads")
            .waits_for_setup
    );
}

#[tokio::test]
async fn a_members_hooks_have_every_members_ports() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    with_web(&core, &fx).await;
    core.task_new("demo", "kept", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("makes a task");
    shop(&core);
    configure(&fx, "demo", "[ports]\nhttp = 4000\n");
    configure(
        &fx,
        "web",
        "[ports]\nhttp = 5000\n\n[hooks]\nsetup = \"echo {{member.demo.port.http}} \
         {{member.web.port.http}} $SWARMED_MEMBER_DEMO_PORT_HTTP > ports.txt\"\n",
    );

    let task = group_task(&core, "login").await.expect("makes the task");
    let members = members_of(&core, &task);
    // `web` is in its first slot, `demo` in its second: 100 apart for each slot.
    let ports = std::fs::read_to_string(members[0].task.worktree_path.join("ports.txt"));
    assert_eq!(ports.expect("written by setup"), "4200 5100 4200\n");

    // A task of a repository is in no group, and has no such variables.
    let plain = core
        .task_new("web", "plain", NewTaskOptions::default(), &hooks::discard)
        .await;
    assert!(
        matches!(plain, Err(Error::UnknownVariable(ref name)) if name == "member.demo.port.http"),
        "{plain:?}"
    );
}

#[tokio::test]
async fn a_member_whose_configuration_cannot_be_read_costs_its_siblings_only_its_ports() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    with_web(&core, &fx).await;
    shop(&core);
    configure(&fx, "web", "[ports]\nhttp = 5000\n");
    configure(&fx, "demo", "[ports]\nhttp = 4000\n");
    let task = group_task(&core, "login").await.expect("makes the task");
    let members = members_of(&core, &task);
    let in_demo = members[1].task.worktree_path.clone();

    // `web`'s configuration is not TOML: `demo` is set up all the same, with its own ports.
    configure(&fx, "web", "this is [not toml");
    configure(
        &fx,
        "demo",
        "[ports]\nhttp = 4000\n\n[hooks]\nsetup = \"echo {{port.http}} > own.txt\"\n",
    );
    core.task_setup("demo", "login", None, &hooks::discard)
        .await
        .expect("sets it up");
    let own = std::fs::read_to_string(in_demo.join("own.txt"));
    assert_eq!(own.expect("written by setup"), "4100\n");

    // Only a template naming one of `web`'s ports fails.
    configure(
        &fx,
        "demo",
        "[ports]\nhttp = 4000\n\n[hooks]\nsetup = \"echo {{member.web.port.http}}\"\n",
    );
    let named = core
        .task_setup("demo", "login", None, &hooks::discard)
        .await;
    assert!(
        matches!(named, Err(Error::UnknownVariable(ref name)) if name == "member.web.port.http"),
        "{named:?}"
    );
}

/// The scripted agent, keeping where each start was to work, its variables and its guidance.
#[derive(Debug, Default)]
struct Recording {
    agent: FakeBackend,
    given: Mutex<Vec<SessionSpec>>,
}

impl AgentBackend for Recording {
    fn start(&self, spec: SessionSpec) -> swarmed_core::Result<AgentHandle> {
        if let Ok(mut given) = self.given.lock() {
            given.push(spec.clone());
        }
        self.agent.start(spec)
    }
}

#[tokio::test]
async fn a_group_session_works_in_its_folder_told_each_worktree_and_branch() {
    let fx = fixture();
    let backend = Arc::new(Recording::default());
    let agent: Arc<dyn AgentBackend> = Arc::<Recording>::clone(&backend);
    let mut core = Core::with_backend(fx.paths.clone(), agent).expect("test setup");
    core.set_stays();
    let core = Arc::new(core);
    core.project_add(&fx.repo, None).await.expect("test setup");
    with_web(&core, &fx).await;
    shop(&core);
    let task = group_task(&core, "login").await.expect("makes the task");
    let members = members_of(&core, &task);
    let mut bus = core.subscribe();

    let session = core
        .session_new("shop", "login", &SessionOptions::default())
        .expect("creates");
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    core.session_send(session.id, "hello").expect("sends");
    turn(&mut bus, session.id).await;
    let spec = backend.given.lock().expect("not poisoned")[0].clone();
    assert_eq!(spec.cwd, task.worktree_path);
    let guidance = spec.append_system_prompt.unwrap_or_default();
    assert!(
        guidance.contains("# Your task's folder and worktrees"),
        "{guidance}"
    );
    assert!(
        !guidance.contains("# Your task's branch and worktree"),
        "{guidance}"
    );
    for member in &members {
        let listed = format!(
            "- `{0}/`: a worktree of the repository `{0}`, on the branch `{1}`",
            member.repository, member.task.branch
        );
        assert!(guidance.contains(&listed), "{guidance}");
    }
    // A task's session for the command line, with no variables of a task's of its own.
    let env = &spec.env.0;
    let id = session.id.to_string();
    assert!(
        env.iter()
            .any(|(name, value)| name == SESSION_ENV && *value == id)
    );
    assert!(
        !env.iter().any(|(name, _)| name == "SWARMED_TASK"),
        "{env:?}"
    );
}

const ASKED: RemoveOptions = RemoveOptions {
    force: false,
    delete_branch: true,
};

const FORCED: RemoveOptions = RemoveOptions {
    force: true,
    delete_branch: true,
};

/// The names of `project`'s current tasks.
fn task_names(core: &Core, project: &str) -> Vec<String> {
    let tasks = core.tasks(project, false).expect("lists");
    tasks.into_iter().map(|task| task.name).collect()
}

/// Whether `project`'s task `name` is put away.
fn put_away(core: &Core, project: &str, name: &str) -> bool {
    let (_, task) = core.task(project, name).expect("there");
    task.done_at.is_some()
}

/// Whether group `shop`'s task `login` and each of its members are put away, as `expected`.
fn all_put_away(core: &Core, expected: bool) {
    for project in ["shop", "web", "demo"] {
        assert_eq!(put_away(core, project, "login"), expected, "{project}");
    }
}

/// A new session of `project`'s task `task`, its agent running, after one turn.
async fn running_session(core: &Core, project: &str, task: &str) -> Session {
    let mut bus = core.subscribe();
    let session = core
        .session_new(project, task, &SessionOptions::default())
        .expect("test setup");
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    core.session_send(session.id, "hello").expect("sends");
    turn(&mut bus, session.id).await;
    session
}

/// Waits until `folder` holds `count` entries at most, as the deletions moved out of the
/// way go on.
async fn until_left(folder: &Path, count: usize) {
    for _ in 0..500 {
        let left = std::fs::read_dir(folder).map_or(0, Iterator::count);
        if left <= count {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("{} still holds more than {count}", folder.display());
}

#[tokio::test]
async fn a_removal_with_one_members_work_uncommitted_is_refused_whole_and_forced_takes_all() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let web = with_web(&core, &fx).await;
    shop(&core);
    // A stack in a member, which a refusal leaves running, as a task's refusal does.
    configure(&fx, "demo", "[hooks]\nstart = \"sleep 30\"\n");
    let task = group_task(&core, "login").await.expect("makes the task");
    let members = members_of(&core, &task);
    let in_demo = &members[1].task;
    assert!(core.stack_is_running("demo", "login").expect("asks"));
    let draft = in_demo.worktree_path.join("draft.txt");
    std::fs::write(&draft, "draft").expect("test setup");

    let refused = core.task_remove("shop", "login", ASKED, &hooks::discard);
    let refused = refused.await;
    let named = matches!(
        refused,
        Err(Error::TaskNotClean { ref task, ref reason })
            if task == "login" && reason == "uncommitted changes, in `demo`"
    );
    assert!(named, "{refused:?}");
    // Nothing was taken, and nothing stopped that a task's refusal does not stop.
    for project in ["shop", "web", "demo"] {
        assert_eq!(task_names(&core, project), ["login"]);
    }
    assert!(task.worktree_path.is_dir());
    assert!(members.iter().all(|m| m.task.worktree_path.is_dir()));
    assert!(core.stack_is_running("demo", "login").expect("asks"));

    // Nor is what the folder holds beside the worktrees, which exists nowhere else.
    std::fs::remove_file(&draft).expect("test setup");
    std::fs::write(task.worktree_path.join("notes.md"), "plan").expect("test setup");
    let refused = core.task_remove("shop", "login", ASKED, &hooks::discard);
    let refused = refused.await;
    assert!(
        matches!(refused, Err(Error::TaskNotClean { ref reason, .. }) if reason == "files in its folder"),
        "{refused:?}"
    );
    // A member alone is not removed, even by force.
    let alone = core.task_remove("web", "login", FORCED, &hooks::discard);
    let alone = alone.await;
    assert!(
        matches!(
            alone,
            Err(Error::GroupMember { ref task, ref group_task })
                if task == "login" && group_task == "shop / login"
        ),
        "{alone:?}"
    );

    // Forced, everything goes; what its own tool locked stays where the removal moved it.
    std::fs::write(&draft, "draft").expect("test setup");
    let locked = in_demo.worktree_path.join("pkg/mod");
    std::fs::create_dir_all(&locked).expect("test setup");
    std::fs::write(locked.join("module.go"), vec![b'x'; 50_000]).expect("test setup");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).expect("test setup");
    let notes = core.task_remove("shop", "login", FORCED, &hooks::discard);
    assert_eq!(notes.await.expect("removes"), Vec::<String>::new());
    for project in ["shop", "web", "demo"] {
        assert_eq!(task_names(&core, project), Vec::<String>::new());
    }
    assert!(!task.worktree_path.exists());
    assert!(!core.stack_is_running("demo", "login").unwrap_or(false));
    // Each member's branch deleted, and its repository's record of the worktree forgotten.
    assert_eq!(branches_of(&web), ["main"]);
    assert_eq!(branches_of(&fx.repo), ["main"]);
    assert_eq!((worktrees_of(&web), worktrees_of(&fx.repo)), (1, 1));

    // Nothing was moved aside but beside the group's tasks, where the clean-up finds it.
    let removed = fx.paths.worktrees_root.join("shop").join(".removed");
    for repository in ["web", "demo"] {
        assert!(!fx.paths.worktrees_root.join(repository).exists());
    }
    until_left(&removed, 1).await;
    let listed = core.cleanup_items(CleanupKind::Removed).await;
    let listed = listed.expect("lists");
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0].project, "shop");
    assert_eq!(listed[0].task.as_deref(), Some("login"));
    assert!(Path::new(&listed[0].name).starts_with(&removed));
    assert!(core.usage().await.expect("measures").removed_bytes > 0);
    // Nothing is stale.
    let stale = core.cleanup_items(CleanupKind::Stale).await;
    assert_eq!(stale.expect("lists"), []);
    let cleaned = core.cleanup_clean(CleanupKind::Removed, None, None).await;
    assert_eq!(cleaned.expect("cleans").deleted, [listed[0].key.clone()]);
    assert_eq!(core.usage().await.expect("measures").removed_bytes, 0);
}

#[tokio::test]
async fn a_pin_on_a_member_or_on_its_open_session_keeps_the_group_task() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    with_web(&core, &fx).await;
    shop(&core);
    let task = group_task(&core, "login").await.expect("makes the task");
    let session = running_session(&core, "demo", "login").await;

    core.task_pin("web", "login", true).expect("pins");
    let pinned = |result: &swarmed_core::Result<()>| {
        matches!(
            result,
            Err(Error::TaskPinned { project, task }) if project == "web" && task == "login"
        )
    };
    let removed = core.task_remove("shop", "login", FORCED, &hooks::discard);
    let removed = removed.await.map(drop);
    assert!(pinned(&removed), "{removed:?}");
    let put = core.task_done("shop", "login", false, &hooks::discard);
    let put = put.await.map(drop);
    assert!(pinned(&put), "{put:?}");
    core.task_pin("web", "login", false).expect("unpins");

    core.session_pin(session.id, true).expect("pins");
    let refused_for_session = |result: &swarmed_core::Result<()>| matches!(result, Err(Error::SessionPinned { id, .. }) if *id == session.id);
    let removed = core.task_remove("shop", "login", FORCED, &hooks::discard);
    let removed = removed.await.map(drop);
    assert!(refused_for_session(&removed), "{removed:?}");
    let put = core.task_done("shop", "login", false, &hooks::discard);
    let put = put.await.map(drop);
    assert!(refused_for_session(&put), "{put:?}");
    // Refused before anything was stopped: the member's agent still runs.
    assert!(core.running_sessions().contains(&session.id));
    assert!(!put_away(&core, "shop", "login") && !put_away(&core, "demo", "login"));
    assert!(task.worktree_path.is_dir());

    // Put away, the pin of its member's session still open keeps it from the clean-up.
    core.session_pin(session.id, false).expect("unpins");
    core.task_done("shop", "login", false, &hooks::discard)
        .await
        .expect("puts away");
    core.session_pin(session.id, true).expect("pins");
    let listed = core.cleanup_items(CleanupKind::PutAway).await;
    assert_eq!(listed.expect("lists"), []);
    core.session_pin(session.id, false).expect("unpins");
    let listed = core.cleanup_items(CleanupKind::PutAway).await;
    assert_eq!(listed.expect("lists").len(), 1);
}

#[tokio::test]
async fn a_group_task_is_put_away_and_brought_back_with_every_member() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    with_web(&core, &fx).await;
    shop(&core);
    configure(&fx, "web", "[hooks]\nstart = \"sleep 30\"\n");
    group_task(&core, "login").await.expect("makes the task");
    let own = running_session(&core, "shop", "login").await;
    let member = running_session(&core, "demo", "login").await;
    assert!(core.stack_is_running("web", "login").expect("asks"));

    // A member alone is neither put away nor brought back.
    let alone = core.task_done("web", "login", false, &hooks::discard).await;
    assert!(matches!(alone, Err(Error::GroupMember { .. })), "{alone:?}");
    all_put_away(&core, false);

    let put = core.task_done("shop", "login", false, &hooks::discard);
    assert_eq!(put.await.expect("puts away").notes, Vec::<String>::new());
    all_put_away(&core, true);
    let running = core.running_sessions();
    assert!(!running.contains(&own.id) && !running.contains(&member.id));
    assert!(!core.stack_is_running("web", "login").expect("asks"));
    let alone = core.task_undone("demo", "login");
    assert!(matches!(alone, Err(Error::GroupMember { .. })), "{alone:?}");
    all_put_away(&core, true);

    core.task_undone("shop", "login").expect("brings back");
    all_put_away(&core, false);

    // Its sessions closed as it goes, reopening a member's brings them all back.
    core.set_settings(&Settings {
        put_away_closes_sessions: true,
        ..Settings::default()
    })
    .expect("saves");
    core.task_done("shop", "login", false, &hooks::discard)
        .await
        .expect("puts away");
    assert_eq!(core.sessions("demo", "login").expect("lists"), []);
    assert_eq!(core.sessions("shop", "login").expect("lists"), []);
    core.session_reopen(member.id).expect("reopens");
    all_put_away(&core, false);

    // So does starting a member's stack.
    core.task_done("shop", "login", false, &hooks::discard)
        .await
        .expect("puts away");
    assert!(core.stack_start("web", "login").expect("starts"));
    all_put_away(&core, false);
    core.stack_stop("web", "login", &hooks::discard)
        .await
        .expect("stops");
}

#[tokio::test]
async fn the_clean_up_and_storage_show_a_group_task_once_and_count_nothing_twice() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    with_web(&core, &fx).await;
    shop(&core);
    let task = group_task(&core, "login").await.expect("makes the task");
    let members = members_of(&core, &task);
    let big = members[0].task.worktree_path.join("build.bin");
    std::fs::write(&big, vec![0_u8; 300_000]).expect("test setup");
    std::fs::write(task.worktree_path.join("notes.md"), "plan").expect("test setup");

    // Each listed once: the group's task without its members' worktrees.
    let usage = core.usage().await.expect("measures");
    let mut shown: Vec<(&str, &str)> = (usage.worktrees.iter())
        .map(|worktree| (worktree.project.as_str(), worktree.task.as_str()))
        .collect();
    shown.sort_unstable();
    assert_eq!(
        shown,
        [("demo", "login"), ("shop", "login"), ("web", "login")]
    );
    let bytes_of = |project: &str| {
        let listed = usage.worktrees.iter().find(|w| w.project == project);
        listed.expect("listed").bytes.expect("measured")
    };
    assert!(bytes_of("web") >= 300_000, "{usage:?}");
    assert!(bytes_of("shop") < 300_000, "{usage:?}");

    // Put away, it is one item, at risk for its notes and its member's file.
    core.task_done("shop", "login", false, &hooks::discard)
        .await
        .expect("puts away");
    let listed = core.cleanup_items(CleanupKind::PutAway).await;
    let listed = listed.expect("lists");
    assert_eq!(listed.len(), 1, "{listed:?}");
    let item = &listed[0];
    assert_eq!(
        (item.key.as_str(), item.project.as_str()),
        ("shop:login", "shop")
    );
    assert_eq!(Path::new(&item.name), task.worktree_path);
    assert!(item.at_risk, "{item:?}");
    assert!(item.reason.contains("web: "), "{item:?}");
    assert!(item.reason.contains("its folder holds files"), "{item:?}");
    assert!(item.bytes.is_some_and(|bytes| bytes >= 300_000), "{item:?}");

    // Asked for everything, it is kept; named on its own, it goes with every member.
    let cleaned = core.cleanup_clean(CleanupKind::PutAway, None, None).await;
    assert_eq!(cleaned.expect("cleans").deleted, Vec::<String>::new());
    let named = [item.key.clone()];
    let cleaned = core
        .cleanup_clean(CleanupKind::PutAway, Some(&named), Some(&named))
        .await
        .expect("cleans");
    assert_eq!(cleaned.deleted, named);
    for project in ["shop", "web", "demo"] {
        assert_eq!(task_names(&core, project), Vec::<String>::new());
    }
    let stale = core.cleanup_items(CleanupKind::Stale).await;
    assert_eq!(stale.expect("lists"), []);
    let removed = core.cleanup_items(CleanupKind::Removed).await;
    assert!(
        removed
            .expect("lists")
            .iter()
            .all(|item| item.project == "shop")
    );
}

#[tokio::test]
async fn the_rules_put_away_and_remove_a_group_task_with_its_members() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    core.arrive().expect("arrives");
    with_web(&core, &fx).await;
    shop(&core);
    group_task(&core, "login").await.expect("makes the task");
    running_session(&core, "demo", "login").await;
    core.set_settings(&Settings {
        put_away_idle: true,
        put_away_idle_days: 3,
        put_away_remove_days: 1,
        ..Settings::default()
    })
    .expect("saves");
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    db.execute(
        "UPDATE tasks SET created_at = datetime('now', '-4 days')",
        [],
    )
    .expect("backdates");

    // Its member's session spoke just now: work in a member is work in it.
    assert_eq!(core.tasks_put_away_due().await.expect("looks"), []);
    db.execute(
        "UPDATE session_events SET created_at = datetime('now', '-4 days')",
        [],
    )
    .expect("backdates");
    let put = core.tasks_put_away_due().await.expect("looks");
    let put: Vec<(&str, &str)> = put
        .iter()
        .map(|(p, t, _)| (p.as_str(), t.as_str()))
        .collect();
    assert_eq!(put, [("shop", "login")]);
    assert!(put_away(&core, "web", "login") && put_away(&core, "demo", "login"));

    db.execute(
        "UPDATE tasks SET done_at = done_at - 2 * 86400 WHERE done_at IS NOT NULL",
        [],
    )
    .expect("backdates");
    let removed = core.tasks_removed_due().await.expect("looks");
    let removed: Vec<(&str, &str)> = (removed.iter())
        .map(|(p, t, _)| (p.as_str(), t.as_str()))
        .collect();
    assert_eq!(removed, [("shop", "login")]);
    for project in ["shop", "web", "demo"] {
        assert_eq!(task_names(&core, project), Vec::<String>::new());
    }
}

#[tokio::test]
async fn a_group_task_is_not_removed_while_a_members_session_runs_in_another_swarmed() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    with_web(&core, &fx).await;
    shop(&core);
    let task = group_task(&core, "login").await.expect("makes the task");
    let members = members_of(&core, &task);
    let in_web = core
        .session_new("web", "login", &SessionOptions::default())
        .expect("creates");
    let there =
        Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens");
    let mut theirs = there.subscribe();
    there
        .session_message(in_web.id, "slow", &Attached::default(), Auth::Subscription)
        .expect("sends");
    // Its turn is under way there.
    while !matches!(
        next(&mut theirs).await.event,
        AgentEvent::UserMessage { .. }
    ) {}

    // Neither the group's task nor the group goes here, even by force.
    let removed = core
        .task_remove("shop", "login", FORCED, &hooks::discard)
        .await;
    let elsewhere = |removed: &swarmed_core::Result<Vec<String>>| matches!(removed, Err(Error::RunsElsewhere(id)) if *id == in_web.id);
    assert!(elsewhere(&removed), "{removed:?}");
    let removed = core.project_remove("shop", true, &hooks::discard).await;
    assert!(elsewhere(&removed), "{removed:?}");
    assert!(task.worktree_path.exists());
    assert!(members.iter().all(|m| m.task.worktree_path.exists()));
    assert_eq!(core.groups().expect("lists").len(), 1);
    there.session_stop(in_web.id);
}

#[tokio::test]
async fn removing_a_group_removes_its_tasks_with_their_members() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let web = with_web(&core, &fx).await;
    shop(&core);
    let task = group_task(&core, "login").await.expect("makes the task");
    let members = members_of(&core, &task);
    let tests = Action {
        name: "Tests".into(),
        prompt: "run the tests".into(),
        ..Action::default()
    };
    core.action_save(Some("shop"), &tests).expect("keeps");
    let actions = fx.paths.project_actions("shop");
    assert!(actions.exists());

    let notes = core.project_remove("shop", false, &hooks::discard).await;
    assert_eq!(notes.expect("removes the group"), Vec::<String>::new());
    assert_eq!(core.groups().expect("lists"), []);
    // Nothing kept under its name is left for a repository added under it later.
    assert!(!actions.exists());
    for project in ["web", "demo"] {
        assert_eq!(task_names(&core, project), Vec::<String>::new());
    }
    assert!(!task.worktree_path.exists());
    assert!(members.iter().all(|m| !m.task.worktree_path.exists()));
    // As a repository's tasks go with it: their branches are kept.
    assert!(branches_of(&web).contains(&members[0].task.branch));
    assert_eq!((worktrees_of(&web), worktrees_of(&fx.repo)), (1, 1));
}

#[tokio::test]
async fn a_members_own_setup_has_the_group_task_follow_its_members() {
    let fx = fixture();
    let core = Arc::new(core_with_project(&fx).await);
    with_web(&core, &fx).await;
    shop(&core);
    configure(&fx, "web", "[hooks]\nsetup = \"exit 3\"\n");
    let mut bus = core.subscribe();
    let (started, going) = core
        .task_start(
            "shop",
            "login",
            NewTaskOptions::default(),
            first("fix the login"),
            Auth::default(),
            &hooks::discard,
        )
        .await
        .expect("starts");
    let session = started.session.id;
    going.finished().await.expect_err("a member failed");

    // The member that failed, set up again on its own, sets the group's task up; without
    // `send`, its prompt still waits.
    configure(&fx, "web", "");
    let in_web = core.task_setup("web", "login", None, &hooks::discard).await;
    assert_eq!(in_web.expect("sets it up").setup, SetupStatus::Ok);
    let (_, task) = core.task("shop", "login").expect("kept");
    assert_eq!((task.setup, task.setup_reason), (SetupStatus::Ok, None));
    assert!(core.session(session).expect("reads").waits_for_setup);
    let said = said_by_user(&core.session_events(session).expect("reads"));
    assert_eq!(said, Vec::<String>::new());

    // One that fails on its own fails it, named with its reason.
    configure(&fx, "demo", "[hooks]\nsetup = \"exit 4\"\n");
    let in_demo = core
        .task_setup("demo", "login", Some(Auth::default()), &hooks::discard)
        .await;
    assert!(in_demo.is_err());
    let (_, task) = core.task("shop", "login").expect("kept");
    assert_eq!(task.setup, SetupStatus::Failed);
    let reason = task.setup_reason.expect("says why");
    assert!(
        reason.starts_with("demo: `setup` failed: it exited with status 4"),
        "{reason}"
    );
    assert!(!reason.contains("web"), "{reason}");
    assert!(core.session(session).expect("reads").waits_for_setup);

    // Set up well with `send`, the last member sends the group's task's waiting prompt.
    configure(&fx, "demo", "");
    core.task_setup("demo", "login", Some(Auth::default()), &hooks::discard)
        .await
        .expect("sets it up");
    let (_, task) = core.task("shop", "login").expect("kept");
    assert_eq!(task.setup, SetupStatus::Ok);
    let events = turn(&mut bus, session).await;
    assert_eq!(said_by_user(&events), ["fix the login"]);
    assert!(!core.session(session).expect("reads").waits_for_setup);
}

/// A `gh` that answers from files in a folder beside it named after the folder it runs in: a
/// repository's own (`pr list`) or a member's worktree (`pr view`, `pr edit`), both named after
/// the repository. It notes every call in `asked`, and what each `pr edit` was given on its
/// standard input in `edited`.
const GH: &str = r#"#!/bin/sh
here="$(dirname "$0")"
in="$(basename "$(pwd)")"
at="$here/$in"
echo "$in: $*" >> "$here/asked"
case "$*" in
  "pr list --state open --author @me"*)
    if [ -f "$at/list.json" ]; then cat "$at/list.json"; else echo "[]"; fi ;;
  "pr view "*" --json body")
    if [ -f "$at/body.json" ]; then cat "$at/body.json"; else echo '{"body": ""}'; fi ;;
  "pr edit "*" --body-file -")
    if [ -f "$at/edit-fails" ]; then echo "GraphQL: Resource not accessible" >&2; exit 1; fi
    cat > "$at/edited" ;;
  "pr view "*)
    if [ -f "$at/view.json" ]; then cat "$at/view.json"
    else echo "no pull requests found for branch \"$3\"" >&2; exit 1; fi ;;
  "pr checks "*) echo "HTTP 502: Bad Gateway" >&2; exit 1 ;;
  "api user --jq .login") echo "me" ;;
  *) echo "unexpected: $*" >&2; exit 2 ;;
esac
"#;

/// The stand-in `gh`, answering for each repository from its own folder.
struct Gh {
    tools: PathBuf,
}

impl Gh {
    fn new(data: &Path) -> Self {
        let tools = data.join("tools");
        std::fs::create_dir_all(&tools).expect("test setup");
        common::executable(&tools.join("gh"), GH);
        Self { tools }
    }

    /// Has it answer `file` in `repository`'s folder with `text`.
    fn says(&self, repository: &str, file: &str, text: &str) {
        let folder = self.tools.join(repository);
        std::fs::create_dir_all(&folder).expect("test setup");
        std::fs::write(folder.join(file), text).expect("test setup");
    }

    /// What the last `pr edit` in `repository`'s folder was given, taken away.
    fn edited(&self, repository: &str) -> Option<String> {
        let file = self.tools.join(repository).join("edited");
        let edited = std::fs::read_to_string(&file).ok();
        std::fs::remove_file(&file).ok();
        edited
    }

    /// What it was asked since the last time, one call to a line, each after its folder.
    fn asked(&self) -> Vec<String> {
        let file = self.tools.join("asked");
        let asked = std::fs::read_to_string(&file).unwrap_or_default();
        std::fs::remove_file(&file).ok();
        asked.lines().map(str::to_string).collect()
    }
}

/// A core with the fixture's `demo` added that asks the stand-in `gh`, keeping house if
/// `house`.
fn core_asking(fx: &common::Fixture, gh: &Gh, house: bool) -> Core {
    let backend = Arc::new(FakeBackend::default());
    let mut core = Core::with_backend(fx.paths.clone(), backend).expect("test setup");
    core.set_tool_dirs(vec![gh.tools.clone()]);
    if house {
        core.arrive().expect("arrives");
    }
    core
}

/// A third repository, `api`, beside `demo` and `web`, added to `core`.
async fn with_api(core: &Core, fx: &common::Fixture) {
    let api = fx.repo.with_file_name("api");
    std::fs::create_dir(&api).expect("test setup");
    common::git(&api, &["init", "--quiet", "-b", "main"]);
    std::fs::write(api.join("main.go"), "package main\n").expect("test setup");
    common::git(&api, &["add", "."]);
    common::git(&api, &["commit", "--quiet", "-m", "init"]);
    core.project_add(&api, None).await.expect("test setup");
}

/// The address of `repository`'s pull request `number`.
fn pull_url(repository: &str, number: u64) -> String {
    format!("https://github.com/o/{repository}/pull/{number}")
}

/// `repository`'s pull request `number` as `gh` prints it, on `branch`, as `state` says, with
/// its one check `Test` as `conclusion` says (`""` for running).
fn printed_pull(
    (repository, number): (&str, u64),
    branch: &str,
    state: &str,
    conclusion: &str,
) -> String {
    let status = if conclusion.is_empty() {
        "IN_PROGRESS"
    } else {
        "COMPLETED"
    };
    let url = pull_url(repository, number);
    format!(
        r#"{{"number": {number}, "title": "feat: the login", "url": "{url}",
            "state": "{state}", "isDraft": false, "reviewDecision": "", "mergeable": "MERGEABLE",
            "headRefName": "{branch}", "headRefOid": "abc", "baseRefName": "main",
            "isCrossRepository": false, "updatedAt": "2026-12-20T10:00:00Z",
            "statusCheckRollup": [{{"__typename": "CheckRun", "name": "Test", "workflowName": "CI",
              "status": "{status}", "conclusion": "{conclusion}",
              "detailsUrl": "https://github.com/o/{repository}/actions/runs/1/job/2"}}]}}"#
    )
}

/// Group `shop` of `web`, `demo` and `api`, in that order, and its task `login`; the stand-in
/// answers that none of the members has a pull request yet.
async fn three_members(fx: &common::Fixture, core: &Core) -> Task {
    with_web(core, fx).await;
    with_api(core, fx).await;
    let added = core.group_add("shop", &named(&["web", "demo", "api"]));
    added.expect("adds the group");
    group_task(core, "login").await.expect("makes the task")
}

/// Has `gh` give `repository`'s pull request `number` on `branch` as `state`, and has the core
/// read it, as the panel does.
async fn pull_read(
    gh: &Gh,
    core: &Core,
    (repository, number): (&str, u64),
    branch: &str,
    state: &str,
) {
    let printed = printed_pull((repository, number), branch, state, "SUCCESS");
    gh.says(repository, "view.json", &printed);
    let read = core.task_pull(repository, "login").await.expect("reads");
    assert_eq!(read.map(|pull| pull.number), Some(number), "{repository}");
}

const LINKS: &str = "Part of one change across repositories, with:";

#[tokio::test]
async fn a_members_draft_links_its_siblings_pull_requests() {
    let fx = fixture();
    let gh = Gh::new(&fx.paths.data_dir);
    let core = core_asking(&fx, &gh, false);
    core.project_add(&fx.repo, None).await.expect("test setup");
    let task = three_members(&fx, &core).await;
    let branch = members_of(&core, &task)[0].task.branch.clone();

    // No sibling has a pull request: no block.
    let draft = core.task_pull_draft("demo", "login").await.expect("drafts");
    assert_eq!(draft.body, "");

    // Its own is never linked; an open sibling's and a merged one's are, in the group's order.
    pull_read(&gh, &core, ("demo", 3), &branch, "OPEN").await;
    pull_read(&gh, &core, ("api", 12), &branch, "MERGED").await;
    pull_read(&gh, &core, ("web", 7), &branch, "OPEN").await;
    gh.asked();
    let draft = core.task_pull_draft("demo", "login").await.expect("drafts");
    let (web, api) = (pull_url("web", 7), pull_url("api", 12));
    assert_eq!(draft.body, format!("{LINKS}\n- {web}\n- {api}"));
    assert!(!draft.body.contains(&pull_url("demo", 3)), "{}", draft.body);
    // Drafted from what was read: nothing is asked of `gh` for it.
    assert_eq!(gh.asked(), Vec::<String>::new());

    // A closed one is no part of the change any more.
    pull_read(&gh, &core, ("web", 7), &branch, "CLOSED").await;
    let draft = core.task_pull_draft("demo", "login").await.expect("drafts");
    assert_eq!(draft.body, format!("{LINKS}\n- {api}"));

    // A task of no group's drafts as it always did.
    core.task_new("demo", "alone", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("makes a task");
    let alone = core.task_pull_draft("demo", "alone").await.expect("drafts");
    assert_eq!(alone.body, "");
}

#[tokio::test]
async fn opening_a_members_pull_request_links_it_from_each_open_sibling() {
    let fx = fixture();
    let gh = Gh::new(&fx.paths.data_dir);
    let core = core_asking(&fx, &gh, false);
    core.project_add(&fx.repo, None).await.expect("test setup");
    let task = three_members(&fx, &core).await;
    let branch = members_of(&core, &task)[0].task.branch.clone();
    let printed =
        |repository, number, state| printed_pull((repository, number), &branch, state, "SUCCESS");
    gh.says("demo", "view.json", &printed("demo", 3, "OPEN"));
    gh.says("web", "view.json", &printed("web", 7, "OPEN"));
    gh.says("web", "body.json", r#"{"body": "Why it changes."}"#);
    gh.says("api", "view.json", &printed("api", 12, "MERGED"));

    // The open sibling links it, by a line on its standard input; the merged one is left be.
    let links = core
        .task_pull_link_siblings("demo", "login")
        .await
        .expect("links");
    let own = pull_url("demo", 3);
    let linked = SiblingLink {
        repository: "web".to_string(),
        number: 7,
        url: pull_url("web", 7),
        outcome: LinkOutcome::Linked,
        why: None,
    };
    assert_eq!(links, std::slice::from_ref(&linked));
    let edited = gh.edited("web").expect("edited");
    assert_eq!(edited, format!("Why it changes.\n\n{LINKS}\n- {own}"));
    let asked = gh.asked();
    let edit = format!("web: pr edit {} --body-file -", pull_url("web", 7));
    assert!(asked.contains(&edit), "{asked:?}");
    assert!(
        !asked.iter().any(|a| a.starts_with("api: pr view https")),
        "{asked:?}"
    );
    assert_eq!(gh.edited("api"), None);

    // Linked already: left as it is. A failed edit is that sibling's, and fails nothing.
    gh.says(
        "web",
        "body.json",
        &serde_json::json!({ "body": edited }).to_string(),
    );
    gh.says("api", "view.json", &printed("api", 12, "OPEN"));
    gh.says("api", "edit-fails", "");
    let links = core
        .task_pull_link_siblings("demo", "login")
        .await
        .expect("links");
    let failed = SiblingLink {
        repository: "api".to_string(),
        number: 12,
        url: pull_url("api", 12),
        outcome: LinkOutcome::Failed,
        why: Some("GraphQL: Resource not accessible".to_string()),
    };
    let already = SiblingLink {
        outcome: LinkOutcome::Already,
        ..linked
    };
    assert_eq!(links, [already, failed]);
    assert_eq!(gh.edited("web"), None);
    let json = serde_json::to_value(&links[1]).expect("serialises");
    assert_eq!(json["outcome"], "failed");

    // A task of no group's has none to link.
    core.task_new("demo", "alone", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("makes a task");
    let alone = core.task_pull_link_siblings("demo", "alone").await;
    assert!(
        matches!(alone, Err(Error::Pull(ref why)) if why.contains("in no group")),
        "{alone:?}"
    );
}

/// What changed on a pull request, as recorded in `session`.
fn news_in(core: &Core, session: i64) -> Vec<PullChange> {
    let events = core.session_events(session).expect("reads");
    let change = |event: AgentEvent| match event {
        AgentEvent::PullChanged { change, .. } => Some(change),
        _ => None,
    };
    events.into_iter().filter_map(change).collect()
}

/// Writes to session `id`, starting its agent, and waits for its turn to end.
async fn written_to(core: &Core, id: i64) {
    let mut bus = core.subscribe();
    core.session_start(id, Auth::default()).expect("starts");
    core.session_send(id, "hello").expect("sends");
    turn(&mut bus, id).await;
}

#[tokio::test]
async fn a_members_pull_request_news_goes_to_the_session_written_to_last_of_it_and_its_group_task()
{
    let fx = fixture();
    let gh = Gh::new(&fx.paths.data_dir);
    let core = core_asking(&fx, &gh, false);
    core.project_add(&fx.repo, None).await.expect("test setup");
    with_web(&core, &fx).await;
    shop(&core);
    let task = group_task(&core, "login").await.expect("makes the task");
    let branch = members_of(&core, &task)[0].task.branch.clone();
    let options = SessionOptions::default();
    let group = core.session_new("shop", "login", &options).expect("new").id;
    let own = core.session_new("demo", "login", &options).expect("new").id;
    written_to(&core, group).await;
    let read_as = |conclusion| {
        gh.says(
            "demo",
            "view.json",
            &printed_pull(("demo", 3), &branch, "OPEN", conclusion),
        );
        core.task_pull("demo", "login")
    };

    // The group's task's session was written to last: the member's news goes there.
    read_as("").await.expect("reads");
    read_as("FAILURE").await.expect("reads");
    let failed = PullChange::ChecksFailed {
        checks: vec!["Test".to_string()],
    };
    assert_eq!(news_in(&core, group), std::slice::from_ref(&failed));
    assert_eq!(news_in(&core, own), []);
    // Its notice names the repository, beside the task.
    let event = SessionEvent {
        session_id: group,
        event_id: None,
        status: None,
        unread: None,
        background: None,
        active_at: None,
        status_since: None,
        event: AgentEvent::PullChanged {
            number: 3,
            url: pull_url("demo", 3),
            change: failed.clone(),
        },
        elsewhere: false,
    };
    let notice = core.notice_for(&event).expect("asks").expect("a notice");
    assert_eq!(notice.title, "Checks failed: login demo#3");
    // A front end that prints the session's events names it the same way.
    let named = core.pull_repository_in(group, &pull_url("demo", 3));
    assert_eq!(named.expect("reads").as_deref(), Some("demo"));
    let unnamed = core.pull_repository_in(own, &pull_url("demo", 3));
    assert_eq!(unnamed.expect("reads"), None);

    // The member's own, written to since, takes it.
    written_to(&core, own).await;
    read_as("SUCCESS").await.expect("reads");
    assert_eq!(news_in(&core, own), [PullChange::ChecksPassed]);
    assert_eq!(news_in(&core, group), std::slice::from_ref(&failed));
    let in_own = SessionEvent {
        session_id: own,
        event_id: None,
        event: AgentEvent::PullChanged {
            number: 3,
            url: pull_url("demo", 3),
            change: PullChange::ChecksPassed,
        },
        ..event
    };
    let notice = core.notice_for(&in_own).expect("asks").expect("a notice");
    assert_eq!(notice.title, "Checks passed: login #3");

    // Closed, it takes nothing more: the group's task's gets it again.
    core.session_close(own, false).expect("closes");
    read_as("FAILURE").await.expect("reads");
    assert_eq!(news_in(&core, group), [failed.clone(), failed]);
}

/// The text an agent echoed of the message with a pull request's news that Swarmed sent it by
/// itself, among a turn's `events`.
fn told_in(events: &[AgentEvent]) -> Option<String> {
    let fix = |event: &AgentEvent| {
        matches!(
            event,
            AgentEvent::UserMessage {
                pull_fix: Some(_),
                ..
            }
        )
    };
    let at = events.iter().position(fix)?;
    events[at..].iter().find_map(|event| match event {
        AgentEvent::Text { text } => text.strip_prefix("echo: ").map(str::to_string),
        _ => None,
    })
}

/// What the agent of session `id` was told in the next turns, once one tells it news.
async fn told_next(bus: &mut Receiver<SessionEvent>, id: i64) -> String {
    for _ in 0..3 {
        if let Some(told) = told_in(&turn(bus, id).await) {
            return told;
        }
    }
    panic!("no news was told to session {id}");
}

/// Group `shop`'s task `login` with its news sent by itself, its agents asked to push what they
/// fix if `push`: the core that keeps house, the branch of the member in `demo`, and the
/// session of the group's task the user wrote to.
async fn fixing_members(fx: &common::Fixture, gh: &Gh, push: bool) -> (Core, String, i64) {
    let core = core_asking(fx, gh, true);
    core.project_add(&fx.repo, None).await.expect("test setup");
    with_web(&core, fx).await;
    shop(&core);
    let task = group_task(&core, "login").await.expect("makes the task");
    let branch = members_of(&core, &task)[0].task.branch.clone();
    let settings = Settings {
        fix_pull_requests: true,
        push_pull_request_fixes: push,
        ..core.settings().expect("reads")
    };
    core.set_settings(&settings).expect("saves");
    let group = core
        .session_new("shop", "login", &SessionOptions::default())
        .expect("new")
        .id;
    written_to(&core, group).await;
    (core, branch, group)
}

#[tokio::test]
async fn a_members_failure_sent_by_itself_names_the_worktree_of_its_repository() {
    let fx = fixture();
    let gh = Gh::new(&fx.paths.data_dir);
    let (core, branch, group) = fixing_members(&fx, &gh, false).await;
    let listed = |conclusion| {
        let printed = printed_pull(("demo", 3), &branch, "OPEN", conclusion);
        gh.says("demo", "list.json", &format!("[{printed}]"));
    };

    // The first look takes stock; the failure after it goes to the group's task's agent.
    listed("");
    core.pulls_follow().await.expect("follows");
    assert_eq!(news_in(&core, group), []);
    listed("FAILURE");
    drop(core);
    let core = core_asking(&fx, &gh, true);
    let mut bus = core.subscribe();
    core.pulls_follow().await.expect("follows");
    let told = told_next(&mut bus, group).await;
    assert!(
        told.contains("news of the `demo` repository's pull request, #3"),
        "{told}"
    );
    assert!(
        told.contains("fix it in the `demo` repository's worktree, `demo/`, and say"),
        "{told}"
    );
    assert!(!told.contains("this worktree"), "{told}");

    // What the user sends from the window says the same where it is sent: by its folder to
    // the group's task's session, this worktree to the member's own, and without a session
    // the repository's worktree alone, which is true from either.
    let printed = printed_pull(("demo", 3), &branch, "OPEN", "FAILURE");
    gh.says("demo", "view.json", &printed);
    let own = core
        .session_new("demo", "login", &SessionOptions::default())
        .expect("new")
        .id;
    let ending = |worktree: &str| {
        format!("fix the cause in {worktree}, and tell me what you changed. Do not push.")
    };
    for (session, worktree) in [
        (Some(group), "the `demo` repository's worktree, `demo/`"),
        (Some(own), "this worktree"),
        (None, "the `demo` repository's worktree"),
    ] {
        let message = core.task_pull_failure("demo", "login", session).await;
        let message = message.expect("a message");
        assert!(message.ends_with(&ending(worktree)), "{message}");
    }

    // The member's own session, written to last, gets the next failure, on a new head, by
    // itself, and is asked to fix it where it works.
    written_to(&core, own).await;
    let pushed = printed.replace("\"abc\"", "\"def\"");
    gh.says("demo", "list.json", &format!("[{pushed}]"));
    drop(core);
    let core = core_asking(&fx, &gh, true);
    let mut bus = core.subscribe();
    core.pulls_follow().await.expect("follows");
    let told = told_next(&mut bus, own).await;
    assert!(
        told.contains("news of this task's pull request, #3"),
        "{told}"
    );
    assert!(told.contains("fix it in this worktree, and say"), "{told}");
    assert!(!told.contains("repository's"), "{told}");
}

#[tokio::test]
async fn a_push_asked_for_names_the_worktree_of_the_members_repository() {
    let fx = fixture();
    let gh = Gh::new(&fx.paths.data_dir);
    let (core, branch, group) = fixing_members(&fx, &gh, true).await;
    let listed = |conclusion| {
        let printed = printed_pull(("demo", 3), &branch, "OPEN", conclusion);
        gh.says("demo", "list.json", &format!("[{printed}]"));
        printed
    };
    let ending = |worktree: &str| {
        format!(
            " Commit what you changed in {worktree}, and push it to the pull request's branch \
             with an ordinary `git push`. Never force a push, push to another branch or merge the \
             pull request, and do not reply on GitHub. If the push is refused, say why."
        )
    };
    let by_folder = "the `demo` repository's worktree, `demo/`";

    listed("");
    core.pulls_follow().await.expect("follows");
    let failed = listed("FAILURE");
    drop(core);
    let core = core_asking(&fx, &gh, true);
    let mut bus = core.subscribe();
    core.pulls_follow().await.expect("follows");
    let told = told_next(&mut bus, group).await;
    assert!(told.ends_with(&ending(by_folder)), "{told}");

    gh.says("demo", "view.json", &failed);
    let own = core
        .session_new("demo", "login", &SessionOptions::default())
        .expect("new")
        .id;
    for (session, worktree) in [
        (Some(group), by_folder),
        (Some(own), "this worktree"),
        (None, "the `demo` repository's worktree"),
    ] {
        let message = core.task_pull_failure("demo", "login", session).await;
        let message = message.expect("a message");
        assert!(message.ends_with(&ending(worktree)), "{message}");
    }
}

#[tokio::test]
async fn a_message_in_the_groups_task_ends_a_members_pause_that_came_of_sending_without_one() {
    let fx = fixture();
    let gh = Gh::new(&fx.paths.data_dir);
    let (core, branch, group) = fixing_members(&fx, &gh, true).await;
    // One send is as many as go without the user, and each round is over an hour after the last.
    let settings = Settings {
        fix_pull_requests_per_hour: 1,
        ..core.settings().expect("reads")
    };
    core.set_settings(&settings).expect("saves");
    let round = |before: Core, head: &str, conclusion: &str| {
        drop(before);
        minutes_pass(&fx, 61);
        let printed = printed_pull(("demo", 3), &branch, "OPEN", conclusion);
        let printed = printed.replace("\"abc\"", &format!("\"{head}\""));
        gh.says("demo", "list.json", &format!("[{printed}]"));
        core_asking(&fx, &gh, true)
    };
    let core = round(core, "one", "");
    core.pulls_follow().await.expect("follows");
    let core = round(core, "one", "FAILURE");
    let mut bus = core.subscribe();
    core.pulls_follow().await.expect("follows");
    told_next(&mut bus, group).await;

    let core = round(core, "two", "FAILURE");
    core.pulls_follow().await.expect("follows");
    let paused = PullChange::FixesPaused {
        per_hour: 1,
        without_you: true,
    };
    assert!(news_in(&core, group).contains(&paused));

    written_to(&core, group).await;
    let core = round(core, "three", "FAILURE");
    core.pulls_follow().await.expect("follows");
    assert!(news_in(&core, group).contains(&PullChange::FixesResumed));
    let fixes = core.task_pull_fixes("demo", "login").expect("reads");
    assert!(fixes.is_some_and(|fixes| !fixes.paused));
}

/// Group `shop`'s task `login`, of `web` and `demo` in that order, with its members and a
/// session of it, its agent started.
async fn group_session(core: &Core, fx: &common::Fixture) -> (Task, Vec<MemberTask>, Session) {
    with_web(core, fx).await;
    shop(core);
    let task = group_task(core, "login").await.expect("makes the task");
    let members = members_of(core, &task);
    let session = core
        .session_new("shop", "login", &SessionOptions::default())
        .expect("creates");
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    (task, members, session)
}

/// Sends `text` to session `id` and waits for its turn to end.
async fn say(core: &Core, bus: &mut Receiver<SessionEvent>, id: i64, text: &str) {
    core.session_start(id, Auth::Subscription).expect("starts");
    core.session_send(id, text).expect("sends");
    turn(bus, id).await;
}

/// Sends `slow` to session `id`, whose turn then stays open, once its agent has begun it.
async fn at_work(core: &Core, bus: &mut Receiver<SessionEvent>, id: i64) {
    core.session_send(id, "slow").expect("sends");
    loop {
        let published = next(bus).await;
        let talking = matches!(published.event, AgentEvent::Text { .. });
        if published.session_id == id && talking {
            return;
        }
    }
}

/// Stops session `id`'s turn and waits for its end.
async fn stopped(core: &Core, bus: &mut Receiver<SessionEvent>, id: i64) {
    core.session_interrupt(id).expect("stops");
    turn(bus, id).await;
}

fn read(dir: &Path, path: &str) -> Option<String> {
    std::fs::read_to_string(dir.join(path)).ok()
}

fn paths_of(files: &[FileChange]) -> Vec<(&str, ChangeKind)> {
    files
        .iter()
        .map(|file| (file.path.as_str(), file.kind))
        .collect()
}

fn refused_for<T: std::fmt::Debug>(result: swarmed_core::Result<T>, words: &str) {
    match result {
        Err(Error::Rewind(reason)) => assert!(reason.contains(words), "{reason}"),
        other => panic!("not refused for {words}: {other:?}"),
    }
}

#[tokio::test]
async fn a_group_sessions_turn_keeps_a_tree_of_each_member_and_lists_its_files_by_folder() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let mut bus = core.subscribe();
    let (task, members, session) = group_session(&core, &fx).await;
    let (web, demo) = (&members[0].task, &members[1].task);
    let id = session.id;

    say(&core, &mut bus, id, "write: web/notes.txt = first").await;
    say(&core, &mut bus, id, "write: demo/notes.txt = second").await;

    // Each member's trees in a store of the group's task's own, none in the member's.
    for member in [web, demo] {
        let store = fx.paths.group_checkpoints(task.id, member.id);
        assert!(store.join("objects").is_dir(), "{}", store.display());
        assert!(!fx.paths.checkpoints(member.id).exists());
    }
    let turns = core.session_turns(id).expect("lists");
    let listed: Vec<(usize, bool)> = turns.iter().map(|t| (t.message, t.ended)).collect();
    assert_eq!(listed, [(0, true), (1, true)]);
    let first = core.session_turn_changes(id, 0).await.expect("reads");
    assert_eq!(
        paths_of(&first.files),
        [("web/notes.txt", ChangeKind::Added)]
    );
    let second = core.session_turn_changes(id, 1).await.expect("reads");
    assert_eq!(
        paths_of(&second.files),
        [("demo/notes.txt", ChangeKind::Added)]
    );

    // A turn that changes both, under way and then ended, by folder in one sorted list.
    at_work(&core, &mut bus, id).await;
    std::fs::write(web.worktree_path.join("a.txt"), "a\n").expect("writes");
    std::fs::write(demo.worktree_path.join("b.txt"), "b\n").expect("writes");
    let so_far = core.session_turn_changes(id, 2).await.expect("reads");
    assert!(!so_far.ended);
    let both = [
        ("demo/b.txt", ChangeKind::Added),
        ("web/a.txt", ChangeKind::Added),
    ];
    assert_eq!(paths_of(&so_far.files), both);
    stopped(&core, &mut bus, id).await;
    let ended = core.session_turn_changes(id, 2).await.expect("reads");
    assert!(ended.ended && ended.skipped.is_empty());
    assert_eq!(paths_of(&ended.files), both);
}

#[tokio::test]
async fn a_group_turns_diff_and_versions_are_read_from_the_member_its_path_names() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let mut bus = core.subscribe();
    let (_, _, session) = group_session(&core, &fx).await;
    let id = session.id;
    say(&core, &mut bus, id, "write: web/notes.txt = first").await;
    say(&core, &mut bus, id, "write: web/notes.txt = second").await;
    say(&core, &mut bus, id, "write: demo/notes.txt = other").await;

    let diff = core.session_turn_diff(id, 1, "web/notes.txt").await;
    let diff = diff.expect("reads").text;
    assert!(diff.contains("-first\n+second\n"), "{diff}");
    assert!(diff.contains("+++ b/web/notes.txt"), "{diff}");
    let text = |text: &str| FileVersion::Text {
        text: text.to_string(),
        truncated: false,
        bytes: text.len() as u64,
        opens: false,
    };
    let version = |message, path, side| core.session_turn_version(id, message, path, side);
    let old = version(1, "web/notes.txt", VersionSide::Old).await;
    assert_eq!(old.expect("reads"), text("first\n"));
    let new = version(1, "web/notes.txt", VersionSide::New).await;
    assert_eq!(new.expect("reads"), text("second\n"));
    let before = version(2, "demo/notes.txt", VersionSide::Old).await;
    assert_eq!(before.expect("reads"), FileVersion::Absent);
    let after = version(2, "demo/notes.txt", VersionSide::New).await;
    assert_eq!(after.expect("reads"), text("other\n"));

    // A path under no member's folder is outside, however it is read.
    for path in ["notes.txt", "api/notes.txt", "web", "../web/notes.txt"] {
        let diff = core.session_turn_diff(id, 1, path).await;
        assert!(
            matches!(diff, Err(Error::PathOutsideWorktree(_))),
            "{path}: {diff:?}"
        );
        let version = version(1, path, VersionSide::Old).await;
        assert!(
            matches!(version, Err(Error::PathOutsideWorktree(_))),
            "{path}: {version:?}"
        );
    }
    // Only an image or a PDF is opened, in a member as anywhere.
    let opened = core.session_turn_open(id, 1, "web/notes.txt", VersionSide::New);
    assert!(opened.await.is_err());
}

#[tokio::test]
async fn a_group_turns_diff_asks_the_member_whether_it_ignores_the_file() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let mut bus = core.subscribe();
    let (_, members, session) = group_session(&core, &fx).await;
    let id = session.id;
    say(&core, &mut bus, id, "write: web/.env = NAME=made-up").await;
    say(&core, &mut bus, id, "write: demo/.env = NAME=made-up").await;

    // Ignored since, by one of the two members alone.
    let web = &members[0].task.worktree_path;
    std::fs::write(web.join(".gitignore"), "/.env\n").expect("writes");
    for (message, path, ignored) in [(0, "web/.env", true), (1, "demo/.env", false)] {
        let diff = core.session_turn_diff(id, message, path).await;
        let diff = diff.expect("reads");
        assert!(diff.text.contains("+NAME=made-up\n"), "{}", diff.text);
        assert_eq!(diff.ignored, ignored, "{path}");
    }
}

#[tokio::test]
async fn a_member_whose_checkpoint_cannot_be_taken_keeps_none_of_the_turn() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let mut bus = core.subscribe();
    let (task, members, session) = group_session(&core, &fx).await;
    let id = session.id;
    // Where `demo`'s store would be, a file: no checkpoint of it can be taken.
    let blocked = fx.paths.group_checkpoints(task.id, members[1].task.id);
    std::fs::create_dir_all(fx.paths.checkpoints(task.id)).expect("test setup");
    std::fs::write(&blocked, "in the way").expect("test setup");

    say(&core, &mut bus, id, "write: web/notes.txt = first").await;
    assert_eq!(core.session_turns(id).expect("lists"), vec![]);
    assert!(matches!(
        core.session_turn_changes(id, 0).await,
        Err(Error::TurnNotKept { message: 0, .. })
    ));

    std::fs::remove_file(&blocked).expect("test setup");
    say(&core, &mut bus, id, "write: web/notes.txt = second").await;
    let turns = core.session_turns(id).expect("lists");
    assert_eq!(turns.iter().map(|t| t.message).collect::<Vec<_>>(), [1]);
    let changes = core.session_turn_changes(id, 1).await.expect("reads");
    assert_eq!(
        paths_of(&changes.files),
        [("web/notes.txt", ChangeKind::Modified)]
    );
}

#[tokio::test]
async fn rewinding_a_group_session_takes_every_member_back_and_puts_them_back() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let mut bus = core.subscribe();
    let (_, members, session) = group_session(&core, &fx).await;
    let (web, demo) = (
        &members[0].task.worktree_path,
        &members[1].task.worktree_path,
    );
    let id = session.id;
    say(&core, &mut bus, id, "write: web/notes.txt = first").await;
    say(&core, &mut bus, id, "write: demo/notes.txt = first").await;
    common::git(web, &["add", "notes.txt"]);
    common::git(web, &["commit", "--quiet", "-m", "notes"]);
    say(&core, &mut bus, id, "write: web/notes.txt = second").await;
    say(&core, &mut bus, id, "write: demo/other.txt = new").await;
    assert!(core.session_in_group(id).expect("reads"));

    let check = core.session_rewind_check(id, 1).await.expect("checks");
    assert_eq!((check.refused, check.files_refused), (None, None));
    assert_eq!(
        paths_of(&check.files),
        [
            ("demo/notes.txt", ChangeKind::Deleted),
            ("demo/other.txt", ChangeKind::Deleted),
            ("web/notes.txt", ChangeKind::Modified),
        ]
    );
    // One commit since, in `web`; none in `demo`.
    assert_eq!(check.commits_since, Some(1));

    let done = core.session_rewind(id, 1, true).await.expect("rewinds");
    assert!(done.files);
    assert_eq!(done.commits_since, Some(1));
    assert_eq!(read(web, "notes.txt").as_deref(), Some("first\n"));
    assert_eq!(read(demo, "notes.txt"), None);
    assert_eq!(read(demo, "other.txt"), None);

    core.session_files_put_back(id).await.expect("puts back");
    assert_eq!(read(web, "notes.txt").as_deref(), Some("second\n"));
    assert_eq!(read(demo, "notes.txt").as_deref(), Some("first\n"));
    assert_eq!(read(demo, "other.txt").as_deref(), Some("new\n"));
    let events = core.session_events(id).expect("reads");
    assert!(matches!(
        events.last(),
        Some(AgentEvent::FilesPutBack { to: 1 })
    ));
    refused_for(core.session_files_put_back(id).await, "no files");
}

#[tokio::test]
async fn a_group_rewind_refused_in_one_member_takes_none_back() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let mut bus = core.subscribe();
    let (_, members, session) = group_session(&core, &fx).await;
    let (web, demo) = (
        &members[0].task.worktree_path,
        &members[1].task.worktree_path,
    );
    let id = session.id;
    say(&core, &mut bus, id, "write: web/notes.txt = first").await;
    say(&core, &mut bus, id, "write: web/notes.txt = second").await;
    say(&core, &mut bus, id, "write: demo/notes.txt = later").await;
    let untouched = || {
        assert_eq!(read(web, "notes.txt").as_deref(), Some("second\n"));
        assert_eq!(read(demo, "notes.txt").as_deref(), Some("later\n"));
    };

    // A rebase under way in `demo`, the second member: `web` is not written either.
    let state = PathBuf::from(git_says(
        demo,
        &["rev-parse", "--path-format=absolute", "--git-dir"],
    ))
    .join("rebase-merge");
    std::fs::create_dir_all(&state).expect("test setup");
    let check = core.session_rewind_check(id, 1).await.expect("checks");
    let refused = check.files_refused.expect("refused");
    assert!(
        refused.starts_with("in `demo`: a rebase is under way"),
        "{refused}"
    );
    let rebase = core.session_rewind(id, 1, true).await;
    refused_for(rebase, "in `demo`: a rebase is under way");
    untouched();
    std::fs::remove_dir_all(&state).expect("test setup");

    // `demo`'s own session at work.
    let own = core
        .session_new("demo", "login", &SessionOptions::default())
        .expect("creates");
    core.session_start(own.id, Auth::Subscription)
        .expect("starts");
    at_work(&core, &mut bus, own.id).await;
    let check = core.session_rewind_check(id, 1).await.expect("checks");
    let refused = check.files_refused.expect("refused");
    assert!(refused.starts_with("in `demo`: "), "{refused}");
    assert!(refused.contains("is at work in this worktree"), "{refused}");
    refused_for(core.session_rewind(id, 1, true).await, "in `demo`: ");
    untouched();
    stopped(&core, &mut bus, own.id).await;

    core.session_rewind(id, 1, true).await.expect("rewinds");
    assert_eq!(read(web, "notes.txt").as_deref(), Some("first\n"));
    assert_eq!(read(demo, "notes.txt"), None);
}

#[tokio::test]
async fn a_members_own_rewind_is_refused_while_a_group_tasks_session_works() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let mut bus = core.subscribe();
    let (_, members, group) = group_session(&core, &fx).await;
    let web = &members[0].task.worktree_path;
    let own = core
        .session_new("web", "login", &SessionOptions::default())
        .expect("creates");
    say(&core, &mut bus, own.id, "write: notes.txt = mine").await;
    say(&core, &mut bus, own.id, "write: notes.txt = mine again").await;

    // The group's task's session writes into this worktree too.
    at_work(&core, &mut bus, group.id).await;
    let check = core.session_rewind_check(own.id, 1).await.expect("checks");
    let refused = check.files_refused.expect("refused");
    assert!(refused.contains("is at work in this worktree"), "{refused}");
    refused_for(core.session_rewind(own.id, 1, true).await, "at work");
    assert_eq!(read(web, "notes.txt").as_deref(), Some("mine again\n"));
    // Once the group's task's session is idle again, the files go back.
    stopped(&core, &mut bus, group.id).await;

    core.session_rewind(own.id, 1, true).await.expect("rewinds");
    assert_eq!(read(web, "notes.txt").as_deref(), Some("mine\n"));
    assert!(!core.session_in_group(own.id).expect("reads"));
}

#[tokio::test]
async fn a_turn_names_beside_it_only_the_sessions_that_write_into_its_worktrees() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let mut bus = core.subscribe();
    let (_, _, group) = group_session(&core, &fx).await;
    let titled = |project: &str, title: &str| {
        let made = core
            .session_new(project, "login", &SessionOptions::default())
            .expect("creates");
        core.session_rename(made.id, title).expect("renames");
        made
    };
    core.session_rename(group.id, "group").expect("renames");
    let own = titled("web", "web's own");
    let sibling = titled("demo", "demo's own");
    core.session_start(sibling.id, Auth::Subscription)
        .expect("starts");

    // The group's task's session and the sibling member's own are at work while web's own
    // takes a turn.
    at_work(&core, &mut bus, group.id).await;
    at_work(&core, &mut bus, sibling.id).await;
    say(&core, &mut bus, own.id, "write: notes.txt = mine").await;
    let beside = |id: i64| {
        let turns = core.session_turns(id).expect("lists");
        let mut named = turns.last().expect("a turn").beside.clone();
        named.sort();
        named
    };
    // A member's turn names its group's task's session, which writes into its worktree, and
    // never a sibling's, which cannot.
    assert_eq!(beside(own.id), ["group"]);
    assert_eq!(beside(sibling.id), ["group"]);
    // The group's task's turn names every member's own, since it writes into all of them.
    assert_eq!(beside(group.id), ["demo's own", "web's own"]);
    stopped(&core, &mut bus, group.id).await;
    stopped(&core, &mut bus, sibling.id).await;
}

#[tokio::test]
async fn a_members_line_authors_name_the_group_sessions_turns() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let mut bus = core.subscribe();
    let (_, _, group) = group_session(&core, &fx).await;
    let own = core
        .session_new("web", "login", &SessionOptions::default())
        .expect("creates");
    say(&core, &mut bus, group.id, "write: web/notes.txt = g1").await;
    say(&core, &mut bus, own.id, "write: notes.txt = g1\nm1").await;
    say(
        &core,
        &mut bus,
        group.id,
        "write: web/notes.txt = g1\nm1\ng2",
    )
    .await;

    let authors = core
        .task_line_authors("web", "login", "notes.txt")
        .await
        .expect("reads");
    let by = |session: i64, message: usize| LineAuthor::Turns {
        turns: vec![TurnRef { session, message }],
    };
    let run = |line: u32, by: LineAuthor| AuthorRun {
        from: line,
        to: line,
        by,
    };
    assert_eq!(
        authors.runs,
        [
            run(1, by(group.id, 0)),
            run(2, by(own.id, 0)),
            run(3, by(group.id, 1)),
        ]
    );
    // The group's task's session by its id, placed among the member's sessions, oldest first.
    let named: Vec<(i64, usize, usize)> = authors
        .turns
        .iter()
        .map(|turn| (turn.session, turn.place, turn.message))
        .collect();
    assert_eq!(named, [(group.id, 0, 0), (own.id, 1, 0), (group.id, 0, 1)]);
    assert_eq!(authors.turns[0].words, "write: web/notes.txt = g1");
    // Each session's turns name the other's at work beside them when they overlap: here none.
    let turns = core.session_turns(own.id).expect("lists");
    assert!(turns.iter().all(|turn| turn.beside.is_empty()));
}

/// Makes branch `branch` in the repository at `repo`, a commit ahead of `main` with
/// `stack.txt`, leaving `main` checked out.
fn branch_ahead(repo: &Path, branch: &str) {
    common::git(repo, &["switch", "--quiet", "-c", branch]);
    std::fs::write(repo.join("stack.txt"), format!("{branch}\n")).expect("test setup");
    common::git(repo, &["add", "stack.txt"]);
    common::git(repo, &["commit", "--quiet", "-m", branch]);
    common::git(repo, &["switch", "--quiet", "main"]);
}

/// What the tool server of `core` answers session `from`'s `start_task` call with
/// `arguments`.
async fn start_task_asked(core: &Arc<Core>, from: i64, arguments: serde_json::Value) -> String {
    let socket = core.serve_session_tools().expect("serves");
    let request =
        serde_json::json!({ "session": from, "tool": "start_task", "arguments": arguments });
    let mut stream = tokio::net::UnixStream::connect(&socket)
        .await
        .expect("connects");
    stream
        .write_all(format!("{request}\n").as_bytes())
        .await
        .expect("writes");
    let mut line = String::new();
    tokio::io::BufReader::new(stream)
        .read_line(&mut line)
        .await
        .expect("reads");
    let answer: serde_json::Value = serde_json::from_str(&line).expect("json");
    assert_eq!(answer["ok"], true, "{answer}");
    answer["text"].as_str().expect("text").to_string()
}

#[tokio::test]
async fn start_task_from_a_group_session_starts_a_task_in_the_group() {
    let fx = fixture();
    let mut core = core_with_project(&fx).await;
    core.set_stays();
    let core = Arc::new(core);
    let (_, _, session) = group_session(&core, &fx).await;
    let web = fx.repo.with_file_name("web");
    let mut bus = core.subscribe();

    // A task in the same group, a worktree of each member on one new branch.
    let arguments = serde_json::json!({ "name": "more", "prompt": "Do more.", "title": "More" });
    let answer = start_task_asked(&core, session.id, arguments).await;
    let (_, more) = core.task("shop", "more").expect("made in the group");
    let made = members_of(&core, &more);
    assert_eq!(
        made.iter()
            .map(|m| m.repository.as_str())
            .collect::<Vec<_>>(),
        ["web", "demo"]
    );
    let folder = format!("in the folder {}", more.worktree_path.display());
    assert!(answer.contains(&folder), "{answer}");
    for member in &made {
        assert!(member.task.worktree_path.starts_with(&more.worktree_path));
        let listed = format!(
            "`{}` in {}, on the branch `{}`",
            member.repository,
            member.task.worktree_path.display(),
            member.task.branch
        );
        assert!(answer.contains(&listed), "{answer}");
    }
    // Its session is told the work is this folder's worktrees and their branches.
    let started = core.sessions("shop", "more").expect("lists");
    turn(&mut bus, started[0].id).await;
    let told = said_by_user(&core.session_events(started[0].id).expect("reads"));
    assert!(
        told[0].contains("which is yours: this folder's worktrees and their branches"),
        "{told:?}"
    );

    // With `from`, each member stacks on its own branch of that name.
    branch_ahead(&web, "stack");
    branch_ahead(&fx.repo, "stack");
    let stacked = PeerTask {
        name: "next",
        prompt: "Do the next part.",
        from: Some("stack"),
        ..PeerTask::default()
    };
    let next = core
        .peer_start_task(session.id, stacked)
        .await
        .expect("starts");
    for member in members_of(&core, &next.task) {
        assert_eq!(member.task.base_ref, "stack", "{}", member.repository);
        let stack = read(&member.task.worktree_path, "stack.txt");
        assert_eq!(stack.as_deref(), Some("stack\n"), "{}", member.repository);
    }

    // A member without that branch refuses the whole, naming its repository.
    branch_ahead(&web, "only-web");
    let lacking = PeerTask {
        name: "lacking",
        prompt: "Do it.",
        from: Some("only-web"),
        ..PeerTask::default()
    };
    let refused = core.peer_start_task(session.id, lacking).await;
    let said = refused.as_ref().map_err(ToString::to_string).err();
    assert!(
        matches!(&refused, Err(Error::InMember { repository, error })
            if repository == "demo" && matches!(**error, Error::NoBranchToStartFrom(_))),
        "{refused:?}"
    );
    let said = said.expect("refused");
    assert!(
        said.starts_with("in `demo`: there is no branch only-web"),
        "{said}"
    );
    // An existing branch stays refused for a group.
    let existing = PeerTask {
        name: "existing",
        prompt: "Do it.",
        branch: Some("stack"),
        ..PeerTask::default()
    };
    let refused = core.peer_start_task(session.id, existing).await;
    assert!(
        matches!(refused, Err(Error::NotForGroup("an existing branch"))),
        "{refused:?}"
    );
    assert_eq!(task_names(&core, "shop"), ["login", "more", "next"]);
    assert_eq!(task_names(&core, "web"), ["login", "more", "next"]);
}

#[tokio::test]
async fn removing_a_group_task_deletes_its_checkpoints() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let mut bus = core.subscribe();
    let (task, members, session) = group_session(&core, &fx).await;
    say(&core, &mut bus, session.id, "write: web/notes.txt = first").await;
    let own = core
        .session_new("demo", "login", &SessionOptions::default())
        .expect("creates");
    say(&core, &mut bus, own.id, "write: notes.txt = mine").await;
    let demo = &members[1].task;
    assert!(fx.paths.group_checkpoints(task.id, demo.id).exists());
    assert!(fx.paths.checkpoints(demo.id).exists());

    core.task_remove("shop", "login", FORCED, &hooks::discard)
        .await
        .expect("removes");
    assert!(!fx.paths.checkpoints(task.id).exists());
    for member in &members {
        assert!(!fx.paths.checkpoints(member.task.id).exists());
    }
    let stale = core.cleanup_items(CleanupKind::Checkpoints).await;
    assert_eq!(stale.expect("lists"), []);
}
