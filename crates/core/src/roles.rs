//! What a session is for: its role. A role is data (a name, what it is for, the rules its agent
//! keeps to, the supervision it starts in, whether it changes files, which roles it may start
//! and which it starts unless told otherwise), so that roles of the user's own can come later.
//! Four are built in: architect, planner, implementer and reviewer. A session with no role
//! works as the user asks, as every session did before.
//!
//! A planner hands its part's changes to implementers in its own worktree, and work outside its
//! part that needs a branch of its own to a planner in a task of its own (`start_task`), which
//! works for it and reports to it. Never to one beside itself in its own task
//! (`spawn_session`), where the second would plan over the first ([`of_child`]).
//!
//! The user chooses a role when a session starts and can change it while it runs. Each change
//! once something was said is recorded as [`AgentEvent::RoleChanged`], so the transcript shows
//! where the new rules start, and the agent is told with its next message. Every start of the
//! agent has the role in its guidance ([`section`]), with what each of the other roles is for
//! and who works with it.
//!
//! A role that changes no files starts its sessions in a supervision of its own ([`holds`]):
//! the architect and the planner in plan mode, the reviewer in Auto, so that it runs the app,
//! its tests and the task's browser without the user approving each step. A reviewer only
//! reports what it found: the session it works for hands the fixes on, and it starts no
//! sessions of its own, so that it never orchestrates anything unasked. The user's role
//! defaults may set any of the three to plan mode or Auto instead
//! (`RoleDefault::supervision`). Auto counts only on an agent that judges each action in it
//! (`Capabilities::judges_in_auto`), as Claude Code does, whose auto mode has a classifier decide
//! what is safe: on any other the role starts in plan mode, which an agent without one takes as
//! its read-only mode (`acp.rs`), since another agent's Auto edits without asking, or allows
//! everything. In Auto nothing but its rules keeps the role from changing files, and its agent is
//! told so ([`KEPT_IN_AUTO`]).
//!
//! Swarmed's session tools are a role's work, so a session with a role uses them without the
//! user being asked ([`uses_unasked`]), in plan mode too: Claude Code holds every MCP tool that
//! is not read-only at a question there, whatever its allow rules say. The two that start a
//! session are the exception in plan mode, where the user is asked about each start: what it
//! starts changes files, and nothing of a plan was approved yet. So is a message that reopens a
//! closed session (`send_message` with `reopen`), whose agent starts again just as well.
//!
//! Only a call that the agent's backend names for sure ([`McpCall`]) goes unasked, never one that
//! is only shown as one of these. So far that is on Claude Code: on any other agent the user may
//! be asked about each, and the agent is told so.
//!
//! An architect also decides in the user's place for the sessions that work for it, and lands
//! their work, unless the user turned that off (`Settings::architect_decides`): what it is told
//! of it is here ([`DECIDES`]), and how it does is in `deciding.rs`. It does so unasked only in
//! Auto, where it goes on once its own plan was approved, and in Bypass: in any other
//! supervision the user is asked about each decision, in the architect's session.
//!
//! Tried with Claude Code 2.1.332: in plan mode it holds such a tool at a question before it
//! reads the allow rules (`planModeWriteFloor`), and runs it once the permission prompt allows
//! it. Its model calls an MCP tool there only when told it may (`SESSION_TOOLS_TOLD`,
//! `READING_TOOLS_TOLD`), and an edit there is asked about, not refused.

use serde::Serialize;

use crate::Core;
use crate::agent::{AgentEvent, Effort, McpCall, Supervision};
use crate::agent_setup::capabilities;
use crate::deciding::{self, InPlace};
use crate::error::{Error, Result};
use crate::parents::{self, Relations};
use crate::peers::{self, Starting};
use crate::sessions::{Brought, Session};
use crate::settings::Settings;

/// What a session made with a role starts on where nothing else was chosen for it: the role's
/// defaults in the user's settings (`Settings::role_defaults`), the model only where the
/// session's agent offers it, and the supervision the role holds it in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Defaults {
    /// The role's model, if the agent offers it.
    pub(crate) model: Option<String>,
    /// The role's effort.
    pub(crate) effort: Option<Effort>,
    /// The role's model, where the agent does not offer it and it was passed over.
    pub(crate) passed_over: Option<String>,
    /// The supervision the role holds the session in on its agent ([`holds`]); `None` for no
    /// role or one that holds none.
    pub(crate) holds: Option<Supervision>,
}

/// A role a session can have: what its agent is for, and what it keeps to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Role {
    /// Its name, which the session keeps: `architect` and the like.
    pub name: &'static str,
    /// What it is for, in one line.
    pub description: &'static str,
    /// The rules its agent keeps to, in its guidance.
    #[serde(skip)]
    pub instructions: &'static str,
    /// The supervision it starts in, unless the user's role defaults choose another of
    /// `STARTS_IN` for it, and Auto only on an agent that judges each action in it (`holds`);
    /// `None` for what was chosen for the session, and then the role defaults choose none either.
    pub supervision: Option<Supervision>,
    /// The supervision it goes on in once the user approves a plan it presented, for a role
    /// that changes no files and hands its plan on to sessions it starts and follows: asked
    /// about each step, that would be the user's work. `None` to stay in plan mode.
    pub approved_supervision: Option<Supervision>,
    /// Whether its agent changes files.
    pub changes_files: bool,
    /// Whether its agent decides in the user's place what the sessions that work for it ask,
    /// while the user lets it (`Settings::architect_decides`, `deciding.rs`).
    #[serde(skip)]
    pub decides: bool,
    /// The roles of the sessions it may start; none for a role that starts no sessions.
    pub starts: &'static [&'static str],
    /// Of [`Role::starts`], those it starts only in a task of their own (`start_task`), never
    /// in its own task (`spawn_session`), where they would do the work it does itself: a
    /// planner's planner, which beside it would plan over its plan.
    #[serde(skip)]
    pub only_in_a_task: &'static [&'static str],
    /// The role of a session it starts without naming one.
    pub child: Option<&'static str>,
    /// What its agent goes on with once the user approves a plan it presented, for a role that
    /// changes no files: it is told this instead of the usual go-ahead, which would have it
    /// carry the plan out itself. `None` for a role that changes files, which goes on to carry
    /// its plan out.
    #[serde(skip)]
    pub approved: Option<&'static str>,
}

/// The architect: over a whole feature, across tasks.
const ARCHITECT: Role = Role {
    name: "architect",
    description: "shapes a whole feature across tasks: splits it into parts, each one task, one \
                  branch and one pull request, and starts a planner for each",
    instructions: "You decide the shape of the whole: the boundaries between the parts, the data \
model, the interfaces between them, the trade-offs, the order they land in, and which pull \
request stacks on which. Split the work into parts that each can be one task, one branch and one \
pull request. Starting a task for each part is your job, so once the user asked you for the \
work, start them with `start_task` without asking again: each with a planner in it (its `role` \
is `planner` unless you name another), told its part, what is settled about it, and the branch \
it starts from (`from`) when it stacks on another part. Then follow them: answer what they ask, \
check that the parts fit together and land in order, and report to the user. You change no \
files yourself: each part is its planner's to plan and its implementers' to build.",
    supervision: Some(Supervision::Plan),
    approved_supervision: Some(Supervision::Auto),
    changes_files: false,
    decides: true,
    starts: &["planner", "reviewer"],
    only_in_a_task: &[],
    child: Some("planner"),
    approved: Some(
        "Start a task for each part now with `start_task`, each with a planner in it, and follow \
         them as your role says.",
    ),
};

