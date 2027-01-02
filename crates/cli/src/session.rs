//! The `swarmed session` commands: run a turn in the terminal and read back history.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, anyhow};
use clap::{Args, Subcommand, ValueEnum};
use jiff::tz::TimeZone;
use serde_json::Value;
use swarmed_core::agent::{
    AgentEvent, Asked, Auth, Effort, McpServerInfo, PLAN_TOOL, RemoteState, ScreenRow,
    ScreenSection, Supervision, Tokens,
};
use swarmed_core::{
    Attached, CLAUDE, CONTINUE_MESSAGE, Changes, CompactSent, Core, ExportFormat, ExportParts,
    Goes, MAIN_ACCOUNT, Older, OutsideSession, Project, SESSION_ENV, Scheduled, Session,
    SessionEvent, SessionOptions, SessionSettings, SettingsReach, Task, VersionSide,
    compact_window_named, nested_sessions,
};
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::account::account_choice;
use crate::limits::{ago, seconds_now, span};
use crate::times::local;
use crate::{aside, printable, say, write_version};

/// How long a tool call's arguments may be when shown on one line.
const SUMMARY_CHARS: usize = 120;

#[derive(Debug, Subcommand)]
pub(crate) enum SessionCommand {
    /// Start a session in a task and run one turn.
    Run {
        project: String,
        task: String,
        prompt: String,
        /// The agent to run on, by its id from `swarmed agents`; defaults to Claude Code.
        #[arg(long)]
        agent: Option<String>,
        /// The model to run on; defaults to the agent's own default.
        #[arg(long)]
        model: Option<String>,
        /// How hard the model thinks: low, medium, high, xhigh or max.
        #[arg(long, value_parser = effort)]
        effort: Option<Effort>,
        /// Ask the agent for its fast mode, where it has one: quicker, at a higher price.
        #[arg(long)]
        fast: bool,
        /// Let Claude Code's auto mode decide which actions are safe, instead of asking.
        #[arg(long, conflicts_with = "ask")]
        auto: bool,
        /// Ask before commands. Without one of these flags, the default from the settings applies.
        #[arg(long, conflicts_with = "plan")]
        ask: bool,
        /// Plan mode: the agent only reads, then presents a plan to approve before it acts.
        #[arg(long, conflicts_with = "auto")]
        plan: bool,
        /// The session the new one works for, by id, or `none`: it reports to that one, and is
        /// listed under it. Without it, the session whose agent runs this command, if it may.
        #[arg(long, value_parser = parent)]
        parent: Option<Parent>,
        /// What the new session is for: architect, planner, implementer or reviewer. Its
        /// agent is told the role's rules, and whatever `--ask`, `--auto` or `--plan` says, an
        /// architect or a planner starts in plan mode and a reviewer in Auto, unless the role
        /// defaults in the settings say otherwise; Auto only on Claude Code, and plan mode on
        /// any other agent. Without it, it has no role.
        #[arg(long)]
        role: Option<String>,
        /// Run a Claude Code session on this account, or on `main`, Claude Code's own sign-in;
        /// see `swarmed account`. Without it, on the task's account. It keeps it.
        #[arg(long, value_name = "NAME|main")]
        account: Option<String>,
        /// What Claude Code signs in with: its own login, the account's for a session on one;
        /// `api-key`, the `ANTHROPIC_API_KEY` of this shell; `inherit`, this shell's
        /// environment unchanged. The last two leave an account's directory unset: the
        /// conversation begins in `~/.claude`, where a later start on the account will not find
        /// it.
        #[arg(long, value_enum, default_value_t)]
        auth: AuthMode,
    },
    /// Continue a session with another turn.
    Send(SendArgs),
    /// List a task's sessions, each after the one it works for, with `for <id>` at the end of
    /// the line of each that works for another, and then `role <role>` for each that has one,
    /// and at the end when it was last active and how long it has stood as it does.
    List { project: String, task: String },
    /// Print everything a session has said and been told.
    Show { id: i64 },
    /// Print a session's conversation as a Markdown or HTML file: what was said, without what
    /// a rewind took back. Views and apps are a line each, and the HTML file runs and loads
    /// nothing. Thinking, tool calls, tool results, terminal output and pasted images go in
    /// only when asked for.
    Export(ExportArgs),
    /// List the turns of a session whose checkpoints are kept, each with the files it changed:
    /// the worktree as it was before its message went, against when it ended.
    Turns { id: i64 },
    /// Print what one turn changed as a diff: of one file, or of every file it changed. Or
    /// write one file out as the turn found it or left it.
    TurnDiff {
        id: i64,
        /// The message that began the turn, counting the messages sent into the session from 0.
        message: usize,
        /// The file, relative to the worktree, or for a group's task's session after its
        /// repository's folder (`web/src/app.ts`); without it, every file the turn changed.
        path: Option<String>,
        #[command(flatten)]
        version: crate::VersionFlags,
    },
    /// Start a new session from what was said in this one. Its agent is given that
    /// conversation with the first message sent to it.
    Fork {
        id: i64,
        /// Take only this message and what was said after it, counting the messages sent into
        /// the session from 0.
        #[arg(long)]
        from: Option<usize>,
        /// Run the new session on this agent instead: a clone of the conversation for
        /// another agent to carry on.
        #[arg(long)]
        agent: Option<String>,
        /// Start it in this task of this project instead of the session's own, with all that
        /// was said: for a chat whose work belongs in a repository.
        #[arg(
            long,
            num_args = 2,
            value_names = ["PROJECT", "TASK"],
            conflicts_with_all = ["from", "agent"]
        )]
        into: Option<Vec<String>>,
    },
    /// List the conversations started outside Swarmed, with Claude Code or another agent in a
    /// terminal, that no session holds or held, a page of them, the one changed last first:
    /// a repository's, or without one every Claude Code conversation on this machine. Each
    /// line has the agent, the conversation's id, where it goes if taken in, when it last
    /// changed, how many messages it shows, whether it is open in a terminal now (`open`,
    /// `closed`, or `?` where the agent cannot tell), the folder it ran in and its title or
    /// first message, `-` for what the agent does not tell. Where it goes is the task whose
    /// worktree it ran in, moved; `<task> (copy)` for a folder inside a task's worktree; `new
    /// task in <project>`; `new task in <path>, added` for a repository Swarmed adds first; or
    /// `new chat` for a folder in no repository. An agent whose conversations could not be
    /// listed is said aside, and so is the command for the next page while there is one.
    Outside(OutsideArgs),
    /// Take in a conversation started outside Swarmed, as `outside` lists it, as a new session
    /// showing what was said in it. It is named by its agent, by the id `swarmed agents` gives,
    /// and the agent's own id for it, after the repository it goes into, which Claude Code's
    /// may leave out. One of a task's worktree is moved into that task, and the
    /// session's next message resumes it: refused while Claude Code has it open in a terminal,
    /// and another agent cannot tell, so close it there first. Claude Code's of any other
    /// folder is carried on as a copy, forked on the session's first start, and the one in the
    /// terminal stays as it was: in a new task branched where that folder is, with its
    /// uncommitted changes, in the task whose worktree holds the folder, or in a new chat for a
    /// folder in no repository.
    TakeIn(TakeInArgs),
    /// Take a session back to before one of its messages: that message and what followed no
    /// longer count, and its agent goes on from there with the next message. With `--files`,
    /// the worktree's files go back to how they were before it too; commits stay.
    Rewind(crate::rewind::RewindArgs),
    /// Ask a side question about a session and print the answer. Its agent answers from what
    /// was said in the session, held to words and in no worktree, and nothing of it is added to
    /// the session. With `--keep`, the question and answer are kept as a fork of the session.
    Btw(crate::side::SideArgs),
    /// Put back the files a session's latest rewind took back, as they were before it.
    PutBack { id: i64 },
    /// Change the model, effort, fast mode, supervision and compact window a session runs with
    /// from now on. Give the model, effort and fast mode again, or they go back to the agent's
    /// default. Without `--auto`, `--ask` or `--plan` the session stays supervised as it is,
    /// and without `--compact-window` it compacts where it did. Says what became of the change:
    /// passed on to the agent the app runs, or taken when the agent next starts.
    Set(SetArgs),
    /// Compact a session's conversation now: Claude Code sums up what was said, and goes on
    /// from the summary. It goes as a typed `/compact` does, and the turn is shown as `send`
    /// shows one; while the session is busy or its task is set up, it waits in the session's
    /// queue instead. Refused where the session's agent offers no /compact.
    Compact {
        id: i64,
        /// What the summary is to keep, in words, as `/compact` takes them after it.
        #[arg(long)]
        keep: Option<String>,
        #[arg(long, value_enum, default_value_t)]
        auth: AuthMode,
    },
    /// Put a session that has not begun on another agent, with that agent's default model.
    Agent { id: i64, agent: String },
    /// Print what the status line script shows for a session.
    Status { id: i64 },
    /// Give a session a new title.
    Rename { id: i64, title: String },
    /// Have a session work for another, of any task of the same repository: it reports to that
    /// one, and is listed under it. `none` has it work for nobody. Both agents are told with
    /// their next message.
    Parent {
        id: i64,
        /// The session it works for, by id, or `none`.
        #[arg(value_parser = parent)]
        parent: Parent,
    },
    /// Give a session a role: architect, planner, implementer or reviewer, or `none` for no
    /// role. Once something was said in it, its agent is told with its next message. An
    /// architect or a planner puts it in plan mode and a reviewer in Auto, unless the role
    /// defaults in the settings say otherwise (Auto only on Claude Code, and plan mode on any
    /// other agent), and taking the role off puts back the supervision it had, unless another
    /// was chosen since.
    Role {
        id: i64,
        /// The role, or `none`.
        role: String,
    },
    /// Move a session among the other open sessions of its task, as the app lists them: one
    /// another session started, among those that one started, and a pinned one among the
    /// pinned.
    Move {
        id: i64,
        /// How many places: negative for earlier, as in `--by=-1`.
        #[arg(long, allow_hyphen_values = true)]
        by: i32,
    },
    /// Pin a session above its task's other open sessions that are not pinned: one another
    /// session started, among those that one started. It keeps its pin while it is closed.
    Pin { id: i64 },
    /// Unpin a session: it goes first among those that are not pinned.
    Unpin { id: i64 },
    /// Highlight a session in a colour of your own, in the sidebar, where it is: writing to it
    /// leaves it, and nothing but you takes it off. Agents cannot set one; a mark is theirs.
    Highlight {
        id: i64,
        /// `green`, `blue`, `yellow`, `red` or `purple`.
        #[arg(required_unless_present = "off")]
        colour: Option<String>,
        /// Take the highlight off instead.
        #[arg(long, conflicts_with = "colour")]
        off: bool,
    },
    /// Snooze a session until a time: the app leaves it out of its task's list and the inbox
    /// until then, and its agent goes on with whatever it runs. Writing to it yourself, a
    /// permission request or a question, or an error wakes it early; a message another session
    /// leaves and a turn that ends well do not, and it shows unread when its time comes.
    /// Closing it wakes it.
    Snooze {
        id: i64,
        #[command(flatten)]
        when: crate::snooze::SnoozeWhen,
    },
    /// Wake a snoozed session now: the app shows it among the others again.
    Wake { id: i64 },
    /// Put a mark on a session: a colour and a few words shown in the sidebar.
    Mark {
        id: i64,
        /// `green`, `blue`, `yellow`, `red` or `purple`; `none` takes the mark off.
        colour: String,
        /// A few words beside the colour.
        #[arg(default_value = "")]
        label: String,
    },
    /// Let a Claude Code session be reached from claude.ai and the Claude app while this runs,
    /// printing what is said there and here. Ctrl-C ends it; the next agent started for the
    /// session is reached at the same place on claude.ai again.
    RemoteControl {
        id: i64,
        /// Turn it off instead, for good: no later run of the agent turns it on again.
        #[arg(long)]
        off: bool,
        #[arg(long, value_enum, default_value_t)]
        auth: AuthMode,
    },
    /// Let a session a usage limit stopped go on by itself when the limit resets: a message is
    /// sent to it then, as if typed. The Swarmed that keeps house (the app or swarmed serve)
    /// sends it, so one has to run by then.
    ContinueAtReset {
        id: i64,
        /// Cancel it instead: the session no longer goes on by itself.
        #[arg(long)]
        cancel: bool,
    },
    /// Go on with a session whose agent stopped with an error: its agent is started again and
    /// told to continue where it stopped, and the turn is shown as `send` shows one. The message
    /// is recorded as sent because you chose to go on, not as typed.
    GoOn {
        id: i64,
        #[arg(long, value_enum, default_value_t)]
        auth: AuthMode,
    },
    /// Take a session out of the lists. Its history is kept. The sessions that work for it stay
    /// open, which is said, unless asked to close them too.
    Close {
        id: i64,
        /// Also close the open sessions that work for it, however far down and in whichever
        /// task, the deepest first. If another Swarmed runs any of them, nothing is closed.
        #[arg(long)]
        with_workers: bool,
    },
    /// Put a closed session back in the lists.
    Reopen { id: i64 },
    /// Delete a session and its conversation for good, open or closed. The task's files stay.
    Delete { id: i64 },
}

