//! The `swarmed` command: a thin front end over `swarmed-core`.

mod account;
mod action;
mod browser;
mod builtin;
mod cleanup;
mod device;
mod events;
mod group;
mod inbox;
mod issue;
mod layout;
mod limits;
mod link;
mod merge;
mod notify;
mod pairing;
mod phone_pairing;
mod pr;
mod prompt;
mod publish;
mod pull;
mod review;
mod rewind;
mod schedule;
mod serve;
mod session;
mod setup;
mod side;
mod sites;
mod snooze;
mod terminal;
#[cfg(test)]
mod testing;
mod times;
mod upkeep;
mod watch;

use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use account::{AccountCommand, account_choice, account_named};
use action::ActionCommand;
use anyhow::Result;
use clap::{Args, Parser, Subcommand, ValueEnum};
use group::GroupCommand;
use issue::IssueCommand;
use layout::LayoutCommand;
use pr::PrCommand;
use prompt::PromptCommand;
use schedule::ScheduleCommand;
use session::SessionCommand;
use swarmed_core::agent::FakeBackend;
use swarmed_core::{
    AgentSetup, ApiKeyInfo, CloudOrigin, CloudProvider, CloudTask, Core, Coverage,
    EnvironmentChoice, FileVersion, Found, FoundKind, Group, IssueRef, LinkOutcome, MarkColour,
    McpServerView, ModelInfo, NewTaskOptions, Paths, Project, RemoveOptions, Settings, SetupStatus,
    SiblingLink, Task, VersionSide, annotated,
};
use terminal::TerminalCommand;
use watch::WatchCommand;