/// The planner: over one part, inside one task.
const PLANNER: Role = Role {
    name: "planner",
    description: "plans one part inside one task, hands every change to implementers in its \
                  worktree, and checks what they report against the plan",
    instructions: "The design of your part is settled: turn it into concrete steps, which files \
change, which tests show it works, and in what order. Hand every change to an implementer with \
`spawn_session` (its `role` is `implementer` unless you name another): they share this worktree, \
so give each a part that does not touch the same files as another's. Check what each reports \
back against the plan, have a reviewer read the whole when it is worth one and hand the fixes it \
reports to implementers, and report to the session you work for, or to the user if you work for \
none. You change no files, run nothing that \
changes anything, and do not implement through sub-agents of your own either: a change you would \
make, an implementer makes. If the design does not hold, say so to whom you report rather than \
change it alone. Work outside your part that needs a branch of its own, such as a separate fix \
or a follow-up that stacks on your pull request, goes into a task of its own with a planner in \
it: start it with `start_task` and `role` `planner`, told its part and the branch it starts from \
(`from`) when it stacks on yours, at once when the user asked for that work, and after asking \
the user when it is only your own idea. That planner works for you and reports to you. A \
finding that is a whole feature is not yours to start: tell whom you report to.",
    supervision: Some(Supervision::Plan),
    approved_supervision: Some(Supervision::Auto),
    changes_files: false,
    decides: false,
    starts: &["implementer", "reviewer", "planner"],
    only_in_a_task: &["planner"],
    child: Some("implementer"),
    approved: Some(
        "Hand each change to an implementer now with `spawn_session`, in parts that do not touch \
         the same files, and check what each reports back against the plan.",
    ),
};

/// The implementer: builds what it was given.
const IMPLEMENTER: Role = Role {
    name: "implementer",
    description: "builds the part it was given and nothing beside it, and reports back when done \
                  or stuck",
    instructions: "Do the part you were given and nothing beside it: a change you find is needed \
elsewhere, you suggest to the session you work for. When you are done, report what you did and \
found to it with `send_message`. When you are stuck, ask it first, and the user only when it \
cannot decide. You start no sessions and no tasks.",
    supervision: None,
    approved_supervision: None,
    changes_files: true,
    decides: false,
    starts: &[],
    only_in_a_task: &[],
    child: None,
    approved: None,
};

/// The reviewer: reads, and changes nothing. It reports what it found, and the session it
/// works for hands the fixes on: it starts no sessions.
const REVIEWER: Role = Role {
    name: "reviewer",
    description: "reads and reviews what it is pointed at, changes nothing itself, and reports \
                  its findings",
    instructions: "Read and review what you were asked to: whether it is correct, whether it does \
what was asked, and whether it reads clearly. You change no files and run nothing that changes \
anything; running the app, its tests and checks is fine, and so is using the task's browser to see \
the change work, to make sure of a finding before you report it. Report your findings to the \
session you work for with `send_message`, or to the user if you work for none: each with where it \
is, why it matters and the fix to make, the most severe first. The session you work for hands the \
fixes on: you start no sessions and no tasks.",
    supervision: Some(Supervision::Auto),
    approved_supervision: None,
    changes_files: false,
    decides: false,
    starts: &[],
    only_in_a_task: &[],
    child: None,
    approved: Some(
        "Report your findings now to the session you work for with `send_message`, or to the \
         user if you work for none.",
    ),
};

/// The roles built in, in the order they are offered.
pub const ROLES: [Role; 4] = [ARCHITECT, PLANNER, IMPLEMENTER, REVIEWER];

/// How an architect and a planner are told apart, as every agent with a role is told and
/// `docs/coding-agents.md` shows it.
pub(crate) const TABLE: &str = "\
| | Architect | Planner |
| --- | --- | --- |
| Works on | the whole feature, across tasks | one part, inside one task |
| Decides | the shape: boundaries, data model, interfaces between parts, trade-offs, which pull request stacks on which | the steps: which files, which tests, in what order |
| Hands work to | planners, each in a task of its own (`start_task`) | implementers in its own worktree (`spawn_session`), and work outside its part to a planner in a task of its own (`start_task`) |
| Checks | that the parts fit together and land in order | that each implementer's report matches the plan |
| Reports to | the user | the architect or planner that started it, or the user |";

/// The role called `name`, if there is one. A name no role here has, such as a newer
/// Swarmed's role, counts as no role wherever rules apply.
#[must_use]
pub(crate) fn find(name: &str) -> Option<&'static Role> {
    ROLES.iter().find(|role| role.name == name)
}

/// The role called `name`, or an error that names the roles there are.
pub(crate) fn known(name: &str) -> Result<&'static Role> {
    find(name).ok_or_else(|| {
        let names: Vec<&str> = ROLES.iter().map(|role| role.name).collect();
        Error::UnknownRole {
            name: name.to_string(),
            known: names.join(", "),
        }
    })
}

/// What every role is for, and how an architect and a planner are told apart.
fn overview() -> String {
    let roles: Vec<String> = ROLES
        .iter()
        .map(|role| format!("- `{}`: {}.", role.name, role.description))
        .collect();
    format!(
        "## The roles\n\nThe user gives a session one of these roles, or none:\n{}\nA session \
         with no role works as the user asks. Start each piece of work with the role it \
         belongs to, and when work belongs to another role than yours, hand it on rather than \
         do it. An architect and a planner are told apart by level:\n\n{TABLE}",
        roles.join("\n")
    )
}

/// What a session with `role` may start, in sentences for its agent: the roles, the one it
/// starts without naming one, and those it starts only in a task of their own.
fn starting(role: &Role) -> String {
    if role.starts.is_empty() {
        return "You start no sessions.".to_string();
    }
    let names: Vec<String> = role.starts.iter().map(|name| format!("`{name}`")).collect();
    let unless = role.child.map_or_else(String::new, |child| {
        format!(", and one you start without naming a role is given `{child}`")
    });
    let apart = role.only_in_a_task.iter().map(|name| {
        format!(
            " You start {} `{name}` only in a task of its own, with `start_task`, never beside \
             you in yours with `spawn_session`, where it would do the work you do.",
            article(name)
        )
    });
    format!(
        "The sessions you start have a role: {}{unless}.{}",
        either(&names),
        apart.collect::<String>()
    )
}

/// `names` as a sentence offers one of them: "`a`, `b` or `c`".
fn either(names: &[impl AsRef<str>]) -> String {
    match names {
        [] => String::new(),
        [one] => one.as_ref().to_string(),
        [rest @ .., last] => {
            let rest: Vec<&str> = rest.iter().map(AsRef::as_ref).collect();
            format!("{} or {}", rest.join(", "), last.as_ref())
        }
    }
}

/// The article `name` takes: "an" architect, "a" planner.
fn article(name: &str) -> &'static str {
    if name.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    }
}

/// `name` with the article it takes at the start of a sentence: "An architect", "A planner".
fn with_article(name: &str) -> String {
    let capital = if article(name) == "an" { "An" } else { "A" };
    format!("{capital} {name}")
}

/// How a role that changes no files is kept to it when it holds its session in plan mode, as
/// its agent is told.
const KEPT_IN_PLAN: &str = "Swarmed keeps you to that: your role starts you in plan mode, or in \
your agent's read-only mode where it has no plan mode, either of which keeps you from changing \
files.";

/// How a role that changes no files is kept to it when it holds its session in Auto, as its
/// agent is told: by its rules alone.
const KEPT_IN_AUTO: &str = "Your role starts you in Auto mode, so that running the app, its \
tests and the task's browser needs no approval of each step; nothing but these rules keeps you \
from changing files there, so keep to them.";

/// What a role that changes no files and starts sessions is told of Swarmed's session tools,
/// whatever mode it is in: that they are its work, in plan mode too.
const SESSION_TOOLS_TOLD: &str = "Swarmed's session tools (`list_sessions`, `read_session`, \
`send_message`, `spawn_session`, `start_task`, `close_session`) change none of your files and are \
your role's work, so they are yours to use, in plan mode too, even where it says to run nothing \
that changes anything. On Claude Code the user is not asked about them, but for one thing: while \
you are in plan mode the user is asked about each session or task you start (`spawn_session`, \
`start_task`), since what you start changes files. On any other agent the user may be asked about \
each. When a plan you present is approved, you are told how to hand it on: an approval is never \
a go-ahead to make its changes yourself.";