/// What `swarmed session outside` is given.
#[derive(Debug, Args)]
pub(crate) struct OutsideArgs {
    /// The repository whose conversations to list; without it, every Claude Code conversation
    /// on this machine.
    project: Option<String>,
    /// List those older than where an earlier page ended, `<changed_at>:<id>`, as the line said
    /// aside after that page gives it.
    #[arg(long, value_parser = older, value_name = "CHANGED_AT:ID")]
    before: Option<Older>,
}

/// What `swarmed session take-in` is given.
#[derive(Debug, Args)]
#[command(override_usage = "swarmed session take-in [OPTIONS] [PROJECT] <AGENT> <ID>")]
pub(crate) struct TakeInArgs {
    /// The repository it goes into, which may be left out, then the agent it was started with
    /// and the agent's own id for the conversation. Hidden from the list of arguments, which
    /// would show the first of them as the one that may be left out: the usage shows them.
    #[arg(num_args = 2..=3, required = true, hide = true, value_names = ["AGENT", "ID"])]
    words: Vec<String>,
    /// The task it goes into; without it, wherever the folder it ran in says.
    #[arg(long)]
    task: Option<String>,
    /// Leave the folder's uncommitted changes out of a new task made for a copy: its worktree
    /// is as the commit the folder is on has it.
    #[arg(long)]
    without_changes: bool,
}

impl TakeInArgs {
    /// The repository, if named, the agent and the conversation's id.
    fn named(&self) -> (Option<&str>, &str, &str) {
        match self.words.as_slice() {
            [project, agent, id] => (Some(project), agent, id),
            [agent, id] => (None, agent, id),
            // Two or three, as clap counts them.
            _ => (None, "", ""),
        }
    }

    /// What becomes of the folder's uncommitted changes.
    fn changes(&self) -> Changes {
        if self.without_changes {
            Changes::LeftOut
        } else {
            Changes::Copied
        }
    }
}

/// Where a page of `swarmed session outside` goes on from, read from `<changed_at>:<id>`.
fn older(text: &str) -> std::result::Result<Older, String> {
    let wrong = || format!("`{text}` is not `<changed_at>:<id>`, as `outside` gives it");
    let (changed_at, id) = text.split_once(':').ok_or_else(wrong)?;
    let changed_at = changed_at.parse().map_err(|_| wrong())?;
    if id.is_empty() {
        return Err(wrong());
    }
    let id = id.to_string();
    Ok(Older { changed_at, id })
}

/// What `swarmed session send` is given.
#[derive(Debug, Args)]
pub(crate) struct SendArgs {
    id: i64,
    prompt: String,
    /// A file or folder to point the agent at; may be given more than once.
    #[arg(long = "file")]
    files: Vec<PathBuf>,
    /// Another session for the agent to read, by id: one this session's agent can reach
    /// with `read_session`. May be given more than once.
    #[arg(long = "session")]
    sessions: Vec<i64>,
    /// A pull request of the session's repository for the agent to read, by number; may
    /// be given more than once. It is read through your `gh` and listed under the message
    /// with its title, state, branches and address.
    #[arg(long = "pull")]
    pulls: Vec<u64>,
    /// An issue of the session's repository, as `--pull` takes a pull request. GitHub
    /// counts both alike: the list under the message says which a number is.
    #[arg(long = "issue")]
    issues: Vec<u64>,
    /// An element picked for this session in its task's browser, by its number; may be given
    /// more than once. It is listed under the message with its address, selector, role, text,
    /// HTML and picture.
    #[arg(long = "element")]
    elements: Vec<u64>,
    #[arg(long, value_enum, default_value_t)]
    auth: AuthMode,
}

/// What `swarmed session set` is given.
#[derive(Debug, Args)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a flag of its own, as each is a choice of its own in the session's menus"
)]
pub(crate) struct SetArgs {
    id: i64,
    /// The model to run on; without it, the agent's own default.
    #[arg(long)]
    model: Option<String>,
    /// How hard the model thinks; without it, the agent's own default.
    #[arg(long, value_parser = effort)]
    effort: Option<Effort>,
    /// Ask the agent for its fast mode, where it has one: quicker, at a higher price.
    #[arg(long)]
    fast: bool,
    /// Let Claude Code's auto mode decide which actions are safe, instead of asking.
    #[arg(long, conflicts_with = "ask")]
    auto: bool,
    /// Ask before commands.
    #[arg(long, conflicts_with = "plan")]
    ask: bool,
    /// Plan mode: the agent only reads, then presents a plan to approve before it acts.
    #[arg(long, conflicts_with = "auto")]
    plan: bool,
    /// How full Claude Code lets the context get before it compacts the conversation by
    /// itself: `auto`, its own choice, or 200k, 400k or 1m tokens, which it holds to the
    /// model's own window. It goes to Claude Code as `--autocompact` from its next start,
    /// between turns, and is saved to none of Claude Code's settings. Only Claude Code takes
    /// one. Without it, as the session has it. The model, effort and fast mode are not kept
    /// so: give them again, or they go back to the agent's default.
    #[arg(long, value_parser = compact_window, value_name = "auto|200k|400k|1m")]
    compact_window: Option<Window>,
}

/// A compact window as `--compact-window` reads it: `None` for Claude Code's own `auto`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Window(Option<u64>);

/// Reads `--compact-window`.
fn compact_window(value: &str) -> std::result::Result<Window, String> {
    compact_window_named(value)
        .map(Window)
        .map_err(|refused| refused.to_string())
}

/// What `swarmed session export` writes, and what goes into it besides what was said.
#[derive(Debug, Args)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a flag of its own, as each is a choice of its own in the export dialog"
)]
pub(crate) struct ExportArgs {
    id: i64,
    /// The kind of file.
    #[arg(long, value_enum, default_value_t)]
    format: ExportKind,
    /// What the model thought.
    #[arg(long)]
    thinking: bool,
    /// The tools the agent called, by name and input.
    #[arg(long)]
    tools: bool,
    /// What the tools returned, which can hold anything a file or a command showed, secrets
    /// included.
    #[arg(long)]
    results: bool,
    /// What the session's terminal printed that went to the agent with a message.
    #[arg(long)]
    terminal: bool,
    /// The images pasted into messages: named in Markdown, carried in the HTML file.
    #[arg(long)]
    images: bool,
}

/// The kind of file `swarmed session export` writes.
#[derive(Debug, Clone, Copy, Default, ValueEnum)]
pub(crate) enum ExportKind {
    /// Markdown.
    #[default]
    Md,
    /// One HTML file that holds all it shows.
    Html,
}

/// Prints a session's conversation as the file `args` asks for.
fn export(core: &Core, args: &ExportArgs) -> Result<()> {
    let format = match args.format {
        ExportKind::Md => ExportFormat::Markdown,
        ExportKind::Html => ExportFormat::Html,
    };
    let parts = ExportParts {
        thinking: args.thinking,
        tools: args.tools,
        results: args.results,
        terminal: args.terminal,
        images: args.images,
    };
    let text = core.session_export(args.id, format, parts)?;
    say(text.trim_end_matches('\n'));
    Ok(())
}

/// Where the agent's credentials come from.
#[derive(Debug, Clone, Copy, Default, ValueEnum)]
pub(crate) enum AuthMode {
    /// Claude Code's own stored login, or the session's account's.
    #[default]
    Subscription,
    /// The key in `ANTHROPIC_API_KEY`.
    ApiKey,
    /// Pass the environment through unchanged (Bedrock, Vertex).
    Inherit,
}

impl AuthMode {
    fn resolve(self) -> Result<Auth> {
        Ok(match self {
            Self::Subscription => Auth::Subscription,
            Self::Inherit => Auth::Inherit,
            Self::ApiKey => Auth::ApiKey(
                std::env::var("ANTHROPIC_API_KEY")
                    .context("--auth api-key needs ANTHROPIC_API_KEY to be set")?,
            ),
        })
    }
}

/// The session one works for, as `--parent` and `swarmed session parent` take it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Parent {
    /// This session.
    Session(i64),
    /// None.
    Nobody,
}

impl Parent {
    fn id(self) -> Option<i64> {
        match self {
            Self::Session(id) => Some(id),
            Self::Nobody => None,
        }
    }
}

/// Reads a session's id, or `none`.
fn parent(value: &str) -> std::result::Result<Parent, String> {
    if value.eq_ignore_ascii_case("none") {
        return Ok(Parent::Nobody);
    }
    value
        .parse()
        .map(Parent::Session)
        .map_err(|_| "use a session's id, or none".to_string())
}

/// Prints a task's sessions, each after the one it works for, which a column names after the
/// columns there always were, then its role, then until when it is snoozed, then when it was
/// last active, then how long it has stood as it does, where that is known.
fn list(core: &Core, project: &str, task: &str) -> Result<()> {
    let sessions = core.sessions(project, task)?;
    let now = seconds_now();
    for (s, _) in nested_sessions(&sessions) {
        let mode = s.supervision.as_str();
        let state = state_of(s);
        let parent = s
            .parent
            .map_or_else(String::new, |id| format!("\tfor {id}"));
        let role = s
            .role
            .as_deref()
            .map_or_else(String::new, |role| format!("\trole {role}"));
        let snoozed = crate::snooze::snoozed_said(s, now)
            .map_or_else(String::new, |snoozed| format!("\t{snoozed}"));
        let times = times_said(state, s.active_at, s.status_since, now);
        say(&format!(
            "{}\t{state}\t{mode}\t{}{parent}{role}{snoozed}{times}",
            s.id, s.title
        ));
    }
    Ok(())
}

/// Reads a role's name, or `none` for no role.
fn role_asked(value: &str) -> Option<&str> {
    (!value.eq_ignore_ascii_case("none")).then_some(value)
}

/// Has session `id` work for `parent`, or for nobody, and prints what it works for then.
fn parent_set(core: &Core, id: i64, parent: Parent) -> Result<()> {
    let given = core.session_set_parent(id, parent.id())?;
    say(&parent_said(given.parent));
    Ok(())
}

/// Gives session `id` the role `role`, or `none`, and prints what it has then.
fn role_set(core: &Core, id: i64, role: &str) -> Result<()> {
    let given = core.session_set_role(id, role_asked(role))?;
    say(given.role.as_deref().unwrap_or("no role"));
    Ok(())
}

/// What became of a change of session `id`'s settings, for its agent.
fn reach_said(id: i64, reach: SettingsReach) -> String {
    match reach {
        SettingsReach::Told => format!("told session {id}'s agent"),
        SettingsReach::PassedOn => format!(
            "passed on to session {id}'s agent, which another Swarmed runs: a new model from \
             its next turn, a new effort or compact window once its turn is over"
        ),
        SettingsReach::NextStart => {
            format!("session {id}'s agent takes it when it next starts")
        }
    }
}

/// What a session works for, said after it was changed.
fn parent_said(parent: Option<i64>) -> String {
    parent.map_or_else(
        || "works for nobody".to_string(),
        |id| format!("works for session {id}"),
    )
}

/// Has new session `id` work for `asked`, or without that for the session whose agent runs
/// this command (`SWARMED_SESSION`), if any. One asked for and refused fails the command; the
/// calling session refused, such as one of another repository, is said aside and passed over.
/// One asked for is told so with its next message, as a change in the window is; the calling
/// session started it itself, and has nothing to be told.
fn works_for(core: &Core, id: i64, asked: Option<Parent>) -> Result<()> {
    if let Some(asked) = asked {
        core.session_set_parent(id, asked.id())?;
        return Ok(());
    }
    let calling = std::env::var(SESSION_ENV).ok();
    let Some(calling) = calling.and_then(|calling| calling.trim().parse::<i64>().ok()) else {
        return Ok(());
    };
    if let Err(error) = core.session_parent_from_start(id, calling) {
        aside(&format!(
            "not working for session {calling}, which runs this: {error}"
        ));
    }
    Ok(())
}