/// Swarmed: coding agents side by side, each in a git worktree of its own.
#[derive(Debug, Parser)]
#[command(name = "swarmed", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Manage registered repositories.
    #[command(subcommand)]
    Project(ProjectCommand),
    /// Manage groups: repositories already added, named together for work across them.
    #[command(subcommand)]
    Group(GroupCommand),
    /// Manage tasks: one worktree, one branch and one stack each.
    #[command(subcommand)]
    Task(TaskCommand),
    /// Run agent sessions in a task's worktree.
    #[command(subcommand)]
    Session(SessionCommand),
    /// List a repository's issues, or read one, from GitHub through your own `gh`, or from the
    /// Linear team or Jira project its issues come from; say or set where that is; sign Swarmed
    /// in to Linear or Jira.
    #[command(subcommand)]
    Issue(IssueCommand),
    /// List a repository's pull requests and issues, as `#` in the message box offers them,
    /// and review pull requests, other people's included, through your own `gh`.
    #[command(subcommand)]
    Pr(PrCommand),
    /// List the MCP servers agents are given: those set up in Swarmed and Claude Code's own.
    /// `swarmed mcp builtin` sets up Swarmed's built-in ones.
    Mcp(McpArgs),
    /// Show what Swarmed takes up on disk, and in memory and processor time right now.
    Usage,
    /// Show the last account usage figures, or explicitly refresh them through a session.
    Limits(limits::LimitsArgs),
    /// List tasks put away, what removed tasks left behind, and the snapshots, or delete them:
    /// tasks put away, removed with their branch; removed worktrees not deleted yet, branches
    /// of removed tasks, stale worktrees, snapshots, and the checkpoints of tasks that are gone.
    /// Nothing of a task that is not put away, no remote branch and no repository's own
    /// checkout is listed.
    Cleanup(cleanup::CleanupArgs),
    /// Keep what a task's setup produced, for new tasks of its environment to start from.
    Snapshot {
        #[command(subcommand)]
        command: SnapshotCommand,
    },
    /// Print what the agents report their work has cost: by day and by task, at API prices.
    Costs,
    /// Print the sessions' turns by day, task, agent and model, as tab-separated values.
    Analytics,
    /// List the agents sessions can run on.
    Agents,
    /// Set up an agent: install one other than Claude Code, choose the models it offers, or
    /// read again those Claude Code offers an account.
    #[command(subcommand)]
    Agent(AgentCommand),
    /// Manage accounts: sign-ins of Claude Code's other than your own, such as a work
    /// subscription, chosen per repository, task and session. `main` is your own sign-in.
    #[command(subcommand)]
    Account(AccountCommand),
    /// Serve Swarmed's own tools to an agent over standard input and output. Agents start
    /// this themselves.
    #[command(name = swarmed_core::TOOL_SERVER_ARG, hide = true)]
    ToolServer,
    /// Show the command that opens a folder in your editor, or set it.
    Editor {
        /// The new command, such as `code`, `zed` or `cursor`.
        command: Option<String>,
    },
    /// List a project's environments: the ways a task can be set up in it, the default one
    /// marked. They are edited in the app. With `--default` or `--no-default`, choose the one
    /// a new task is set up in when it names none.
    Environment {
        project: String,
        /// Set new tasks that name no environment up in this one.
        #[arg(long, value_name = "NAME", conflicts_with = "no_default")]
        default: Option<String>,
        /// Set new tasks that name no environment up the project's own way.
        #[arg(long)]
        no_default: bool,
    },
    /// List the skills Swarmed knows of, or those a session on AGENT would be offered: the
    /// ones that agent does not have by itself.
    Skills {
        /// An agent's id, such as `claude` or `codex`.
        #[arg(long)]
        agent: Option<String>,
    },
    /// Hand work to an agent in the cloud, or see what was handed over.
    #[command(subcommand)]
    Cloud(CloudCommand),
    /// Print the note kept on a project or on one of its tasks, or replace it.
    Note {
        project: String,
        /// The task the note is on; without it, the project's own note.
        task: Option<String>,
        /// Replace the note with what is read from standard input, so it stays out of the
        /// shell history. Nothing but blank space removes it.
        #[arg(long)]
        set: bool,
    },
    /// List what Claude Code remembers of a repository, MEMORY.md first, or print one memory.
    /// Only read: a memory is changed in your editor.
    Memories {
        project: String,
        /// A memory's file name, such as `MEMORY.md`, to print it whole.
        file: Option<String>,
    },
    /// Manage actions: buttons of your own that send a prompt or run a command.
    #[command(subcommand)]
    Action(ActionCommand),
    /// Manage saved prompts: sent again by typing `/name`, the first few offered as chips on
    /// New task, each by its label or else its name.
    #[command(subcommand)]
    Prompt(PromptCommand),
    /// Manage schedules: prompts sent at a time, or again and again, into a session or a new
    /// one. Only the app or `swarmed serve` sends them, while it runs.
    #[command(subcommand)]
    Schedule(ScheduleCommand),
    /// Manage watches: prompts started when something happens on GitHub, a failed run, a new
    /// issue or a new pull request. Only the app or `swarmed serve` looks, while it runs, with
    /// your own `gh`.
    #[command(subcommand)]
    Watch(WatchCommand),
    /// List the sites agents may open in a task's browser and those they may not, or allow,
    /// refuse or remove one: everywhere, in a repository or in a task. They count while
    /// Settings asks before agents open a new site.
    Sites(sites::SitesArgs),
    /// Show or replace your custom layout: sizes, spacing, fonts and colours of your own; turn
    /// your own stylesheet on or off.
    #[command(subcommand)]
    Layout(LayoutCommand),
    /// Show or replace how the terminal looks and behaves: font, cursor, colours and more.
    #[command(subcommand)]
    Terminal(TerminalCommand),
    /// Pair a browser on another device for remote access, list the paired devices or revoke
    /// one. Not a task's iOS Simulator or Android emulator: `swarmed task device`.
    #[command(subcommand)]
    Device(pairing::DeviceCommand),
    /// Serve remote access to paired browsers with no app open, as on a machine with no window,
    /// until Ctrl-C. Turns remote access on. The first Swarmed on the data also does the app's
    /// work in the background (schedules, watches, pull requests); beside an app that does,
    /// it waits and takes over once the app quits. Needs the window's files: a release's
    /// `swarmed` has them, one from `cargo install` does not.
    Serve,
    /// Print what happens in every session as it happens, whichever Swarmed does it: the app,
    /// another command or this one. Ctrl-C ends it.
    Events,
    /// Show how each kind of notice tells you (with a sound, quietly or not at all), the sound
    /// they play and the muted repositories, or set a kind's level or the sound.
    Notify(notify::NotifyArgs),
    /// Print what waits for you (needs you, failed, unread) and what runs, across every
    /// repository and the chats, as the menu bar's icon lists them: each session's id, title,
    /// repository and task, and how long it has waited.
    Inbox,
    /// Find the sessions in which something was said, closed ones included.
    Search {
        /// The words to look for, as they were written.
        query: String,
    },
    /// Find repositories, tasks and sessions by name, branch, pull request or issue number.
    ///
    /// Every word has to stand, in any case, in a name or title, a branch a task's worktree was
    /// on, a task's pull request's number or title, or its issue's number. Put-away tasks and
    /// closed sessions are included, marked, after the open ones.
    Find {
        /// The words to look for.
        #[arg(required = true)]
        words: Vec<String>,
    },
    /// Read a `swarmed://` link and say what it opens, or write one: to a repository, a task
    /// or a session, or one that fills New task with text for whoever opens it to read and
    /// send. A link never sends or starts anything by itself.
    Link(link::LinkArgs),
    /// Print the rules every agent is given, whatever the agent or model, or replace them.
    Rules {
        /// Replace the rules with what is read from standard input. Nothing but blank space
        /// removes them. Sessions started from then on get them.
        #[arg(long)]
        set: bool,
    },
    /// Store, remove or list the API keys given to agents other than Claude Code, or with
    /// `--project` a repository's secrets, given to every agent of its tasks.
    #[command(subcommand)]
    Key(KeyCommand),
    /// Show whether new sessions are named by a model after their first message, or set it.
    AutoTitle {
        #[arg(value_enum)]
        state: Option<Switch>,
    },
    /// Show the branch a task called fix-login would get, or set what new tasks' branches
    /// start with. A repository whose config sets a `branch_pattern` of its own keeps it.
    BranchPrefix {
        /// The new prefix, such as `jd` or `team-a/feat`, joined to the task by one `/`; `""`
        /// for your login, as without one.
        prefix: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
enum AgentCommand {
    /// List the agents that can be set up, and whether each is installed and configured.
    Status,
    /// Install an agent with Homebrew and configure it.
    Install { id: String },
    /// Configure an installed agent; with MODELS, offer those in its model menu.
    Configure { id: String, models: Vec<String> },
    /// Ask an agent that knows its own models, such as Codex, which ones it offers, and
    /// offer those. For `claude`, read again those Claude Code offers an account, and print
    /// each: its value (what `--model` takes), its name, whether it is pinned or an alias, and
    /// the efforts it takes.
    Models {
        id: String,
        /// Claude Code's account to ask for, or `main`, its own sign-in, as without one.
        #[arg(long)]
        account: Option<String>,
    },
    /// Make MODEL the one a session on the agent starts on when it picks none, for an agent
    /// whose default Swarmed chooses, such as Cursor: it is listed first from then on.
    Default { id: String, model: String },
    /// Turn updating the agents by themselves on or off: their own programs, where Swarmed can,
    /// and which models they offer, once a day, by the Swarmed that keeps running. Without a
    /// state, print it, with how each agent stands.
    Updates { state: Option<Switch> },
}

#[derive(Debug, Subcommand)]
enum CloudCommand {
    /// Hand PROMPT to a Codex cloud agent working on the project's repository as it is on
    /// GitHub. Refused if the repository has no cloud environment at the provider.
    Delegate {
        project: String,
        prompt: String,
        /// Start from this task's branch, if it has been pushed; else from the base branch.
        #[arg(long)]
        task: Option<String>,
        /// Whose cloud: `codex` or `claude`.
        #[arg(long, default_value = "codex")]
        provider: String,
    },
    /// Hand the conversation of session SESSION to a cloud agent: what was said in it and the
    /// plans its agent proposed, under what the cloud agent is to do with them.
    HandOn {
        session: i64,
        /// What to do with it. Left out, the cloud agent carries on where it ended.
        #[arg(default_value = "")]
        instruction: String,
        /// Whose cloud: `codex` or `claude`.
        #[arg(long, default_value = "codex")]
        provider: String,
    },
    /// List the cloud tasks delegated from a project, with their statuses as of now.
    List { project: String },
    /// Print what a Codex cloud task changed, by its id from `cloud list`.
    Diff { id: i64 },
    /// Apply what a Codex cloud task changed to a local task's worktree, uncommitted.
    Apply {
        id: i64,
        project: String,
        task: String,
    },
    /// Move a cloud task among the others of its project, as the app lists them.
    Move {
        id: i64,
        /// How many places: negative for earlier, as in `--by=-1`.
        #[arg(long, allow_hyphen_values = true)]
        by: i32,
    },
}

#[derive(Debug, Subcommand)]
enum KeyCommand {
    /// List the providers a key can be stored for, and which have one; with `--project`, the
    /// names of that repository's secrets, never their values.
    List {
        /// The repository whose secrets to list.
        #[arg(long)]
        project: Option<String>,
    },
    /// Store a provider's key, or with `--project` a repository's secret, read from standard
    /// input so it stays out of the shell history.
    Set {
        /// The environment variable it is for, such as `OPENROUTER_API_KEY`, or a secret's
        /// own, such as `STRIPE_TEST_KEY`.
        name: String,
        /// Keep it as this repository's secret, which every agent of its tasks gets as
        /// `$NAME` from its next start.
        #[arg(long)]
        project: Option<String>,
    },
    /// Remove a provider's key, or with `--project` a repository's secret.
    Rm {
        name: String,
        /// The repository whose secret to remove.
        #[arg(long)]
        project: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Switch {
    On,
    Off,
}

#[derive(Debug, Subcommand)]
enum ProjectCommand {
    /// Register the git repository at PATH.
    Add {
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Project name; defaults to the repository's directory name.
        #[arg(long)]
        name: Option<String>,
    },
    /// List registered projects: each repository with its folder, the chats and groups marked.
    List,
    /// Take a project out of Swarmed: its tasks' worktrees, its sessions' history and its notes
    /// go; the repository and its branches stay. A repository a group names stays until the
    /// group is removed; a group is removed as `swarmed group rm` removes it.
    Rm {
        project: String,
        /// Also remove tasks that hold uncommitted or unpushed work.
        #[arg(long)]
        force: bool,
    },
    /// Print the path of a project's local config file.
    Config { project: String },
    /// Move a project among the others, as the app lists them: a pinned one among the pinned.
    Move {
        project: String,
        /// How many places: negative for earlier, as in `--by=-1`.
        #[arg(long, allow_hyphen_values = true)]
        by: i32,
    },
    /// Pin a project above the others that are not pinned.
    Pin { project: String },
    /// Unpin a project: it goes first among the others that are not pinned.
    Unpin { project: String },
    /// Mute a repository: none of its notices interrupts you. Its sessions still count on the
    /// Dock and in the inbox.
    Mute { project: String },
    /// Unmute a repository: its notices tell you again, as `swarmed notify` says.
    Unmute { project: String },
}

/// What `swarmed task new` is given.
#[derive(Debug, Args)]
struct NewArgs {
    project: String,
    name: String,
    /// Check out this existing branch instead of creating a new one.
    #[arg(long)]
    branch: Option<String>,
    /// Start the new branch from this branch instead of the base, which it then is for
    /// the task: for work stacked on another branch's. For a group, each repository's new
    /// branch starts from its own branch of this name.
    #[arg(long, conflicts_with = "branch")]
    from: Option<String>,
    /// Set the task up in this environment of the project; see `swarmed environment`.
    /// Without it, the task is set up in the project's default environment, if it has one.
    #[arg(long, conflicts_with = "no_environment")]
    environment: Option<String>,
    /// Set the task up the project's own way, whatever its default environment.
    #[arg(long)]
    no_environment: bool,
    /// Run the task's Claude Code sessions on this account, or on `main`, Claude Code's own
    /// sign-in; see `swarmed account`. Without it, on the project's default account, if it has
    /// one. The task keeps it.
    #[arg(long, value_name = "NAME|main")]
    account: Option<String>,
    /// Start the task's first session with this prompt: the session is made at once, the
    /// prompt waits for the setup, and goes once it finished well.
    #[arg(long)]
    prompt: Option<String>,
    /// The agent the first session runs on, by its id from `swarmed agents`; defaults to
    /// Claude Code.
    #[arg(long, requires = "prompt")]
    agent: Option<String>,
    /// The model the first session runs on; defaults to the agent's own default.
    #[arg(long, requires = "prompt")]
    model: Option<String>,
    /// What the first session is for: architect, planner, implementer or reviewer; an
    /// architect or a planner starts in plan mode and a reviewer in Auto, unless the role
    /// defaults in the settings say otherwise; Auto only on Claude Code. Without it, it has no
    /// role.
    #[arg(long, requires = "prompt")]
    role: Option<String>,
    /// The issue the task is for, which it records: a GitHub issue's number (`12`), which its
    /// pull request text then closes (`Closes #12`), or a key of the tracker the repository's
    /// issues come from (`ENG-123`), which its pull request text names. See `swarmed issue
    /// list` and `swarmed issue source`.
    #[arg(long, value_parser = issue::issue_ref)]
    issue: Option<IssueRef>,
    /// Make the task on this pull request's branch, after a fetch. One from a fork is
    /// fetched into a branch of the task's own, `pr-N`, which cannot be pushed back to it: no
    /// remote is added. See `swarmed pr list --open`.
    #[arg(
        long = "pr",
        value_parser = clap::value_parser!(u64).range(1..),
        conflicts_with_all = ["branch", "from"]
    )]
    pull: Option<u64>,
}

#[derive(Debug, Subcommand)]
enum TaskCommand {
    /// Create a task: branch, worktree, then the `setup` hook. In the project `.chats`, a
    /// chat: a folder of its own, with no repository and no branch.
    New(NewArgs),
    /// Suggest a name for a task that starts with PROMPT, as the app names new tasks.
    Name {
        project: String,
        prompt: String,
        /// The agent the task is to run on, which thinks of the name. Claude Code if left out.
        #[arg(long)]
        agent: Option<String>,
        /// The account the task is to run on, which Claude Code names it on, or `main`.
        /// Without it, the project's default account, if it has one.
        #[arg(long, value_name = "NAME|main")]
        account: Option<String>,
    },
    /// List a project's tasks.
    List {
        project: String,
        /// Include removed tasks.
        #[arg(long)]
        all: bool,
    },
    /// Run the `setup` hook again. What a session of the task waits to send until it is set
    /// up goes once it finished well.
    Setup { project: String, name: String },
    /// Send what a session of the task waits to send until it is set up now, in the worktree
    /// as it is: for a setup that failed, was stopped or was cut short.
    StartAnyway { project: String, name: String },
    /// Print what the task's last setup printed, and how it ended.
    SetupLog { project: String, name: String },
    /// Run the task's `start` command in the foreground until it ends or is interrupted, the
    /// way the app keeps it running in the background.
    Start { project: String, name: String },
    /// Run `teardown`, remove the worktree and archive the task.
    Rm {
        project: String,
        name: String,
        /// Remove despite uncommitted changes, unpushed commits or a failing teardown.
        #[arg(long)]
        force: bool,
        /// Also delete the task's local branch, unless commits on it are on neither the base nor
        /// a remote: then it is kept, and that is said.
        #[arg(long)]
        delete_branch: bool,
    },
    /// Put a finished task away: stop its agents and its stack, and list it as done. Its
    /// sessions are closed too if the settings say so. Nothing is deleted.
    Done {
        project: String,
        name: String,
        /// Also close the open sessions of other tasks that work for its sessions, however far
        /// down. Their tasks stay as they are.
        #[arg(long)]
        close_workers: bool,
    },
    /// Bring a task that was put away back to the others. Nothing is started.
    Undone { project: String, name: String },
    /// Show the pull request of the task's branch and how its checks stand, or resume sending
    /// its news to the agent by itself.
    Pull(pull::PullArgs),
    /// Merge the pull request of the task's branch as it is now, or have GitHub merge it once
    /// its requirements are met. No branch is deleted.
    Merge(merge::MergeArgs),
    /// Ask someone to review the pull request of the task's branch, or list who can be asked.
    Review(review::ReviewArgs),
    /// Move a task among the project's other open tasks, as the app lists them: a pinned one
    /// among the pinned.
    Move {
        project: String,
        name: String,
        /// How many places: negative for earlier, as in `--by=-1`.
        #[arg(long, allow_hyphen_values = true)]
        by: i32,
    },
    /// Pin a task above the project's other open tasks that are not pinned.
    Pin { project: String, name: String },
    /// Unpin a task: it goes first among the project's tasks that are not pinned.
    Unpin { project: String, name: String },
    /// Highlight a task in a colour of your own, in the sidebar, where it is: nothing but you
    /// takes it off.
    Highlight {
        project: String,
        name: String,
        /// `green`, `blue`, `yellow`, `red` or `purple`.
        #[arg(required_unless_present = "off")]
        colour: Option<String>,
        /// Take the highlight off instead.
        #[arg(long, conflicts_with = "colour")]
        off: bool,
    },
    /// List what the task's agents left running in the background, and how it ended.
    Background { project: String, name: String },
    /// Commit everything in the task's worktree, once the repository's `commit` hook passes.
    Commit {
        project: String,
        name: String,
        /// The commit message.
        #[arg(short, long)]
        message: String,
    },
    /// Print a commit message written for the task's uncommitted work. Commits nothing.
    CommitMessage {
        project: String,
        name: String,
        /// Have this session's agent write it, on the session's model. Without it, and for a
        /// session on Claude Code, Claude Code's smallest model writes.
        #[arg(long)]
        session: Option<i64>,
    },
    /// Print a pull request title and description written for the task's branch. Opens
    /// nothing.
    PrMessage {
        project: String,
        name: String,
        /// Have this session's agent write it, on the session's model. Without it, and for a
        /// session on Claude Code, Claude Code's smallest model writes.
        #[arg(long)]
        session: Option<i64>,
    },
    /// Push the branch the task's worktree is on to its remote, once the repository's `push`
    /// hook passes.
    Push { project: String, name: String },
    /// Put the task's worktree on another of the branches it has been on: the task's own,
    /// unless one is named. Changes that are not committed come along unless they conflict.
    Switch {
        project: String,
        name: String,
        /// One of the branches `swarmed task commit` or the app has seen the worktree on.
        branch: Option<String>,
    },
    /// Open a pull request for the task's branch. Without a title, the task's commits give
    /// the title and the description, which for a member of a group's task links its siblings'
    /// pull requests; once it is open, each sibling's open one links it in its description too.
    Pr {
        project: String,
        name: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        body: Option<String>,
        /// Open it as a draft.
        #[arg(long)]
        draft: bool,
        /// For a member of a group's task, leave its siblings' pull requests' descriptions as
        /// they are.
        #[arg(long)]
        no_link_siblings: bool,
    },
    /// List the files the task has changed, or print one file's diff, or write one version of
    /// it out.
    Changes {
        project: String,
        name: String,
        /// Print this file's diff instead of the list.
        path: Option<String>,
        #[command(flatten)]
        version: VersionFlags,
        /// Print the diff with who wrote each line it adds beside it: `#12 t3` for the turn of
        /// session 12 that message 3 began, `outside` for outside any turn, nothing for a line
        /// from before the oldest checkpoint kept.
        #[arg(long, requires = "path", conflicts_with_all = ["old", "new"])]
        who: bool,
    },
    /// Print one file of the task's worktree: text, cut as a diff is when long; an image byte
    /// for byte, to send to a file; anything else said by what it is.
    File {
        project: String,
        name: String,
        /// The file, relative to the worktree.
        path: String,
    },
    /// Open the task's worktree in your editor, or its running stack in the browser.
    Open {
        project: String,
        name: String,
        /// Open the project's `open_url` in the browser instead of the editor.
        #[arg(long)]
        browser: bool,
    },
    /// Start the task's own Chrome, or find the one that runs, and print where its DevTools
    /// endpoint answers, for tools that drive a browser. It runs on after this command ends,
    /// until it is stopped, its task is put away or removed, or the app stops it unused.
    Browser(browser::BrowserArgs),
    /// Start the task's own iOS Simulator or Android emulator, made on first use, in a window
    /// of its own, and print its id: the simulator's UDID or the emulator's serial. It runs on
    /// after this command ends, until it is stopped, its task is put away or removed, or the
    /// app stops it unused.
    Device(device::DeviceArgs),
}

/// Which version of a changed file to write out in place of its diff.
#[derive(Debug, Args)]
pub(crate) struct VersionFlags {
    /// Write the file out as it was: where the task's branch started, or where the turn began.
    /// An image is written byte for byte, to send to a file.
    #[arg(long, requires = "path", conflicts_with = "new")]
    old: bool,
    /// Write the file out as it is: in the worktree now, or where the turn ended.
    #[arg(long, requires = "path")]
    new: bool,
}

impl VersionFlags {
    /// The version asked for, if one is.
    pub(crate) fn side(&self) -> Option<VersionSide> {
        if self.old {
            Some(VersionSide::Old)
        } else if self.new {
            Some(VersionSide::New)
        } else {
            None
        }
    }
}

/// Writes one version of the file `path` out, a changed one or any of a task's worktree: text as
/// it is, an image byte for byte, for sending to a file. What is not written, a file not there,
/// something neither text nor an image, or an image for a terminal, is said aside in one line,
/// and so is text cut short. A closed pipe is not an error, as with [`say`].
pub(crate) fn write_version(path: &str, side: VersionSide, version: &FileVersion) {
    let out = |bytes: &[u8]| drop(std::io::stdout().lock().write_all(bytes));
    match version {
        FileVersion::Absent if side == VersionSide::Old => {
            aside(&format!("{path} was not there: it is new"));
        }
        FileVersion::Absent => aside(&format!("{path} is not there: it was deleted")),
        FileVersion::Text {
            text, truncated, ..
        } => {
            out(text.as_bytes());
            if *truncated {
                aside("[the file is longer; the rest is not shown]");
            }
        }
        FileVersion::Image { bytes, .. } if std::io::stdout().is_terminal() => aside(&format!(
            "{path} is an image of {bytes} bytes: send it to a file, as with `> image`"
        )),
        FileVersion::Image { .. } => out(&version.image_bytes().unwrap_or_default()),
        FileVersion::Other { what, bytes, .. } => {
            aside(&format!(
                "{path} is {what}, of {bytes} bytes: not written out"
            ));
        }
    }
}

/// Prints the file `path` of a task's worktree as [`write_version`] writes one out. One not
/// there is only said to be so: it may never have been, a path mistyped.
async fn print_file(core: &Core, (project, name): (&str, &str), path: &str) -> Result<()> {
    match core.task_file(project, name, path).await?.version {
        FileVersion::Absent => aside(&format!("{path} is not there")),
        version => write_version(path, VersionSide::New, &version),
    }
    Ok(())
}

/// Lists the files a task has changed, or prints one file's diff, with who wrote each added
/// line if `who`, or writes one version of it out.
async fn changes(
    core: &Core,
    (project, name): (&str, &str),
    path: Option<String>,
    (side, who): (Option<VersionSide>, bool),
) -> Result<()> {
    match (path, side) {
        (Some(path), Some(side)) => {
            let version = core.task_change_version(project, name, &path, side).await?;
            write_version(&path, side, &version);
        }
        (Some(path), None) if who => {
            let diff = core.task_diff(project, name, &path).await?;
            let authors = core.task_line_authors(project, name, &path).await?;
            say(&annotated(&diff.text, &authors));
        }
        (Some(path), None) => say(&core.task_diff(project, name, &path).await?.text),
        (None, _) => {
            for file in core.task_changes(project, name).await? {
                let count = |n: Option<u32>| n.map_or_else(|| "-".to_string(), |n| n.to_string());
                let (added, removed) = (count(file.added), count(file.removed));
                say(&format!("+{added}\t-{removed}\t{}", file.path));
            }
        }
    }
    Ok(())
}

/// Writes a line to stdout. A closed pipe (`swarmed task list | head`) is not an error worth
/// reporting, which is why this is not `println!`: that panics instead.
pub(crate) fn say(line: &str) {
    writeln!(std::io::stdout().lock(), "{line}").ok();
}

/// What a task or a session is highlighted in, said after it was changed.
pub(crate) fn highlight_said(colour: Option<MarkColour>) -> String {
    colour.map_or_else(
        || "not highlighted".to_string(),
        |colour| format!("highlighted {}", colour.as_str()),
    )
}

/// Text someone else wrote on GitHub (an issue, a pull request's title, a check's name),
/// without the control characters that would make the terminal do something, such as set its
/// title or the clipboard. Line breaks and tabs stay.
pub(crate) fn printable(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect()
}

/// Writes a line to stderr, apart from what a command prints: a note on the side, which must
/// not get into what is piped on. A closed stderr is no reason to fail either.
pub(crate) fn aside(line: &str) {
    writeln!(std::io::stderr().lock(), "{line}").ok();
}

/// Shows hook output, indented so it reads apart from Swarmed's own lines.
pub(crate) fn hook_line(line: &str) {
    say(&format!("  | {line}"));
}

/// `SWARMED_FAKE_AGENT` swaps Claude for the scripted agent, to try the CLI without tokens.
fn open_core() -> Result<Core> {
    let paths = Paths::from_env()?;
    if std::env::var_os("SWARMED_FAKE_AGENT").is_some() {
        return Ok(Core::with_backend(paths, Arc::new(FakeBackend::default()))?);
    }
    let mut core = Core::open(paths)?;
    // An agent starts this same executable to reach Swarmed's own tools.
    if let Ok(executable) = std::env::current_exe() {
        core.set_tool_server(executable);
    }
    Ok(core)
}

#[tokio::main]
async fn main() -> Result<ExitCode> {
    let cli = Cli::parse();
    // Needs no data directory, and must not print anything but the protocol.
    if matches!(cli.command, Command::ToolServer) {
        let served = swarmed_core::serve_tools(std::io::stdin().lock(), std::io::stdout().lock());
        return Ok(served?);
    }
    let mut core = open_core()?;
    // `swarmed serve` goes on after the turns it runs, as the app does: a session it runs may
    // start a task, and it takes the house once that is free.
    if matches!(cli.command, Command::Serve) {
        core.set_stays();
    }
    let core = Arc::new(core);
    // What of the configuration could not be understood: said, and the command goes on with
    // the rest.
    for problem in core.config_problems().unwrap_or_default() {
        aside(&problem);
    }
    let done = match cli.command {
        // Apart from the rest: `action run` waits for what it started to end.
        Command::Action(command) => action::run(&core, command).await,
        Command::Session(command) => sessions(&core, command).await,
        // Pairing the phone app waits for the phone and for an answer.
        Command::Device(command) => pairing::run(&core, &command).await,
        // Apart from the rest too: it keeps the core for the followers it spawns, and leaves
        // as the app does.
        Command::Serve => serve::run(Arc::clone(&core)).await,
        command => run(&core, command).await,
    };
    // A stack a command started lives only as long as this process: it is not left behind.
    // Only those: the stacks of a Swarmed running beside this command are its own. So are the
    // actions it ran in the background.
    core.stacks_stop_started().await;
    core.action_runs_stop_started().await;
    // The core goes before the command ends, as it would after any other command.
    drop(core);
    match done {
        // A run that did not end well ends the command with its own code.
        Err(error) if error.is::<action::Ended>() => {
            aside(&error.to_string());
            let status = error
                .downcast_ref::<action::Ended>()
                .map_or(1, |ended| ended.code);
            Ok(ExitCode::from(u8::try_from(status).unwrap_or(1)))
        }
        done => done.map(|()| ExitCode::SUCCESS),
    }
}

async fn run(core: &Arc<Core>, command: Command) -> Result<()> {
    match command {
        Command::Project(command) => project(core, command).await,
        Command::Group(command) => group::run(core, command).await,
        Command::Task(command) => task(core, command).await,
        Command::Issue(command) => issue::run(core, command).await,
        Command::Pr(command) => pr::run(core, command).await,
        // Answered in `main`: the tool server before anything was opened, an action apart,
        // since `action run` waits for what it started to end, a session with the tools for
        // reaching other sessions, a device, since pairing one may wait, and serving, which leaves
        // as the app does.
        Command::ToolServer
        | Command::Action(_)
        | Command::Session(_)
        | Command::Device(_)
        | Command::Serve => Ok(()),
        Command::Agent(command) => agent(core, command).await,
        Command::Account(command) => account::run(core, command),
        Command::Mcp(args) => mcp_command(core, args).await,
        Command::Usage => usage(core).await,
        Command::Limits(args) => limits::run(core, args).await,
        Command::Cleanup(args) => cleanup::run(core, args).await,
        Command::Snapshot { command } => snapshot(core, command).await,
        Command::Costs => costs(core),
        Command::Analytics => analytics(core),
        Command::Agents => {
            agents(core);
            Ok(())
        }
        Command::Editor { command } => editor(core, command),
        Command::AutoTitle { state } => auto_title(core, state),
        Command::BranchPrefix { prefix } => branch_prefix(core, prefix),
        Command::Key(command) => key(core, command),
        Command::Note { project, task, set } => note(core, &project, task.as_deref(), set),
        Command::Memories { project, file } => memories(core, &project, file.as_deref()),
        Command::Environment {
            project,
            default,
            no_default,
        } => environments(core, &project, default.as_deref(), no_default),
        Command::Cloud(command) => cloud(core, command).await,
        Command::Skills { agent } => {
            skills(core, agent.as_deref());
            Ok(())
        }
        Command::Rules { set } => rules(core, set),
        Command::Prompt(command) => prompt::run(core, command),
        Command::Schedule(command) => schedule::run(core, command),
        Command::Watch(command) => watch::run(core, command),
        Command::Sites(args) => sites::run(core, args),
        Command::Layout(command) => layout::run(core, &command),
        Command::Terminal(command) => terminal::run(core, &command),
        Command::Search { query } => search(core, &query),
        Command::Find { words } => find(core, &words.join(" ")),
        Command::Link(args) => link::run(core, args),
        Command::Events => events::run(core).await,
        Command::Inbox => inbox::run(core),
        Command::Notify(args) => notify::run(core, args),
    }
}

/// `swarmed session`: a session run from here gets the same tools for reaching other sessions
/// as in the app.
async fn sessions(core: &Arc<Core>, command: SessionCommand) -> Result<()> {
    if let Err(error) = core.serve_session_tools() {
        aside(&format!("Could not start session tools: {error}"));
    }
    session::session(core, command).await
}

/// Prints what the agents report their work has cost.
fn costs(core: &Core) -> Result<()> {
    let costs = core.costs()?;
    let covered = costs.coverage;
    say(&format!(
        "today {}\tlast 7 days {}\tin all {}",
        cost_of(costs.today, covered.today),
        cost_of(costs.week, covered.week),
        cost_of(costs.total, covered.total)
    ));
    for task in &costs.tasks {
        say(&format!(
            "${:.2}\t{} / {}",
            task.usd, task.project, task.task
        ));
    }
    Ok(())
}

/// A sum of costs as read: "not reported" where no turn said one, and how many turns it covers
/// where only some did, rather than a cost of nothing for the rest.
fn cost_of(usd: f64, coverage: Coverage) -> String {
    let Coverage { turns, priced } = coverage;
    match priced {
        0 if turns > 0 => "not reported".to_string(),
        priced if priced < turns => format!("${usd:.2} ({priced} of {turns} turns priced)"),
        _ => format!("${usd:.2}"),
    }
}

#[derive(Debug, Subcommand)]
enum SnapshotCommand {
    /// Keep the files git ignores in the task's worktree as the snapshot of its environment.
    Save { project: String, task: String },
    /// List the project's snapshots, saying which are behind the base: their dependencies have
    /// changed there since they were taken.
    List { project: String },
    /// Forget a snapshot: the one of tasks without an environment, unless one is named.
    Remove {
        project: String,
        #[arg(long)]
        environment: Option<String>,
    },
}

async fn snapshot(core: &Core, command: SnapshotCommand) -> Result<()> {
    let describe = |snapshot: &swarmed_core::Snapshot| {
        let environment = snapshot.environment.as_deref().unwrap_or("(none)");
        let behind = if snapshot.behind {
            "\tbehind the base: its dependencies have changed there since"
        } else {
            ""
        };
        format!(
            "{environment}\tfrom {}\t{} entries{behind}",
            snapshot.task, snapshot.entries
        )
    };
    match command {
        SnapshotCommand::Save { project, task } => {
            say(&describe(&core.snapshot_save(&project, &task).await?));
        }
        SnapshotCommand::List { project } => {
            for snapshot in core.snapshots(&project).await? {
                say(&describe(&snapshot));
            }
        }
        SnapshotCommand::Remove {
            project,
            environment,
        } => core.snapshot_remove(&project, environment.as_deref())?,
    }
    Ok(())
}

/// Prints the sessions' turns added up, one day, task, agent and model to a line.
fn analytics(core: &Core) -> Result<()> {
    // `priced` comes last, so that what reads the columns by place still finds the others.
    say("day\tproject\ttask\tagent\tmodel\tturns\tfailed\tusd\tseconds\tpriced");
    for stats in core.analytics()? {
        say(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.4}\t{}\t{}",
            stats.day,
            stats.project,
            stats.task,
            stats.agent,
            stats.model,
            stats.turns,
            stats.failed,
            stats.usd,
            stats.duration_ms / 1000,
            stats.priced
        ));
    }
    Ok(())
}