/// What a role that changes no files and starts no sessions, as a reviewer, is told of
/// Swarmed's session tools: only those it uses, which are its work in plan mode too.
const READING_TOOLS_TOLD: &str = "Swarmed's session tools for seeing, reading and telling the \
others (`list_sessions`, `read_session`, `send_message`) change none of your files and are your \
role's work, so they are yours to use, in plan mode too, even where it says to run nothing that \
changes anything. On Claude Code the user is not asked about them. On any other agent the user \
may be asked about each. When a plan you present is approved, you are told how to go on: an \
approval is never a go-ahead to change anything yourself.";

/// How a role that changes no files is kept to it, as its agent is told, when its role holds
/// it in `holds`: by plan mode, or by its rules alone in Auto; then which of Swarmed's session
/// tools are its work, those that start sessions only for a role that starts any.
///
/// `holds` is what the role holds the session in under the settings as they are now, not the
/// session's own supervision, which the user or an approved plan may have changed since: a
/// planner in Auto once its plan was approved is still a role that starts in plan mode, and is
/// told so. Its limit: a reviewer started in Auto, whose role default the user then sets to
/// plan mode, is told at its next start that plan mode keeps it from changing files, though
/// it still runs in Auto until the user changes that too.
fn kept(role: &Role, holds: Option<Supervision>) -> String {
    let opening = if holds == Some(Supervision::Auto) {
        KEPT_IN_AUTO
    } else {
        KEPT_IN_PLAN
    };
    let tools = if role.starts.is_empty() {
        READING_TOOLS_TOLD
    } else {
        SESSION_TOOLS_TOLD
    };
    format!("{opening} {tools}")
}

/// What a role that decides in the user's place is told of it, while the user lets it: what
/// reaches it, how it answers, that landing the work is its own too, and what stays the
/// user's.
const DECIDES: &str = "\
You decide in the user's place for every session that works for you, however far down, so that \
the user has only you to talk to. What one of them would ask the user, to approve its plan, to \
allow a step such as a commit, a push or a merge, or to answer a question, is put to you as a \
message with the request's id: read it, hold it against its part and the whole, and answer it \
with `send_message` and its `request` and `decision`. Such a session waits until it has your \
answer, so answer before you end your turn; while you are in plan mode, the user is asked about \
each answer you give. Allow what its part needs. Refuse what does not \
fit, and say what to do instead. Settle questions yourself from what the user asked for and what \
the code shows.

Landing the work is yours too. See to it that each part is committed, pushed and opened as a \
pull request, and merge the pull requests yourself, in the order they land in, each once its \
required checks are green and its review's findings are dealt with. Where the user or the \
repository's own instructions say otherwise about who commits, pushes or merges, keep to that.

Ask the user, in your own session, only what is theirs to decide: a change to what they asked \
for, and what cannot be undone or reaches beyond the work itself, such as a release, a \
deployment or deleting data.";

/// What a role that could decide in the user's place is told where the user keeps that to
/// themselves.
const DECIDES_NOTHING: &str = "The plans, permissions and questions of the sessions that work \
for you are the user's to answer, and so is merging: run nothing that changes anything.";

/// Swarmed's session tools, as its tool server names them. Each is a role's work: seeing and
/// reading the others, telling them, starting them and closing them. What a role may start is
/// checked when it starts one, not here.
const SESSION_TOOLS: [&str; 6] = [
    "list_sessions",
    "read_session",
    "send_message",
    "spawn_session",
    "start_task",
    "close_session",
];

/// The session tools that start a session, which then works by its own supervision and may
/// change files: the user is asked about these while the session that calls them is in plan
/// mode, where nothing it proposed was approved yet.
const STARTING_TOOLS: [&str; 2] = ["spawn_session", "start_task"];

/// The session tool that reopens a closed session when its input asks to
/// ([`peers::reopens`]), which then starts as one of [`STARTING_TOOLS`] would.
const REOPENING_TOOL: &str = "send_message";

/// The session tool that decides a request in the user's place when its input names one
/// ([`deciding::decides`]).
const DECIDING_TOOL: &str = REOPENING_TOOL;

/// Whether `call` is of one of Swarmed's session tools, by an agent that was given Swarmed's tool
/// server as `given`. The server's name has to be exactly that, and the tool's exactly Swarmed's,
/// since a match means that nobody is asked.
fn is_session_tool(call: &McpCall, given: &str) -> bool {
    call.server == given && SESSION_TOOLS.contains(&call.tool.as_str())
}

/// Whether `call`, of a session tool, starts a session: one of [`STARTING_TOOLS`], or a message
/// that reopens one. A reopen of a session that is open already starts nothing, but only the
/// core knows whether it is, so in plan mode the user is asked about that one too.
fn starts_one(call: &McpCall) -> bool {
    STARTING_TOOLS.contains(&call.tool.as_str())
        || (call.tool == REOPENING_TOOL && peers::reopens(&call.arguments))
}

/// How a role works in a session by the user's settings, as its agent is told.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Terms {
    /// The supervision the role holds the session in ([`holds`]).
    pub(crate) holds: Option<Supervision>,
    /// Whether the user lets a role that can decide in their place (`Role::decides`).
    pub(crate) decides: bool,
}

impl Terms {
    /// How `role` works in a session on `agent` by `settings`.
    pub(crate) fn by(settings: &Settings, role: Option<&Role>, agent: &str) -> Self {
        Self {
            holds: holds_by(settings, role, agent),
            decides: settings.architect_decides,
        }
    }
}

/// The rules of `role`, as its agent keeps to them under `terms`: what it is, its own rules,
/// what it decides in the user's place if its role does, how it is kept from changing files if
/// it changes none, and what it may start, then what every role is for.
fn rules(role: &Role, terms: Terms) -> String {
    let opening = format!(
        "Your role in this session is {}. {} {}.",
        role.name,
        with_article(role.name),
        role.description
    );
    let decides = if terms.decides {
        DECIDES
    } else {
        DECIDES_NOTHING
    };
    let kept = (!role.changes_files).then(|| kept(role, terms.holds));
    let parts = [
        Some(opening),
        Some(role.instructions.to_string()),
        role.decides.then(|| decides.to_string()),
        kept,
        Some(starting(role)),
        Some(overview()),
    ];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    parts.join("\n\n")
}

/// What the agent of a session with `role` is told when a plan it presented is approved, in
/// place of the usual go-ahead: who approved it, `by`, for a role that changes no files that it
/// still changes none, the mode it goes on in, and how it hands the plan on. `None` for a role
/// that changes files, which goes on to carry its plan out.
pub(crate) fn approval(role: &Role, by: &str) -> Option<String> {
    let next = role.approved?;
    let mode = if role.approved_supervision.is_some() {
        "You are out of plan mode now, so that starting and following the sessions that carry it \
         out needs no approval of each step; you still change nothing yourself."
    } else {
        "You stay in the mode that keeps you from it."
    };
    Some(format!(
        "{by} approved your plan. Your role, the {}'s, changes no files: this is no go-ahead \
         to change anything yourself. {mode} {next}",
        role.name
    ))
}