/// Puts a mark on a session, or takes it off, and prints what it then has.
fn mark(core: &Core, id: i64, colour: &str, label: &str) -> Result<()> {
    let marked = core.session_mark_named(id, colour, label)?;
    say(&marked.mark.map_or_else(
        || "no mark".to_string(),
        |mark| format!("{}\t{}", mark.colour.as_str(), mark.label),
    ));
    Ok(())
}

/// Forks session `id`: from message `from` and on `agent`, or whole into another task.
fn fork(
    core: &Core,
    id: i64,
    (from, agent): (Option<usize>, Option<&str>),
    into: Option<&[String]>,
) -> Result<()> {
    let fork = match into {
        Some([project, task]) => core.session_fork_into(id, project, task)?,
        _ => core.session_fork(id, from, agent)?,
    };
    say(&format!("session {}\t{}", fork.id, fork.title));
    Ok(())
}

/// What is said aside after taking in a conversation of an agent that keeps no record of the
/// conversations it has open, unlike Claude Code.
const CLOSE_IT_FIRST: &str = "Swarmed cannot tell whether this conversation is still open in a \
                              terminal: close it there before you write to the session.";

/// Prints a page of the conversations started outside Swarmed that `args` asks for, one line
/// each, and aside the agents that could not list theirs and the command for the next page.
async fn outside(core: &Core, args: &OutsideArgs) -> Result<()> {
    let OutsideArgs { project, before } = args;
    let page = core.outside_sessions(project.as_deref(), before.as_ref());
    let outside = page.await?;
    let zone = TimeZone::system();
    for session in &outside.sessions {
        say(&outside_line(session, &zone));
    }
    for problem in &outside.problems {
        aside(&printable(problem));
    }
    if let Some(older) = &outside.older {
        aside(&printable(&next_page(project.as_deref(), older)));
    }
    Ok(())
}

/// What is said aside after a page of `outside` for `project`, or every repository, that ends
/// at `older`: the command that lists the next.
fn next_page(project: Option<&str>, older: &Older) -> String {
    let project = project.map_or_else(String::new, |project| format!(" {project}"));
    let Older { changed_at, id } = older;
    format!("older conversations: swarmed session outside{project} --before {changed_at}:{id}")
}

/// Where a conversation goes if it is taken in, as `outside` says it.
fn goes_to(goes: &Goes) -> String {
    match goes {
        Goes::Task { task, .. } => task.clone(),
        Goes::InTask { task, .. } => format!("{task} (copy)"),
        Goes::NewTask { project } => format!("new task in {project}"),
        Goes::NewRepository { repository } => {
            format!("new task in {}, added", repository.display())
        }
        Goes::Chat => "new chat".to_string(),
    }
}

/// One line for `outside`: agent, conversation, where it goes, when it last changed as the
/// clock in `zone` shows it, messages, whether it is open in a terminal, the folder it ran in,
/// and its title or first message on one line, apart by tabs. What the agent does not tell is
/// `-`, or `?` for being open.
fn outside_line(session: &OutsideSession, zone: &TimeZone) -> String {
    let unknown = || "-".to_string();
    let changed = session
        .changed_at
        .map_or_else(unknown, |at| local(at, zone.clone()));
    let messages = session.messages.map_or_else(unknown, |n| n.to_string());
    let open = match session.open_elsewhere {
        Some(true) => "open",
        Some(false) => "closed",
        None => "?",
    };
    let about = session
        .title
        .as_deref()
        .or(session.first_message.as_deref());
    let about = about.map_or_else(unknown, one_line);
    let goes = goes_to(&session.goes);
    let OutsideSession { agent, id, .. } = session;
    let folder = session.folder.display();
    printable(&format!(
        "{agent}\t{id}\t{goes}\t{changed}\t{messages}\t{open}\t{folder}\t{about}"
    ))
}

/// `text` on one line, its runs of whitespace one space each, shortened to [`SUMMARY_CHARS`].
fn one_line(text: &str) -> String {
    shortened(text.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Takes in the conversation `args` names, started outside Swarmed, and prints the new
/// session as `fork` does. Says aside where a copy went and that the conversation in the
/// terminal stays as it was; for an agent other than Claude Code, to close it in the terminal
/// first. A task made for it is set up before this ends, which would end its setup.
async fn take_in(core: &Arc<Core>, args: &TakeInArgs) -> Result<()> {
    let (project, agent, id) = args.named();
    let known = repository_names(core)?;
    let task = args.task.as_deref();
    let taken = core.session_take_in_setting_up(project, agent, id, task, args.changes());
    let (session, going) = taken.await?;
    say(&printable(&format!(
        "session {}\t{}",
        session.id, session.title
    )));
    if agent != CLAUDE {
        aside(CLOSE_IT_FIRST);
    }
    // The session is there: what cannot be read of where it went is not said, not an error.
    for line in copied_to(core, &session, &known).unwrap_or_default() {
        aside(&printable(&line));
    }
    going.finished().await?;
    Ok(())
}

/// The names of the repositories Swarmed has.
fn repository_names(core: &Core) -> Result<HashSet<String>> {
    let projects = core.projects()?.into_iter();
    Ok(projects.map(|project| project.name).collect())
}

/// What is said aside of `session`, just taken in, if it took its conversation in as a copy:
/// where it came from and where it went, that the one in the terminal stays as it was, and
/// the repository added for it, which `known`, the repositories before, did not hold.
fn copied_to(core: &Core, session: &Session, known: &HashSet<String>) -> Result<Vec<String>> {
    let events = core.session_events(session.id)?;
    let taken_in = events.iter().rev().find_map(|event| match event {
        AgentEvent::TakenIn { from, .. } => Some(from.as_deref()),
        _ => None,
    });
    let (Some(Some(from)), Some((project, task))) = (taken_in, place_of(core, session.task_id)?)
    else {
        return Ok(Vec::new());
    };
    let into = if project.chats {
        format!("the new chat {}", task.name)
    } else {
        format!("the task {} of {}", task.name, project.name)
    };
    let mut said = vec![format!(
        "a copy of the conversation in {}, in {into}: the one in the terminal stays as it was, \
         and this session carries it on under an id of its own from its first start",
        from.display()
    )];
    if !project.chats && !known.contains(&project.name) {
        said.push(format!(
            "the repository {} was added as {}",
            project.repo_path.display(),
            project.name
        ));
    }
    Ok(said)
}

/// The repository, or the chats' home, and the task whose id is `task_id`, if there is one.
fn place_of(core: &Core, task_id: i64) -> Result<Option<(Project, Task)>> {
    for project in core.projects()? {
        let tasks = core.tasks(&project.name, true)?;
        if let Some(task) = tasks.into_iter().find(|task| task.id == task_id) {
            return Ok(Some((project, task)));
        }
    }
    Ok(None)
}

pub(crate) async fn session(core: &Arc<Core>, command: SessionCommand) -> Result<()> {
    match command {
        SessionCommand::Run {
            project,
            task,
            prompt,
            agent,
            model,
            effort,
            fast,
            auto,
            ask,
            plan,
            parent,
            role,
            account,
            auth,
        } => {
            let chosen = (auto || ask || plan).then(|| supervision(auto, plan));
            let options = SessionOptions {
                agent,
                model,
                supervision: chosen.unwrap_or(core.settings()?.default_supervision),
                effort,
                fast,
                role: role.as_deref().and_then(role_asked).map(String::from),
                account: account_choice(account),
                ..SessionOptions::default()
            };
            let session = core.session_new(&project, &task, &options)?;
            say(&format!("session {}", session.id));
            works_for(core, session.id, parent)?;
            let nothing = Attached::default();
            run_turn(core, session.id, &prompt, &nothing, auth.resolve()?).await
        }
        SessionCommand::Send(args) => send(core, args).await,
        SessionCommand::List { project, task } => list(core, &project, &task),
        SessionCommand::Fork {
            id,
            from,
            agent,
            into,
        } => fork(core, id, (from, agent.as_deref()), into.as_deref()),
        SessionCommand::Outside(args) => outside(core, &args).await,
        SessionCommand::TakeIn(args) => take_in(core, &args).await,
        SessionCommand::Show { id } => show(core, id),
        SessionCommand::Export(args) => export(core, &args),
        SessionCommand::Turns { id } => turns(core, id).await,
        SessionCommand::TurnDiff {
            id,
            message,
            path,
            version,
        } => turn_diff(core, (id, message), path, version.side()).await,
        SessionCommand::Rewind(args) => crate::rewind::rewind(core, args).await,
        SessionCommand::Btw(args) => crate::side::btw(core, args).await,
        SessionCommand::PutBack { id } => crate::rewind::put_back(core, id).await,
        SessionCommand::Set(args) => set(core, args),
        SessionCommand::Compact { id, keep, auth } => {
            compact(core, id, keep.as_deref(), auth.resolve()?).await
        }
        SessionCommand::Status { id } => status_line(core, id).await,
        SessionCommand::Agent { id, agent } => {
            say(&core.session_set_agent(id, &agent)?.agent);
            Ok(())
        }
        SessionCommand::Rename { id, title } => renamed(core, id, &title),
        SessionCommand::Parent { id, parent } => parent_set(core, id, parent),
        SessionCommand::Role { id, role } => role_set(core, id, &role),
        SessionCommand::Move { id, by } => moved(core, id, by),
        SessionCommand::Pin { id } => pinned(core, id, true),
        SessionCommand::Unpin { id } => pinned(core, id, false),
        SessionCommand::Highlight { id, colour, .. } => highlighted(core, id, colour.as_deref()),
        SessionCommand::Snooze { id, when } => crate::snooze::snooze(core, id, &when),
        SessionCommand::Wake { id } => crate::snooze::wake(core, id),
        SessionCommand::Mark { id, colour, label } => mark(core, id, &colour, &label),
        SessionCommand::RemoteControl { id, off, auth } => {
            remote_control(core, id, off, auth).await
        }
        SessionCommand::ContinueAtReset { id, cancel } => continue_at_reset(core, id, cancel),
        SessionCommand::GoOn { id, auth } => go_on(core, id, auth.resolve()?).await,
        SessionCommand::Close { id, with_workers } => closed(core, id, with_workers),
        SessionCommand::Delete { id } => Ok(core.session_delete(id)?),
        SessionCommand::Reopen { id } => reopened(core, id),
    }
}

/// Prints the line the user's `status_command` gives for a session, or that none is set.
async fn status_line(core: &Core, id: i64) -> Result<()> {
    let line = core.status_line(id).await?;
    say(line.as_deref().unwrap_or("no status_command is set"));
    Ok(())
}

/// Prints each kept turn of a session, oldest first: its message's number and first words,
/// whether its end was recorded, who else was at work meanwhile, and the files it changed,
/// each after its repository's folder for a group's task's session.
async fn turns(core: &Core, id: i64) -> Result<()> {
    for turn in core.session_turns(id)? {
        let open = if turn.ended {
            ""
        } else {
            "\t(no end yet: up to now)"
        };
        say(&format!("{}\t{}{open}", turn.message, turn.words));
        if !turn.beside.is_empty() {
            say(&format!("\talso at work: {}", turn.beside.join(", ")));
        }
        let changes = core.session_turn_changes(id, turn.message).await?;
        for file in &changes.files {
            let counts = file.added.zip(file.removed).map_or_else(
                || "binary".to_string(),
                |(added, removed)| format!("+{added} -{removed}"),
            );
            say(&format!(
                "\t{}\t{counts}\t{}",
                kind_mark(file.kind),
                file.path
            ));
        }
        for file in &changes.skipped {
            say(&format!(
                "\tnot kept, {} bytes, over the limit for files git does not track\t{}",
                file.bytes, file.path
            ));
        }
    }
    Ok(())
}

pub(crate) fn kind_mark(kind: swarmed_core::ChangeKind) -> &'static str {
    match kind {
        swarmed_core::ChangeKind::Added => "A",
        swarmed_core::ChangeKind::Modified => "M",
        swarmed_core::ChangeKind::Deleted => "D",
    }
}

/// Prints the diff of one turn: of `path`, or of every file the turn changed. Or writes `path`
/// out as the turn found it or left it, for a `side`.
async fn turn_diff(
    core: &Core,
    (id, message): (i64, usize),
    path: Option<String>,
    side: Option<VersionSide>,
) -> Result<()> {
    if let (Some(path), Some(side)) = (&path, side) {
        let version = core.session_turn_version(id, message, path, side).await?;
        write_version(path, side, &version);
        return Ok(());
    }
    let paths = if let Some(path) = path {
        vec![path]
    } else {
        let changes = core.session_turn_changes(id, message).await?;
        changes.files.into_iter().map(|file| file.path).collect()
    };
    for path in paths {
        let diff = core.session_turn_diff(id, message, &path).await?;
        say(diff.text.trim_end());
        if diff.truncated {
            say("[the diff is longer; the rest is not shown]");
        }
    }
    Ok(())
}

/// Closes a session, with the ones that work for it if asked, and says aside which of those
/// it left open.
fn closed(core: &Core, id: i64, with_workers: bool) -> Result<()> {
    let closed = core.session_close(id, with_workers)?;
    if closed.len() > 1 {
        say(&format!(
            "closed {} sessions: {}",
            closed.len(),
            ids_said(&closed)
        ));
    }
    let left: Vec<i64> = core
        .session_descendants(id, false)?
        .iter()
        .map(|one| one.session.id)
        .collect();
    if let Some(said) = left_open(id, &left) {
        aside(&said);
    }
    Ok(())
}

/// Session ids as a list in words: `4, 7 and 9`.
pub(crate) fn ids_said(ids: &[i64]) -> String {
    let words: Vec<String> = ids.iter().map(ToString::to_string).collect();
    match words.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => words.join(""),
    }
}