/// Prints the sessions in which `query` was said.
fn search(core: &Core, query: &str) -> Result<()> {
    for hit in core.sessions_search(query)? {
        let closed = if hit.closed { ", closed" } else { "" };
        say(&format!(
            "{}\t{} / {}{closed}\t{}\n\t{}",
            hit.session_id, hit.project, hit.task, hit.title, hit.snippet
        ));
    }
    Ok(())
}

/// Prints what `words` find, one line each: its kind, where it is, then what it is known by.
fn find(core: &Core, words: &str) -> Result<()> {
    for found in core.find(words)? {
        say(&found_line(&found));
    }
    Ok(())
}

/// One place found as a line of tab-separated fields: a task with its branch, pull request
/// and issue, a session with its title.
fn found_line(found: &Found) -> String {
    let place = format!(
        "{} / {}",
        found.project,
        found.task.as_deref().unwrap_or_default()
    );
    let mut fields = match found.kind {
        FoundKind::Project => return format!("repository\t{}", found.project),
        FoundKind::Task => task_fields(found, place),
        FoundKind::Session => vec![
            format!("session {}", found.session_id.unwrap_or_default()),
            place,
            printable(&found.title),
        ],
    };
    let marks = [(found.put_away, "put away"), (found.closed, "closed")];
    fields.extend(
        marks
            .iter()
            .filter(|(on, _)| *on)
            .map(|(_, mark)| mark.to_string()),
    );
    fields.join("\t")
}

