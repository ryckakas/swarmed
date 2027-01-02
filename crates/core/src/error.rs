use std::path::PathBuf;

use crate::setups::SetupStop;

/// The result type of every fallible core operation.
pub type Result<T> = std::result::Result<T, Error>;

/// Everything that can go wrong in the core.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// No project is registered under this name.
    #[error("project `{0}` not found")]
    ProjectNotFound(String),
    /// A project with this name is already registered.
    #[error("project `{0}` already exists")]
    ProjectExists(String),
    /// The project has no active task with this name.
    #[error("task `{task}` not found in project `{project}`")]
    TaskNotFound {
        /// The project that was searched.
        project: String,
        /// The task name that was asked for.
        task: String,
    },
    /// The project has no environment with this name.
    #[error("project `{project}` has no environment `{environment}`")]
    EnvironmentNotFound {
        /// The project that was searched.
        project: String,
        /// The environment that was asked for.
        environment: String,
    },
    /// An environment that tasks still use cannot be removed.
    #[error("environment `{environment}` is used by {tasks}: remove those tasks first")]
    EnvironmentInUse {
        /// The environment that was to be removed.
        environment: String,
        /// The tasks that use it, by name.
        tasks: String,
    },
    /// A name that cannot be an environment variable's.
    #[error("`{0}` cannot be the name of a variable: use letters, digits and underscores")]
    InvalidVariable(String),
    /// No account has this name (`accounts.rs`): it was never added, or was removed since.
    #[error(
        "there is no account `{0}`: add it again, or choose another account (`main` is Claude \
         Code's own sign-in)"
    )]
    NoSuchAccount(String),
    /// Claude Code's models could not be read for an account (`claude_models.rs`): why, in
    /// words. What was read before is still offered, or the four aliases.
    #[error("Claude Code's models could not be read: {0}")]
    ModelsUnread(String),
    /// An account of this name is there already (`accounts.rs`).
    #[error("there is an account `{0}` already: choose another name")]
    AccountExists(String),
    /// An account cannot be added or used as asked: its name, agent or directory, or the agent
    /// of the session it was chosen for. Says why (`accounts.rs`).
    #[error("{0}")]
    AccountInvalid(String),
    /// An account that tasks or sessions still run on cannot be removed (`accounts.rs`): their
    /// conversations are kept in its directory. Nor one a schedule's new task is to run on.
    #[error("account `{account}` is used by {users}: remove those first")]
    AccountInUse {
        /// The account that was to be removed.
        account: String,
        /// The tasks, sessions and schedules that use it, said for the user.
        users: String,
    },
    /// The project already has an active task with this name.
    #[error("task `{task}` already exists in project `{project}`")]
    TaskExists {
        /// The project the task belongs to.
        project: String,
        /// The name that is taken.
        task: String,
    },
    /// Swarmed's data could not be brought up to this version's form. Nothing was changed.
    #[error("Swarmed's data could not be brought up to date: {0}")]
    Migration(String),
    /// A new task's branch exists already, here or on a remote, left by an earlier task or
    /// made outside Swarmed.
    #[error(
        "a branch named {0} exists already: name the task differently, or start it from that branch"
    )]
    BranchExists(String),
    /// A new task's branch was asked to start from a branch that is neither here nor on a
    /// remote.
    #[error("there is no branch {0} to start from, here or on a remote")]
    NoBranchToStartFrom(String),
    /// A task on an existing branch was also asked to start from another: it is checked out
    /// as it is.
    #[error(
        "the existing branch {0} is checked out as it is, so it cannot start from another branch"
    )]
    ExistingBranchStartsFromNothing(String),
    /// A branch prefix git would not take at the start of a branch's name.
    #[error("the branch prefix `{prefix}` cannot be used: {reason}")]
    BranchPrefix {
        /// The prefix, without the slashes at its ends.
        prefix: String,
        /// What git said of a branch named with it.
        reason: String,
    },
    /// A new task's worktree folder is there already.
    #[error("{} exists already: name the task differently", .0.display())]
    TaskFolderExists(PathBuf),
    /// No free name for a new task was found among the ones tried.
    #[error("no free name for a task called {task} in {project}, up to {task}-99")]
    NoFreeTaskName {
        /// The project.
        project: String,
        /// The name asked for.
        task: String,
    },
    /// A project or task name outside the allowed character set.
    #[error("`{0}` is not a valid name: use lowercase letters, digits, `-`, `_` and `.`")]
    InvalidName(String),
    /// A project name that would have its files taken for another project's.
    #[error(
        "`{0}` cannot be a project's name: a name ending in `.actions` or `.environments` is that of a file of another project's"
    )]
    ReservedName(String),
    /// The path is not inside a git repository.
    #[error("{0} is not a git repository")]
    NotARepo(PathBuf),
    /// A `git` command exited with an error.
    #[error("`git {args}` failed: {stderr}")]
    Git {
        /// The arguments git was called with.
        args: String,
        /// What git printed to stderr.
        stderr: String,
    },
    /// A project hook exited with a non-zero status.
    #[error("the `{hook}` hook failed with {status}")]
    HookFailed {
        /// Which hook: `setup`, `start`, `stop`, `teardown`, `commit` or `push`.
        hook: &'static str,
        /// The exit status as the platform describes it.
        status: String,
    },
    /// A task's `setup` was stopped on purpose before it finished, which is no failure of the
    /// hook's: by removing the task, or by asking.
    #[error("the setup of `{task}` was stopped {}", .why.said())]
    SetupStopped {
        /// The task's name.
        task: String,
        /// What stopped it.
        why: SetupStop,
    },
    /// The task's `setup` runs already.
    #[error("the setup of `{0}` is running already")]
    SetupRunning(String),
    /// A clean-up runs already in this process: one runs at a time (`cleanup.rs`).
    #[error("a clean-up is under way already: wait for it to end")]
    CleanupRunning,
    /// The task's `setup` runs in another Swarmed process, which alone can stop it.
    #[error("the setup of `{0}` runs in another Swarmed, which alone can stop it")]
    SetupRunsElsewhere(String),
    /// None of the task's sessions keeps a message waiting for its setup.
    #[error("nothing of `{0}`'s sessions waits for its setup")]
    NothingWaitsForSetup(String),
    /// As many of the project's stacks run as its config, or the task's environment, allows.
    #[error(
        "`{project}` already has {limit} stack(s) running, which is its `max_stacks`: stop one, or raise the limit in the task's environment or the project's config"
    )]
    TooManyStacks {
        /// The project whose limit is reached.
        project: String,
        /// The limit: the environment's `max_stacks`, or else the project's.
        limit: u32,
    },
    /// The task holds work that removing it would destroy.
    #[error("task `{task}` has {reason}; pass force to remove it anyway")]
    TaskNotClean {
        /// The task that was to be removed.
        task: String,
        /// What would be lost.
        reason: String,
    },
    /// What only a repository has (a branch, changes, a pull request, a stack, the cloud)
    /// was asked of a chat, which has none, or of a group, which has none of its own.
    #[error(
        "a chat has no repository, and a group has none of its own: start a task in a \
         repository for that"
    )]
    NoRepository,
    /// A repository that a group names cannot be removed while the group is there
    /// (`groups.rs`).
    #[error("`{project}` is in the group `{group}`: remove the group first")]
    InGroup {
        /// The repository that was to be removed.
        project: String,
        /// The group that names it, the first of them if several do.
        group: String,
    },
    /// A member task goes only with its group's task (`groups.rs`): it is not removed or put
    /// away on its own.
    #[error("task `{task}` is part of the group's task `{group_task}`: do this to that task")]
    GroupMember {
        /// The member task, by name.
        task: String,
        /// The group's task it belongs to, as `group / task`.
        group_task: String,
    },
    /// What only a group can do was asked of something else (`groups.rs`).
    #[error("`{0}` is not a group")]
    NotAGroup(String),
    /// A group names at least two repositories (`groups.rs`).
    #[error("a group names at least two repositories")]
    GroupTooSmall,
    /// A group names each of its repositories once (`groups.rs`).
    #[error("`{0}` is named twice: a group names each repository once")]
    GroupMemberTwice(String),
    /// Only a repository can be in a group (`groups.rs`): not the chats, nor another group.
    #[error("`{0}` is not a repository, and only a repository can be in a group")]
    NotARepository(String),
    /// What one member of a group's task refused, said with its repository (`groups.rs`).
    #[error("in `{repository}`: {error}")]
    InMember {
        /// The member's repository, by name.
        repository: String,
        /// What it refused.
        error: Box<Error>,
    },
    /// A group's task cannot take this yet (`groups.rs`): it is said what.
    #[error("a group's task cannot take {0} yet: start it without, or in a repository")]
    NotForGroup(&'static str),
    /// A group's task is not set up while the setup of one of its members failed
    /// (`groups.rs`).
    #[error("`{task}` is not set up, as its repositories' setups failed:\n{reasons}")]
    MembersNotSetUp {
        /// The group's task, by name.
        task: String,
        /// Each member that failed, a line each: its repository's name, then why.
        reasons: String,
    },
    /// A template names a variable that does not exist.
    #[error("unknown variable `{{{{{0}}}}}` in template")]
    UnknownVariable(String),
    /// A template opens `{{` without closing it.
    #[error("unclosed `{{{{` in template `{0}`")]
    UnclosedVariable(String),
    /// A project config file could not be parsed or holds an invalid value.
    #[error("invalid config {path}: {message}")]
    Config {
        /// The config file.
        path: PathBuf,
        /// What is wrong with it.
        message: String,
    },
    /// The editor or the browser could not be started.
    #[error("could not open {what}: {reason}")]
    OpenFailed {
        /// What was to be opened, or the command that was to open it.
        what: String,
        /// Why it did not start.
        reason: String,
    },
    /// The task's project does not say where its dev stack can be reached.
    #[error("project `{0}` has no `open_url` in its config")]
    NoOpenUrl(String),
    /// A file path that does not stay within the task's worktree.
    #[error("`{0}` is not a path inside the worktree")]
    PathOutsideWorktree(String),
    /// The user's home directory is unknown, so the default locations cannot be derived.
    #[error("could not determine the home directory")]
    NoHome,
    /// An agent could not be installed, or what is needed to set it up could not be had.
    #[error("could not set up {agent}: {reason}")]
    Install {
        /// What was being set up.
        agent: String,
        /// Why it did not work.
        reason: String,
    },
    /// An agent's program is not where its configuration says, usually because it is not
    /// installed.
    #[error(
        "the agent's program `{0}` was not found. It is probably not installed: install it \
         from Settings, under Agents, or correct its path in agents.toml"
    )]
    AgentMissing(String),
    /// Claude Code is not installed, or not where Swarmed looks for it.
    #[error(
        "Claude Code was not found (`{0}`). Swarmed runs your own Claude Code: install it from \
         Settings, under Agents, run `claude` once in a terminal to sign in, then try again. Or \
         pick another agent there"
    )]
    ClaudeMissing(String),
    /// No agent is configured under this id.
    #[error("agent `{0}` is not configured")]
    AgentNotFound(String),
    /// The place API keys are kept could not be read or written.
    #[error("the key store failed: {0}")]
    Secrets(String),
    /// A key for a provider Swarmed does not know.
    #[error("`{0}` is not an API key Swarmed can store")]
    UnknownApiKey(String),
    /// An API key with nothing in it.
    #[error("an API key cannot be empty")]
    EmptyApiKey,
    /// A repository's secret with nothing in it.
    #[error("a secret cannot be empty")]
    EmptySecret,
    /// A name a repository's secret cannot have: one of Swarmed's own variables'
    /// (`SWARMED_*`), which no secret may take the place of.
    #[error("`{0}` is Swarmed's own: a secret's name cannot start with SWARMED_")]
    ReservedSecretName(String),
    /// The user's status line script could not be run, failed, or took too long.
    #[error("status line: {0}")]
    StatusLine(String),
    /// A session's terminal could not be started or reached.
    #[error("terminal: {0}")]
    Terminal(String),
    /// The session has no terminal open.
    #[error("session {0} has no terminal open")]
    TerminalNotOpen(i64),
    /// A command whose screen Swarmed does not open in the agent's own terminal: one Swarmed
    /// does in its own way or refuses, a name that is no command's, or an agent without one.
    #[error("/{0} is not opened in Claude Code's own terminal from Swarmed")]
    NoClaudeScreen(String),
    /// Rules longer than rules may be.
    #[error("the rules can hold at most {0} bytes")]
    RulesTooLong(usize),
    /// A number of open sessions that may work for one session outside what the settings
    /// take ([`WORKER_LIMITS`](crate::WORKER_LIMITS)).
    #[error(
        "how many open sessions may work for one session is from {fewest} to {most}, not {0}",
        fewest = crate::WORKER_LIMITS.start(),
        most = crate::WORKER_LIMITS.end()
    )]
    WorkersOutOfRange(usize),
    /// A number of times an hour a task's pull request news may be sent by itself outside what
    /// the settings take ([`FIX_LIMITS`](crate::FIX_LIMITS)).
    #[error(
        "how many times an hour a task's pull request news may be sent by itself is from \
         {fewest} to {most}, not {0}",
        fewest = crate::FIX_LIMITS.start(),
        most = crate::FIX_LIMITS.end()
    )]
    FixesPerHourOutOfRange(u32),
    /// A number of tasks' devices that may run at once outside what the settings take
    /// ([`DEVICE_LIMITS`](crate::DEVICE_LIMITS)).
    #[error(
        "how many tasks' devices may run at once is from {fewest} to {most}, not {0}",
        fewest = crate::DEVICE_LIMITS.start(),
        most = crate::DEVICE_LIMITS.end()
    )]
    DevicesOutOfRange(usize),
    /// A role's default model in the settings that none of the agents offers.
    #[error(
        "no agent offers the model `{model}` chosen for the {role}'s sessions; the models \
         offered are {offered}"
    )]
    RoleModelNotOffered {
        /// The role it was chosen for.
        role: String,
        /// The model chosen.
        model: String,
        /// The models the agents offer, joined by commas.
        offered: String,
    },
    /// A supervision in a role's defaults that its sessions cannot be set to start in: only a
    /// role that changes no files can be, and only in plan mode or Auto.
    #[error(
        "the {role}'s sessions cannot be set to start in `{supervision}`: only a role that \
         changes no files can be, and only in `plan` or `auto`"
    )]
    RoleSupervisionRefused {
        /// The role it was chosen for.
        role: String,
        /// The supervision chosen, as the settings name it.
        supervision: String,
    },
    /// A supervision in which the agent asks nothing, chosen from a paired device for a session or
    /// for those a schedule or a watch starts: only the Mac itself may (`from_device.rs`).
    #[error(
        "\"{mode}\" (`{supervision}`), in which {agent} asks nothing, can be chosen only on the Mac \
         itself: nothing was changed"
    )]
    AsksNothingFromDevice {
        /// The supervision as users see it named.
        mode: &'static str,
        /// The same as it is stored.
        supervision: &'static str,
        /// What the agent is called.
        agent: String,
    },
    /// A note longer than notes may be.
    #[error("a note can hold at most {0} bytes")]
    NoteTooLong(usize),
    /// Work could not be handed to a cloud agent. Says why, and what to do about it.
    #[error("{0}")]
    Cloud(String),
    /// A task's work could not be committed, pushed or put in a pull request. Says why.
    #[error("{0}")]
    Pull(String),
    /// A repository's issue could not be read. Says why.
    #[error("{0}")]
    Issue(String),
    /// Signing in to an issue tracker, or out, did not work. Says why.
    #[error("{0}")]
    Tracker(String),
    /// A pull request under review could not be read, or a review, a reply or a Viewed mark
    /// could not be sent. Says why.
    #[error("{0}")]
    Review(String),
    /// A guided reading of a pull request could not be written, or the answer was not one.
    /// Says why.
    #[error("{0}")]
    Guide(String),
    /// A side question about a session could not be answered, or its side chat could not be
    /// kept as a fork (`side.rs`). Says why.
    #[error("{0}")]
    SideQuestion(String),
    /// A prompt could not be kept. Says why.
    #[error("{0}")]
    Template(String),
    /// A change to Swarmed's configuration that an agent asked for was not made. Says why.
    #[error("{0}")]
    Configure(String),
    /// What a command an agent left running printed cannot be read from where it is said to
    /// be: not a file this session's agent named, or not one Claude Code writes such output to.
    #[error("{0}")]
    BackgroundOutput(String),
    /// A message was to be told to an agent in the middle of its turn, which it cannot take.
    #[error(
        "{0} takes no message in the middle of its turn: send it now instead, which stops the turn"
    )]
    HearsNoMessageMidTurn(String),
    /// Something an agent left running was to be stopped, and the agent offers no way to stop
    /// it: it runs until it ends by itself or the agent goes.
    #[error("`{0}` cannot be stopped from Swarmed: its agent offers no way to stop it")]
    Unstoppable(String),
    /// Work a call waits on was to be sent to the background, which only Claude Code can do.
    #[error("only Claude Code can send work to the background, and this session runs `{0}`")]
    NoSendingToBackground(String),
    /// The agent would not send work to the background, or did not say whether it did. Says
    /// why, in words for the user.
    #[error("not sent to the background: {0}")]
    NotSentToBackground(String),
    /// An app an MCP server attached to a tool call could not be kept with its session.
    #[error("{0}")]
    AppNotKept(String),
    /// No app is kept for the call or under the file named: it was never shown here, or its
    /// session is gone.
    #[error("no app is kept for `{0}`")]
    AppNotFound(String),
    /// An app asked to call a tool it may not: one of another server, or one its server keeps
    /// from apps.
    #[error("this app may not call the tool `{0}`")]
    AppToolRefused(String),
    /// A tool an app asked for did not run. Says why, in the agent's words.
    #[error("the tool did not run: {0}")]
    AppCallFailed(String),
    /// A port's name is not one a hook could use.
    #[error(
        "`{0}` cannot name a port: use lowercase letters, digits and underscores, starting with a letter"
    )]
    InvalidPortName(String),
    /// An environment's stack limit would let none of its stacks start.
    #[error("an environment's `max_stacks` must be at least 1; leave it out for the project's own")]
    NoRoomForAStack,
    /// A terminal's configuration cannot be used as given. Says why.
    #[error("{0}")]
    TerminalConfig(String),
    /// A custom layout cannot be drawn or read as given. Says why.
    #[error("{0}")]
    Layout(String),
    /// The user's stylesheet cannot be kept as given. Says why.
    #[error("{0}")]
    Stylesheet(String),
    /// A mark could not be put on a session. Says why.
    #[error("{0}")]
    Mark(String),
    /// A `swarmed://` link cannot be read, or names nothing there is (`links.rs`). Says why.
    #[error("{0}")]
    Link(String),
    /// A task or a session could not be highlighted. Says why.
    #[error("{0}")]
    Highlight(String),
    /// An action could not be kept or found. Says why.
    #[error("{0}")]
    Action(String),
    /// An action was to run in the background where a run of it has not ended yet
    /// (`action_runs.rs`).
    #[error("`{0}` is still running: stop it in the task's Background list to run it again")]
    ActionRunning(String),
    /// A skill could not be saved or found. Says why.
    #[error("{0}")]
    Skill(String),
    /// A file asked for as one of a repository's memories that is not one: not a Markdown
    /// file right in its memory folder, a link, or not there (`memories.rs`).
    #[error("`{0}` is not one of the repository's memories")]
    NoMemory(String),
    /// A snapshot could not be taken or put into a worktree. Says why.
    #[error("{0}")]
    Snapshot(String),
    /// Something one session asked about another was refused.
    #[error("{0}")]
    Peers(String),
    /// A session cannot work for the session asked for: says why (`parents.rs`).
    #[error("session {child} cannot work for session {parent}: {why}")]
    CannotWorkFor {
        /// The session that would work for the other.
        child: i64,
        /// The session it would work for.
        parent: i64,
        /// Why not.
        why: String,
    },
    /// There is no role of the name asked for (`roles.rs`).
    #[error("there is no role called `{name}`; the roles are {known}")]
    UnknownRole {
        /// The name asked for.
        name: String,
        /// The names of the roles there are, joined by commas.
        known: String,
    },
    /// An MCP server could not be saved or found as asked.
    #[error("{0}")]
    Mcp(String),
    /// A file attached to a message is not there, or was not named by its whole path.
    #[error("{} cannot be attached: there is no such file", .0.display())]
    NoSuchAttachment(PathBuf),
    /// A message with nothing in it.
    #[error("a message cannot be empty")]
    EmptyMessage,
    /// A session a message mentions is not another open session that the session the message
    /// goes to can read.
    #[error(
        "session {0} cannot be mentioned here: it is not another open session this one can read"
    )]
    CannotMention(i64),
    /// A pull request or issue a message mentions could not be read from GitHub. Says why.
    #[error("#{0} cannot be mentioned: {1}")]
    CannotMentionOnGitHub(u64, String),
    /// An element a message names that was not picked for its session, or whose description
    /// is gone.
    #[error("element {0} was not picked for this session: pick it again in the browser")]
    NoSuchElement(u64),
    /// A pasted image in a format agents do not read, or something that is no image at all.
    /// Says which, when the format is known.
    #[error("{0} cannot be attached: agents read only PNG, JPEG, GIF and WebP images")]
    ImageNotRead(String),
    /// A pasted image larger than one is kept, in megabytes.
    #[error("an image of more than {0} MB cannot be attached")]
    ImageTooLarge(usize),
    /// A path that is not an image kept for the session it was asked of: one pasted into it, or
    /// one of its tools returned.
    #[error("{} is not an image kept for this session", .0.display())]
    NotPastedImage(PathBuf),
    /// A conversation is exported only to a whole path that ends as its kind of file does, so
    /// that an export never writes over a file of another kind (`export.rs`).
    #[error("an export goes to a whole path ending in {endings}, not {}", .path.display())]
    ExportPath {
        /// The path that was refused.
        path: PathBuf,
        /// The endings the file may have, such as `.md or .markdown`.
        endings: String,
    },
    /// A command of the agent's that Swarmed does not send on: it has its own way to do what
    /// the command does in a terminal, or does not leave it to the agent at all.
    #[error("/{command} is not sent. {instead}")]
    TerminalOnly {
        /// The command, without its slash.
        command: String,
        /// What to do in Swarmed instead, or why it is not done.
        instead: String,
    },
    /// An answer to a command's question that is none of what the command can be set to.
    #[error("`{answer}` is not something /{command} can be set to")]
    NotAChoice {
        /// The command, without its slash.
        command: String,
        /// What was answered.
        answer: String,
    },
    /// A session title with nothing in it.
    #[error("a session title cannot be empty")]
    EmptyTitle,
    /// No session has this id.
    #[error("session {0} not found")]
    SessionNotFound(i64),
    /// The session has no checkpoints of the turn of this message: it began before they were
    /// taken, it is older than the turns kept, or a checkpoint could not be taken.
    #[error("session {session} keeps no checkpoints of the turn of its message {message}")]
    TurnNotKept {
        /// The session.
        session: i64,
        /// The message that began the turn, counting from 0.
        message: usize,
    },
    /// A session cannot be taken back to before one of its messages, or its files cannot be
    /// put back, now: the reason says why, and what to do about it.
    #[error("{0}")]
    Rewind(String),
    /// The session has talked to its agent, which holds the conversation from then on.
    #[error("session {0} has begun: another agent would not know what was said")]
    SessionBegun(i64),
    /// This agent has no account usage reader.
    #[error("no account usage reader is available for `{0}`")]
    UsageNotReported(String),
    /// A usage reader could not fetch the account's figures. The reason is the reader's own,
    /// said for the user, with nothing of what the agent or its service answered.
    #[error("{0}")]
    UsageRead(String),
    /// The usage reader of this agent gave no answer in time.
    #[error("the usage reader of `{0}` did not answer in time")]
    UsageNotAnswered(String),
    /// Only a Claude Code session can be reached from claude.ai.
    #[error("only a Claude Code session has Remote Control, and this session runs `{0}`")]
    NoRemoteControl(String),
    /// Compacting at once needs a `compact` command of the session's agent's own
    /// (`compacting.rs`), named here.
    #[error("`{0}` offers no /compact: this session's conversation cannot be compacted from here")]
    NoCompact(String),
    /// Claude Code takes no compact window under 100K tokens (`compacting.rs`).
    #[error("a compact window of {0} tokens is too small: Claude Code takes 100000 at least")]
    CompactWindowTooSmall(u64),
    /// A compact window named by a word that names none (`compacting.rs`).
    #[error("`{0}` is not a compact window: use auto, 200k, 400k or 1m")]
    CompactWindowName(String),
    /// A session goes on by itself only when a usage limit stopped its latest turn and has
    /// not reset yet.
    #[error(
        "no usage limit that is still to reset stopped session {0}'s latest turn: there is \
         nothing to wait for"
    )]
    NoLimitToWaitFor(i64),
    /// Going on after an error is only for a session whose agent stopped with one, and has not
    /// been sent anything since (`go_on.rs`).
    #[error("session {0} has not stopped with an error: there is nothing to go on from")]
    NotErrored(i64),
    /// No cloud task has this id.
    #[error("cloud task {0} not found")]
    CloudTaskNotFound(i64),
    /// The task was put away. It has no place among the open tasks until it is brought back.
    #[error("task `{task}` of `{project}` is put away: bring it back first")]
    TaskPutAway {
        /// The task's repository.
        project: String,
        /// The task.
        task: String,
    },
    /// The session was closed. Its agent is not started until it is reopened.
    #[error("session {0} is closed: reopen it first")]
    SessionClosed(i64),
    /// The session is pinned (`pinned.rs`): neither it nor what would take it along is closed,
    /// deleted, put away or removed until it is unpinned.
    #[error("{name} is pinned: unpin it first")]
    SessionPinned {
        /// The session.
        id: i64,
        /// How it is named: its number, its title, and its task's name where that says more.
        name: String,
    },
    /// The task is pinned (`pinned.rs`): it is not put away or removed until it is unpinned.
    #[error("task `{task}` of `{project}` is pinned: unpin it first")]
    TaskPinned {
        /// The task's repository.
        project: String,
        /// The task.
        task: String,
    },
    /// The session is an interactive helper (`helpers.rs`): Claude Code with its own screen,
    /// which takes no messages, is never started headless, and once closed is not reopened.
    #[error(
        "session {0} is an interactive helper: Claude Code in a terminal of its own, which only \
         the user types into. It takes no messages and, once closed, is not opened again; it \
         reports to the session it works for when it is done"
    )]
    InteractiveHelper(i64),
    /// A session was to be snoozed until a time that is not in the future (`snooze.rs`).
    #[error("session {id} cannot be snoozed until a time that has come already: pick a later one")]
    SnoozePast {
        /// The session.
        id: i64,
        /// The time asked for, in seconds since 1970.
        until: i64,
    },
    /// No schedule has this id (`schedules.rs`).
    #[error("schedule {0} not found: list the schedules to see which there are")]
    ScheduleNotFound(i64),
    /// A schedule that runs once was set for a time that has passed (`schedules.rs`).
    #[error("a schedule that runs once cannot be set for a time that has passed: pick a later one")]
    SchedulePast,
    /// A repeating schedule was to start a new task each time (`schedules.rs`): each would make
    /// a worktree and run its setup.
    #[error(
        "only a schedule that runs once can start a new task: choose once, or have it start a \
         new session in a task each time"
    )]
    ScheduleRepeatsNewTask,
    /// A schedule's time, hours, weekdays or place cannot be read or used; says why, and what
    /// to do (`schedules.rs`).
    #[error("{0}")]
    ScheduleInvalid(String),
    /// What a schedule or a watch sends into, a task or a repository, is not there, or was
    /// removed (`schedules.rs`, `watches.rs`).
    #[error("{0} is not there any more: choose where it goes again")]
    ScheduleNowhere(String),
    /// No watch has this id (`watches.rs`).
    #[error("watch {0} not found: list the watches to see which there are")]
    WatchNotFound(i64),
    /// A watch's repository, what it looks for, its prompt's places, its limit or where it
    /// sends cannot be used; says why, and what to do (`watches.rs`).
    #[error("{0}")]
    WatchInvalid(String),
    /// The session's agent has not been started, or has exited.
    #[error("session {0} is not running")]
    SessionNotRunning(i64),
    /// The user stopped the session's agent before it had the message, which is recorded and
    /// waits nowhere.
    #[error("session {0} was stopped before its agent had the message")]
    AgentStopped(i64),
    /// A conversation started outside Swarmed could not be taken in: it was not found, its
    /// agent could not list it, it goes elsewhere than asked, the folder it ran in is gone or
    /// left out, or that folder's changes could not be copied (`outside.rs`). Says why.
    #[error("{0}")]
    TakeIn(String),
    /// A session holds, or held, the conversation started outside Swarmed that was to be taken
    /// in: one conversation goes on in one session (`outside.rs`).
    #[error("session {session} holds this conversation already: go on with it there")]
    ConversationHeld {
        /// The agent's own id for the conversation.
        conversation: String,
        /// The session that holds it.
        session: i64,
    },
    /// Another Claude Code, such as one in a terminal, has the conversation open: two would
    /// each go on from where they think it stands. Refused to take it in, and to start a
    /// session that took it in (`outside.rs`).
    #[error(
        "this conversation is open in another Claude Code (process {pid}), such as in a \
         terminal: close it there first, then try again"
    )]
    OpenElsewhere {
        /// Claude Code's own id for the conversation.
        conversation: String,
        /// The process that has it open.
        pid: u32,
    },
    /// Claude Code's record says another of its processes has the conversation open, and
    /// whether that process still runs could not be checked: neither `ps` nor `/proc` could
    /// tell. Counted as open, so that the conversation is not driven twice (`outside.rs`).
    #[error(
        "Swarmed could not check whether Claude Code process {pid} still has this conversation \
         open: `ps` could not tell. Close it there if it runs, then try again"
    )]
    OpenUnchecked {
        /// Claude Code's own id for the conversation.
        conversation: String,
        /// The process its record names.
        pid: u32,
    },
    /// Another Swarmed on the same data, such as the app or a command line, runs the session's
    /// agent until it is stopped there or that Swarmed quits: a second one would take the
    /// conversation over from it.
    #[error(
        "session {0} runs in another Swarmed: do this there, or once it is stopped there or \
         that Swarmed has quit"
    )]
    RunsElsewhere(i64),
    /// The agent's program is being replaced by a newer version, by this Swarmed or another on the
    /// same data (`agent_upkeep.rs`): no session starts on it meanwhile.
    #[error("{0} is being updated: try again in a moment")]
    AgentUpdating(String),
    /// No browser that speaks Chrome's DevTools protocol is on this machine.
    #[error(
        "no Google Chrome, Chromium, Microsoft Edge or Brave was found: install one, or set \
         the browser's program in Settings"
    )]
    BrowserMissing,
    /// A task's browser could not do what was asked; Chrome's own words where it gave any.
    #[error("the browser of `{task}`: {reason}")]
    Browser {
        /// The task whose browser it is.
        task: String,
        /// Why not.
        reason: String,
    },
    /// The task's browser does not run, or runs where this Swarmed is not connected to it.
    #[error("the browser of `{0}` is not running: open it first")]
    BrowserNotRunning(String),
    /// A task's iOS Simulator or Android emulator could not do what was asked; the tools' own
    /// words where they gave any (`devices.rs`).
    #[error("the {platform} device of `{task}`: {reason}")]
    Device {
        /// The task whose device it is.
        task: String,
        /// Which of the task's devices.
        platform: crate::DevicePlatform,
        /// Why not.
        reason: String,
    },
    /// A site for the browser's lists cannot be kept as written; says why, and what to write
    /// instead (`browser/sites.rs`).
    #[error("{0}")]
    SiteInvalid(String),
    /// No site on the browser's lists has this id (`browser/sites.rs`).
    #[error("site {0} not found: list the sites to see which there are")]
    SiteNotFound(i64),
    /// A pairing code that pairs nothing: wrong, used, expired, or past the tries every code
    /// has together (`pairing.rs`). Which of them is not said, to whoever is guessing.
    #[error("that code pairs nothing: it is wrong, used or expired. Make a new one on the Mac")]
    PairingRefused,
    /// A paired device's name that cannot be kept as written; says why (`pairing.rs`).
    #[error("{0}")]
    DeviceNameInvalid(String),
    /// The phone app's host key is there and cannot be used (`phone_app.rs`): it cannot be read,
    /// or is not a key. Never a reason to make another, which would unpair every phone.
    #[error(
        "the host key of the phone app, {}, cannot be used: {reason}. Until it is, no paired phone \
         gets in. Put it back from a backup, or delete it: a new one is then made, and every phone \
         has to be paired again",
        .path.display()
    )]
    HostKeyUnusable {
        /// The key's file.
        path: PathBuf,
        /// What is wrong with it, for the user. Nothing of what it holds.
        reason: String,
    },
    /// The host key that was asked about is not the one that is there: its file is gone, or holds
    /// another (`phone_app.rs`). Whether a phone is paired under it cannot be told.
    #[error(
        "the host key of the phone app that is in use is not in {} any more, so whether a phone is \
         paired under it cannot be told",
        .0.display()
    )]
    HostKeyGone(PathBuf),
    /// The key that notices to phones are signed with is there and cannot be used
    /// (`phone_push/signing.rs`): it cannot be read, or is not a key.
    #[error(
        "the key that notices to phones are signed with, {}, cannot be used: {reason}. Until it is, \
         no phone gets any. Delete it: a new one is then made, and each phone gets notices again once \
         its app was opened",
        .path.display()
    )]
    PushKeyUnusable {
        /// The key's file.
        path: PathBuf,
        /// What is wrong with it, for the user. Nothing of what it holds.
        reason: String,
    },
    /// The name that agents other than Claude Code are given Swarmed's tool server under is there
    /// and cannot be used (`server_name.rs`): it cannot be read, or is not one Swarmed made.
    #[error(
        "the name of Swarmed's own tools for agents other than Claude Code, in {}, cannot be used: \
         {reason}. Delete the file: a new name is then made, which a rule in such an agent's own \
         settings has to name from then on",
        .path.display()
    )]
    ToolServerNameUnusable {
        /// The name's file.
        path: PathBuf,
        /// What is wrong with it, for the user.
        reason: String,
    },
    /// A file of the repository sets up an MCP server under a name that is kept for Swarmed's own
    /// tools on the session's agent (`repo_servers.rs`).
    #[error(
        "{file} sets up an MCP server called {name}. Names that begin with `swarmed` are kept for \
         Swarmed's own tools on this agent: rename or remove the server there, then start the \
         session again"
    )]
    ServerNameKept {
        /// The file, as its path in the worktree.
        file: String,
        /// The server's name, or as much of it as may be shown.
        name: String,
    },
    /// Notices to phones are off, or not sent from here (`phone_push.rs`).
    #[error("notices on a locked phone are off")]
    PhonePushOff,
    /// Where or how a phone wants its notices is not taken (`phone_push.rs`); says why, and nothing
    /// of what it was.
    #[error("this phone cannot get notices: {0}")]
    PhonePushNotTaken(&'static str),
    /// A phone registers for notices with an address that it got for another signing key than there is
    /// now, or while there is none (`phone_push.rs`).
    #[error(
        "this phone's notices would go to an address that is for another key than this Swarmed signs \
         them with now"
    )]
    PhonePushAnotherKey,
    /// A phone wants a sample of its notices, and has no address that they could go to
    /// (`phone_push.rs`).
    #[error("this phone is not registered for notices")]
    PhonePushNotRegistered,
    /// A phone wants a sample of its notices, and the one before is under way or was a moment ago
    /// (`phone_push.rs`).
    #[error("the sample before this one was only a moment ago")]
    PhonePushTooSoon,
    /// The user names relays for the phone app, in these settings, and none of them can be used
    /// (`phone_relays.rs`).
    #[error(
        "no phone can be paired: none of the addresses in remote_relays can be used, and the code \
         would lead nowhere. Correct them in {}, or take the list out to use the default relays",
        .0.display()
    )]
    PhoneRelaysUnusable(PathBuf),
    /// No paired device has this id (`pairing.rs`).
    #[error("device {0} is not paired: list the paired devices to see which there are")]
    DeviceNotPaired(i64),
    /// A stored or outgoing event could not be converted to or from JSON.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    /// A filesystem or process error.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// A database error.
    #[error(transparent)]
    Store(#[from] rusqlite::Error),
}