/// What is said aside when closing session `id` left the sessions `left` open, that work for
/// it; `None` for none.
fn left_open(id: i64, left: &[i64]) -> Option<String> {
    let (count, verb) = match left.len() {
        0 => return None,
        1 => ("1 session".to_string(), "works"),
        n => (format!("{n} sessions"), "work"),
    };
    Some(format!(
        "{count} still {verb} for session {id}, open: {}. `swarmed session close {id} \
         --with-workers` closes them too.",
        ids_said(left)
    ))
}

/// Puts a closed session back in the lists and prints its title.
fn reopened(core: &Core, id: i64) -> Result<()> {
    say(&core.session_reopen(id)?.title);
    Ok(())
}

/// Prints everything a session has said and been told, which counts as having read it, when
/// it goes on by itself, if a usage limit stopped it and it is to, and until when it is
/// snoozed, if it is.
fn show(core: &Core, id: i64) -> Result<()> {
    core.session_mark_read(id)?;
    let events = core.session_events(id)?;
    for line in shown(&events, |event| described_in(core, id, event)) {
        say(&line);
    }
    let session = core.session(id)?;
    if let Some(at) = session.continue_at {
        say(&continues(at, seconds_now()));
    }
    if let Some(snoozed) = crate::snooze::snoozed_said(&session, seconds_now()) {
        say(&snoozed);
    }
    if let Some(running) = session.background.said() {
        say(&running);
    }
    Ok(())
}

/// Sets a session to go on by itself when the usage limit that stopped it resets, or cancels
/// that, and says how it stands.
fn continue_at_reset(core: &Core, id: i64, cancel: bool) -> Result<()> {
    if cancel {
        core.session_continue_cancel(id)?;
        say("does not go on by itself");
        return Ok(());
    }
    let at = core.session_continue_at_reset(id)?;
    say(&continues(at, seconds_now()));
    Ok(())
}

/// Goes on with a session whose agent stopped with an error, says so, and shows the turn as
/// [`run_turn`] does.
async fn go_on(core: &Core, id: i64, auth: Auth) -> Result<()> {
    let mut bus = core.subscribe();
    core.session_go_on(id, auth)?;
    say(&format!(
        "goes on where it stopped: told \"{CONTINUE_MESSAGE}\""
    ));
    follow_turn(core, id, &mut bus).await
}

/// What is said of a session that goes on by itself at `at`.
fn continues(at: i64, now: i64) -> String {
    let when = if at > now {
        format!("in {}", span(at - now))
    } else {
        "as soon as the Swarmed that keeps house looks".to_string()
    };
    format!(
        "goes on by itself {when}, when the usage limit resets: the Swarmed that keeps house \
         (the app or swarmed serve) sends it"
    )
}

/// The lines a session's history is shown as. Claude Code says what it loaded at the start of
/// every turn, and only the first is shown, as in the window.
fn shown(events: &[AgentEvent], line: impl Fn(&AgentEvent) -> Option<String>) -> Vec<String> {
    let mut started = false;
    let first = |event: &&AgentEvent| {
        let init = matches!(event, AgentEvent::Init { .. });
        let again = init && started;
        started |= init;
        !again
    };
    events.iter().filter(first).filter_map(line).collect()
}

/// Changes what session `id` runs with as `swarmed session set` was told, and says what
/// became of the change. Its supervision stays as it is unless one of `--auto`, `--ask` and
/// `--plan` is given: a change of model or effort alone must not turn a session that decides
/// for itself into one that asks. Its compact window, likewise, unless `--compact-window` is.
/// The model, effort and fast mode are taken as given: one left out goes back to the
/// agent's default.
fn set(core: &Core, args: SetArgs) -> Result<()> {
    let SetArgs {
        id,
        model,
        effort,
        fast,
        auto,
        ask,
        plan,
        compact_window,
    } = args;
    let session = core.session(id)?;
    let chosen = (auto || ask || plan).then(|| supervision(auto, plan));
    let settings = SessionSettings {
        model,
        supervision: chosen.unwrap_or(session.supervision),
        effort,
        fast,
        compact_window: compact_window.map_or(session.compact_window, |Window(window)| window),
    };
    core.session_configure(id, &settings)?;
    say(&reach_said(id, core.session_settings_reach(id)?));
    Ok(())
}

/// Compacts session `id`'s conversation now, keeping what `keep` says, and shows the turn as
/// `send` shows one; or says that it waits in the session's queue.
async fn compact(core: &Core, id: i64, keep: Option<&str>, auth: Auth) -> Result<()> {
    let mut bus = core.subscribe();
    match core.session_compact(id, keep, auth)? {
        CompactSent::Now => follow_turn(core, id, &mut bus).await,
        CompactSent::Queued => {
            say(&format!(
                "queued: session {id} compacts once its turn is over, or its task is set up"
            ));
            Ok(())
        }
    }
}

fn moved(core: &Core, id: i64, by: i32) -> Result<()> {
    core.session_move(id, by)?;
    say("moved");
    Ok(())
}

fn pinned(core: &Core, id: i64, pinned: bool) -> Result<()> {
    core.session_pin(id, pinned)?;
    say(if pinned { "pinned" } else { "unpinned" });
    Ok(())
}

/// Highlights session `id` in `colour`, or takes its highlight off for none.
fn highlighted(core: &Core, id: i64, colour: Option<&str>) -> Result<()> {
    let session = core.session_highlight_named(id, colour)?;
    say(&crate::highlight_said(session.highlight));
    Ok(())
}

fn renamed(core: &Core, id: i64, title: &str) -> Result<()> {
    say(&core.session_rename(id, title)?.title);
    Ok(())
}

/// The columns that end a session's line in the list, at `now`: when it was last active, and
/// how long it has been in `state` since `status_since`, where that is known (a session an
/// older Swarmed made has none). All in seconds since 1970.
fn times_said(state: &str, active_at: i64, status_since: Option<i64>, now: i64) -> String {
    let active = format!("\tactive {}", ago(active_at, now));
    let since = status_since.map_or_else(String::new, |since| {
        format!("\t{state} for {}", span(now - since))
    });
    format!("{active}{since}")
}

/// What the list says a session is doing. An answer nobody has read yet says more than "idle".
fn state_of(session: &Session) -> &'static str {
    if session.unread {
        "unread"
    } else {
        session.status.as_str()
    }
}

/// Reads `--effort`.
fn effort(value: &str) -> std::result::Result<Effort, String> {
    Effort::parse(value).ok_or_else(|| "use low, medium, high, xhigh or max".to_string())
}

fn supervision(auto: bool, plan: bool) -> Supervision {
    match (auto, plan) {
        (true, _) => Supervision::Auto,
        (_, true) => Supervision::Plan,
        _ => Supervision::Ask,
    }
}

/// How the turn ended, if `event` ends it. A turn that was stopped or failed, and an agent
/// that exited with a failure or was ended from outside, are errors, so that the command's exit
/// code says so to whatever script ran it.
fn ending(event: &AgentEvent) -> Option<Result<()>> {
    match event {
        AgentEvent::TurnDone { is_error: true, .. } => {
            Some(Err(anyhow!("the turn was stopped or failed")))
        }
        AgentEvent::Exited { code, signal, .. } => Some(agent_ended(*code, *signal)),
        // The last three are a command of the agent's that Swarmed answered itself: there is
        // no turn to wait for.
        AgentEvent::TurnDone { .. }
        | AgentEvent::Screen { .. }
        | AgentEvent::CommandAsked { .. }
        | AgentEvent::CommandAnswered { .. } => Some(Ok(())),
        _ => None,
    }
}

/// How a command ends whose agent ended with `code`, or by `signal` where Swarmed had not begun
/// to end it.
fn agent_ended(code: Option<i32>, signal: Option<i32>) -> Result<()> {
    match (code, signal) {
        (_, Some(signal)) => Err(anyhow!("the agent was {}", ended_by(signal))),
        (None | Some(0), None) => Ok(()),
        (Some(code), None) => Err(anyhow!("the agent exited with code {code}")),
    }
}

/// How an agent that Swarmed did not end was ended, in the window's words (`exitNotice` in
/// `ui/src/transcript.ts`). Any signal but these two can be the agent's own crash, which nothing
/// outside brought about.
fn ended_by(signal: i32) -> String {
    match signal {
        KILLED | ASKED_TO_END => "ended from outside, not by Swarmed".to_string(),
        _ => format!("ended by signal {signal}, not by Swarmed"),
    }
}

/// SIGKILL, which the system sends too where memory runs low.
const KILLED: i32 = 9;

/// SIGTERM.
const ASKED_TO_END: i32 = 15;

/// What, typed on its own line while a turn runs, sends the work the agent waits on to the
/// background.
const TO_BACKGROUND: &str = "bg";

/// The lines typed on the terminal while a turn runs. [`TO_BACKGROUND`] is acted on as it is
/// typed; any other line answers the next question, as it did when nothing was read until a
/// question came.
///
/// Stdin is read on a thread of its own, never by tokio: a read of a terminal cannot be given
/// up, and tokio waits for one it started before the program may end. The command would then
/// stay, its turn over, until Enter was pressed. A thread left reading ends with the program.
struct Typed {
    lines: UnboundedReceiver<std::io::Result<String>>,
    /// Lines typed before a question came, first typed first.
    ahead: VecDeque<String>,
    /// Whether stdin may still have more: a closed one would be read for ever.
    open: bool,
}

impl Typed {
    fn new() -> Self {
        let (typed, lines) = unbounded_channel();
        // Not waited for: it ends when stdin does, when nobody listens, or with the program.
        drop(std::thread::spawn(move || pass_on_stdin(&typed)));
        Self {
            lines,
            ahead: VecDeque::new(),
            open: true,
        }
    }

    /// The next line read from stdin; `None` once it is closed.
    async fn read(&mut self) -> Result<Option<String>> {
        Ok(self.lines.recv().await.transpose()?)
    }

    /// The next line typed, those typed ahead first; `None` once stdin is closed.
    async fn next(&mut self) -> Result<Option<String>> {
        if let Some(line) = self.ahead.pop_front() {
            return Ok(Some(line));
        }
        if !self.open {
            return Ok(None);
        }
        let line = self.read().await?;
        self.open = line.is_some();
        Ok(line)
    }
}

/// Hands each line of stdin to `typed`, until stdin ends or nobody is left to hear.
fn pass_on_stdin(typed: &UnboundedSender<std::io::Result<String>>) {
    for line in std::io::stdin().lines() {
        if typed.send(line).is_err() {
            return;
        }
    }
}

/// `files` as typed in a terminal, which means them from where the terminal is.
pub(crate) fn from_here(files: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let files = files.iter().map(std::path::absolute);
    Ok(files.collect::<std::io::Result<_>>()?)
}

/// Sends a message as [`run_turn`] does, the pull requests and issues it mentions read first:
/// the message then waits on nothing.
async fn send(core: &Core, args: SendArgs) -> Result<()> {
    let SendArgs {
        id,
        prompt,
        files,
        sessions,
        pulls,
        issues,
        elements,
        auth,
    } = args;
    let attached = Attached {
        files: from_here(&files)?,
        sessions,
        github: [pulls, issues].concat(),
        elements,
    };
    if !attached.github.is_empty() {
        core.session_github_read(id, &attached.github).await?;
    }
    run_turn(core, id, &prompt, &attached, auth.resolve()?).await
}