/// Whether the agent of a session with `role`, supervised as `supervision`, may make `call`
/// without the user being asked: one of Swarmed's session tools, by the name `given` that the
/// agent was given their server under, for a session with a role, whose work they are. A session
/// with no role is asked about them as before, and so is any session whose agent's backend does
/// not say for sure what the call is (`None`).
///
/// In plan mode the two that start a session are still put to the user, and so is a message
/// that reopens a closed one, which starts its agent again ([`starts_one`]). An architect or a
/// planner leaves plan mode once its plan is approved and starts unasked from then on; until
/// then it could start implementers, which change files, with nothing approved. One the
/// user's role defaults start in Auto starts unasked from the first, as an agent that may be held
/// there judges that call itself; one held in plan mode, by the user's role defaults or its
/// agent, is asked about each start as long as it stays there. A reviewer, which starts in Auto
/// where that counts ([`holds`]), uses the rest unasked and starts none at all: a start it asks
/// for is refused ([`of_child`]), whatever its supervision.
///
/// A message that decides another session's request in the user's place (`deciding.rs`) goes
/// unasked only in Auto and Bypass ([`decides_unasked`]): a session the user watches step by
/// step must not allow others unseen what it is asked about itself.
pub(crate) fn uses_unasked(
    role: Option<&Role>,
    supervision: Supervision,
    given: &str,
    call: Option<&McpCall>,
) -> bool {
    let own = call.filter(|call| role.is_some() && is_session_tool(call, given));
    let Some(call) = own else {
        return false;
    };
    if call.tool == DECIDING_TOOL && deciding::decides(&call.arguments) {
        return decides_unasked(supervision);
    }
    supervision != Supervision::Plan || !starts_one(call)
}

/// Whether an architect supervised as `supervision` decides in the user's place without being
/// asked about each decision. Where it does not, a decision counts only once the user allowed
/// it (`peers/own_calls.rs`).
pub(crate) fn decides_unasked(supervision: Supervision) -> bool {
    matches!(supervision, Supervision::Auto | Supervision::Bypass)
}

/// The supervisions a role that changes no files may be set to start in by the user's role
/// defaults (`RoleDefault::supervision`).
pub(crate) const STARTS_IN: [Supervision; 2] = [Supervision::Plan, Supervision::Auto];

/// Whether `role`'s sessions may be set to start in `supervision` by the user's role defaults:
/// one of [`STARTS_IN`], for a role that holds a supervision of its own.
pub(crate) fn may_start_in(role: &Role, supervision: Supervision) -> bool {
    role.supervision.is_some() && STARTS_IN.contains(&supervision)
}

/// The supervision `role` holds a session on `agent` in, given `chosen`, the one the user's
/// role defaults name for it: none for no role or one that holds none, which ignores the
/// setting; else the one chosen if it is one of [`STARTS_IN`], else the role's own. Auto counts
/// only on an agent that judges each action in it (`Capabilities::judges_in_auto`): on any other
/// it is plan mode, since another agent's Auto edits without asking, or allows everything.
///
/// Asked with a [`Core`] at hand and without one (`role_terms` in `sessions.rs`), which have to
/// get one answer. So it goes by the table of known agents and not by the agents there are
/// (`agent_setup::capabilities`).
pub(crate) fn holds(
    role: Option<&Role>,
    chosen: Option<Supervision>,
    agent: &str,
) -> Option<Supervision> {
    let own = role?.supervision?;
    let held = chosen
        .filter(|chosen| STARTS_IN.contains(chosen))
        .unwrap_or(own);
    let elsewhere = held == Supervision::Auto && !capabilities(agent).judges_in_auto;
    Some(if elsewhere { Supervision::Plan } else { held })
}

/// The supervision `role` holds a session on `agent` in by `settings` ([`holds`]), with the
/// one its role default there chooses.
pub(crate) fn holds_by(
    settings: &Settings,
    role: Option<&Role>,
    agent: &str,
) -> Option<Supervision> {
    let chosen = role
        .and_then(|role| settings.role_defaults.get(role.name))
        .and_then(|chosen| chosen.supervision);
    holds(role, chosen, agent)
}

/// The supervision a session supervised as `now` has once its role holds it in `holds`
/// ([`holds`]), and what to keep as the supervision its role took the place of, given
/// `before`, what an earlier role took the place of if one did: a role that holds a
/// supervision puts the session in it and remembers what it took the place of, the first it
/// did; one that holds none puts that back, and remembers nothing.
pub(crate) fn held(
    holds: Option<Supervision>,
    now: Supervision,
    before: Option<Supervision>,
) -> (Supervision, Option<Supervision>) {
    match holds {
        Some(own) if own == now => (own, before),
        Some(own) => (own, Some(before.unwrap_or(now))),
        None => (before.unwrap_or(now), None),
    }
}

/// The supervision a new session whose role holds it in `holds` starts in when it was asked
/// to start as `asked`, and what to put back when its role is taken off: the one its role
/// holds, if it holds one.
pub(crate) fn starts_in(
    holds: Option<Supervision>,
    asked: Supervision,
) -> (Supervision, Option<Supervision>) {
    held(holds, asked, None)
}

/// What the agent of a session with `role`, which works there under `terms`, is told at its
/// start of its role and of who works with it, which `relations` says where the session can
/// reach the others.
pub(crate) fn instructions(role: &Role, terms: Terms, relations: Option<&Relations>) -> String {
    let heading = format!("# Your role: {}", role.name);
    let team = relations.and_then(parents::sentences);
    let team = team.map(|said| format!("## Who you work with\n\n{said}"));
    let parts = [Some(heading), Some(rules(role, terms)), team];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    parts.join("\n\n")
}

/// What the agent of a session is told at its start of what it is for and who works with it:
/// its role's section with `role`, which works there under `terms`, else who works with it, if
/// anyone does. `relations` only where the session can reach the others.
pub(crate) fn section(
    role: Option<&Role>,
    terms: Terms,
    relations: Option<&Relations>,
) -> Option<String> {
    match role {
        Some(role) => Some(instructions(role, terms, relations)),
        None => relations.and_then(parents::guidance),
    }
}

/// What an agent is told along with its next message when its role changed from `previous` to
/// `now`, which works there under `terms`, since its last: the new role and its rules, and that the
/// old one's no longer apply.
pub(crate) fn note(now: Option<&Role>, terms: Terms, previous: Option<&str>) -> String {
    let before = previous.map_or_else(
        || "Until now you had no role, and worked as the user asked.".to_string(),
        |name| format!("The rules of your role until now, the {name}'s, no longer apply."),
    );
    let after = now.map_or_else(
        || "You have no role now: work as the user asks.".to_string(),
        |role| {
            format!(
                "From this message on, keep to these:\n\n{}",
                rules(role, terms)
            )
        },
    );
    format!("<role>\nThe user changed your role in this session. {before} {after}\n</role>")
}

/// The latest change of role since the last message its agent was sent, by `events`, its
/// history so far, as the role now and the role it had then: the agent is told it with the
/// next message. A change before the first message is not: the agent starts with that role in
/// its guidance. A message that `brought` the model nothing is passed over, but where no other was
/// sent yet, the agent has started for the first of them all the same.
pub(crate) fn changed(
    events: &[AgentEvent],
    brought: &Brought,
) -> Option<(Option<String>, Option<String>)> {
    let message = |event: &AgentEvent| matches!(event, AgentEvent::UserMessage { .. });
    let last = (0..events.len())
        .rfind(|at| message(&events[*at]) && brought.something(*at))
        .or_else(|| events.iter().position(message))?;
    let changes: Vec<(&Option<String>, &Option<String>)> = events[last + 1..]
        .iter()
        .filter_map(|event| match event {
            AgentEvent::RoleChanged { role, previous } => Some((role, previous)),
            _ => None,
        })
        .collect();
    let (_, then) = changes.first()?;
    let (now, _) = changes.last()?;
    (now != then).then(|| ((*now).clone(), (*then).clone()))
}