/// A task found, where it is, its branch, its pull request and its issue, as fields of a line.
fn task_fields(found: &Found, place: String) -> Vec<String> {
    let mut fields = vec!["task".to_string(), place];
    fields.extend(found.branch.clone());
    if let (Some(number), Some(title)) = (found.pull, &found.pull_title) {
        fields.push(format!("#{number} {}", printable(title)));
    }
    fields.extend(found.issue.map(|number| format!("issue #{number}")));
    fields
}

fn editor(core: &Core, command: Option<String>) -> Result<()> {
    if let Some(editor) = command {
        let settings = Settings {
            editor,
            ..core.settings()?
        };
        core.set_settings(&settings)?;
    }
    say(&core.settings()?.editor);
    Ok(())
}

/// Sets the branch prefix if one is given, then prints the branch a task gets with it.
fn branch_prefix(core: &Core, prefix: Option<String>) -> Result<()> {
    if let Some(branch_prefix) = prefix {
        let settings = Settings {
            branch_prefix,
            ..core.settings()?
        };
        core.set_settings(&settings)?;
    }
    let prefix = core.settings()?.branch_prefix;
    say(&swarmed_core::branch_example(&prefix)?);
    Ok(())
}

/// A provider's key, or with a project that repository's secret: listed by name, stored from
/// standard input or removed. Neither is ever printed.
fn key(core: &Core, command: KeyCommand) -> Result<()> {
    match command {
        KeyCommand::List { project: None } => {
            core.api_keys()?.iter().for_each(|key| say(&key_row(key)));
        }
        KeyCommand::List {
            project: Some(project),
        } => core
            .project_secrets(&project)?
            .iter()
            .for_each(|name| say(name)),
        KeyCommand::Set { name, project } => {
            let value = line_from_stdin()?;
            match project {
                Some(project) => core.set_project_secret(&project, &name, &value)?,
                None => core.set_api_key(&name, &value)?,
            }
            say(&format!("stored {name}"));
        }
        KeyCommand::Rm {
            name,
            project: Some(project),
        } => core.delete_project_secret(&project, &name)?,
        KeyCommand::Rm {
            name,
            project: None,
        } => core.delete_api_key(&name)?,
    }
    Ok(())
}

/// One line read from standard input, as a secret is typed or piped in.
fn line_from_stdin() -> Result<String> {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    Ok(line)
}

fn note(core: &Core, project: &str, task: Option<&str>, set: bool) -> Result<()> {
    if set {
        let text = std::io::read_to_string(std::io::stdin())?;
        return Ok(core.set_note(project, task, &text)?);
    }
    say(core.note(project, task)?.trim_end());
    Ok(())
}

/// The folder Claude Code keeps a repository's memories in, on the side, then one line per
/// memory: its file, its name and what it is about. With `file`, that memory whole. What an
/// agent wrote is printed without the control characters that would make the terminal do
/// something.
fn memories(core: &Core, project: &str, file: Option<&str>) -> Result<()> {
    if let Some(file) = file {
        say(&printable(core.memory(project, file)?.trim_end()));
        return Ok(());
    }
    let memories = core.memories(project)?;
    let guessed = if memories.guessed {
        " (guessed: run /memory once in a Claude Code session of the repository)"
    } else {
        ""
    };
    let folder = memories.folder.display();
    aside(&printable(&format!("{folder}{guessed}")));
    for memory in &memories.memories {
        let line = format!("{}\t{}\t{}", memory.file, memory.name, memory.description);
        say(&printable(&line));
    }
    Ok(())
}

/// One line per skill: whose it is, its name, whether it is shared, and when to use it.
fn skills(core: &Core, agent: Option<&str>) {
    let skills = agent.map_or_else(|| core.skills(), |agent| core.skills_offered(agent, None));
    for skill in skills {
        let shared = ["kept back", "shared"][usize::from(skill.shared)];
        say(&format!(
            "{}\t{}\t{shared}\t{}",
            skill.origin, skill.name, skill.description
        ));
    }
}