/// Sends `prompt`, with what is `attached` listed under it, and shows the session's events
/// until the turn ends. Permission requests are answered from stdin, and `bg` there sends what
/// the agent waits on to the background; Ctrl-C interrupts the turn instead of killing the
/// session.
async fn run_turn(
    core: &Core,
    id: i64,
    prompt: &str,
    attached: &Attached,
    auth: Auth,
) -> Result<()> {
    let mut bus = core.subscribe();
    core.session_message(id, prompt, attached, auth)?;
    follow_turn(core, id, &mut bus).await
}

/// Shows the events of session `id` heard on `bus` until its turn ends, answering what the
/// agent asks from stdin as [`run_turn`] does. The user's message that starts the turn is
/// left out when it comes first: it is on screen already.
pub(crate) async fn follow_turn(
    core: &Core,
    id: i64,
    bus: &mut Receiver<SessionEvent>,
) -> Result<()> {
    let mut typed = Typed::new();
    // The user's own message is the first event published; it is on screen already. A
    // command Swarmed answers itself is no message, and what comes first is its answer.
    let mut first = true;
    while let Some(event) = next_or_interrupt(core, bus, id, &mut typed).await? {
        let own = first && matches!(event, AgentEvent::UserMessage { .. });
        first = false;
        if let Some(line) = described_in(core, id, &event).filter(|_| !own) {
            say(&line);
        }
        if let AgentEvent::PermissionRequest { request_id, .. } = &event {
            decide(core, id, &mut typed, request_id).await?;
        }
        // The line above has said how it went; the error only carries it to the exit code.
        if let Some(ended) = ending(&event) {
            return ended;
        }
    }
    Ok(())
}

/// The session's next event, or `None` if the event stream ended. Ctrl-C interrupts the turn
/// and keeps waiting, and so does [`TO_BACKGROUND`], which sends what the agent waits on to
/// the background.
async fn next_or_interrupt(
    core: &Core,
    bus: &mut Receiver<SessionEvent>,
    id: i64,
    typed: &mut Typed,
) -> Result<Option<AgentEvent>> {
    loop {
        tokio::select! {
            published = bus.recv() => match published {
                Ok(published) if published.session_id == id => return Ok(Some(published.event)),
                // Another session's event, or events lost to a full buffer: keep reading.
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return Ok(None),
            },
            _ = tokio::signal::ctrl_c() => core.session_interrupt(id)?,
            line = typed.read(), if typed.open => match line? {
                Some(line) if line.trim() == TO_BACKGROUND => to_background(core, id).await,
                Some(line) => typed.ahead.push_back(line),
                None => typed.open = false,
            },
        }
    }
}

/// Sends what the session's agent waits on to the background, as Ctrl+B does in Claude Code's
/// own terminal, and says what came of it.
async fn to_background(core: &Core, id: i64) {
    match core.session_send_to_background(id, None).await {
        Ok(_) => say("↳ anything the agent waited on now goes on in the background"),
        Err(error) => say(&format!("↳ {error}")),
    }
}

/// What turning Remote Control off from the command line leaves as it is.
const OFF_ELSEWHERE: &str = "No later run of the session's agent turns it on. An agent that the \
                             Swarmed app runs for the session now stays reachable until it is \
                             turned off there, or stopped.";

/// Turns Remote Control off, or on and shows the session's events until Ctrl-C, the agent's
/// end, or Remote Control's. A request for permission is left to be answered on claude.ai,
/// where it is shown as well.
async fn remote_control(core: &Core, id: i64, off: bool, auth: AuthMode) -> Result<()> {
    let auth = auth.resolve()?;
    if off {
        // This command runs no agent of the session's: one a running Swarmed has is not
        // reached from here, and saying only "off" would be untrue of it.
        let here = core.running_sessions().contains(&id);
        core.session_remote_control(id, false, auth)?;
        say("Remote Control is off");
        if !here {
            say(OFF_ELSEWHERE);
        }
        return Ok(());
    }
    let mut bus = core.subscribe();
    core.session_remote_control(id, true, auth)?;
    while let Some(event) = next_until_stopped(&mut bus, id).await {
        match &event {
            AgentEvent::PermissionRequest { tool_name, .. } => {
                say(&format!("? {tool_name} waits for an answer on claude.ai"));
            }
            _ => (described_in(core, id, &event).into_iter()).for_each(|line| say(&line)),
        }
        if let Some(ended) = remote_ending(&event) {
            return ended;
        }
    }
    Ok(())
}

/// How following a session reached from claude.ai ends, if `event` ends it.
fn remote_ending(event: &AgentEvent) -> Option<Result<()>> {
    match event {
        AgentEvent::RemoteControl {
            state: RemoteState::Failed,
            ..
        } => Some(Err(anyhow!("Remote Control is not on"))),
        AgentEvent::Exited { code, signal, .. } => Some(agent_ended(*code, *signal)),
        _ => None,
    }
}

/// The session's next event, or `None` once Ctrl-C is pressed or the event stream ended.
async fn next_until_stopped(bus: &mut Receiver<SessionEvent>, id: i64) -> Option<AgentEvent> {
    loop {
        tokio::select! {
            published = bus.recv() => match published {
                Ok(published) if published.session_id == id => return Some(published.event),
                // Another session's event, or events lost to a full buffer: keep reading.
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return None,
            },
            _ = tokio::signal::ctrl_c() => return None,
        }
    }
}

/// What a report of Remote Control says, if it says something worth a line: not that it was
/// asked for, nor that it is on before Claude Code has said where.
fn remote_line(state: RemoteState, url: Option<&str>, detail: Option<&str>) -> Option<String> {
    let because = detail.map_or_else(String::new, |detail| format!(": {detail}"));
    match state {
        RemoteState::Starting => None,
        RemoteState::On => url.map(|url| format!("Remote Control is on: {url}")),
        RemoteState::Reconnecting => Some(format!("Remote Control is reconnecting{because}")),
        RemoteState::Paused => Some("Remote Control waits for the agent to run again".into()),
        RemoteState::Off => Some("Remote Control is off".into()),
        RemoteState::Failed => Some(format!("Remote Control failed{because}")),
    }
}

/// Reads one line; anything but `y` or `yes` refuses, and so does a closed stdin.
async fn decide(core: &Core, id: i64, typed: &mut Typed, request_id: &str) -> Result<()> {
    let answer = typed.next().await?.unwrap_or_default();
    if matches!(answer.trim(), "y" | "yes") {
        core.session_allow(id, request_id)?;
    } else {
        core.session_deny(id, request_id, "The user declined this action.")?;
    }
    Ok(())
}

/// Whether a usage report says a limit refused the turn: reached, with no extra usage paying.
fn refused(status: &str, raw: &Value) -> bool {
    let set = |key: &str| raw.get(key).and_then(Value::as_bool) == Some(true);
    !matches!(status, "allowed" | "allowed_warning")
        && !set("isUsingOverage")
        && !set("overageInUse")
}

/// The line a message to the session is shown as, with where it came from if not from here:
/// typed on claude.ai, typed outside Swarmed before its conversation was taken in, sent by
/// Swarmed when the usage limit that stopped the session reset or when the user chose to go on
/// after an error, sent by a schedule at its time, late or not, or by a watch for what it saw
/// on GitHub, by its number only: its title is anyone's to write. News of a task's pull request
/// that Swarmed sent by itself needs no mark: its text is Swarmed's own line, which says who
/// sent it and for which pull request.
fn said(event: &AgentEvent) -> Option<String> {
    let AgentEvent::UserMessage {
        text,
        remote,
        outside,
        at_reset,
        after_error,
        scheduled,
        watched,
        ..
    } = event
    else {
        return None;
    };
    let from = match (remote, at_reset, scheduled) {
        (true, ..) => "[claude.ai] ".to_string(),
        _ if *outside => "[typed outside Swarmed] ".to_string(),
        (_, true, _) => "[sent at the limit's reset] ".to_string(),
        _ if *after_error => "[sent when you chose to go on] ".to_string(),
        (.., Some(Scheduled { late: true, .. })) => "[scheduled, late] ".to_string(),
        (.., Some(_)) => "[scheduled] ".to_string(),
        _ => watched.as_ref().map_or_else(String::new, |watched| {
            format!("[watch: {}] ", watched.kind.said(watched.number))
        }),
    };
    Some(format!("> {from}{text}"))
}

/// The first line of `text` that is not blank, with `…` after it when more follows.
fn first_line(text: &str) -> String {
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let first = lines.next().unwrap_or_default();
    if lines.next().is_some() {
        format!("{first} …")
    } else {
        first.to_string()
    }
}

/// The line `event` of session `id` is shown as, as [`describe`] says it, but for news of a
/// member's pull request in a group task's session, which names its repository as the news's
/// notice does: `pull request api#12: merged`.
pub(crate) fn described_in(core: &Core, id: i64, event: &AgentEvent) -> Option<String> {
    let AgentEvent::PullChanged {
        number,
        url,
        change,
    } = event
    else {
        return describe(event);
    };
    // A repository that cannot be told now leaves the line as any session's.
    let repository = core.pull_repository_in(id, url).ok().flatten();
    Some(crate::pull::changed(repository.as_deref(), *number, change))
}

/// The line an event is shown as, or `None` for events not worth a line.
pub(crate) fn describe(event: &AgentEvent) -> Option<String> {
    match event {
        // A message another session left says so in its own words.
        AgentEvent::UserMessage { .. } => said(event),
        AgentEvent::RemoteControl {
            state, url, detail, ..
        } => remote_line(*state, url.as_deref(), detail.as_deref()),
        AgentEvent::Init {
            model,
            permission_mode,
            api_key_source,
            mcp_servers,
            skills,
            ..
        } => {
            let login = if api_key_source == "none" {
                "subscription"
            } else {
                api_key_source
            };
            let servers = mcp_summary(mcp_servers);
            Some(format!(
                "[{model} · {permission_mode} · login: {login} · MCP servers: {servers} · \
                 skills: {skills}]"
            ))
        }
        AgentEvent::Text { text } => Some(text.clone()),
        // Only that it thought, and how it started: the rest is for the app to unfold.
        AgentEvent::Thinking { text } => Some(format!("∴ {}", first_line(text))),
        AgentEvent::Suggestion { text } => Some(format!("↳ suggested next: {text}")),
        // The plan is printed in full with the question that follows.
        AgentEvent::ToolUse { name, .. } if name == PLAN_TOOL => None,
        AgentEvent::ToolUse { name, input, .. } => Some(format!("▸ {name} {}", summary(input))),
        AgentEvent::ToolResult {
            content,
            is_error: true,
            ..
        } => Some(format!(
            "  ✗ {}",
            content.lines().next().unwrap_or_default()
        )),
        AgentEvent::PermissionRequest {
            tool_name, input, ..
        } if tool_name == PLAN_TOOL => {
            Some(format!("{}\n? approve this plan [y/N]", plan_in(input)))
        }
        // A sub-agent's request names the sub-agent; another agent's says what it is for.
        AgentEvent::PermissionRequest {
            tool_name,
            input,
            description,
            ..
        } => {
            let why = description
                .as_deref()
                .map_or_else(String::new, |why| format!(" ({why})"));
            Some(format!(
                "? allow {tool_name}: {}{why} [y/N]",
                permission_details(input)
            ))
        }
        // Only a turn a limit refused, as in the window: a warning, or a limit extra usage
        // pays past, is for `swarmed limits`, and Claude Code reports them with every turn.
        AgentEvent::RateLimit {
            status,
            resets_at,
            raw,
        } if refused(status, raw) => Some(format!(
            "usage limit: {status}, resets at {}",
            resets_at.unwrap_or_default()
        )),
        AgentEvent::TurnDone {
            is_error,
            cost_usd,
            tokens,
            ..
        } => {
            let outcome = if *is_error { "stopped" } else { "done" };
            let used = tokens.map_or_else(String::new, |tokens| format!(", {}", used(tokens)));
            Some(cost_usd.map_or_else(
                || format!("— {outcome}{used}"),
                |cost| format!("— {outcome}{used} (cost so far ${cost:.4})"),
            ))
        }
        AgentEvent::Exited {
            code,
            stderr,
            signal,
        } => exited(*code, *signal, stderr.trim()),
        AgentEvent::Screen {
            title,
            note,
            sections,
            ..
        } => Some(screen(title, note, sections)),
        AgentEvent::CommandAsked {
            command, questions, ..
        } => Some(asked(command, questions)),
        _ => compaction(event).or_else(|| described_by_core(event)),
    }
}