/// The role of a session `parent` starts as `what` says, asking for `asked`: that one, else
/// what `parent`'s role starts by default. A session with no role may start any role, or none;
/// one with a role only those its role names, and those it starts only in a task of their own
/// (`Role::only_in_a_task`) only so. `None` for no role.
pub(crate) fn of_child(
    parent: &Session,
    asked: Option<&str>,
    what: Starting,
) -> Result<Option<&'static Role>> {
    let own = parent.role.as_deref().and_then(find);
    let child = match asked {
        Some(name) => Some(known(name)?),
        None => own.and_then(|role| role.child).and_then(find),
    };
    let Some(own) = own else {
        return Ok(child);
    };
    let Some(child) = child.filter(|child| own.starts.contains(&child.name)) else {
        let refusal = if own.starts.is_empty() {
            format!("a session whose role is {} starts no sessions", own.name)
        } else {
            format!(
                "a session whose role is {} may start only {}",
                own.name,
                either(own.starts)
            )
        };
        return Err(Error::Peers(refusal));
    };
    let beside = matches!(what, Starting::Session);
    if beside && own.only_in_a_task.contains(&child.name) {
        let name = child.name;
        return Err(Error::Peers(format!(
            "a session whose role is {} starts {} {name} only in a task of its own, with \
             start_task, never beside itself in its own task, where it would do the work it does",
            own.name,
            article(name)
        )));
    }
    Ok(Some(child))
}

impl Core {
    /// Gives session `id` the role called `role`, or with `None` takes its role off, as the
    /// user chooses. Refused for a closed session and for a role there is not.
    ///
    /// Before anything was said in the session, its agent starts with the role in its
    /// guidance, and nothing is recorded. After, the change is recorded as
    /// [`AgentEvent::RoleChanged`], where the transcript shows the new rules start, and the
    /// agent is told along with its next message. Front ends are told to read the tree again.
    ///
    /// A role that changes no files holds the session in the supervision it starts in on the
    /// session's agent, by the user's role defaults (`holds`): plan mode, which an agent
    /// without one takes as its read-only mode (`acp.rs`), or Auto where that counts. Taking it
    /// off puts back the supervision it took the place of, unless the user chose another
    /// meanwhile: their choice wins. Either is recorded as [`AgentEvent::SupervisionChanged`]
    /// and told to a running agent at once.
    pub fn session_set_role(&self, id: i64, role: Option<&str>) -> Result<Session> {
        let session = self.session(id)?;
        if self.store().session_is_closed(id)? {
            return Err(Error::SessionClosed(id));
        }
        let role = role.map(known).transpose()?;
        let name = role.map(|role| role.name);
        if session.role.as_deref() == name {
            return Ok(session);
        }
        self.store().session_set_role(id, name)?;
        let said = self
            .session_events(id)?
            .iter()
            .any(|event| matches!(event, AgentEvent::UserMessage { .. }));
        if said {
            let changed = AgentEvent::RoleChanged {
                role: name.map(String::from),
                previous: session.role.clone(),
            };
            self.live.note(&self.store, id, changed)?;
        }
        self.role_supervision(&session, role)?;
        self.live.publish_apart(AgentEvent::TreeChanged);
        self.session(id)
    }

    /// Puts `session` under the supervision `role`, its role now, holds on the session's agent
    /// by the user's role defaults, or back under the one its earlier role took the place of
    /// ([`held`]).
    pub(crate) fn role_supervision(&self, session: &Session, role: Option<&Role>) -> Result<()> {
        let holds = self.role_holds(role, &session.agent)?;
        let before = self.store().session_supervision_before_role(session.id)?;
        let (supervision, before) = held(holds, session.supervision, before);
        self.store()
            .session_set_supervision_before_role(session.id, before)?;
        if supervision != session.supervision {
            self.supervise(session.id, supervision)?;
        }
        Ok(())
    }

    /// The model and effort the user's settings give `role`'s sessions on `agent` and
    /// `account`, the main account for `None`, and the supervision the role holds them in there
    /// ([`Defaults`]): nothing for no role, and only the role's own supervision for a role with
    /// no defaults. A model the agent does not offer on that account (`models_offered`) is
    /// passed over, and the session starts as if the role had none: on the model of the agent
    /// that started it, or the agent's own default.
    pub(crate) fn role_defaults(
        &self,
        role: Option<&Role>,
        agent: &str,
        account: Option<&str>,
    ) -> Result<Defaults> {
        let Some(role) = role else {
            return Ok(Defaults::default());
        };
        let mut settings = self.settings()?;
        let chosen = settings.role_defaults.remove(role.name).unwrap_or_default();
        let values = self.models_offered(agent, account).values();
        let offered = |model: &String| values.contains(model);
        let (model, passed_over) = match chosen.model {
            Some(model) if !offered(&model) => (None, Some(model)),
            model => (model, None),
        };
        Ok(Defaults {
            model,
            effort: chosen.effort,
            passed_over,
            holds: holds(Some(role), chosen.supervision, agent),
        })
    }

    /// The supervision `role` holds a session on `agent` in, by the user's role defaults
    /// ([`holds`]): `None` for no role or one that holds none.
    pub(crate) fn role_holds(
        &self,
        role: Option<&Role>,
        agent: &str,
    ) -> Result<Option<Supervision>> {
        if role.is_none_or(|role| role.supervision.is_none()) {
            return Ok(None);
        }
        Ok(holds_by(&self.settings()?, role, agent))
    }