async fn cloud(core: &Core, command: CloudCommand) -> Result<()> {
    let row = |task: &CloudTask| {
        say(&format!(
            "{}\t{}\t{}\t{}\t{}",
            task.provider,
            task.status,
            task.branch,
            task.url,
            task.prompt.lines().next().unwrap_or_default()
        ));
    };
    match command {
        CloudCommand::Delegate {
            project,
            prompt,
            task,
            provider,
        } => {
            let provider = CloudProvider::parse(&provider)
                .ok_or_else(|| anyhow::anyhow!("there is no cloud provider `{provider}`"))?;
            let origin = CloudOrigin {
                task: task.as_deref(),
                session: None,
                provider,
            };
            row(&core.cloud_delegate(&project, &prompt, origin).await?);
        }
        CloudCommand::HandOn {
            session,
            instruction,
            provider,
        } => {
            let provider = CloudProvider::parse(&provider)
                .ok_or_else(|| anyhow::anyhow!("there is no cloud provider `{provider}`"))?;
            let handed = core.cloud_delegate_conversation(session, &instruction, provider);
            row(&handed.await?);
        }
        CloudCommand::List { project } => {
            core.cloud_tasks(&project, true).await?.iter().for_each(row);
        }
        CloudCommand::Diff { id } => say(&core.cloud_task_diff(id).await?),
        CloudCommand::Move { id, by } => {
            core.cloud_task_move(id, by)?;
            say("moved");
        }
        CloudCommand::Apply { id, project, task } => {
            core.cloud_task_apply(id, &project, &task).await?;
            say(&format!("applied to `{task}`, uncommitted"));
        }
    }
    Ok(())
}

/// Opens a task's pull request, from its commits unless a title or a body is given; for a
/// member of a group's task, then links it from its siblings' open ones, unless `link` is off.
async fn open_pull(
    core: &Core,
    (project, name): (&str, &str),
    (title, body): (Option<String>, Option<String>),
    (draft, link): (bool, bool),
) -> Result<()> {
    let mut text = core.task_pull_draft(project, name).await?;
    text.title = title.unwrap_or(text.title);
    text.body = body.unwrap_or(text.body);
    let opened = core.task_pull_create(project, name, &text, draft).await?;
    say(&format!("opened #{} {}", opened.number, opened.url));
    let (_, task) = core.task(project, name)?;
    if link && task.group_task.is_some() {
        link_siblings(core, project, name).await;
    }
    Ok(())
}

/// Links a member's pull request, just opened, from its siblings' open ones, and says how each
/// went. What fails here fails nothing: the pull request is open.
async fn link_siblings(core: &Core, project: &str, name: &str) {
    match core.task_pull_link_siblings(project, name).await {
        Ok(links) => {
            for link in &links {
                say(&printable(&link_line(link)));
            }
        }
        Err(error) => aside(&format!(
            "its siblings' pull requests were not linked: {error}"
        )),
    }
}

/// How linking from one sibling went, in one line. `gh`'s words come from GitHub.
fn link_line(link: &SiblingLink) -> String {
    let pull = format!("{}#{}", link.repository, link.number);
    match (link.outcome, &link.why) {
        (LinkOutcome::Linked, _) => format!("linked from {pull}"),
        (LinkOutcome::Already, _) => format!("{pull} links it already"),
        (LinkOutcome::Failed, why) => {
            let why = why.as_deref().unwrap_or("`gh` did not say why");
            format!("not linked from {pull}: {why}")
        }
    }
}

/// Prints what the task's agents left running, one to a line.
fn background(core: &Core, project: &str, name: &str) -> Result<()> {
    let tasks = core.task_background(project, name)?;
    if tasks.is_empty() {
        say("nothing was left running");
    }
    for task in tasks {
        say(&format!(
            "{:?}\t{}\t{}\tsession {}",
            task.state, task.task_id, task.description, task.session_id
        ));
    }
    Ok(())
}

/// Waits for what sets a task up. Ctrl-C stops the setup with everything it started, as
/// quitting the app does, and it then ends as stopped; a second Ctrl-C stops waiting for that.
/// The setup runs in a process group of its own, which Ctrl-C does not reach by itself.
pub(crate) async fn setting_up<T>(
    core: &Core,
    making: impl Future<Output = swarmed_core::Result<T>>,
) -> Result<T> {
    let mut making = std::pin::pin!(making);
    tokio::select! {
        made = &mut making => return Ok(made?),
        _ = tokio::signal::ctrl_c() => {}
    }
    aside("stopping setup; Ctrl-C again to stop waiting for it");
    let stopping = async {
        core.setups_stop_all().await;
        making.await
    };
    tokio::select! {
        made = stopping => Ok(made?),
        _ = tokio::signal::ctrl_c() => Err(anyhow::anyhow!("interrupted while setup was stopping")),
    }
}

/// Runs a task's stack until it ends or Ctrl-C, printing what it prints, then stops it.
async fn stack(core: &Core, project: &str, name: &str) -> Result<()> {
    if !core.stack_start(project, name)? {
        say("this task's project has no `start` command");
        return Ok(());
    }
    say("started; Ctrl-C stops it");
    let mut printed = 0;
    let mut interrupted = Box::pin(tokio::signal::ctrl_c());
    loop {
        // Asked before the log is read, so that what a stack printed last is not missed.
        let running = core.stack_is_running(project, name)?;
        let (new, end) = core.stack_log_from(project, name, printed)?;
        printed = end;
        if !new.is_empty() {
            say(new.trim_end());
        }
        if !running {
            say("ended by itself");
            return Ok(());
        }
        let wait = tokio::time::sleep(std::time::Duration::from_millis(500));
        tokio::select! {
            _ = &mut interrupted => break,
            () = wait => {}
        }
    }
    core.stack_stop(project, name, &hook_line).await?;
    say("stopped");
    Ok(())
}

/// What is said of a task just created. Its environment is named, since a task that names none
/// may still have been set up in the project's default. A chat has no branch to name.
pub(crate) fn created(task: &Task) -> String {
    if task.branch.is_empty() {
        return format!(
            "created chat `{}` at {}",
            task.name,
            task.worktree_path.display()
        );
    }
    let set_up_in = task
        .environment
        .as_ref()
        .map_or_else(String::new, |name| format!(" in environment `{name}`"));
    let issue = issue::issue_said(task.issue, task.tracker_issue.as_ref())
        .map_or_else(String::new, |said| format!(" for {said}"));
    // Said only for an account of its own: without one, it runs on Claude Code's own sign-in.
    let on_account = task
        .account
        .as_ref()
        .map_or_else(String::new, |name| format!(" on account `{name}`"));
    format!(
        "created task `{}`{issue} on branch `{}` (slot {}){set_up_in}{on_account} at {}",
        task.name,
        task.branch,
        task.slot,
        task.worktree_path.display()
    )
}

/// What is said of a task just made in `project`: as [`created`] says it, or for a group's task
/// its folder, then a line for each member's task: its repository, branch, slot and worktree.
pub(crate) fn made_said(core: &Core, project: &str, task: &Task) -> Result<String> {
    let members = core.group_task_members(task)?;
    if members.is_empty() {
        return Ok(created(task));
    }
    let mut lines = vec![format!(
        "created task `{}` of group `{project}` in {}",
        task.name,
        task.worktree_path.display()
    )];
    lines.extend(members.iter().map(|member| {
        format!(
            "  {}: branch `{}` (slot {}) at {}",
            member.repository,
            member.task.branch,
            member.task.slot,
            member.task.worktree_path.display()
        )
    }));
    Ok(lines.join("\n"))
}

/// The environment a new task is asked for: the one named, the project's own setup, or else
/// whatever the project's default is.
fn environment_choice(named: Option<String>, own: bool) -> EnvironmentChoice {
    match (named, own) {
        (Some(name), _) => EnvironmentChoice::Named(name),
        (None, true) => EnvironmentChoice::Own,
        (None, false) => EnvironmentChoice::Default,
    }
}

/// One line per environment: its name, what it sets up with, and the names of its variables,
/// then `default` on the one new tasks that name none are set up in.
fn environments(core: &Core, project: &str, selected: Option<&str>, clear: bool) -> Result<()> {
    if selected.is_some() || clear {
        core.environment_set_default(project, selected)?;
    }
    let default = core.environment_default(project)?;
    for (name, environment) in core.environments(project)? {
        let variables: Vec<&str> = environment.env.keys().map(String::as_str).collect();
        let marked = if default.as_ref() == Some(&name) {
            "\tdefault"
        } else {
            ""
        };
        say(&format!(
            "{name}\t{}\t{}{marked}",
            environment.setup,
            variables.join(", ")
        ));
    }
    Ok(())
}

fn rules(core: &Core, set: bool) -> Result<()> {
    if set {
        let rules = std::io::read_to_string(std::io::stdin())?
            .trim()
            .to_string();
        let settings = Settings {
            rules,
            ..core.settings()?
        };
        return Ok(core.set_settings(&settings)?);
    }
    say(core.settings()?.rules.trim_end());
    Ok(())
}

fn key_row(key: &ApiKeyInfo) -> String {
    let state = if key.stored { "stored" } else { "not set" };
    format!("{}\t{}\t{state}", key.name, key.provider)
}

fn auto_title(core: &Core, state: Option<Switch>) -> Result<()> {
    if let Some(state) = state {
        let settings = Settings {
            auto_title: state == Switch::On,
            ..core.settings()?
        };
        core.set_settings(&settings)?;
    }
    say(if core.settings()?.auto_title {
        "on"
    } else {
        "off"
    });
    Ok(())
}

async fn agent(core: &Core, command: AgentCommand) -> Result<()> {
    let row = |setup: &AgentSetup| say(&setup_row(setup));
    match command {
        AgentCommand::Status => core.agent_setups()?.iter().for_each(row),
        AgentCommand::Install { id } => row(&core.agent_install(&id, &hook_line).await?),
        AgentCommand::Models { id, account } => {
            for line in models_read(core, &id, account.as_deref()).await? {
                say(&line);
            }
        }
        AgentCommand::Default { id, model } => row(&core.agent_default_model(&id, &model)?),
        AgentCommand::Configure { id, models } => {
            let models = (!models.is_empty()).then_some(models);
            row(&core.agent_configure(&id, models)?);
        }
        AgentCommand::Updates { state } => upkeep::updates(core, state)?,
    }
    Ok(())
}

/// An agent that can be set up, as the `agent` commands print it: its id, where it is installed,
/// whether it is configured, and the models offered for it.
fn setup_row(setup: &AgentSetup) -> String {
    let installed = setup.installed.as_ref().map_or_else(
        || format!("not installed ({})", setup.install_command),
        |path| path.display().to_string(),
    );
    let configured = if setup.configured {
        "configured"
    } else {
        "not configured"
    };
    format!(
        "{}\t{installed}\t{configured}\t{}",
        setup.id,
        setup.models.join(", ")
    )
}

/// Reads again which models agent `id` offers, and returns what `agent models` prints of them: where
/// each account has its own, as with Claude Code, a line for each that is offered to the one the word
/// `account` names, and for any other agent the one line it has everywhere.
async fn models_read(core: &Core, id: &str, account: Option<&str>) -> Result<Vec<String>> {
    let account = account.and_then(account_named);
    let list = core.models_refresh(id, account).await?;
    if core.models_per_account(id) {
        return Ok(list.models.iter().map(model_row).collect());
    }
    Ok(vec![setup_row(&core.agent_setup(id)?)])
}

#[derive(Debug, Args)]
struct McpArgs {
    #[command(subcommand)]
    command: Option<McpCommand>,
}