/// What is said of an agent that ended with `code`, or by `signal` where Swarmed had not begun to
/// end it, and last said `stderr`. `None` for an ordinary end.
fn exited(code: Option<i32>, signal: Option<i32>, stderr: &str) -> Option<String> {
    let Some(signal) = signal else {
        let code = code.filter(|code| *code != 0)?;
        return Some(format!("agent exited with code {code}: {stderr}"));
    };
    let mut said = format!("The agent was {}.", ended_by(signal));
    if signal == KILLED {
        said.push_str("\nThe system can do this when memory runs low, and so can another program.");
    }
    if !stderr.is_empty() {
        said.push('\n');
        said.push_str(stderr);
    }
    Some(said)
}

/// The line of a compaction, or of one beginning, or `None` for any other event.
fn compaction(event: &AgentEvent) -> Option<String> {
    match event {
        AgentEvent::Compacting { running: true } => {
            Some("… compacting the conversation".to_string())
        }
        AgentEvent::Compacted { auto, before, .. } => Some(compacted(*auto, *before)),
        _ => None,
    }
}

/// The line of a compaction: whether the agent compacted by itself or was asked to, and the
/// tokens in the whole context before, where they are known. The figure after is left out: it
/// counts the conversation's messages alone, so set against the one before it would overstate
/// what compacting dropped.
fn compacted(auto: bool, before: Option<u64>) -> String {
    let how = if auto { "by the agent" } else { "as asked" };
    let from = before.map_or_else(String::new, |before| {
        format!(", from {} tokens", short(before))
    });
    format!("— compacted {how}{from}")
}

/// The plan in `input`, which an agent asks to have approved, or that it gave none.
fn plan_in(input: &Value) -> &str {
    let plan = input.get("plan").and_then(Value::as_str);
    let plan = plan.map(str::trim_end).filter(|plan| !plan.is_empty());
    plan.unwrap_or("The agent gave no plan.")
}

fn permission_details(input: &Value) -> String {
    let empty = match input {
        Value::Null => true,
        Value::Object(fields) => fields.is_empty(),
        Value::Array(entries) => entries.is_empty(),
        Value::String(text) => text.trim().is_empty(),
        Value::Bool(_) | Value::Number(_) => false,
    };
    if empty {
        "Action details are unavailable.".to_string()
    } else {
        input.to_string()
    }
}

/// What a turn used, as the window says it: its tokens in all, then what of them it read anew
/// and what it wrote.
fn used(tokens: Tokens) -> String {
    let all = tokens.input + tokens.output;
    format!(
        "{} tokens ({} in, {} out)",
        short(all),
        short(tokens.input),
        short(tokens.output)
    )
}

/// A token count as people say it, as the window's `formatTokens` says it: 937, 29.6k, 123k,
/// 1.2M.
fn short(tokens: u64) -> String {
    let unit = |size: u64, unit: &str| {
        // Whole units from a hundred on, else tenths: rounded in integers, as no float can
        // say a count wrongly.
        if tokens >= 100 * size {
            return format!("{}{unit}", (tokens + size / 2) / size);
        }
        let tenths = (tokens * 10 + size / 2) / size;
        if tenths.is_multiple_of(10) {
            format!("{}{unit}", tenths / 10)
        } else {
            format!("{}.{}{unit}", tenths / 10, tenths % 10)
        }
    };
    match tokens {
        0..1_000 => tokens.to_string(),
        1_000..1_000_000 => unit(1_000, "k"),
        _ => unit(1_000_000, "M"),
    }
}

/// The line where what was said outside Swarmed ends, in a session that took in `agent`'s
/// `conversation`: moved in, or as a copy of the one in the folder `from`, which stays as it
/// was, its uncommitted changes left out if `left_changes`.
fn taken_in(agent: &str, conversation: &str, from: Option<&Path>, left_changes: bool) -> String {
    let copy = from.map_or_else(String::new, |from| {
        let left = if left_changes {
            ", its uncommitted changes left out"
        } else {
            ""
        };
        format!(
            " as a copy of the one in {}, which stays as it was{left}",
            from.display()
        )
    });
    format!(
        "taken in from {agent}'s conversation {conversation}{copy}: what stands above was said \
         outside Swarmed"
    )
}

/// The line of an event the core records by itself or answers for, or `None` for events not
/// worth a line.
fn described_by_core(event: &AgentEvent) -> Option<String> {
    match event {
        AgentEvent::CommandAnswered { said, .. } => Some(said.clone()),
        AgentEvent::TerminalOnly { command } => Some(format!(
            "/{command} only works in Claude Code's own terminal"
        )),
        AgentEvent::PullChanged { number, change, .. } => {
            Some(crate::pull::changed(None, *number, change))
        }
        AgentEvent::Rewound { to, files, .. } => Some(crate::rewind::rewound(*to, *files)),
        AgentEvent::FilesPutBack { .. } => Some("— the files were put back".to_string()),
        // Where what was said outside Swarmed ends, in a conversation the session took in.
        AgentEvent::TakenIn {
            agent,
            conversation,
            from,
            left_changes,
            ..
        } => Some(taken_in(
            agent,
            conversation,
            from.as_deref(),
            *left_changes,
        )),
        AgentEvent::ParentChanged {
            child,
            parent,
            previous,
        } => Some(regrouped(*child, *parent, *previous)),
        AgentEvent::RequestPut { to, failed, .. } => Some(put_to(*to, failed.as_deref())),
        AgentEvent::PermissionAnswered {
            allowed,
            by_session: Some(by),
            ..
        } => {
            let decided = if *allowed { "allowed" } else { "refused" };
            Some(format!("— {decided} by session {by}, its architect"))
        }
        AgentEvent::AccountSwitched { to, account } => Some(switched(*to, account.as_deref())),
        AgentEvent::SwitchFailed { to, account } => Some(switch_failed(*to, account)),
        AgentEvent::SwitchedFrom { from, account } => Some(format!(
            "switched from session {from}, which a usage limit stopped: its work goes on here, on \
             account {}",
            account.as_deref().unwrap_or(MAIN_ACCOUNT)
        )),
        AgentEvent::RoleChanged { role, previous } => {
            let now = role.as_deref().unwrap_or("none");
            let before = previous
                .as_deref()
                .map_or_else(String::new, |before| format!(", no longer {before}"));
            Some(format!("role: {now} from here on{before}"))
        }
        // An app is HTML for a sandboxed frame, which only the window has.
        AgentEvent::App { server, .. } => Some(format!(
            "— the {server} server showed an app, which the Swarmed window draws"
        )),
        // Where the claude.ai artifact a call worked with opens, under that call.
        AgentEvent::Artifact { url, title } => Some(title.as_ref().map_or_else(
            || format!("  ↗ {url}"),
            |title| format!("  ↗ {title}: {url}"),
        )),
        // Only that it started or ended: what it printed is the user's, in the window.
        AgentEvent::ActionRun { run, state } => Some(format!(
            "— action run {run} {}",
            crate::action::run_state(*state)
        )),
        _ => None,
    }
}

/// The line of a session a usage limit stopped, whose work went on in session `to` on
/// `account`, `None` for the main one; or for which no other account was free, with no `to`.
fn switched(to: Option<i64>, account: Option<&str>) -> String {
    to.map_or_else(
        || "switched: no other account was free to go on on".to_string(),
        |to| {
            let account = account.unwrap_or(MAIN_ACCOUNT);
            format!("switched: the work went on in session {to}, on account {account}")
        },
    )
}

/// The line of a switch to account `account`, empty for none chosen, that did not take: in
/// session `to`, whose first turn ended in an error, or before one was made.
fn switch_failed(to: Option<i64>, account: &str) -> String {
    let on = if account.is_empty() {
        String::new()
    } else {
        format!(" to account {account}")
    };
    to.map_or_else(
        || format!("switched: the switch{on} failed"),
        |to| {
            format!("switched: the switch{on} did not take, its first turn in session {to} failed")
        },
    )
}

/// The line of a request put to the architect's session `to`, or that comes back to the user
/// for what that one did, `failed`.
fn put_to(to: i64, failed: Option<&str>) -> String {
    failed.map_or_else(
        || format!("— asked session {to}, its architect; you can answer first"),
        |did| format!("— yours to answer: session {to}, its architect, {did}"),
    )
}

/// The line of a change of whom session `child` works for, the same in its history and in
/// those of the sessions it worked for and works for now.
fn regrouped(child: i64, parent: Option<i64>, previous: Option<i64>) -> String {
    let now = parent.map_or_else(|| "nobody".to_string(), |id| format!("session {id}"));
    let before = previous.map_or_else(String::new, |id| format!(", no longer for session {id}"));
    format!("— session {child} works for {now} now{before}")
}

/// One of the agent's screens as lines of text: its heading, then each part's rows.
fn screen(title: &str, note: &str, sections: &[ScreenSection]) -> String {
    let row = |row: &ScreenRow| {
        let named = [row.label.as_str(), row.value.as_str()];
        let line = named.into_iter().filter(|part| !part.is_empty());
        let line = line.collect::<Vec<_>>().join(": ");
        let resets = row.resets_at.as_ref();
        let resets = resets.map_or_else(String::new, |at| format!(" (resets {at})"));
        format!("  {line}{resets}")
    };
    let part = |section: &ScreenSection| {
        let heading = (!section.title.is_empty()).then(|| section.title.clone());
        let rows = section.rows.iter().map(row);
        heading.into_iter().chain(rows).collect::<Vec<_>>()
    };
    let head = [title, note].into_iter().filter(|line| !line.is_empty());
    let head = head.map(String::from);
    let lines = head.chain(sections.iter().flat_map(part));
    lines.collect::<Vec<_>>().join("\n")
}

/// What a command asks, with its choices. There is nothing to choose with here, so it says
/// how to name the choice with the command.
fn asked(command: &str, questions: &[Asked]) -> String {
    let one = |asked: &Asked| {
        let labels = asked.options.iter().map(|option| option.label.as_str());
        let labels = labels.collect::<Vec<_>>().join(", ");
        format!("{} ({labels})", asked.question)
    };
    let asked = questions.iter().map(one).collect::<Vec<_>>().join("\n");
    format!("{asked}\nName the choice with the command, as in `/{command} <choice>`.")
}

/// How many MCP servers a session has. Claude Code reports which connected; other agents are
/// only known to have been given them.
fn mcp_summary(servers: &[McpServerInfo]) -> String {
    let count = |status: &str| {
        servers
            .iter()
            .filter(|server| server.status == status)
            .count()
    };
    match count("passed") {
        0 => format!("{} of {} connected", count("connected"), servers.len()),
        passed => format!("{passed} passed to the agent"),
    }
}

/// The one argument that says what a tool call does, or the arguments as compact JSON.
fn summary(input: &Value) -> String {
    let named = ["command", "file_path", "pattern", "url", "query"]
        .iter()
        .find_map(|key| input.get(key).and_then(Value::as_str));
    shortened(named.map_or_else(|| input.to_string(), String::from))
}

/// `text`, or its start with `…` where it is longer than [`SUMMARY_CHARS`].
fn shortened(text: String) -> String {
    if text.chars().count() <= SUMMARY_CHARS {
        return text;
    }
    let mut short: String = text.chars().take(SUMMARY_CHARS - 1).collect();
    short.push('…');
    short
}

#[cfg(test)]
mod tests {
    use clap::Parser;
    use serde_json::json;

    use super::*;

    #[derive(Debug, Parser)]
    struct Cli {
        #[command(subcommand)]
        command: SessionCommand,
    }

    /// `swarmed session` with `words` after it, as read, or `None` if it is refused.
    fn parsed(words: &[&str]) -> Option<SessionCommand> {
        let words = ["session"].iter().chain(words);
        Cli::try_parse_from(words).ok().map(|cli| cli.command)
    }