    /// What becomes of the plan of session `id` that was approved, by the user or `by` an
    /// architect in their place, if its role changes no files: what its agent is told instead
    /// of the go-ahead, and the supervision it goes on in, if it leaves plan mode to hand the
    /// plan on.
    pub(crate) fn approved_kept(
        &self,
        id: i64,
        by: Option<&InPlace<'_>>,
    ) -> Result<Option<(String, Option<Supervision>)>> {
        let session = self.session(id)?;
        let role = session.role.as_deref().and_then(find);
        let who = by.map_or_else(|| "The user".to_string(), InPlace::named);
        let kept = role.and_then(|role| {
            let told = approval(role, &who)?;
            let told = match by {
                Some(by) => by.with_remark(told),
                None => told,
            };
            Some((told, role.approved_supervision))
        });
        Ok(kept)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::sessions::Turn;
    use crate::toolserver::SERVER_NAME;

    fn message() -> AgentEvent {
        said("go on")
    }

    fn said(text: &str) -> AgentEvent {
        AgentEvent::UserMessage {
            text: text.into(),
            remote: false,
            outside: false,
            at_reset: false,
            after_error: false,
            from_session: None,
            scheduled: None,
            watched: None,
            pull_fix: None,
        }
    }

    fn changed_to(role: Option<&str>, previous: Option<&str>) -> AgentEvent {
        AgentEvent::RoleChanged {
            role: role.map(String::from),
            previous: previous.map(String::from),
        }
    }

    #[test]
    fn every_role_is_found_by_its_name_and_what_it_starts_is_a_role() {
        for role in ROLES {
            assert_eq!(find(role.name), Some(&role));
            let mut named = role.starts.iter().chain(role.child.iter());
            assert!(named.all(|name| find(name).is_some()), "{}'s", role.name);
            let child = role.child.is_none_or(|child| role.starts.contains(&child));
            assert!(child, "{}'s default is one it starts", role.name);
            // What it starts only in a task is one it starts, and never its default, which
            // `spawn_session` without a role would then be refused.
            let apart = role.only_in_a_task;
            let started = apart.iter().all(|name| role.starts.contains(name));
            assert!(started, "{}'s are some it starts", role.name);
            let child = role.child.is_none_or(|child| !apart.contains(&child));
            assert!(child, "{}'s default is not one of them", role.name);
            assert!(!role.description.ends_with('.'), "a sentence is made of it");
        }
        assert!(find("boss").is_none());
        let error = known("boss").expect_err("no such role");
        assert!(
            error
                .to_string()
                .contains("architect, planner, implementer, reviewer")
        );
    }

    /// How `role` works where the user changed no setting.
    fn terms(role: &Role) -> Terms {
        Terms {
            holds: role.supervision,
            decides: true,
        }
    }

    #[test]
    fn a_role_s_section_holds_its_rules_every_role_and_who_works_with_it() {
        let planner = find("planner").expect("built in");
        let alone = instructions(planner, terms(planner), None);
        assert!(alone.starts_with(
            "# Your role: planner\n\nYour role in this session is planner. A planner plans one"
        ));
        assert!(alone.contains(planner.instructions));
        assert!(alone.contains("a role: `implementer`, `reviewer` or `planner`, and one"));
        assert!(alone.contains("without naming a role is given `implementer`."));
        assert!(alone.contains(
            " You start a `planner` only in a task of its own, with `start_task`, never beside \
             you in yours with `spawn_session`, where it would do the work you do."
        ));
        for role in ROLES {
            assert!(alone.contains(&format!("- `{}`: {}.", role.name, role.description)));
        }
        assert!(alone.contains(TABLE));
        assert!(!alone.contains("## Who you work with"));

        let implementer = find("implementer").expect("built in");
        let told = instructions(implementer, Terms::default(), None);
        assert!(told.contains("You start no sessions."));
        assert!(told.contains("An implementer builds the part"));

        let nobody = Relations::default();
        let none = Terms::default();
        assert_eq!(section(None, none, Some(&nobody)), None);
        assert_eq!(section(None, none, None), None);
        assert!(
            !section(Some(planner), terms(planner), Some(&nobody))
                .expect("a role")
                .contains("## Who you work with")
        );
    }

    #[test]
    fn a_change_is_told_once_with_the_next_message() {
        let to_planner = changed_to(Some("planner"), None);
        assert_eq!(
            changed(std::slice::from_ref(&to_planner), &Brought::default()),
            None,
            "before any message"
        );
        assert_eq!(
            changed(&[message(), to_planner.clone()], &Brought::default()),
            Some((Some("planner".into()), None))
        );
        assert_eq!(
            changed(
                &[message(), to_planner.clone(), message()],
                &Brought::default()
            ),
            None
        );
        // Changed twice since: told the latest against what the agent last heard.
        let to_reviewer = changed_to(Some("reviewer"), Some("planner"));
        assert_eq!(
            changed(
                &[message(), to_planner.clone(), to_reviewer],
                &Brought::default()
            ),
            Some((Some("reviewer".into()), None))
        );
        // And back: nothing to tell.
        let back = changed_to(None, Some("planner"));
        assert_eq!(
            changed(&[message(), to_planner, back], &Brought::default()),
            None
        );
    }

    #[test]
    fn a_change_is_still_to_be_told_after_a_command_sent_alone() {
        let command = || said("/compact");
        let told = |events: &[AgentEvent]| {
            let turn = |text: &str| match text {
                "/compact" => Turn::Command,
                _ => Turn::Model,
            };
            changed(events, &Brought::by(events, turn))
        };
        let planner = Some((Some("planner".to_string()), None));
        let change = || changed_to(Some("planner"), None);
        assert_eq!(told(&[message(), change(), command()]), planner);
        assert_eq!(told(&[message(), change(), command(), message()]), None);
        // The agent was started for the command, with the role it had then.
        assert_eq!(told(&[command(), change()]), planner);
        assert_eq!(told(&[command(), change(), command()]), planner);
        assert_eq!(told(&[change(), command()]), None);
    }

    #[test]
    fn the_note_names_the_new_rules_and_drops_the_old() {
        let reviewer = find("reviewer");
        let auto = Terms {
            holds: Some(Supervision::Auto),
            decides: true,
        };
        let said = note(reviewer, auto, Some("implementer"));
        assert!(said.starts_with("<role>\n") && said.ends_with("\n</role>"));
        assert!(said.contains("the implementer's, no longer apply"));
        assert!(said.contains("Your role in this session is reviewer. A reviewer reads"));
        let off = note(None, Terms::default(), Some("planner"));
        assert!(off.contains("the planner's, no longer apply"));
        assert!(off.contains("You have no role now"));
        assert!(note(reviewer, auto, None).contains("Until now you had no role"));
        assert!(
            said.contains(KEPT_IN_AUTO),
            "told what its role holds it in"
        );
    }

    #[test]
    fn a_role_starts_only_what_it_may() {
        let with = |role: Option<&str>| Session {
            role: role.map(String::from),
            ..parents::tests::session(1, "")
        };
        let named =
            |found: Result<Option<&'static Role>>| found.map(|role| role.map(|role| role.name));
        let (beside, apart) = (Starting::Session, Starting::Task);
        assert_eq!(named(of_child(&with(None), None, beside)).ok(), Some(None));
        assert_eq!(
            named(of_child(&with(None), Some("architect"), beside)).ok(),
            Some(Some("architect"))
        );
        let planner = with(Some("planner"));
        for what in [beside, apart] {
            assert_eq!(
                named(of_child(&planner, None, what)).ok(),
                Some(Some("implementer"))
            );
            assert_eq!(
                named(of_child(&planner, Some("reviewer"), what)).ok(),
                Some(Some("reviewer"))
            );
            let refused = of_child(&planner, Some("architect"), what).expect_err("not a planner's");
            assert!(
                refused
                    .to_string()
                    .contains("may start only implementer, reviewer or planner")
            );
        }
        // A planner starts a planner in a task of its own, for work outside its part; never
        // beside itself, where the two would plan over each other.
        assert_eq!(
            named(of_child(&planner, Some("planner"), apart)).ok(),
            Some(Some("planner"))
        );
        let refused = of_child(&planner, Some("planner"), beside).expect_err("one per task");
        assert_eq!(
            refused.to_string(),
            "a session whose role is planner starts a planner only in a task of its own, with \
             start_task, never beside itself in its own task, where it would do the work it does"
        );
        // An architect starts its planners either way.
        let architect = with(Some("architect"));
        for what in [beside, apart] {
            let started = named(of_child(&architect, None, what)).ok();
            assert_eq!(started, Some(Some("planner")));
        }
        // An implementer and a reviewer start none, not even the role a planner starts.
        let starting_none = ["implementer", "reviewer"]
            .into_iter()
            .flat_map(|role| [None, Some("implementer")].map(|asked| (role, asked)));
        for (role, asked) in starting_none {
            let refused = of_child(&with(Some(role)), asked, apart).expect_err("starts none");
            assert!(refused.to_string().contains("starts no sessions"), "{role}");
        }
        assert!(of_child(&planner, Some("boss"), apart).is_err());
    }

    #[test]
    fn a_choice_of_roles_reads_as_a_sentence() {
        let none: [&str; 0] = [];
        assert_eq!(either(&none), "");
        assert_eq!(either(&["planner"]), "planner");
        assert_eq!(either(&["planner", "reviewer"]), "planner or reviewer");
        let three = ["implementer", "reviewer", "planner"];
        assert_eq!(either(&three), "implementer, reviewer or planner");
        assert_eq!((article("architect"), article("planner")), ("an", "a"));
        assert_eq!(with_article("implementer"), "An implementer");
        assert_eq!(with_article("reviewer"), "A reviewer");
    }

    #[test]
    fn a_role_that_changes_no_files_holds_a_supervision_and_is_told_how_it_is_kept() {
        for role in ROLES {
            assert_eq!(
                role.supervision.is_some(),
                !role.changes_files,
                "{}",
                role.name
            );
            assert_eq!(role.approved.is_none(), role.changes_files, "{}", role.name);
            let told = instructions(&role, terms(&role), None);
            let kept = kept(&role, role.supervision);
            assert_eq!(told.contains(&kept), !role.changes_files, "{}", role.name);
            assert_eq!(approval(&role, "The user").is_some(), !role.changes_files);
        }
        let planner = find("planner").expect("built in");
        let approved = approval(planner, "The user").expect("kept");
        assert!(approved.starts_with("The user approved your plan. Your role, the planner's,"));
        assert!(approved.contains("You are out of plan mode now"));
        assert!(approved.ends_with(planner.approved.expect("kept")));
        let plan = Some(Supervision::Plan);
        assert!(note(Some(planner), terms(planner), None).contains(&kept(planner, plan)));
        // A reviewer has no sessions to follow once approved: it stays where it reads, and
        // reports; the session it works for hands the fixes on.
        let reviewing = find("reviewer").expect("built in");
        let reviewer = approval(reviewing, "The user").expect("kept");
        assert!(reviewer.contains("You stay in the mode that keeps you from it."));
        assert!(reviewer.ends_with(
            "Report your findings now to the session you work for with `send_message`, or to the \
             user if you work for none."
        ));
        assert!(
            reviewing
                .instructions
                .contains("why it matters and the fix to make")
        );
        let hands_on = "The session you work for hands the fixes on: you start no sessions";
        assert!(reviewing.instructions.contains(hands_on));
    }

    /// Each role is told how what it holds keeps it from changing files: plan mode, or in Auto
    /// its rules alone, and the session tools as its work either way.
    #[test]
    fn a_role_is_told_how_the_supervision_it_holds_keeps_it_from_changes() {
        let claude = crate::agents::CLAUDE;
        let told = |name: &str, agent: &str| {
            let role = find(name).expect("built in");
            let terms = Terms {
                holds: holds(Some(role), None, agent),
                decides: true,
            };
            instructions(role, terms, None)
        };
        let planning = told("planner", claude);
        assert!(planning.contains(KEPT_IN_PLAN), "{planning}");
        assert!(!planning.contains(KEPT_IN_AUTO), "{planning}");
        let reviewing = told("reviewer", claude);
        assert!(reviewing.contains(KEPT_IN_AUTO), "{reviewing}");
        assert!(!reviewing.contains(KEPT_IN_PLAN), "{reviewing}");
        assert!(reviewing.contains("running the app, its tests and checks is fine"));
        assert!(reviewing.contains("the task's browser to see the change work"));
        for said in [&planning, &reviewing] {
            assert!(said.contains("yours to use, in plan mode too,"));
        }
        // Of the session tools, a reviewer is told only of those it uses: it starts none.
        assert!(reviewing.contains("You start no sessions."));
        assert!(planning.contains(SESSION_TOOLS_TOLD));
        assert!(reviewing.contains(READING_TOOLS_TOLD));
        assert!(!reviewing.contains(SESSION_TOOLS_TOLD));
        // Held in plan mode on another agent, a reviewer is told so.
        assert!(told("reviewer", "codex").contains(KEPT_IN_PLAN));
    }

    /// A role holds its own supervision, or the one the user's role defaults choose of those it
    /// may start in; Auto counts only on Claude Code.
    #[test]
    fn a_role_holds_its_own_supervision_or_the_one_chosen_and_auto_only_on_claude_code() {
        let (ask, auto, bypass, plan) = (
            Supervision::Ask,
            Supervision::Auto,
            Supervision::Bypass,
            Supervision::Plan,
        );
        let (claude, codex) = (crate::agents::CLAUDE, "codex");
        let (reviewer, planner) = (find("reviewer"), find("planner"));
        assert_eq!(holds(reviewer, None, claude), Some(auto));
        assert_eq!(holds(reviewer, None, codex), Some(plan));
        assert_eq!(holds(planner, None, claude), Some(plan));
        assert_eq!(holds(find("architect"), None, claude), Some(plan));
        // Chosen in the role defaults, plan mode or Auto overrides the role's own.
        assert_eq!(holds(reviewer, Some(plan), claude), Some(plan));
        assert_eq!(holds(planner, Some(auto), claude), Some(auto));
        assert_eq!(holds(find("architect"), Some(auto), claude), Some(auto));
        assert_eq!(holds(planner, Some(auto), codex), Some(plan));
        // Any other is none a role may start in, and is ignored.
        for other in [ask, bypass] {
            assert_eq!(holds(reviewer, Some(other), claude), Some(auto));
            assert_eq!(holds(planner, Some(other), claude), Some(plan));
        }
        // A role that holds none ignores the setting, and so does a session with no role.
        for chosen in [None, Some(plan), Some(auto)] {
            assert_eq!(holds(find("implementer"), chosen, claude), None);
            assert_eq!(holds(None, chosen, claude), None);
        }
    }

    /// What a role may be set to start in, and how the settings set it: by its own entry.
    #[test]
    fn a_role_that_holds_a_supervision_may_be_set_to_plan_mode_or_auto_in_the_settings() {
        let (auto, plan) = (Supervision::Auto, Supervision::Plan);
        for role in ROLES {
            let own = role.supervision.is_none_or(|own| may_start_in(&role, own));
            assert!(own, "{} starts in one it may be set to", role.name);
            let set = [Supervision::Ask, Supervision::Bypass, plan, auto]
                .into_iter()
                .filter(|supervision| may_start_in(&role, *supervision));
            let expected = STARTS_IN.into_iter().filter(|_| !role.changes_files);
            assert!(set.eq(expected), "{}", role.name);
        }
        let claude = crate::agents::CLAUDE;
        let (reviewer, planner) = (find("reviewer"), find("planner"));
        let mut settings = Settings::default();
        assert_eq!(holds_by(&settings, reviewer, claude), Some(auto));
        let chosen = crate::settings::RoleDefault {
            supervision: Some(plan),
            ..crate::settings::RoleDefault::default()
        };
        settings.role_defaults.insert("reviewer".into(), chosen);
        assert_eq!(holds_by(&settings, reviewer, claude), Some(plan));
        assert_eq!(holds_by(&settings, planner, claude), Some(plan));
        assert_eq!(holds_by(&settings, None, claude), None);
    }

    #[test]
    fn a_role_that_hands_its_plan_on_to_sessions_it_follows_leaves_plan_mode_once_approved() {
        let after = |name: &str| find(name).expect("built in").approved_supervision;
        assert_eq!(after("architect"), Some(Supervision::Auto));
        assert_eq!(after("planner"), Some(Supervision::Auto));
        assert_eq!(after("reviewer"), None);
        assert_eq!(after("implementer"), None);
        for role in ROLES {
            let leaves = role.approved_supervision.is_some();
            assert!(!leaves || role.approved.is_some(), "{} is told", role.name);
        }
    }

    /// A call of `tool` of the MCP server `server` with `arguments`.
    fn call_of(server: &str, tool: &str, arguments: Value) -> McpCall {
        McpCall {
            server: server.to_string(),
            tool: tool.to_string(),
            arguments,
        }
    }

    /// Whether a call of Swarmed's own `tool` with `arguments` goes unasked.
    fn unasked(
        role: Option<&Role>,
        supervision: Supervision,
        tool: &str,
        arguments: &Value,
    ) -> bool {
        let call = call_of(SERVER_NAME, tool, arguments.clone());
        uses_unasked(role, supervision, SERVER_NAME, Some(&call))
    }

    /// The session tools the user is asked about in a session with `role` supervised as
    /// `supervision`.
    fn put_to_user(role: &Role, supervision: Supervision) -> Vec<&'static str> {
        let asked = |tool: &&str| !unasked(Some(role), supervision, tool, &Value::Null);
        SESSION_TOOLS.into_iter().filter(asked).collect()
    }