#[derive(Debug, Subcommand)]
enum McpCommand {
    /// Swarmed's built-in MCP servers: repolore, off until you turn it on. Without a
    /// command, how it stands.
    Builtin {
        #[command(subcommand)]
        command: Option<builtin::BuiltinCommand>,
    },
}

/// The `mcp` commands: the servers agents get, or with `builtin`, Swarmed's own.
async fn mcp_command(core: &Core, args: McpArgs) -> Result<()> {
    match args.command {
        None => mcp(core),
        Some(McpCommand::Builtin { command }) => builtin::run(core, command).await,
    }
}

fn mcp(core: &Core) -> Result<()> {
    let row = |server: &McpServerView| {
        let state = if server.enabled { "on" } else { "off" };
        let status = server.status.as_deref().unwrap_or("-");
        say(&format!(
            "{}\t{}\t{state}\t{status}\t{}",
            server.name, server.origin, server.target
        ));
    };
    core.mcp_servers()?.iter().for_each(row);
    Ok(())
}

/// A size as people say it: 512 B, 3.4 MB, 1.2 GB.
pub(crate) fn bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["kB", "MB", "GB", "TB"];
    let mut unit = "B";
    #[allow(
        clippy::cast_precision_loss,
        reason = "a size for reading, not for arithmetic"
    )]
    let mut value = bytes as f64;
    for next in UNITS {
        if value < 1000.0 {
            break;
        }
        value /= 1000.0;
        unit = next;
    }
    if unit == "B" {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {unit}")
    }
}

async fn usage(core: &Core) -> Result<()> {
    let usage = core.usage().await?;
    let database = bytes(usage.database_bytes);
    say(&format!("database\t{database}\t{} events", usage.events));
    say(&format!("notes\t{}", bytes(usage.notes_bytes)));
    say(&format!("images\t{}", bytes(usage.images_bytes)));
    say(&format!("checkpoints\t{}", bytes(usage.checkpoints_bytes)));
    say(&format!("browsers\t{}", bytes(usage.browsers_bytes)));
    say(&format!("devices\t{}", bytes(usage.devices_bytes)));
    // The built-in repolore's home, once there is one.
    if usage.repolore_bytes > 0 {
        say(&format!("repolore\t{}", bytes(usage.repolore_bytes)));
    }
    for worktree in &usage.worktrees {
        let size = worktree
            .bytes
            .map_or_else(|| "not measured".to_string(), bytes);
        // A column more for a task put away, which `cleanup put-away` removes.
        let done = if worktree.put_away { "\tput away" } else { "" };
        say(&format!(
            "worktree\t{size}\t{}/{}{done}",
            worktree.project, worktree.task
        ));
    }
    if usage.removed_bytes > 0 {
        say(&format!("removed\t{}", bytes(usage.removed_bytes)));
    }
    let running = usage.running;
    say(&format!(
        "running\t{}\t{:.1}% of a core\t{} processes",
        bytes(running.memory_bytes),
        running.cpu_percent,
        running.processes
    ));
    Ok(())
}

/// One of Claude Code's models, as `agent models claude` prints it: its value, its name,
/// whether it is pinned or an alias, and the efforts it takes (`any` where that is not known,
/// `none` for one that takes none).
fn model_row(model: &ModelInfo) -> String {
    let kind = if model.pinned { "pinned" } else { "alias" };
    let efforts = match &model.efforts {
        None => "any".to_string(),
        Some(levels) if levels.is_empty() => "none".to_string(),
        Some(levels) => levels.join(", "),
    };
    format!("{}\t{}\t{kind}\t{efforts}", model.value, model.name)
}

fn agents(core: &Core) {
    for agent in core.agents() {
        let values: Vec<&str> = agent
            .models
            .iter()
            .map(|model| model.value.as_str())
            .collect();
        say(&format!(
            "{}\t{}\t{}",
            agent.id,
            agent.name,
            values.join(", ")
        ));
    }
    say(&format!(
        "configure more in {}",
        core.paths().agents_config().display()
    ));
}

async fn project(core: &Core, command: ProjectCommand) -> Result<()> {
    match command {
        ProjectCommand::Add { path, name } => {
            let project = core.project_add(&path, name.as_deref()).await?;
            say(&format!(
                "added project `{}` at {}",
                project.name,
                project.repo_path.display()
            ));
            say(&format!(
                "config: {}",
                core.paths().project_config(&project.name).display()
            ));
        }
        ProjectCommand::List => {
            let groups = core.groups()?;
            for project in core.projects()? {
                say(&format!("{}\t{}", project.name, place(&project, &groups)));
            }
        }
        ProjectCommand::Rm { project, force } => {
            for note in core.project_remove(&project, force, &hook_line).await? {
                say(&note);
            }
            say(&format!("removed project `{project}`"));
        }
        ProjectCommand::Move { project, by } => {
            core.project_move(&project, by)?;
            projects_in_order(core)?;
        }
        ProjectCommand::Pin { project } => {
            core.project_pin(&project, true)?;
            projects_in_order(core)?;
        }
        ProjectCommand::Unpin { project } => {
            core.project_pin(&project, false)?;
            projects_in_order(core)?;
        }
        ProjectCommand::Mute { project } => {
            core.project_mute(&project, true)?;
            say(&format!("{project}\tmuted"));
        }
        ProjectCommand::Unmute { project } => {
            core.project_mute(&project, false)?;
            say(&format!("{project}\tnotifies"));
        }
        ProjectCommand::Config { project } => {
            let project = core.project(&project)?;
            say(&core
                .paths()
                .project_config(&project.name)
                .display()
                .to_string());
        }
    }
    Ok(())
}

/// Where `swarmed project list` says `project` is: a repository's folder, or what it is when
/// it has none, a group with its repositories among `groups`.
fn place(project: &Project, groups: &[Group]) -> String {
    if let Ok(repo) = project.repo() {
        return repo.display().to_string();
    }
    if !project.group {
        return "the chats, with no repository".to_string();
    }
    let group = groups.iter().find(|group| group.project.id == project.id);
    let members = group.map_or_else(String::new, |group| group.members.join(", "));
    format!("a group of {members}")
}

/// Prints a commit message or a pull request written for a task, if that is what `command`
/// asks for; else hands the command back.
async fn written(core: &Core, command: TaskCommand) -> Result<Option<TaskCommand>> {
    match command {
        TaskCommand::CommitMessage {
            project,
            name,
            session,
        } => say(&core.task_commit_message(&project, &name, session).await?),
        TaskCommand::PrMessage {
            project,
            name,
            session,
        } => {
            let draft = core.task_pull_message(&project, &name, session).await?;
            say(&format!("{}\n\n{}", draft.title, draft.body));
        }
        other => return Ok(Some(other)),
    }
    Ok(None)
}

/// Does what a command asks of a task's branch or of its place among the others: pushing it,
/// putting the worktree on another, moving or pinning the task, putting it away or bringing it
/// back. Hands any other command back.
async fn sent_or_switched(core: &Core, command: TaskCommand) -> Result<Option<TaskCommand>> {
    match command {
        TaskCommand::Push { project, name } => publish::push(core, &project, &name).await?,
        TaskCommand::Switch {
            project,
            name,
            branch,
        } => {
            let branch = match branch {
                Some(branch) => branch,
                None => core.task(&project, &name)?.1.branch,
            };
            core.task_switch(&project, &name, &branch).await?;
            say(&format!("on `{branch}`"));
        }
        TaskCommand::Move { project, name, by } => {
            core.task_move(&project, &name, by)?;
            tasks_in_order(core, &project)?;
        }
        TaskCommand::Pin { project, name } => {
            core.task_pin(&project, &name, true)?;
            tasks_in_order(core, &project)?;
        }
        TaskCommand::Unpin { project, name } => {
            core.task_pin(&project, &name, false)?;
            tasks_in_order(core, &project)?;
        }
        TaskCommand::Highlight {
            project,
            name,
            colour,
            ..
        } => {
            let task = core.task_highlight_named(&project, &name, colour.as_deref())?;
            say(&highlight_said(task.highlight));
        }
        TaskCommand::Done {
            project,
            name,
            close_workers,
        } => {
            let done = core
                .task_done(&project, &name, close_workers, &hook_line)
                .await?;
            for note in &done.notes {
                say(note);
            }
            say(&format!("put away task `{name}`"));
            done_left_open(core, &project, &name, &done.workers_closed, close_workers)?;
        }
        TaskCommand::Undone { project, name } => {
            core.task_undone(&project, &name)?;
            say(&format!("brought back task `{name}`"));
        }
        other => return Ok(Some(other)),
    }
    Ok(None)
}

/// Says what became of the sessions of other tasks that worked for the sessions of task `name`
/// once it is put away: those it `closed`, as the core says it closed them, and aside, those
/// still open, read after. A task put away already closes none, `close_workers` or not.
fn done_left_open(
    core: &Core,
    project: &str,
    name: &str,
    closed: &[i64],
    close_workers: bool,
) -> Result<()> {
    if !closed.is_empty() {
        let listed = session::ids_said(closed);
        say(&format!("closed sessions of other tasks: {listed}"));
    }
    let open: Vec<i64> = core
        .task_descendants_elsewhere(project, name)?
        .iter()
        .map(|one| one.session.id)
        .collect();
    if open.is_empty() {
        return Ok(());
    }
    let one_by_one = "`swarmed session close <id> --with-workers` closes one with those under it.";
    let how = match (close_workers, closed.is_empty()) {
        (false, _) => "`--close-workers` closes them too.".to_string(),
        (true, true) => format!("The task was put away already, so none were closed: {one_by_one}"),
        (true, false) => one_by_one.to_string(),
    };
    aside(&format!(
        "sessions of other tasks still work for its sessions, open: {}. {how}",
        session::ids_said(&open)
    ));
    Ok(())
}

/// Does a command that `written`, `sent_or_switched` or `set_up` knows, and hands any other
/// back.
async fn done_first(core: &Core, command: TaskCommand) -> Result<Option<TaskCommand>> {
    let Some(command) = written(core, command).await? else {
        return Ok(None);
    };
    match sent_or_switched(core, command).await? {
        Some(command) => set_up(core, command).await,
        None => Ok(None),
    }
}

/// Does a command about a task's setup, and hands any other back.
async fn set_up(core: &Core, command: TaskCommand) -> Result<Option<TaskCommand>> {
    match command {
        TaskCommand::Setup { project, name } => setup::again(core, &project, &name).await?,
        TaskCommand::StartAnyway { project, name } => {
            setup::anyway(core, &project, &name).await?;
        }
        TaskCommand::SetupLog { project, name } => setup::log(core, &project, &name)?,
        other => return Ok(Some(other)),
    }
    Ok(None)
}