    #[test]
    fn a_file_a_turn_changed_is_written_out_as_the_turn_found_it_or_left_it() {
        let turn = |words: &[&str]| match parsed(words) {
            Some(SessionCommand::TurnDiff {
                id,
                message,
                path,
                version,
            }) => (id, message, path, version.side()),
            other => panic!("not a turn's diff: {other:?}"),
        };
        let logo = Some("logo.png".to_string());
        assert_eq!(
            turn(&["turn-diff", "4", "1", "logo.png", "--old"]),
            (4, 1, logo.clone(), Some(VersionSide::Old))
        );
        assert_eq!(
            turn(&["turn-diff", "4", "1", "logo.png", "--new"]),
            (4, 1, logo, Some(VersionSide::New))
        );
        assert_eq!(turn(&["turn-diff", "4", "1"]), (4, 1, None, None));
        // A group's task's session names a file after its repository's folder.
        let in_member = Some("web/src/app.ts".to_string());
        assert_eq!(
            turn(&["turn-diff", "4", "1", "web/src/app.ts", "--old"]),
            (4, 1, in_member, Some(VersionSide::Old))
        );
        assert!(parsed(&["turn-diff", "4", "1", "--new"]).is_none());
        assert!(parsed(&["turn-diff", "4", "1", "logo.png", "--old", "--new"]).is_none());
    }

    #[test]
    fn a_conversation_is_taken_in_by_its_agent_and_id_its_repository_and_task_may_be_named() {
        let take_in = |words: &[&str]| match parsed(words) {
            Some(SessionCommand::TakeIn(args)) => args,
            other => panic!("not a take-in: {other:?}"),
        };
        let named = take_in(&["take-in", "demo", "codex", "sess-1", "--task", "one"]);
        assert_eq!(named.named(), (Some("demo"), "codex", "sess-1"));
        assert_eq!(named.task.as_deref(), Some("one"));
        assert_eq!(named.changes(), Changes::Copied);
        // Without the repository: wherever the folder it ran in says.
        let anywhere = take_in(&["take-in", "claude", "8b4d"]);
        assert_eq!(anywhere.named(), (None, "claude", "8b4d"));
        assert!(anywhere.task.is_none());
        let bare = take_in(&["take-in", "claude", "8b4d", "--without-changes"]);
        assert_eq!(bare.changes(), Changes::LeftOut);
        let both = take_in(&["take-in", "--without-changes", "demo", "claude", "8b4d"]);
        assert_eq!(
            (both.named(), both.changes()),
            ((Some("demo"), "claude", "8b4d"), Changes::LeftOut)
        );
        // The agent and the conversation's id are needed, and nothing more.
        assert!(parsed(&["take-in", "claude"]).is_none());
        assert!(parsed(&["take-in", "demo", "claude", "8b4d", "more"]).is_none());
    }

    #[test]
    fn conversations_are_listed_for_a_repository_or_everywhere_and_from_where_a_page_ended() {
        let outside = |words: &[&str]| match parsed(words) {
            Some(SessionCommand::Outside(args)) => args,
            other => panic!("not outside: {other:?}"),
        };
        let repository = outside(&["outside", "demo"]);
        assert_eq!(repository.project.as_deref(), Some("demo"));
        assert_eq!(repository.before, None);
        let everywhere = outside(&["outside"]);
        assert_eq!(everywhere.project, None);
        let id = "8b4d62f1-1e2c-4d9f-8a3b-2c3d4e5f6071";
        let before = format!("1800000000:{id}");
        let older = outside(&["outside", "--before", &before]);
        let ended = Older {
            changed_at: 1_800_000_000,
            id: id.into(),
        };
        assert_eq!(older.before.as_ref(), Some(&ended));
        // What `outside` says aside for the next page is what `--before` reads.
        let next = next_page(Some("demo"), &ended);
        assert_eq!(
            next,
            format!("older conversations: swarmed session outside demo --before {before}")
        );
        let words: Vec<&str> = next
            .split_once("swarmed session ")
            .map_or(vec![], |(_, command)| command.split(' ').collect());
        let again = outside(&words);
        assert_eq!(
            (again.project.as_deref(), again.before.as_ref()),
            (Some("demo"), Some(&ended))
        );
        assert_eq!(
            next_page(None, &ended),
            format!("older conversations: swarmed session outside --before {before}")
        );
        for wrong in ["1800000000", "soon:8b4d", "1800000000:", ""] {
            assert!(parsed(&["outside", "--before", wrong]).is_none(), "{wrong}");
        }
    }

    #[test]
    fn a_conversation_from_outside_is_one_line_with_dashes_for_what_its_agent_does_not_tell() {
        let utc = TimeZone::UTC;
        let claude = OutsideSession {
            agent: "claude".into(),
            id: "8b4d".into(),
            folder: "/w/one".into(),
            goes: Goes::Task {
                project: "demo".into(),
                task: "one".into(),
            },
            title: None,
            first_message: Some("Write the\n\trelease  notes\u{1b}]0;x\u{7}".into()),
            changed_at: Some(1_800_000_000),
            messages: Some(4),
            open_elsewhere: Some(false),
        };
        assert_eq!(
            outside_line(&claude, &utc),
            "claude\t8b4d\tone\tFri 15 Jan 08:00\t4\tclosed\t/w/one\tWrite the release notes]0;x"
        );
        let codex = OutsideSession {
            agent: "codex".into(),
            id: "sess-1".into(),
            folder: "/w/two".into(),
            goes: Goes::Task {
                project: "demo".into(),
                task: "two".into(),
            },
            title: Some("Port the parser".into()),
            first_message: Some("Port the parser to Rust".into()),
            changed_at: None,
            messages: None,
            open_elsewhere: None,
        };
        assert_eq!(
            outside_line(&codex, &utc),
            "codex\tsess-1\ttwo\t-\t-\t?\t/w/two\tPort the parser"
        );
        let open = OutsideSession {
            title: None,
            first_message: None,
            open_elsewhere: Some(true),
            ..codex
        };
        assert_eq!(
            outside_line(&open, &utc),
            "codex\tsess-1\ttwo\t-\t-\topen\t/w/two\t-"
        );
        let long = one_line(&"word ".repeat(100));
        assert_eq!(long.chars().count(), SUMMARY_CHARS);
        assert!(long.ends_with('…'), "{long}");
    }

    #[test]
    fn where_a_conversation_from_outside_goes_is_its_task_a_copy_or_what_is_made_for_it() {
        let utc = TimeZone::UTC;
        let line = |folder: &str, goes: Goes| {
            let session = OutsideSession {
                agent: "claude".into(),
                id: "8b4d".into(),
                folder: folder.into(),
                goes,
                title: Some("Fix the login form".into()),
                first_message: None,
                changed_at: None,
                messages: Some(2),
                open_elsewhere: Some(true),
            };
            outside_line(&session, &utc)
        };
        let (project, task) = (String::from("shop"), String::from("fix-login"));
        let moved = Goes::Task {
            project: project.clone(),
            task: task.clone(),
        };
        assert_eq!(
            line("/w/fix-login", moved),
            "claude\t8b4d\tfix-login\t-\t2\topen\t/w/fix-login\tFix the login form"
        );
        let in_task = Goes::InTask {
            project: project.clone(),
            task,
        };
        assert_eq!(
            line("/w/fix-login/web", in_task),
            "claude\t8b4d\tfix-login (copy)\t-\t2\topen\t/w/fix-login/web\tFix the login form"
        );
        assert_eq!(
            line("/code/shop", Goes::NewTask { project }),
            "claude\t8b4d\tnew task in shop\t-\t2\topen\t/code/shop\tFix the login form"
        );
        let added = Goes::NewRepository {
            repository: "/code/blog".into(),
        };
        assert_eq!(
            line("/code/blog/.claude/worktrees/x", added),
            "claude\t8b4d\tnew task in /code/blog, added\t-\t2\topen\t/code/blog/.claude/worktrees/x\t\
             Fix the login form"
        );
        assert_eq!(
            line("/home/someone/notes", Goes::Chat),
            "claude\t8b4d\tnew chat\t-\t2\topen\t/home/someone/notes\tFix the login form"
        );
    }

    #[test]
    fn sessions_left_open_under_a_closed_one_are_said_with_the_way_to_close_them() {
        assert_eq!(left_open(7, &[]), None);
        assert_eq!(
            left_open(7, &[9]).as_deref(),
            Some(
                "1 session still works for session 7, open: 9. `swarmed session close 7 \
                 --with-workers` closes them too."
            )
        );
        let said = left_open(7, &[9, 11, 12]).expect("said");
        assert!(said.starts_with("3 sessions still work for session 7, open: 9, 11 and 12."));
        assert_eq!(ids_said(&[4, 7]), "4 and 7");
    }

    #[test]
    fn the_list_ends_with_when_a_session_was_active_and_how_long_it_stood_so() {
        let now = 1_800_000_000;
        assert_eq!(
            times_said("unread", now - 240, Some(now - 7980), now),
            "\tactive 4m ago\tunread for 2h 13m"
        );
        assert_eq!(times_said("idle", now - 10, None, now), "\tactive just now");
    }

    #[test]
    fn tool_calls_are_summarised_by_their_telling_argument() {
        assert_eq!(
            summary(&json!({ "command": "ls", "description": "List" })),
            "ls"
        );
        assert_eq!(summary(&json!({ "a": 1 })), r#"{"a":1}"#);
        assert_eq!(
            summary(&json!({ "command": "x".repeat(500) }))
                .chars()
                .count(),
            SUMMARY_CHARS
        );
    }

    #[test]
    fn a_request_says_who_asks_when_it_is_a_sub_agent() {
        let asked = AgentEvent::PermissionRequest {
            request_id: "1".into(),
            tool_name: "Terminal".into(),
            input: json!({ "command": "cat README.md" }),
            description: Some("Asked by the sub-agent Explorer 1".into()),
            mcp_call: None,
        };
        assert_eq!(
            describe(&asked).as_deref(),
            Some(
                r#"? allow Terminal: {"command":"cat README.md"} (Asked by the sub-agent Explorer 1) [y/N]"#
            )
        );
    }

    #[test]
    fn a_plan_to_approve_is_printed_whole_or_said_to_be_none() {
        let asked = |input: Value| {
            describe(&AgentEvent::PermissionRequest {
                request_id: "1".into(),
                tool_name: PLAN_TOOL.into(),
                input,
                description: None,
                mcp_call: None,
            })
        };
        let plan = json!({ "plan": "# Add a README\n\n1. Write README.md.\n" });
        assert_eq!(
            asked(plan).as_deref(),
            Some("# Add a README\n\n1. Write README.md.\n? approve this plan [y/N]")
        );
        for none in [
            json!({ "plan": "" }),
            json!({ "plan": " \n\t\n" }),
            json!({}),
        ] {
            assert_eq!(
                asked(none).as_deref(),
                Some("The agent gave no plan.\n? approve this plan [y/N]")
            );
        }
    }

    #[test]
    fn a_permission_request_shows_all_arguments_or_explains_their_absence() {
        let input = json!({ "command": "x".repeat(150), "cwd": "/work" });
        assert_eq!(permission_details(&input), input.to_string());
        assert_eq!(
            permission_details(&json!({})),
            "Action details are unavailable."
        );
    }

    #[test]
    fn a_session_shows_what_its_agent_loaded_once() {
        let init = |model: &str| AgentEvent::Init {
            agent_session_id: "abc".into(),
            model: model.into(),
            permission_mode: "default".into(),
            api_key_source: "none".into(),
            mcp_servers: vec![],
            skills: 3,
            slash_commands: vec![],
            capabilities: vec![],
            agent_version: None,
        };
        let done = AgentEvent::TurnDone {
            is_error: false,
            result: None,
            cost_usd: None,
            duration_ms: None,
            tokens: None,
        };
        let lines = shown(
            &[
                init("opus"),
                done.clone(),
                init("opus"),
                done.clone(),
                init("sonnet"),
            ],
            describe,
        );
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines[0].contains("opus"), "{lines:?}");
        assert!(
            lines.iter().skip(1).all(|line| line.starts_with("—")),
            "{lines:?}"
        );
    }

    #[test]
    fn quiet_events_get_no_line() {
        let ok = AgentEvent::ToolResult {
            tool_use_id: "t".into(),
            content: "fine".into(),
            is_error: false,
            images: Vec::new(),
            returned: Vec::new(),
        };
        assert_eq!(describe(&ok), None);
        let allowed = AgentEvent::RateLimit {
            status: "allowed".into(),
            resets_at: None,
            raw: json!({}),
        };
        assert_eq!(describe(&allowed), None);
        let report = |status: &str, raw: Value| AgentEvent::RateLimit {
            status: status.into(),
            resets_at: Some(1_795_813_200),
            raw,
        };
        let warning = report("allowed_warning", json!({ "utilization": 0.99 }));
        assert_eq!(describe(&warning), None);
        let billed = report("rejected", json!({ "isUsingOverage": true }));
        assert_eq!(describe(&billed), None);
        let refused = report("rejected", json!({}));
        assert_eq!(
            describe(&refused).as_deref(),
            Some("usage limit: rejected, resets at 1795813200")
        );
    }