    #[test]
    fn the_session_tools_go_unasked_only_by_the_name_the_agent_was_given_their_server_as() {
        let role = find("implementer");
        let own = "swarmed_k7m2qd9x";
        let servers = [SERVER_NAME, own, "swarmed_2345abcd", "SWARMED_K7M2QD9X", ""];
        let messages = |server: &str, given: &str| {
            let call = call_of(server, "send_message", Value::Null);
            uses_unasked(role, Supervision::Ask, given, Some(&call))
        };
        let unasked_as = |given: &str| {
            let unasked = servers.into_iter().filter(|server| messages(server, given));
            unasked.collect::<Vec<_>>()
        };
        assert_eq!(unasked_as(SERVER_NAME), [SERVER_NAME]);
        assert_eq!(unasked_as(own), [own]);
    }

    #[test]
    fn only_a_session_with_a_role_uses_the_session_tools_unasked() {
        let others = [
            (SERVER_NAME, "configure"),
            (SERVER_NAME, "delegate_to_cloud"),
            (SERVER_NAME, "show_browser"),
            (SERVER_NAME, "unknown"),
            (SERVER_NAME, "Send_Message"),
            ("other", "send_message"),
            ("Swarmed", "send_message"),
            ("", "send_message"),
        ]
        .map(|(server, tool)| call_of(server, tool, Value::Null));
        let (ask, auto, plan) = (Supervision::Ask, Supervision::Auto, Supervision::Plan);
        for role in ROLES {
            let asked = |call: &McpCall| !uses_unasked(Some(&role), auto, SERVER_NAME, Some(call));
            assert!(others.iter().all(asked), "{}", role.name);
            // And so is what the agent's backend does not say for sure.
            let unsure = uses_unasked(Some(&role), auto, SERVER_NAME, None);
            assert!(!unsure, "{}", role.name);
            // Out of plan mode, every session tool; in it, all but the two that start.
            assert_eq!(put_to_user(&role, ask), [""; 0], "{}", role.name);
            assert_eq!(put_to_user(&role, auto), [""; 0], "{}", role.name);
            assert_eq!(put_to_user(&role, plan), STARTING_TOOLS, "{}", role.name);
        }
        let (spawn, send, none) = (STARTING_TOOLS[0], REOPENING_TOOL, &Value::Null);
        assert!(!unasked(None, auto, spawn, none));
        assert!(!unasked(None, plan, send, none));
    }