/// Makes a task and sets it up; with a prompt, its first session too, whose turn is shown
/// once the setup finished well.
async fn new_task(core: &Arc<Core>, args: NewArgs) -> Result<()> {
    let NewArgs {
        project,
        name,
        branch,
        from,
        environment,
        no_environment,
        account,
        prompt,
        agent,
        model,
        role,
        issue,
        pull,
    } = args;
    let (issue, tracker_issue) =
        issue::recorded(issue, |key| core.tracker_issue_of(&project, key))?;
    // The name is the user's own: one that is taken is refused, not changed.
    let options = NewTaskOptions {
        existing_branch: branch.as_deref(),
        from: from.as_deref(),
        at: None,
        environment: environment_choice(environment, no_environment),
        account: account_choice(account),
        free_name: false,
        issue,
        tracker_issue,
        pull,
    };
    if let Some(prompt) = prompt {
        let role = role.filter(|role| !role.eq_ignore_ascii_case("none"));
        let prompted = setup::Prompted::new(prompt, agent, model, role);
        return setup::start(core, (&project, &name), options, prompted).await;
    }
    let making = core.task_new(&project, &name, options, &hook_line);
    let task = setting_up(core, making).await?;
    say(&made_said(core, &project, &task)?);
    Ok(())
}

async fn task(core: &Arc<Core>, command: TaskCommand) -> Result<()> {
    let Some(command) = done_first(core, command).await? else {
        return Ok(());
    };
    match command {
        TaskCommand::Name {
            project,
            prompt,
            agent,
            account,
        } => {
            let account = account_choice(account);
            let naming = core.task_name_for(&project, &prompt, agent.as_deref(), &account);
            let naming = naming.await?;
            say(&naming.map_or_else(
                || "no name: naming is off, or no answer came in time".to_string(),
                |naming| format!("{}\t{}", naming.name, naming.title),
            ));
        }
        TaskCommand::New(args) => new_task(core, args).await?,
        TaskCommand::List { project, all } => {
            core.tasks(&project, all)?
                .iter()
                .for_each(|task| say(&task_row(task)));
        }
        TaskCommand::Start { project, name } => stack(core, &project, &name).await?,
        TaskCommand::Rm {
            project,
            name,
            force,
            delete_branch,
        } => {
            let options = RemoveOptions {
                force,
                delete_branch,
            };
            remove_task(core, &project, &name, options).await?;
        }
        TaskCommand::Pull(args) => pull::run(core, &args).await?,
        TaskCommand::Merge(args) => merge::run(core, &args).await?,
        TaskCommand::Review(args) => review::run(core, &args).await?,
        TaskCommand::Background { project, name } => background(core, &project, &name)?,
        TaskCommand::Commit {
            project,
            name,
            message,
        } => publish::commit(core, &project, &name, &message).await?,
        // Done by `done_first`, before this.
        TaskCommand::CommitMessage { .. }
        | TaskCommand::PrMessage { .. }
        | TaskCommand::Push { .. }
        | TaskCommand::Switch { .. }
        | TaskCommand::Move { .. }
        | TaskCommand::Pin { .. }
        | TaskCommand::Unpin { .. }
        | TaskCommand::Highlight { .. }
        | TaskCommand::Done { .. }
        | TaskCommand::Undone { .. }
        | TaskCommand::Setup { .. }
        | TaskCommand::StartAnyway { .. }
        | TaskCommand::SetupLog { .. } => {}
        TaskCommand::Pr {
            project,
            name,
            title,
            body,
            draft,
            no_link_siblings,
        } => {
            let how = (draft, !no_link_siblings);
            open_pull(core, (&project, &name), (title, body), how).await?;
        }
        TaskCommand::Changes {
            project,
            name,
            path,
            version,
            who,
        } => changes(core, (&project, &name), path, (version.side(), who)).await?,
        TaskCommand::File {
            project,
            name,
            path,
        } => print_file(core, (&project, &name), &path).await?,
        TaskCommand::Open {
            project,
            name,
            browser: true,
        } => core.task_open_url(&project, &name)?,
        TaskCommand::Open { project, name, .. } => core.task_open_editor(&project, &name)?,
        TaskCommand::Browser(args) => browser::run(core, &args).await?,
        TaskCommand::Device(args) => device::run(core, &args).await?,
    }
    Ok(())
}

/// Removes a task, saying what its removal passed over.
async fn remove_task(core: &Core, project: &str, name: &str, options: RemoveOptions) -> Result<()> {
    for note in core.task_remove(project, name, options, &hook_line).await? {
        say(&note);
    }
    say(&format!("removed task `{name}`"));
    Ok(())
}

/// The projects' names as the app lists them, each pinned one marked so.
fn projects_in_order(core: &Core) -> Result<()> {
    for project in core.projects()? {
        say(&in_order(&project.name, project.pinned));
    }
    Ok(())
}

/// A project's open tasks' names as the app lists them, each pinned one marked so. Those put
/// away are listed apart and moved past by nothing, so they are left out.
fn tasks_in_order(core: &Core, project: &str) -> Result<()> {
    let tasks = core.tasks(project, false)?;
    for task in tasks.iter().filter(|task| task.done_at.is_none()) {
        say(&in_order(&task.name, task.pinned));
    }
    Ok(())
}

/// A name in a list put in order, with `pinned` after it if it is.
fn in_order(name: &str, pinned: bool) -> String {
    if pinned {
        format!("{name}\tpinned")
    } else {
        name.to_string()
    }
}