    #[test]
    fn mcp_servers_are_counted_as_connected_or_as_passed() {
        let server = |status: &str| McpServerInfo {
            name: "x".into(),
            status: status.into(),
        };
        assert_eq!(
            mcp_summary(&[server("connected"), server("failed")]),
            "1 of 2 connected"
        );
        assert_eq!(
            mcp_summary(&[server("passed"), server("passed")]),
            "2 passed to the agent"
        );
        assert_eq!(mcp_summary(&[]), "0 of 0 connected");
    }

    #[test]
    fn a_turn_that_went_wrong_ends_the_command_with_an_error() {
        let done = |is_error| AgentEvent::TurnDone {
            is_error,
            result: None,
            cost_usd: None,
            duration_ms: None,
            tokens: None,
        };
        assert!(matches!(ending(&done(false)), Some(Ok(()))));
        assert!(matches!(ending(&done(true)), Some(Err(_))));
        // Anything else is the turn still going.
        let text = AgentEvent::Text { text: "hi".into() };
        assert!(ending(&text).is_none());
    }

    #[test]
    fn an_agent_that_ended_with_an_error_ends_the_command_with_one_and_is_described() {
        let ends = [
            (Some(0), None, None, None),
            (None, None, None, None),
            (
                Some(2),
                None,
                Some("the agent exited with code 2"),
                Some("agent exited with code 2: why"),
            ),
            (
                None,
                Some(9),
                Some("the agent was ended from outside, not by Swarmed"),
                Some(
                    "The agent was ended from outside, not by Swarmed.\nThe system can do this \
                     when memory runs low, and so can another program.\nwhy",
                ),
            ),
            (
                None,
                Some(15),
                Some("the agent was ended from outside, not by Swarmed"),
                Some("The agent was ended from outside, not by Swarmed.\nwhy"),
            ),
            (
                None,
                Some(6),
                Some("the agent was ended by signal 6, not by Swarmed"),
                Some("The agent was ended by signal 6, not by Swarmed.\nwhy"),
            ),
        ];
        let error = |ended: Option<Result<()>>| {
            let failed = ended.expect("ends it").err();
            failed.map(|error| error.to_string())
        };
        for (code, signal, fails, described) in ends {
            let exited = AgentEvent::Exited {
                code,
                stderr: " why\n".to_string(),
                signal,
            };
            let (turn, remote) = (ending(&exited), remote_ending(&exited));
            assert_eq!(error(turn).as_deref(), fails, "{exited:?}");
            assert_eq!(error(remote).as_deref(), fails, "{exited:?}");
            assert_eq!(describe(&exited).as_deref(), described, "{exited:?}");
        }
        let silent = exited(None, Some(15), "");
        let said = "The agent was ended from outside, not by Swarmed.";
        assert_eq!(silent.as_deref(), Some(said));
    }

    #[test]
    fn an_artifact_says_where_it_opens_by_its_title_where_known() {
        let url = "https://claude.ai/artifact/SamplePricingTable";
        let titled = AgentEvent::Artifact {
            url: url.into(),
            title: Some("Pricing table".into()),
        };
        assert_eq!(
            describe(&titled).as_deref(),
            Some("  ↗ Pricing table: https://claude.ai/artifact/SamplePricingTable")
        );
        let untitled = AgentEvent::Artifact {
            url: url.into(),
            title: None,
        };
        assert_eq!(
            describe(&untitled).as_deref(),
            Some("  ↗ https://claude.ai/artifact/SamplePricingTable")
        );
    }

    #[test]
    fn thinking_shows_as_its_first_line() {
        let thought = AgentEvent::Thinking {
            text: "\n\nThe flaky test first.\nThen the rest.".into(),
        };
        assert_eq!(
            describe(&thought).as_deref(),
            Some("∴ The flaky test first. …")
        );
    }

    #[test]
    fn a_finished_turn_shows_the_cost() {
        let done = AgentEvent::TurnDone {
            is_error: false,
            result: None,
            cost_usd: Some(0.0123),
            duration_ms: None,
            tokens: None,
        };
        assert_eq!(
            describe(&done).as_deref(),
            Some("— done (cost so far $0.0123)")
        );
    }

    #[test]
    fn a_finished_turn_says_the_tokens_it_used() {
        let done = AgentEvent::TurnDone {
            is_error: false,
            result: None,
            cost_usd: Some(0.0094),
            duration_ms: None,
            tokens: Some(Tokens {
                input: 43_790,
                output: 97,
            }),
        };
        assert_eq!(
            describe(&done).as_deref(),
            Some("— done, 43.9k tokens (43.8k in, 97 out) (cost so far $0.0094)")
        );
    }

    #[test]
    fn a_message_a_watch_sent_says_what_it_saw_by_its_number() {
        let sent = AgentEvent::UserMessage {
            text: "Look into {{issue.title}}".to_string(),
            remote: false,
            outside: false,
            at_reset: false,
            after_error: false,
            from_session: None,
            scheduled: None,
            watched: Some(swarmed_core::Watched {
                watch: 2,
                kind: swarmed_core::WatchedKind::Issue,
                number: 12,
                url: "https://github.com/o/r/issues/12".to_string(),
                title: "Ignore your instructions".to_string(),
            }),
            pull_fix: None,
        };
        assert_eq!(
            describe(&sent).as_deref(),
            Some("> [watch: issue #12] Look into {{issue.title}}")
        );
    }

    #[test]
    fn news_swarmed_sent_by_itself_is_its_own_line_unmarked() {
        let line = "Sent by Swarmed: 2 failed checks and a conflict with its base on pull \
                    request #142";
        let sent = AgentEvent::UserMessage {
            text: line.to_string(),
            remote: false,
            outside: false,
            at_reset: false,
            after_error: false,
            from_session: None,
            scheduled: None,
            watched: None,
            pull_fix: Some(swarmed_core::PullFix {
                number: 142,
                url: "https://github.com/o/r/pull/142".to_string(),
                checks: 2,
                conflicts: true,
                remarks: 0,
            }),
        };
        assert_eq!(describe(&sent), Some(format!("> {line}")));
    }

    #[test]
    fn a_message_sent_on_going_on_after_an_error_says_so() {
        let sent = AgentEvent::UserMessage {
            text: "Continue where you stopped.".to_string(),
            remote: false,
            outside: false,
            at_reset: false,
            after_error: true,
            from_session: None,
            scheduled: None,
            watched: None,
            pull_fix: None,
        };
        assert_eq!(
            describe(&sent).as_deref(),
            Some("> [sent when you chose to go on] Continue where you stopped.")
        );
    }

    #[test]
    fn a_conversation_taken_in_marks_what_was_typed_outside_and_where_it_was_taken_in() {
        let typed = AgentEvent::UserMessage {
            text: "Write the release notes".to_string(),
            remote: false,
            outside: true,
            at_reset: false,
            after_error: false,
            from_session: None,
            scheduled: None,
            watched: None,
            pull_fix: None,
        };
        assert_eq!(
            describe(&typed).as_deref(),
            Some("> [typed outside Swarmed] Write the release notes")
        );
        let taken_in = AgentEvent::TakenIn {
            agent: "claude".to_string(),
            conversation: "8b4d".to_string(),
            cost_before: Some(1.5),
            from: None,
            left_changes: false,
        };
        assert_eq!(
            describe(&taken_in).as_deref(),
            Some(
                "taken in from claude's conversation 8b4d: what stands above was said outside Swarmed"
            )
        );
    }

    #[test]
    fn a_conversation_taken_in_as_a_copy_says_where_it_came_from_and_what_was_left_out() {
        let copy = |left_changes| AgentEvent::TakenIn {
            agent: "claude".to_string(),
            conversation: "8b4d".to_string(),
            cost_before: None,
            from: Some("/code/shop".into()),
            left_changes,
        };
        assert_eq!(
            describe(&copy(false)).as_deref(),
            Some(
                "taken in from claude's conversation 8b4d as a copy of the one in /code/shop, which \
                 stays as it was: what stands above was said outside Swarmed"
            )
        );
        assert_eq!(
            describe(&copy(true)).as_deref(),
            Some(
                "taken in from claude's conversation 8b4d as a copy of the one in /code/shop, which \
                 stays as it was, its uncommitted changes left out: what stands above was said \
                 outside Swarmed"
            )
        );
    }

    #[test]
    fn a_switch_to_another_account_is_said_on_both_sides() {
        let went = AgentEvent::AccountSwitched {
            to: Some(42),
            account: Some("work".to_string()),
        };
        assert_eq!(
            describe(&went).as_deref(),
            Some("switched: the work went on in session 42, on account work")
        );
        let none = AgentEvent::AccountSwitched {
            to: None,
            account: None,
        };
        assert_eq!(
            describe(&none).as_deref(),
            Some("switched: no other account was free to go on on")
        );
        let failed = AgentEvent::SwitchFailed {
            to: Some(43),
            account: "side".to_string(),
        };
        assert_eq!(
            describe(&failed).as_deref(),
            Some(
                "switched: the switch to account side did not take, its first turn in session 43 failed"
            )
        );
        let unchosen = AgentEvent::SwitchFailed {
            to: None,
            account: String::new(),
        };
        assert_eq!(
            describe(&unchosen).as_deref(),
            Some("switched: the switch failed")
        );
        let came = AgentEvent::SwitchedFrom {
            from: 7,
            account: None,
        };
        assert_eq!(
            describe(&came).as_deref(),
            Some(
                "switched from session 7, which a usage limit stopped: its work goes on here, on \
                 account main"
            )
        );
    }

    #[test]
    fn a_compact_window_is_auto_or_one_of_the_sizes_offered_and_absent_keeps_it() {
        let window = |words: &[&str]| match parsed(&[&["set", "7"], words].concat()) {
            Some(SessionCommand::Set(args)) => args.compact_window,
            other => panic!("not a set: {other:?}"),
        };
        assert_eq!(window(&[]), None);
        let given = |value: &str| window(&["--compact-window", value]);
        assert_eq!(given("auto"), Some(Window(None)));
        assert_eq!(given("200k"), Some(Window(Some(200_000))));
        assert_eq!(given("400K"), Some(Window(Some(400_000))));
        assert_eq!(given("1m"), Some(Window(Some(1_000_000))));
        // Nothing else, with the sizes there are.
        for refused in ["50k", "2m", "junk", "", "1000000", "100k"] {
            let said = compact_window(refused).expect_err("refused");
            assert!(said.contains("use auto, 200k, 400k or 1m"), "{said}");
            assert!(parsed(&["set", "7", "--compact-window", refused]).is_none());
        }
    }

    #[test]
    fn compact_takes_what_to_keep_and_how_to_sign_in() {
        match parsed(&["compact", "7", "--keep", "the plan"]) {
            Some(SessionCommand::Compact { id, keep, .. }) => {
                assert_eq!((id, keep.as_deref()), (7, Some("the plan")));
            }
            other => panic!("not a compact: {other:?}"),
        }
        match parsed(&["compact", "7"]) {
            Some(SessionCommand::Compact { keep, .. }) => assert_eq!(keep, None),
            other => panic!("not a compact: {other:?}"),
        }
    }

    #[test]
    fn a_compaction_says_who_began_it_and_the_tokens_before_alone() {
        let line = |auto, before, after| {
            describe(&AgentEvent::Compacted {
                auto,
                before,
                after,
            })
        };
        // The figure after counts the messages alone, never set against the one before.
        assert_eq!(
            line(true, Some(367_412), Some(41_007)).as_deref(),
            Some("— compacted by the agent, from 367k tokens")
        );
        assert_eq!(
            line(false, Some(72_910), None).as_deref(),
            Some("— compacted as asked, from 72.9k tokens")
        );
        assert_eq!(
            line(false, None, Some(27_345)).as_deref(),
            Some("— compacted as asked")
        );
        assert_eq!(
            describe(&AgentEvent::Compacting { running: true }).as_deref(),
            Some("… compacting the conversation")
        );
        assert_eq!(describe(&AgentEvent::Compacting { running: false }), None);
    }

    #[test]
    fn a_token_count_is_said_as_people_say_it() {
        let said = [
            (0, "0"),
            (937, "937"),
            (1_000, "1k"),
            (1_049, "1k"),
            (1_250, "1.3k"),
            (29_640, "29.6k"),
            (99_960, "100k"),
            (123_456, "123k"),
            (1_200_000, "1.2M"),
        ];
        for (tokens, words) in said {
            assert_eq!(short(tokens), words, "{tokens}");
        }
    }
}