    /// A message that reopens a closed session starts its agent again, so plan mode puts it to
    /// the user as it does a start; a plain message, or one out of plan mode, goes unasked.
    #[test]
    fn a_reopen_is_asked_about_in_plan_mode_like_a_start() {
        let reopening = serde_json::json!({ "session_id": 7, "text": "fix it", "reopen": true });
        let message = serde_json::json!({ "session_id": 7, "text": "fix it" });
        let not_asked = serde_json::json!({ "session_id": 7, "text": "fix it", "reopen": false });
        let (send, plan, auto) = (REOPENING_TOOL, Supervision::Plan, Supervision::Auto);
        for role in ROLES {
            let role = Some(&role);
            assert!(!unasked(role, plan, send, &reopening));
            assert!(!unasked(role, plan, STARTING_TOOLS[0], &message));
            assert!(unasked(role, plan, send, &message));
            assert!(unasked(role, plan, send, &not_asked));
            assert!(unasked(role, auto, send, &reopening));
        }
        // Without a role every session tool is asked about anyway.
        assert!(!unasked(None, auto, send, &message));
        assert!(SESSION_TOOLS.contains(&REOPENING_TOOL));
    }

    /// What an architect decides in the user's place goes unasked only where the user is not
    /// asked about its own steps either.
    #[test]
    fn a_decision_for_another_session_goes_unasked_only_in_auto_and_bypass() {
        let architect = find("architect");
        let decision = serde_json::json!({ "session_id": 7, "request": "r", "decision": "allow" });
        let decides = |supervision| unasked(architect, supervision, DECIDING_TOOL, &decision);
        assert!(decides(Supervision::Auto) && decides(Supervision::Bypass));
        assert!(!decides(Supervision::Plan) && !decides(Supervision::Ask));
    }

    #[test]
    fn only_an_architect_is_told_that_it_decides_and_only_while_the_user_lets_it() {
        for role in ROLES {
            let told = instructions(&role, terms(&role), None);
            assert_eq!(told.contains(DECIDES), role.name == "architect");
            assert!(!told.contains(DECIDES_NOTHING), "{}", role.name);
            let kept_to_user = Terms {
                decides: false,
                ..terms(&role)
            };
            let told = instructions(&role, kept_to_user, None);
            assert_eq!(told.contains(DECIDES_NOTHING), role.name == "architect");
            assert!(!told.contains(DECIDES), "{}", role.name);
        }
    }

    /// A start is asked about exactly while the session is in plan mode: until an approved plan
    /// takes it out, or never for one the user's role defaults start in Auto on Claude Code. A
    /// role that starts nothing, as a reviewer, is refused whatever it is asked about.
    #[test]
    fn a_role_starts_sessions_unasked_only_once_it_is_out_of_plan_mode() {
        let starts_unasked = |role: &Role, supervision: Option<Supervision>| {
            supervision.map(|supervision| put_to_user(role, supervision).is_empty())
        };
        let claude = crate::agents::CLAUDE;
        let starters = ROLES.iter().filter(|role| !role.starts.is_empty());
        let names: Vec<&str> = starters.clone().map(|role| role.name).collect();
        assert_eq!(names, ["architect", "planner"]);
        for role in starters {
            let starting = starts_unasked(role, role.supervision);
            assert_eq!(starting, Some(false), "{} as it starts", role.name);
            let approved = starts_unasked(role, role.approved_supervision);
            assert_eq!(approved, Some(true), "{} once approved", role.name);
            let set_to_auto = holds(Some(role), Some(Supervision::Auto), claude);
            assert_eq!(
                starts_unasked(role, set_to_auto),
                Some(true),
                "{}",
                role.name
            );
        }
        let reviewer = find("reviewer").expect("built in");
        assert_eq!((reviewer.starts, reviewer.child), (&[][..], None));
        assert!(
            STARTING_TOOLS
                .iter()
                .all(|tool| SESSION_TOOLS.contains(tool))
        );
    }

    /// Every session tool a role uses unasked is one the tool server serves, by that name.
    #[test]
    fn the_session_tools_are_named_as_the_tool_server_names_them() {
        for tool in SESSION_TOOLS {
            assert!(crate::toolserver::serves(tool), "{tool}");
        }
    }

    #[test]
    fn a_role_s_supervision_is_held_and_what_it_took_the_place_of_put_back() {
        let own = |name: &str| holds(find(name), None, crate::agents::CLAUDE);
        let (planner, implementer) = (own("planner"), own("implementer"));
        let reviewer = own("reviewer");
        let (ask, auto, plan) = (Supervision::Ask, Supervision::Auto, Supervision::Plan);
        assert_eq!(starts_in(planner, auto), (plan, Some(auto)));
        assert_eq!(starts_in(planner, plan), (plan, None));
        assert_eq!(starts_in(reviewer, ask), (auto, Some(ask)));
        assert_eq!(starts_in(reviewer, auto), (auto, None));
        assert_eq!(starts_in(implementer, auto), (auto, None));
        assert_eq!(starts_in(None, ask), (ask, None));
        // Set, it remembers what it took the place of the first time only.
        assert_eq!(held(planner, ask, None), (plan, Some(ask)));
        assert_eq!(held(planner, plan, Some(ask)), (plan, Some(ask)));
        assert_eq!(held(reviewer, plan, Some(ask)), (auto, Some(ask)));
        // Taken off, or for one that holds none, that is put back.
        assert_eq!(held(None, plan, Some(ask)), (ask, None));
        assert_eq!(held(implementer, plan, Some(auto)), (auto, None));
        // Nothing to put back: as it is, the user's own choice included.
        assert_eq!(held(None, auto, None), (auto, None));
    }

    /// `docs/coding-agents.md` shows users the same roles their agents are told of.
    #[test]
    fn the_documentation_shows_the_roles_agents_are_told_of() {
        let docs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
        let written = std::fs::read_to_string(docs.join("coding-agents.md"))
            .expect("the documentation is there");
        assert!(written.contains(TABLE), "the architect and planner table");
        for role in ROLES {
            let line = format!("| `{}` | {} |", role.name, role.description);
            assert!(written.contains(&line), "{line}");
        }
    }
}