fn task_row(task: &Task) -> String {
    let state = match (task.archived, task.setup) {
        (true, _) => "archived",
        _ if task.done_at.is_some() => "done",
        (false, SetupStatus::Ok) => "ready",
        (false, SetupStatus::Failed) => "setup failed",
        (false, SetupStatus::Pending) => "setup pending",
    };
    format!(
        "{}\tslot {}\t{state}\t{}\t{}",
        task.name,
        task.slot,
        task.branch,
        task.worktree_path.display()
    )
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Mutex;

    use swarmed_core::agent::{ModelsAsking, ModelsOffered};
    use swarmed_core::{CLAUDE, ModelList};

    use super::*;

    /// `swarmed` with `words` after it, as read, or `None` if it is refused.
    fn parsed(words: &[&str]) -> Option<Command> {
        let words = ["swarmed"].iter().chain(words);
        Cli::try_parse_from(words).ok().map(|cli| cli.command)
    }

    #[test]
    fn a_repository_is_muted_and_unmuted_by_its_name() {
        let project = |words: &[&str]| match parsed(words) {
            Some(Command::Project(command)) => command,
            other => panic!("not a project command: {other:?}"),
        };
        assert!(matches!(
            project(&["project", "mute", "demo"]),
            ProjectCommand::Mute { project } if project == "demo"
        ));
        assert!(matches!(
            project(&["project", "unmute", "demo"]),
            ProjectCommand::Unmute { project } if project == "demo"
        ));
        assert!(parsed(&["project", "mute"]).is_none());
        assert!(parsed(&["project", "mute", "demo", "more"]).is_none());
        assert!(matches!(parsed(&["notify"]), Some(Command::Notify(_))));
    }

    #[test]
    fn a_task_starts_from_a_branch_in_a_repository_or_a_group_alike() {
        let new = |words: &[&str]| match parsed(words) {
            Some(Command::Task(TaskCommand::New(args))) => (args.project, args.name, args.from),
            other => panic!("not a new task: {other:?}"),
        };
        let (group, name, from) = new(&["task", "new", "shop", "next", "--from", "stack"]);
        assert_eq!((group.as_str(), name.as_str()), ("shop", "next"));
        assert_eq!(from.as_deref(), Some("stack"));
        let both = [
            "task", "new", "shop", "next", "--from", "stack", "--branch", "b",
        ];
        assert!(parsed(&both).is_none());
    }

    #[test]
    fn a_changed_file_is_written_out_as_it_was_or_as_it_is() {
        let changes = |words: &[&str]| match parsed(words) {
            Some(Command::Task(TaskCommand::Changes { path, version, .. })) => {
                (path, version.side())
            }
            other => panic!("not a task's changes: {other:?}"),
        };
        let logo = Some("logo.png".to_string());
        let old = changes(&["task", "changes", "demo", "one", "logo.png", "--old"]);
        assert_eq!(old, (logo.clone(), Some(VersionSide::Old)));
        let new = changes(&["task", "changes", "demo", "one", "--new", "logo.png"]);
        assert_eq!(new, (logo.clone(), Some(VersionSide::New)));
        assert_eq!(
            changes(&["task", "changes", "demo", "one", "logo.png"]),
            (logo, None)
        );
        assert_eq!(changes(&["task", "changes", "demo", "one"]), (None, None));
        // A version is of one file, and one version at a time.
        assert!(parsed(&["task", "changes", "demo", "one", "--old"]).is_none());
        let both = [
            "task", "changes", "demo", "one", "logo.png", "--old", "--new",
        ];
        assert!(parsed(&both).is_none());
    }

    #[test]
    fn one_file_of_a_worktree_is_printed_by_its_path() {
        let file = |words: &[&str]| match parsed(words) {
            Some(Command::Task(TaskCommand::File {
                project,
                name,
                path,
            })) => (project, name, path),
            other => panic!("not a task's file: {other:?}"),
        };
        let (project, name, path) = file(&["task", "file", "demo", "one", "src/main.rs"]);
        let said = (project.as_str(), name.as_str(), path.as_str());
        assert_eq!(said, ("demo", "one", "src/main.rs"));
        // One file, always named.
        assert!(parsed(&["task", "file", "demo", "one"]).is_none());
        assert!(parsed(&["task", "file", "demo", "one", "a.rs", "b.rs"]).is_none());
    }

    #[test]
    fn who_wrote_each_line_is_asked_of_one_files_diff_alone() {
        let who = |words: &[&str]| match parsed(words) {
            Some(Command::Task(TaskCommand::Changes { path, who, .. })) => (path, who),
            other => panic!("not a task's changes: {other:?}"),
        };
        let notes = Some("notes.txt".to_string());
        let asked = who(&["task", "changes", "demo", "one", "notes.txt", "--who"]);
        assert_eq!(asked, (notes.clone(), true));
        assert_eq!(
            who(&["task", "changes", "demo", "one", "notes.txt"]),
            (notes, false)
        );
        // Of one file's diff: not of the list, and not of a version written out.
        assert!(parsed(&["task", "changes", "demo", "one", "--who"]).is_none());
        for version in ["--old", "--new"] {
            let words = ["task", "changes", "demo", "one", "a.txt", "--who", version];
            assert!(parsed(&words).is_none(), "{version}");
        }
    }

    #[test]
    fn a_tasks_device_is_a_task_command() {
        let device = |words: &[&str]| {
            let words = [["task", "device", "demo", "one"].as_slice(), words].concat();
            matches!(parsed(&words), Some(Command::Task(TaskCommand::Device(_))))
        };
        assert!(device(&["--ios"]));
        assert!(device(&["--android", "--stop"]));
        assert!(!device(&[]), "one of the two is named");
    }

    #[test]
    fn a_paired_device_is_a_command_of_its_own_beside_a_tasks_device() {
        use pairing::DeviceCommand;
        let device = |words: &[&str]| match parsed(words) {
            Some(Command::Device(command)) => Some(command),
            _ => None,
        };
        assert!(matches!(
            device(&["device", "pair"]),
            Some(DeviceCommand::Pair { app: false })
        ));
        assert!(matches!(
            device(&["device", "list"]),
            Some(DeviceCommand::List)
        ));
        assert!(matches!(
            device(&["device", "revoke", "3"]),
            Some(DeviceCommand::Revoke { id: 3 })
        ));
        assert!(device(&["device", "revoke"]).is_none(), "an id is named");
        assert!(
            device(&["device", "revoke", "phone"]).is_none(),
            "by its id"
        );
        assert!(device(&["device"]).is_none(), "one of the three");
        // A task's device is still the task's.
        let words = ["task", "device", "demo", "one", "--ios"];
        assert!(matches!(
            parsed(&words),
            Some(Command::Task(TaskCommand::Device(_)))
        ));
    }

    #[test]
    fn serving_takes_no_arguments() {
        assert!(matches!(parsed(&["serve"]), Some(Command::Serve)));
        assert!(
            parsed(&["serve", "8080"]).is_none(),
            "the port is a setting"
        );
        assert!(parsed(&["serve", "--port", "8080"]).is_none());
    }

    #[test]
    fn a_group_is_added_with_its_repositories_in_order_and_removed_by_its_name() {
        let group = |words: &[&str]| match parsed(words) {
            Some(Command::Group(command)) => command,
            other => panic!("not a group command: {other:?}"),
        };
        assert!(matches!(
            group(&["group", "add", "shop", "api", "web"]),
            GroupCommand::Add { name, repositories } if name == "shop" && repositories == ["api", "web"]
        ));
        // One repository is the core's to refuse, with its reason; none is no group at all.
        assert!(matches!(
            group(&["group", "add", "shop", "api"]),
            GroupCommand::Add { repositories, .. } if repositories == ["api"]
        ));
        assert!(parsed(&["group", "add", "shop"]).is_none());
        assert!(matches!(group(&["group", "list"]), GroupCommand::List));
        assert!(matches!(
            group(&["group", "rm", "shop", "--force"]),
            GroupCommand::Rm { name, force: true } if name == "shop"
        ));
    }

    #[test]
    fn opening_a_pull_request_links_its_siblings_unless_told_not_to() {
        let pr = |words: &[&str]| match parsed(words) {
            Some(Command::Task(TaskCommand::Pr {
                draft,
                no_link_siblings,
                ..
            })) => (draft, no_link_siblings),
            other => panic!("not a pull request opened: {other:?}"),
        };
        assert_eq!(pr(&["task", "pr", "api", "login"]), (false, false));
        assert_eq!(
            pr(&[
                "task",
                "pr",
                "api",
                "login",
                "--draft",
                "--no-link-siblings"
            ]),
            (true, true)
        );
    }

    #[test]
    fn how_linking_from_each_sibling_went_is_one_line() {
        let link = |outcome, why: Option<&str>| SiblingLink {
            repository: "web".to_string(),
            number: 7,
            url: "https://github.com/o/web/pull/7".to_string(),
            outcome,
            why: why.map(str::to_string),
        };
        assert_eq!(
            link_line(&link(LinkOutcome::Linked, None)),
            "linked from web#7"
        );
        assert_eq!(
            link_line(&link(LinkOutcome::Already, None)),
            "web#7 links it already"
        );
        assert_eq!(
            link_line(&link(LinkOutcome::Failed, Some("HTTP 403"))),
            "not linked from web#7: HTTP 403"
        );
    }

    #[test]
    fn a_group_is_listed_among_the_projects_with_its_repositories() {
        let project = |name: &str, repo_path: &str, chats: bool, group: bool| Project {
            id: i64::from(group),
            name: name.to_string(),
            repo_path: PathBuf::from(repo_path),
            chats,
            group,
            pinned: false,
            muted: false,
        };
        let shop = project("shop", "/w/shop", false, true);
        let groups = [Group {
            project: shop.clone(),
            members: vec!["api".to_string(), "web".to_string()],
        }];
        assert_eq!(place(&shop, &groups), "a group of api, web");
        let api = project("api", "/code/api", false, false);
        assert_eq!(place(&api, &groups), "/code/api");
        let chats = project(".chats", "/w/.chats", true, false);
        assert_eq!(place(&chats, &groups), "the chats, with no repository");
    }

    /// Puts `script` at `path`, to be run. By a child process: a file this process had open for
    /// writing could not be run on Linux while a process another test started still has it too.
    fn executable(path: &Path, script: &str) {
        let source = path.with_extension("source");
        std::fs::write(&source, format!("#!/bin/sh\n{script}\n")).expect("test setup");
        let put = std::process::Command::new("install")
            .args(["-m", "755"])
            .args([&source, path])
            .status();
        assert!(put.expect("test setup").success());
    }

    /// Says which models Claude Code offers, one of each kind, and keeps on which accounts it was
    /// asked.
    #[derive(Debug, Clone, Default)]
    struct Lister(Arc<Mutex<Vec<Option<PathBuf>>>>);

    impl Lister {
        fn answer(&self, account: Option<PathBuf>) -> ModelsAsking {
            self.0.lock().expect("not poisoned").push(account);
            let model = |value: &str, name: &str, efforts: Option<&[&str]>| ModelInfo {
                name: name.to_string(),
                pinned: value.starts_with("claude-"),
                efforts: efforts.map(|efforts| efforts.iter().map(ToString::to_string).collect()),
                ..ModelInfo::plain(value)
            };
            let models = vec![
                model("opus", "Opus 5.5", Some(&["low", "high"])),
                model("haiku", "Haiku 5.5", Some(&[])),
                model("claude-fable-5-1", "Fable 5.1", None),
            ];
            let list = ModelList {
                default: Some(model("default", "Default (recommended)", None)),
                models,
            };
            let version = None;
            let offered = ModelsOffered { list, version };
            Box::pin(std::future::ready(Ok(offered)))
        }
    }

    /// A core that finds programs in the folder `tools` of `root` and nowhere else, with Claude Code
    /// asked through `lister`, and its account `work` in the folder of that name.
    fn core_with_tools(root: &Path, lister: &Lister) -> Core {
        let tools = root.join("tools");
        std::fs::create_dir(&tools).expect("test setup");
        let mut core = testing::core_on(root);
        core.set_tool_dirs(vec![tools]);
        let claude = core.agents().into_iter().find(|agent| agent.id == CLAUDE);
        let lister = lister.clone();
        let lists = FakeBackend::listing(move |account| lister.answer(account));
        core.add_agent(claude.expect("always there"), Arc::new(lists));
        core.account_add("work", CLAUDE, &root.join("work"))
            .expect("adds");
        core
    }

    /// The lines `agent models` prints for agent `id` and the account the word `account` names.
    async fn printed(core: &Core, id: &str, account: Option<&str>) -> Vec<String> {
        models_read(core, id, account).await.expect("reads")
    }

    /// Why `agent models` prints nothing for agent `id` and the account the word `account` names.
    async fn why_not(core: &Core, id: &str, account: &str) -> String {
        let refused = models_read(core, id, Some(account)).await;
        refused.expect_err("refused").to_string()
    }

    #[tokio::test]
    async fn claude_code_s_models_are_printed_one_on_a_line_for_the_account_named() {
        let dir = tempfile::tempdir().expect("temp dir");
        let lister = Lister::default();
        let core = core_with_tools(dir.path(), &lister);
        let expected = [
            "opus\tOpus 5.5\talias\tlow, high",
            "haiku\tHaiku 5.5\talias\tnone",
            "claude-fable-5-1\tFable 5.1\tpinned\tany",
        ];
        assert_eq!(printed(&core, CLAUDE, None).await, expected);
        assert_eq!(printed(&core, CLAUDE, Some("main")).await, expected);
        assert_eq!(printed(&core, CLAUDE, Some("work")).await, expected);
        let refused = models_read(&core, CLAUDE, Some("nope")).await;
        assert!(refused.is_err(), "{refused:?}");
        let asked = lister.0.lock().expect("not poisoned").clone();
        assert_eq!(asked, [None, None, Some(dir.path().join("work"))]);
    }

    /// Puts a stand-in for Codex into the folder `tools` of `root`, which offers two models and notes
    /// in the file this returns that it ran.
    fn with_codex(root: &Path) -> PathBuf {
        let started = root.join("started");
        let answers = r#"echo started >>'STARTED'
read greeting
echo '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1}}'
read session
echo '{"jsonrpc":"2.0","id":2,"result":{"sessionId":"s","configOptions":[{"id":"model","options":[{"value":"gpt-a"},{"value":"gpt-b"}]}]}}'"#;
        let answers = answers.replace("STARTED", &started.to_string_lossy());
        executable(&root.join("tools/codex-acp"), &answers);
        started
    }

    #[tokio::test]
    async fn another_agent_is_asked_where_main_is_named_and_refused_any_other_account() {
        let dir = tempfile::tempdir().expect("temp dir");
        let core = core_with_tools(dir.path(), &Lister::default());
        let started = with_codex(dir.path());
        let refused = "accounts are for Claude Code only for now, not for `codex`";
        assert_eq!(why_not(&core, "codex", "work").await, refused);
        assert_eq!(why_not(&core, "codex", "nope").await, refused);
        assert!(!started.exists(), "refused before it is asked");
        let as_without_one = printed(&core, "codex", Some("main")).await;
        assert!(started.exists());
        assert!(as_without_one[0].ends_with("\tconfigured\tgpt-a, gpt-b"));
        assert_eq!(printed(&core, "codex", None).await, as_without_one);
    }

    #[tokio::test]
    async fn another_agent_s_models_are_printed_on_its_line_and_it_has_no_account_to_name() {
        let dir = tempfile::tempdir().expect("temp dir");
        let core = core_with_tools(dir.path(), &Lister::default());
        let tools = dir.path().join("tools");
        let started = with_codex(dir.path());
        executable(&tools.join("opencode"), "exit 1");

        let refused = models_read(&core, "codex", Some("work")).await;
        assert!(refused.is_err(), "{refused:?}");
        assert!(!started.exists(), "refused before it is asked");

        let picked = ["openrouter/a/one", "openrouter/b/two"].map(String::from);
        core.agent_configure("opencode", Some(picked.to_vec()))
            .expect("sets up");
        let (codex, opencode) = (tools.join("codex-acp"), tools.join("opencode"));
        let codex = format!("codex\t{}\tconfigured\tgpt-a, gpt-b", codex.display());
        assert_eq!(printed(&core, "codex", None).await, [codex]);
        let opencode = format!(
            "opencode\t{}\tconfigured\topenrouter/a/one, openrouter/b/two",
            opencode.display()
        );
        assert_eq!(printed(&core, "opencode", None).await, [opencode]);
        // As every one of the `agent` commands has it, for one that is not here too.
        let setups = core.agent_setups().expect("reads");
        let grok = setups.iter().find(|setup| setup.id == "grok");
        assert_eq!(
            setup_row(grok.expect("a known agent")),
            "grok\tnot installed (curl -fsSL https://x.ai/cli/install.sh | bash)\tnot configured\t"
        );
    }
}
