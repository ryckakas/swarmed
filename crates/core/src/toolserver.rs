//! Swarmed's own tools for agents, served over the Model Context Protocol on standard input and
//! output.
//!
//! Each front end's executable becomes this server when started with [`TOOL_SERVER_ARG`], and
//! every agent is given it, Claude Code under the name [`SERVER_NAME`] and any other under one of
//! this installation's own (`server_name.rs`). [`SHOW_HTML`] leaves the view, with
//! its `id`, `title` and `data`, in the session's spool, which the core records it from when
//! the call's result arrives. It exists because an agent asked for something visual goes
//! looking for a tool, and should find one that puts the result in the conversation. A view
//! shown with an `id` can be kept up to date: shown again under that id, new HTML replaces it
//! in place, and `data` alone is handed to its script, which redraws itself. [`SHOW_BROWSER`]
//! beside it opens the task's browser for the user, for the same reason: an agent asked to
//! look at a page should find the browser the user sees, not launch one. The rest are answered
//! by the core, `start_task` among them: work that needs a branch of its own goes into a task
//! of its own.
//!
//! Started with [`HOOK_ENV`] set, the same executable is instead one of an interactive helper's
//! hooks (`helpers.rs`): it tells the core which hook ran, and nothing else of what the hook
//! was given. Started with [`GIT_HOOK_ENV`] set, it is one of git's, in an agent's own `git
//! commit` or `git push`: it has the core run the repository's hook (`git_hooks.rs`).

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::agent::{AgentEvent, Effort};
use crate::git_hooks::{self, GIT_HOOK_ENV};

/// The argument that makes a front end's executable serve the tools instead of starting up.
pub const TOOL_SERVER_ARG: &str = "tool-server";
/// The name the server is given to Claude Code under, and what the name that any other agent has it
/// under begins with (`server_name.rs`).
pub const SERVER_NAME: &str = "swarmed";
/// The tool that shows HTML to the user in the conversation. Its input has the HTML as `html`,
/// and an `id` for a view to keep up to date.
pub const SHOW_HTML: &str = "show_html";
/// The tool that opens the task's browser beside the conversation, or with `device` starts the
/// task's iOS Simulator or Android emulator (`devices/agents.rs`).
///
/// Answered by the core, as the session tools are, but not at once: the browser or the device
/// may have to start first. Never on Claude Code's allow list: it navigates with the task's
/// logins.
pub const SHOW_BROWSER: &str = "show_browser";
/// The tool that reads out a skill Swarmed offers. Answered by the core, as the session tools are.
pub(crate) const USE_SKILL: &str = "use_skill";
/// The tool that hands work to a cloud agent. Answered by the core, as the session tools are,
/// but not at once: the provider is asked first.
pub(crate) const DELEGATE_TO_CLOUD: &str = "delegate_to_cloud";
/// The tool that starts a new task for work that needs a branch of its own. Answered by the
/// core, as the session tools are, but not at once: the repository is fetched first.
pub(crate) const START_TASK: &str = "start_task";
/// That tool as Claude Code names it: by server, then by tool.
pub(crate) const SHOW_HTML_FOR_CLAUDE: &str = "mcp__swarmed__show_html";
/// The tool that starts a new session beside the one that calls it, an interactive helper too.
pub(crate) const SPAWN_SESSION: &str = "spawn_session";
/// The tool that leaves another session a message, reopens a closed one, and decides what a
/// session asks in the user's place (`deciding.rs`).
pub(crate) const SEND_MESSAGE: &str = "send_message";
/// What one of an interactive helper's hooks is reported to the core as, over the same socket
/// as the session tools, though no agent is offered it as a tool (`helpers.rs`).
pub(crate) const HELPER_HOOK: &str = "helper_hook";
/// The variable that makes the server one of an interactive helper's hooks rather than serve
/// tools. Set on the hook's own command line, never in the helper's environment, which the
/// helper's tool server inherits.
pub(crate) const HOOK_ENV: &str = "SWARMED_HOOK";

/// The environment variable that tells the server where to leave the views it is given. The
/// core sets it to a folder of the session's own, so a view reaches the right conversation
/// whichever way the agent came to call the tool: directly, from a script, or from a subagent.
pub(crate) const VIEW_SPOOL_ENV: &str = "SWARMED_VIEW_SPOOL";
/// A view is left as a [`Spooled`] in JSON.
const VIEW_EXTENSION: &str = "json";
/// What an older tool server left a view as: its HTML alone. One can still be running for an
/// agent started before an update, so these are still read.
const OLD_VIEW_EXTENSION: &str = "html";
/// The longest `id` a view may have.
const MAX_VIEW_ID: usize = 64;
/// The most characters of a view's title kept: it heads the view and every line that says the
/// view was updated.
const MAX_VIEW_TITLE: usize = 80;
/// The environment variables that tell the server which session it serves, and where the core
/// that session belongs to is listening.
pub const SESSION_ENV: &str = "SWARMED_SESSION";
pub(crate) const SOCKET_ENV: &str = "SWARMED_SOCKET";

/// What ties this server to the core: the session whose agent started it, and how to reach
/// the core on its behalf.
#[derive(Debug, Default)]
struct Link {
    /// Where views are left for the core to pick up; nowhere, if the core named no place.
    spool: Option<PathBuf>,
    /// The socket the core answers session tools on.
    socket: PathBuf,
    /// The session this server's agent runs.
    session: i64,
}

/// The protocol revision answered with when the agent names none.
const PROTOCOL: &str = "2025-06-18";
const METHOD_NOT_FOUND: i64 = -32601;

fn tools() -> Value {
    let mut tools = local_tools();
    if let Some(tools) = tools.as_array_mut() {
        tools.push(cloud_tool());
        tools.push(skill_tool());
        tools.push(mark_tool());
        tools.push(configure_tool());
    }
    tools
}

/// Whether the server serves a tool called `name`.
#[cfg(test)]
pub(crate) fn serves(name: &str) -> bool {
    let tools = tools();
    let mut all = tools.as_array().into_iter().flatten();
    all.any(|tool| tool["name"] == name)
}

/// The tools about what happens on this machine: showing views, and the other sessions.
fn local_tools() -> Value {
    json!([{
        "name": SHOW_HTML,
        "title": "Show HTML in the conversation",
        "description": "Shows HTML to the user at once, inline in the conversation, in a \
            sandboxed frame. This is the tool for rendering, previewing or displaying anything \
            visual or interactive: a chart, a diagram, a dashboard, a sortable table, a mock-up. \
            Use it instead of writing an HTML file, starting a server, opening a browser or \
            taking screenshots. Pass one self-contained document or fragment: inline CSS and \
            JavaScript only, no network (no CDN scripts, web fonts or remote images), data \
            embedded. The app's colours are available as the CSS variables --text, --muted, \
            --background, --line and --accent. To keep a view up to date (a dashboard, a \
            build's progress), give it an `id` and call again with that `id`: `html` replaces \
            the view in place, `data` alone is handed to its script, which redraws in \
            swarmed.onData(data => …) without reloading. Writing the HTML in your reply as a \
            fenced code block with the language html-view shows it the same way, without a \
            tool call, but cannot be updated.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "html": {
                    "type": "string",
                    "description": "The HTML to show: a fragment or a whole document.",
                },
                "title": {
                    "type": "string",
                    "description": "A few words saying what the view is, shown as its heading.",
                },
                "id": {
                    "type": "string",
                    "description": "A name of your choosing for the view: 1 to 64 letters, \
                        digits, - and _. Showing again under it updates that view in place.",
                },
                "data": {
                    "type": "object",
                    "description": "A JSON object handed to the view with this `id`, whose \
                        script receives it in swarmed.onData. Alone, it updates the view \
                        without reloading it.",
                },
            },
        },
    },
    show_browser_tool(),
    start_task_tool(),
    {
        "name": "list_sessions",
        "title": "List the user's other agent sessions",
        "description": "Lists the agent sessions the user has open in this project, yours \
            included: each one's id, whether it is idle, working or waiting for the user, the \
            task (worktree) it is in, the session it works for, its role, the model and effort \
            it runs on, and its title. Use it to see who else is at work, and who works for \
            you, before reading from or writing to another session. After them come the \
            sessions you started that work for you and are closed, marked closed and with who \
            closed them, which send_message can reopen. Ends by naming who has messages \
            waiting for you, if any.",
        "inputSchema": { "type": "object", "properties": {} },
    },
    read_session_tool(),
    send_message_tool(),
    spawn_session_tool(),
    {
        "name": "close_session",
        "title": "Close a session you started",
        "description": "Closes a session that you started with spawn_session or start_task and \
            that works for you, once it is idle: it leaves the sidebar and its agent is \
            stopped. Its conversation is kept, and you can reopen it with send_message and \
            `reopen` when work for it comes back, as the user can from the sidebar; a task's \
            worktree, branch and pull request stay. Use it when such a session is done and you \
            have what you need from it, so finished helpers do not pile up and you have room \
            to start more. You cannot close a session you did not start, one that is still \
            working, or one whose task is still being set up.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "session_id": { "type": "integer", "description": "The session to close." },
            },
            "required": ["session_id"],
        },
    }])
}

/// The tool that starts a new session beside the caller's, in its task, or an interactive
/// helper (`helpers.rs`).
fn spawn_session_tool() -> Value {
    json!({
        "name": SPAWN_SESSION,
        "title": "Start a new session beside you",
        "description": "Starts a new agent session in your own task and worktree, on your \
            agent and settings unless you choose its model and effort, and gives it your \
            prompt. It works at the same time as \
            you and on the same files and branch, so give it a part of the work that does not \
            collide with yours, and everything it needs to know: it starts with no knowledge \
            of your conversation. It works for you, and reports back to you with a message \
            when it is done. A session that was itself spawned cannot spawn, and you can have \
            a few open at a time. For work on another branch, use start_task instead.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "prompt": prompt_argument(),
                "skill": skill_argument(),
                "title": { "type": "string", "description": "A few words naming it." },
                "role": role_argument(),
                "model": model_argument(),
                "effort": effort_argument(),
                "interactive": interactive_argument(),
                "beside": beside_argument(),
            },
            "required": ["prompt"],
        },
    })
}

/// The tool that leaves another session a message, reopens a closed one when asked
/// (`peers::reopens`), and for an architect decides what a session waits for (`deciding.rs`).
fn send_message_tool() -> Value {
    json!({
        "name": SEND_MESSAGE,
        "title": "Send a message to another session",
        "description": "Leaves another session a message, which arrives in its conversation \
            marked as coming from you: at once if that session is idle, else when its current \
            turn ends. Its agent then acts on it. Say what you need or what you found in full: \
            the other session does not see your conversation. A closed session gets no \
            message unless you reopen it with `reopen`: only one you started that works for \
            you, as list_sessions lists them, whoever closed it, while you have room for \
            another to work for you. Reopen one when work for it comes back, such as a fix \
            round on the pull request it opened: its agent goes on with its conversation as it \
            was, and a task that was put away comes back with it. As an architect you also \
            decide with it, in the user's place, what a session that works for you waits for: a \
            request is put to you as a message with its id, and `request` with `decision` or \
            `answers` answers it.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "session_id": { "type": "integer", "description": "The session to write to." },
                "text": {
                    "type": "string",
                    "description": format!(
                        "The message. With `decision`, what you say along with it: needed to \
                         refuse, where it says what to do instead. {NAMING_A_SKILL}"
                    ),
                },
                "reopen": {
                    "type": "boolean",
                    "description": "Reopen the session first if it is closed. Left out, a \
                        closed session is refused.",
                },
                "request": {
                    "type": "string",
                    "description": "The id of the request of that session you decide, as it was \
                        put to you. Only for an architect, with `decision` or `answers`.",
                },
                "decision": {
                    "type": "string",
                    "enum": ["allow", "refuse"],
                    "description": "What you decide about `request`: a plan or a step.",
                },
                "answers": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Your answers where `request` asks questions, one for each \
                        in their order: an option's label or words of your own.",
                },
            },
            "required": ["session_id"],
        },
    })
}

/// Whether a session an agent starts beside itself is an interactive helper (`helpers.rs`).
fn interactive_argument() -> Value {
    json!({
        "type": "boolean",
        "description": "Only for a tool your own session lacks that Claude Code offers only \
            with its own screen, such as Artifact (claude.ai artifacts by their link) where \
            your session has no Artifact tool: use your own when you have it. The new session \
            then runs Claude Code with its own screen, in a terminal the user watches and \
            answers its prompts in, and has no transcript Swarmed can show. It takes no \
            messages, has no role, and only Claude Code sessions can start one. What it does \
            reaches you only through the report it sends you; if it stops without one, you are \
            told.",
    })
}

/// How an agent is to name a skill in what it writes to another session.
///
/// Claude Code refuses its agent a skill marked `disable-model-invocation` unless a message
/// holds `/name` as a word of its own: in backticks, or with a comma after it, it does not
/// count. The mark is the user's, so an agent is told when to name one: a flow they started may
/// go on in other sessions, on skills they never called by name.
const NAMING_A_SKILL: &str = "Write a skill it is to use as /name, a word of its own with no \
    quotes, backticks or punctuation touching it: Claude Code lets it run a skill the user keeps \
    for themselves only then. Name such a skill only when the user or a skill you follow asks \
    for it.";

/// What a session an agent starts is told to do, as `spawn_session` and `start_task` take it.
fn prompt_argument() -> Value {
    json!({
        "type": "string",
        "description": format!(
            "What the new session is to do. The skill it starts on goes in `skill`, one for \
             later in here. {NAMING_A_SKILL}"
        ),
    })
}

/// The skill a session an agent starts begins on, as `spawn_session` and `start_task` take it
/// (`skills.rs`).
fn skill_argument() -> Value {
    json!({
        "type": "string",
        "description": "A skill the new session is to start on, by its name alone, such as \
            code-review. It is called for that session, with your prompt as what is asked of \
            it, one the user keeps for themselves too: name such a one only when the user or a \
            skill you follow asks for it. A new task has the repository's own skills as its branch \
            has them.",
    })
}

/// The role a session an agent starts is given, as `spawn_session` and `start_task` take it.
fn role_argument() -> Value {
    let names: Vec<&str> = crate::ROLES.iter().map(|role| role.name).collect();
    json!({
        "type": "string",
        "enum": names,
        "description": "What the new session is for. Left out, the role yours starts by \
            default, or none if you have no role. A role may start only some roles.",
    })
}

/// The model a session an agent starts runs on, as `spawn_session` and `start_task` take it.
fn model_argument() -> Value {
    json!({
        "type": "string",
        "description": "The model it runs on, one your agent offers. Left out, its role's \
            default in the user's settings, or yours.",
    })
}

/// How hard a session an agent starts thinks, as `spawn_session` and `start_task` take it.
fn effort_argument() -> Value {
    json!({
        "type": "string",
        "enum": Effort::ALL.map(Effort::as_str),
        "description": "How hard it thinks. Left out, its role's default in the user's \
            settings, or yours.",
    })
}

/// Whether a session an agent starts is shown beside the agent's own where the user sees it
/// (`AgentEvent::Beside`), as `spawn_session` and `start_task` take it.
fn beside_argument() -> Value {
    json!({
        "type": "boolean",
        "description": "Show the new session beside yours where the user sees it, if yours is \
            on their screen and there is room. Use it when the user asked to watch it, or will \
            need to answer it soon.",
    })
}

/// The tool that starts a new task, with a branch, worktree and session of its own.
fn start_task_tool() -> Value {
    let text = |description: &str| json!({ "type": "string", "description": description });
    json!({
        "name": START_TASK,
        "title": "Start a new task on a branch of its own",
        "description": "Starts a new task in this repository, as the user's New task does (from \
            a group's task, in its group, a worktree of each repository): a \
            branch and worktree of its own, set up as the repository says, and a new agent \
            session on your agent and settings unless you choose its model and effort, which \
            gets your prompt once the setup is \
            done, works for you, and reports back to you with a message when it is done. The \
            user sees it in the sidebar and can watch and answer it. Use it for work that \
            needs a branch of its own: a separate change, a fix to another pull request (pass \
            its `branch`), the next pull request of a stack (pass `from`). Never switch your \
            own worktree to another branch for such work. Start one when the user asks for \
            that work; when it is only your own idea, ask first. The new session knows \
            nothing of your conversation, so the prompt has to say everything it needs. For a \
            part of your own task's work, on your branch, use spawn_session instead.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "name": text("The task's name: lower-case words joined by dashes, such as \
                    fix-login-redirect. A name that is taken gets a number."),
                "prompt": prompt_argument(),
                "skill": skill_argument(),
                "title": text("A few words naming the new session."),
                "branch": text("An existing branch to check out instead of making a new one, \
                    such as a pull request's head branch."),
                "from": text("A branch to start the new branch from instead of the \
                    repository's base, such as the head branch of the pull request this one \
                    stacks on. It becomes the task's base. In a group, each repository's own \
                    branch of this name."),
                "role": role_argument(),
                "model": model_argument(),
                "effort": effort_argument(),
                "beside": beside_argument(),
            },
            "required": ["name", "prompt"],
        },
    })
}

/// The tool that opens the task's browser for the user, or starts one of the task's devices.
fn show_browser_tool() -> Value {
    json!({
        "name": SHOW_BROWSER,
        "title": "Show the task's browser beside the conversation",
        "description": "Opens the task's own browser where the user sees it, beside the \
            conversation: a Chrome with a profile of the task's own, so what the user signed in \
            to there stays signed in. Pass an address to open it on, or none for the task's \
            running app. It opens in a tab of yours, starting the browser if it is not running, \
            and answers with its address for browser tools, its tabs, and how to act in yours. \
            Use it instead of launching a browser or opening a window of your own. It only \
            shows: clicking, typing, reading the page and screenshots are for browser tools \
            connected to its address (Playwright MCP, Chrome DevTools MCP), or for a script \
            that connects to it; the address is in SWARMED_BROWSER. With `device`, it starts \
            the task's own iOS Simulator instead, in a window of its own, or its Android \
            emulator, shown beside the conversation or in a window of its own as the user's \
            settings say, and answers with its id: build and test on that one, never on \
            whichever is booted.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "url": {
                    "type": "string",
                    "description": "Where to go, such as http://localhost:3000/cart; the task's \
                        running app if left out.",
                },
                "device": {
                    "type": "string",
                    "enum": ["ios", "android"],
                    "description": "The task's device to start instead of the browser, made \
                        on first use; `url` is then ignored. Android's is shown in the Device \
                        pane, or in a window of its own, as the settings say.",
                },
            },
        },
    })
}

/// The tool an agent reads another session with: its latest messages, or from one on.
fn read_session_tool() -> Value {
    json!({
        "name": "read_session",
        "title": "Read another session's latest messages",
        "description": "Returns what was last said in another session, by the user and by \
            its agent, oldest first, after who works with it. Tool calls and their output are \
            left out. Also returns what that session wrote to you that still waits in your \
            queue, which then counts as received. Ends by naming who has messages waiting for \
            you, if any.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "session_id": { "type": "integer", "description": "The session to read." },
                "messages": {
                    "type": "integer",
                    "description": "How many messages; 12 if left out.",
                },
                "from": {
                    "type": "integer",
                    "description": "The message to start at, 1 being the first; the latest \
                        ones if left out.",
                },
            },
            "required": ["session_id"],
        },
    })
}

/// The tool an agent changes Swarmed's own configuration with.
fn configure_tool() -> Value {
    json!({
        "name": "configure",
        "title": "Change Swarmed's own settings",
        "description": "Reads or changes the configuration of Swarmed, the app the user runs \
            you in. Use it when the user asks for it: \"keep that as a prompt\", \"add a button \
            that starts the dev server\", \"add a rule: never use em dashes\". Choose a `kind` \
            and an `op` (list, save, remove). \
            prompt: a text kept under `name` (lower-case, dashes) that the user sends again by \
            typing /name; give `name` and `text`, and optionally `label`, a few words New task \
            shows it by. \
            action: a button in the task panel that sends `text` to the agent or runs \
            `command` in the session's terminal; give `name`, optionally `icon`, and one of \
            the two; `everywhere` keeps it for every repository instead of this one. \
            rule: one line every agent is told to keep to; give `text`. \
            status_line: the pieces under the message box, as `items` in order (branch, \
            changes, model, context, cost, agent, worktree, duration, tokens), or a script as \
            `command`. \
            appearance: `theme`, `palette`, `style`, `layout`, `text_size`, `tool_calls` (hiding \
            them is only proposed), `turn_end_lines` (true or false), `menu_bar_icon` (true or \
            false: what waits and runs, listed in the macOS menu bar), `limit_warnings` (the \
            usage notice at the top of the window: frequent, rare, none), `math` (which \
            formulas are drawn: off, standard, with_single_dollars). \
            layout: the user's custom layout, one JSON object of sizes, spacing, fonts and \
            colours; list it to get its schema, save the whole of it as `json`. Saving \
            switches the app to it; what cannot be read, such as text too close to its \
            background, is refused with the reason. \
            terminal: how the terminal looks and behaves (font, size, cursor, scrollback, \
            colours and more), one JSON object; list it for its schema, save the whole of it \
            as `json`. \
            environment: how a task's stack is set up, started and stopped in this repository; \
            give `name` and any of `setup`, `start`, `stop`, `teardown`, `commit`, `push`, \
            `max_hooks`, `open_url`, `ports`, `variables`. When asked to set a repository up, \
            read how it starts (README, package scripts, compose files, Makefile), list this \
            kind first for the rules and the variables that keep tasks apart, try the commands, \
            then save. \
            hooks: what has to pass before a commit or a push in this repository: any of \
            `commit`, `push`, `max_hooks`; list first. \
            schedule: a prompt sent later by itself; give `text` and `rule` ({kind: once, at}, \
            {kind: every, hours, from}, {kind: daily, time}, {kind: weekdays, days: [mon, …], \
            time}; local times as YYYY-MM-DD HH:MM and HH:MM). It goes into this session, or \
            `session`, or a new session in this repository's `task` each time, or, once only, \
            a new task (`new_task`). Remove one by `id`. \
            watch: a prompt started when something new shows on GitHub for this repository; \
            give `text`, `watch` ({kind: failed_runs, branch?, workflow?}, {kind: issues, \
            label?} or {kind: pulls, not_mine?}) and where, as for a schedule; `per_hour` 1 to \
            20, default 3. `text` may hold places such as {{issue.title}}, filled in as marked \
            data. \
            secret: a credential the work needs, such as a test API key: give `name`, the \
            variable (STRIPE_TEST_KEY), and `why`, one line; nothing else. The user types the \
            value into the proposal: never ask for one in words or take one from a message. \
            Kept, it is in $NAME for this repository's agents from their next start; you are \
            started again first. \
            issues: where this repository's issues are read from, as `source`: {kind: github}, \
            {kind: linear, team} or {kind: jira, site, project or jql}; remove sets GitHub \
            again. \
            notifications: how each kind of notice notifies the user, as `levels` by kind \
            (sound, quiet or off), the `sound`, and `muted` for this repository; list shows \
            the kinds and sounds. \
            devices: which iOS Simulator and Android virtual device each task's own device is \
            made from: `ios_device_type` and `ios_runtime` by identifier (as `xcrun simctl \
            list devicetypes` and `xcrun simctl list runtimes` give them), `android_avd` by \
            name; an empty text picks none, or for the runtime the newest; list shows the picks \
            and the AVDs there are. \
            Rules, environments, hooks, schedules, watches, secrets, an issue source, \
            notifications, the devices tasks get, a command for an action and a script for the \
            status line are not made at once: they are proposed to the user, who accepts or \
            declines them in the conversation. API keys, MCP servers, sign-ins, permissions, \
            notes, how many devices run, how long they stay unused, Android's quick boot, where \
            the emulator is shown and the Android SDK cannot be changed this way. List before \
            you change something you have not seen.",
        "inputSchema": {
            "type": "object",
            "properties": configure_properties(),
            "required": ["kind", "op"],
        },
    })
}

/// What the `configure` tool takes, each argument with what it is for.
fn configure_properties() -> Value {
    let text = |description: &str| json!({ "type": "string", "description": description });
    let mut properties = json!({
        "kind": {
            "type": "string",
            "enum": [
                "prompt", "action", "rule", "status_line", "appearance", "layout",
                "terminal", "environment", "hooks", "schedule", "watch", "secret", "issues",
                "notifications", "devices",
            ],
        },
        "op": { "type": "string", "enum": ["list", "save", "remove"] },
        "name": text("The name of the prompt, action, environment or secret."),
        "why": text("What a secret is for, in one line the user is shown."),
        "text": text("A prompt's text, an action's prompt, a rule, or what a schedule or watch sends."),
        "command": text("An action's shell command, or the status line's script."),
        "icon": text("One emoji shown before an action's name."),
        "label": text("A prompt's label, a few words; empty takes it away."),
        "everywhere": {
            "type": "boolean",
            "description": "An action for every repository instead of this one.",
        },
        "background": {
            "type": "boolean",
            "description": "With `command`: start it out of sight instead of typing it into the session's terminal.",
        },
        "items": {
            "type": "array",
            "items": { "type": "string" },
            "description": "The status line's pieces, in order.",
        },
        "theme": text("system, dark or light."),
        "palette": text("dusk, graphite, forest, plum, ember or swarm."),
        "style": text("plain, swarm or colony."),
        "layout": text("classic, senior for larger text and rows, or custom."),
        "json": {
            "type": "object",
            "description": "The whole custom layout, for kind layout, or the whole terminal configuration, for kind terminal.",
        },
        "text_size": { "type": "integer", "description": "In percent, 80 to 150." },
        "setup": text("An environment's command run once after a worktree is created."),
        "start": text("An environment's command that starts what keeps running."),
        "stop": text("An environment's command run when its stack is stopped."),
        "teardown": text("An environment's command run before a worktree is removed."),
        "open_url": text("Where an environment's running stack is reached."),
        "ports": {
            "type": "object",
            "additionalProperties": { "type": "integer" },
            "description": "An environment's base ports by name, used as {{port.<name>}}; 0 removes one.",
        },
        "variables": {
            "type": "object",
            "additionalProperties": { "type": "string" },
            "description": "An environment's variables by name; an empty text removes one. \
                Their values are shown to the user and never read back to you: a credential \
                goes in kind secret.",
        },
        "rule": { "type": "object", "description": "When a schedule runs." },
        "session": { "type": "integer", "description": "The session a schedule or watch sends into." },
        "task": text("A task of this repository a schedule or watch starts a new session in each time."),
        "new_task": { "type": "boolean", "description": "A schedule (once) or watch that starts a new task." },
        "watch": { "type": "object", "description": "What a watch looks for." },
        "per_hour": { "type": "integer", "description": "How many runs an hour a watch may start." },
        "id": { "type": "integer", "description": "The schedule or watch to remove." },
        "source": { "type": "object", "description": "Where this repository's issues are read from." },
        "levels": {
            "type": "object",
            "additionalProperties": { "type": "string", "enum": ["sound", "quiet", "off"] },
            "description": "Each kind of notice's level, by the kind's key as listed.",
        },
        "sound": text("The sound notices play: default, none, or one listed."),
        "muted": { "type": "boolean", "description": "Whether this repository's notices are muted." },
        "ios_device_type": text("The device type each task's simulator is made as; empty for none."),
        "ios_runtime": text("The iOS runtime each task's simulator runs; empty for the newest."),
        "android_avd": text("The Android virtual device each task's emulator is copied from; empty for none."),
    });
    // Apart from the rest, which is as much as `json!` takes at once.
    properties["commit"] = text("The command that has to pass before a commit; empty clears it.");
    properties["push"] = text("The command that has to pass before a push; empty clears it.");
    properties["max_hooks"] = json!({
        "type": "integer",
        "description": "How many of those may run at once; 0 is no limit, -1 leaves an \
            environment's to the repository.",
    });
    properties
}

/// The tool an agent marks its own session with.
fn mark_tool() -> Value {
    json!({
        "name": "set_mark",
        "title": "Mark your session in the sidebar",
        "description": "Puts a colour and a few words on your own session in the user's \
            sidebar, so they see at a glance how its work stands without opening it: green \
            for a check that passed, red for one that failed, yellow for something they \
            should look at. Use it when the user, a skill or a prompt asks for a mark, not as \
            a matter of course. The mark stays until you set it again or the user writes to \
            you; the colour `none` takes it off.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "colour": {
                    "type": "string",
                    "enum": ["green", "blue", "yellow", "red", "purple", "none"],
                    "description": "The colour of the mark, or `none` to take it off.",
                },
                "label": {
                    "type": "string",
                    "description": "A few words shown beside it, such as `e2e passed`. At \
                        most 40 characters; may be left out.",
                },
            },
            "required": ["colour"],
        },
    })
}

/// The tool that hands over a skill the user has with another agent or with Swarmed.
fn skill_tool() -> Value {
    json!({
        "name": USE_SKILL,
        "title": "Use one of the user's skills",
        "description": "Gives you the instructions of a skill named in the list of skills \
            from Swarmed you were given at the start: skills the user keeps with another \
            agent or in Swarmed, which you do not have by yourself. Call it before doing work \
            the skill covers, then follow what it says. Its answer ends with the folder its \
            other files are in.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "The skill's name, as listed." },
            },
            "required": ["name"],
        },
    })
}

/// The tool that hands work to a cloud agent.
fn cloud_tool() -> Value {
    json!({
    "name": DELEGATE_TO_CLOUD,
    "title": "Hand work to a cloud agent",
    "description": "Hands a self-contained piece of work to an agent that runs in the \
        cloud (Codex's, or Claude Code's if `provider` says so), on its own copy of this \
        repository taken from GitHub. Use it for work that \
        can go on without this machine and without you, when the user asks for something \
        to be delegated or run in the cloud. The cloud agent sees only what has been \
        pushed: commits and changes that exist only in this worktree are not there, so \
        push first if it needs them. It starts with no knowledge of your conversation, so \
        the prompt has to say everything. It does not report back to you: you get the \
        address where the user follows it. Refused if the repository is not on GitHub, \
        has no cloud environment yet, or has not been trusted by the user; pass that on \
        to the user as it is.",
    "inputSchema": {
        "type": "object",
        "properties": {
            "prompt": { "type": "string", "description": "What the cloud agent is to do." },
            "provider": {
                "type": "string",
                "enum": ["codex", "claude"],
                "description": "Whose cloud: `codex` (the default) or `claude`.",
            },
        },
        "required": ["prompt"],
    },
    })
}

/// A view as the tool server leaves it for the core: one JSON file each, read back into an
/// [`AgentEvent::View`] with the same fields.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Spooled {
    /// The document or fragment; empty for an update that only hands over `data`.
    html: String,
    /// The name the agent gave the view.
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    /// What the view is, in a few words.
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    /// What is handed to the view with `id`.
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<Value>,
}

impl Spooled {
    /// Whether it shows anything: HTML, or data for a view with an id.
    fn shows_something(&self) -> bool {
        !self.html.trim().is_empty() || (self.id.is_some() && self.data.is_some())
    }

    fn into_event(self) -> AgentEvent {
        let html = if self.html.trim().is_empty() {
            String::new()
        } else {
            self.html
        };
        AgentEvent::View {
            html,
            id: self.id,
            title: self.title,
            data: self.data,
        }
    }
}

/// A name for the next file left in a spool, which sorts after those this process left
/// before it.
fn spool_name() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{:020}-{}", now.as_nanos(), std::process::id())
}

/// Hands the view of a `show_html` call to the core, by leaving it as a file in `spool`. The
/// core picks it up when the call's result arrives. Files are named so that they sort in the
/// order they were written, and appear whole: written under another name, then renamed.
///
/// The view comes from the tool, not from the call: agents call it directly, from a script or
/// from a sub-agent, and the tool gets the HTML whichever way. Reading it out of the call's
/// own shape (`shownHtml` in the UI) is only for conversations recorded before.
fn deliver(spool: &Path, view: &Spooled) -> std::io::Result<()> {
    std::fs::create_dir_all(spool)?;
    let name = spool_name();
    let unfinished = spool.join(format!("{name}.part"));
    std::fs::write(&unfinished, serde_json::to_vec(view)?)?;
    std::fs::rename(unfinished, spool.join(format!("{name}.{VIEW_EXTENSION}")))
}

/// Asks the core, which this server's agent belongs to, to carry out a session tool. The
/// answer is what the agent is told, and whether it is an error.
fn ask_core(link: &Link, tool: &str, arguments: &Value) -> std::io::Result<(String, bool)> {
    let mut stream = UnixStream::connect(&link.socket)?;
    let request = json!({ "session": link.session, "tool": tool, "arguments": arguments });
    writeln!(stream, "{request}")?;
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer)?;
    let reply: Value = serde_json::from_str(&answer).unwrap_or_default();
    let text = reply
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let ok = reply.get("ok").and_then(Value::as_bool).unwrap_or(false);
    Ok((text.to_string(), !ok))
}

/// Whether `id` may name a view: 1 to [`MAX_VIEW_ID`] letters, digits, `-` and `_`.
fn is_view_id(id: &str) -> bool {
    let allowed = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    (1..=MAX_VIEW_ID).contains(&id.len()) && id.chars().all(allowed)
}

/// The `id` a `show_html` call's `arguments` name a view by, if any, or why it cannot be one.
fn asked_id(arguments: &Value) -> Result<Option<&str>, &'static str> {
    match arguments.get("id") {
        None | Some(Value::Null) => Ok(None),
        Some(id) => id.as_str().filter(|id| is_view_id(id)).map(Some).ok_or(
            "The `id` must be 1 to 64 letters, digits, `-` and `_`, such as `sentry-errors`, \
             so nothing was shown. Call again with such an `id`.",
        ),
    }
}

/// The `data` a `show_html` call's `arguments` hand a view, if any: a JSON object, or why
/// it is not one. A null is no data.
fn asked_data(arguments: &Value) -> Result<Option<Value>, &'static str> {
    match arguments.get("data") {
        None | Some(Value::Null) => Ok(None),
        Some(data) if data.is_object() => Ok(Some(data.clone())),
        Some(_) => Err(
            "`data` must be a JSON object, such as {\"errors\": 3}, so nothing was shown. Call \
             again with the data in an object.",
        ),
    }
}

/// The title a `show_html` call's `arguments` give, trimmed and cut to [`MAX_VIEW_TITLE`]
/// characters; none if it is blank.
fn asked_title(arguments: &Value) -> Option<String> {
    let title = arguments.get("title").and_then(Value::as_str)?.trim();
    let cut: String = title.chars().take(MAX_VIEW_TITLE).collect();
    let cut = cut.trim_end();
    (!cut.is_empty()).then(|| cut.to_string())
}

/// The view a `show_html` call's `arguments` ask for, or why nothing is shown.
fn asked_view(arguments: &Value) -> Result<Spooled, &'static str> {
    let id = asked_id(arguments)?;
    let data = asked_data(arguments)?;
    let html = arguments.get("html").and_then(Value::as_str);
    let html = html.filter(|html| !html.trim().is_empty());
    if html.is_none() && data.is_none() {
        return Err(
            "The `html` was empty, so nothing was shown. Call again with the HTML to show.",
        );
    }
    if data.is_some() && id.is_none() {
        return Err(
            "`data` goes to the view with the same `id`, and no `id` was given, so nothing was \
             shown. Call again with the `id` the view was shown with.",
        );
    }
    Ok(Spooled {
        html: html.unwrap_or_default().to_string(),
        id: id.map(str::to_string),
        title: asked_title(arguments),
        data,
    })
}

/// What the agent is told of a view that was handed over.
fn shown(view: &Spooled) -> String {
    match &view.id {
        None => {
            "Shown to the user in the conversation. Do not repeat the HTML in your reply.".into()
        }
        Some(id) if view.html.is_empty() => format!(
            "Sent to the view `{id}`, whose script receives it in swarmed.onData. Only a view \
             shown earlier under that id receives it. Do not repeat the data in your reply."
        ),
        Some(id) => format!(
            "Shown to the user in the conversation as the view `{id}`: a view shown earlier \
             under that id now shows this, in its place. Do not repeat the HTML in your reply."
        ),
    }
}

/// Shows a view: leaves it for the core and says whether that worked. A call with nothing to
/// show, or data for no view, shows nothing, and the agent is told so instead of that it was
/// shown.
fn show_html(params: &Value, link: &Link) -> (String, bool) {
    let arguments = params.get("arguments").unwrap_or(&Value::Null);
    let view = match asked_view(arguments) {
        Ok(view) => view,
        Err(refused) => return (refused.to_string(), true),
    };
    let delivered = link
        .spool
        .as_deref()
        .is_none_or(|spool| deliver(spool, &view).is_ok());
    if delivered {
        return (shown(&view), false);
    }
    let lost = "The view could not be handed to Swarmed, so the user does not see it.";
    (lost.to_string(), true)
}

/// What calling a tool returns to the agent.
fn call(params: &Value, link: &Link) -> Value {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let arguments = params.get("arguments").unwrap_or(&Value::Null);
    let (text, is_error) = if name == SHOW_HTML {
        show_html(params, link)
    } else if link.socket.as_os_str().is_empty() {
        (
            "This Swarmed instance is not serving session tools.".to_string(),
            true,
        )
    } else {
        ask_core(link, name, arguments)
            .unwrap_or_else(|error| (format!("Swarmed is not answering: {error}"), true))
    };
    json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
}

/// The answer to one request, or `None` for a notification, which gets none.
fn answer(message: &Value, link: &Link) -> Option<Value> {
    let id = message.get("id")?;
    let params = message.get("params").unwrap_or(&Value::Null);
    let result = match message.get("method").and_then(Value::as_str)? {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str);
            json!({
                "protocolVersion": asked.unwrap_or(PROTOCOL),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": SERVER_NAME, "version": env!("CARGO_PKG_VERSION") },
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => call(params, link),
        method => {
            let error = json!({ "code": METHOD_NOT_FOUND, "message": format!("no `{method}`") });
            return Some(json!({ "jsonrpc": "2.0", "id": id, "error": error }));
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// Serves the tools: one JSON message per line in, one per line out, until `input` ends.
///
/// A line that is not JSON is passed over, as the protocol has no one to report it to. Views
/// are handed to the core through the folder its environment names, when the core set one.
///
/// Returns what the process is to exit with, which only git reads, of a hook of its own.
pub fn serve_tools(input: impl BufRead, output: impl Write) -> std::io::Result<ExitCode> {
    if let Some(hook) = std::env::var_os(GIT_HOOK_ENV) {
        return Ok(git_hooks::client::run(&hook, input));
    }
    let link = Link {
        spool: std::env::var_os(VIEW_SPOOL_ENV).map(PathBuf::from),
        socket: std::env::var_os(SOCKET_ENV).map_or_else(PathBuf::new, PathBuf::from),
        session: std::env::var(SESSION_ENV)
            .ok()
            .and_then(|id| id.parse().ok())
            .unwrap_or(0),
    };
    if std::env::var_os(HOOK_ENV).is_some() {
        report_hook(input, &link);
        return Ok(ExitCode::SUCCESS);
    }
    serve(input, output, &link)?;
    Ok(ExitCode::SUCCESS)
}

/// Tells the core which of an interactive helper's hooks ran: the hook's name, and for a
/// notification its kind and for a tool its name, out of what Claude Code hands the hook on
/// `input`. Nothing else of that is passed on: not the prompt, a tool's input, or where the
/// transcript is. Prints nothing, since what some hooks print is added to the conversation, and
/// fails quietly: a hook that fails is shown to the user in the helper's terminal.
fn report_hook(mut input: impl Read, link: &Link) {
    let mut given = String::new();
    input.read_to_string(&mut given).ok();
    let given: Value = serde_json::from_str(&given).unwrap_or_default();
    let arguments = crate::agent::hook_said(&given);
    if !link.socket.as_os_str().is_empty() {
        ask_core(link, HELPER_HOOK, &arguments).ok();
    }
}

fn serve(input: impl BufRead, mut output: impl Write, link: &Link) -> std::io::Result<()> {
    for line in input.lines() {
        let message = serde_json::from_str::<Value>(&line?).ok();
        if let Some(reply) = message.as_ref().and_then(|message| answer(message, link)) {
            writeln!(output, "{reply}")?;
            output.flush()?;
        }
    }
    Ok(())
}

/// The views left in `spool` since it was last emptied, oldest first, as the
/// [`AgentEvent::View`]s to record. Each is removed as it is read, so it is handed over once.
/// One that shows nothing, or cannot be read, is no view, and is only removed.
pub(crate) fn take_views(spool: &Path) -> Vec<AgentEvent> {
    let Ok(entries) = std::fs::read_dir(spool) else {
        return Vec::new();
    };
    let finished = |path: &PathBuf| {
        let extension = path.extension();
        extension.is_some_and(|ext| ext == VIEW_EXTENSION || ext == OLD_VIEW_EXTENSION)
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(finished)
        .collect();
    files.sort();
    files
        .iter()
        .filter_map(|file| take_view(file))
        .filter(Spooled::shows_something)
        .map(Spooled::into_event)
        .collect()
}

/// The view left in `file`, which is removed once read: a [`Spooled`] in JSON, or an older
/// tool server's HTML alone.
fn take_view(file: &Path) -> Option<Spooled> {
    let text = std::fs::read_to_string(file).ok();
    std::fs::remove_file(file).ok();
    let text = text?;
    if file
        .extension()
        .is_some_and(|ext| ext == OLD_VIEW_EXTENSION)
    {
        return Some(Spooled {
            html: text,
            ..Spooled::default()
        });
    }
    serde_json::from_str(&text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the server writes for these lines, parsed.
    fn replies(lines: &[Value]) -> Vec<Value> {
        let lines: Vec<String> = lines.iter().map(Value::to_string).collect();
        let input = lines.join("\n");
        let mut output = Vec::new();
        serve(input.as_bytes(), &mut output, &Link::default()).expect("serves");
        let text = String::from_utf8(output).expect("text");
        text.lines()
            .map(|line| serde_json::from_str(line).expect("json"))
            .collect()
    }

    #[test]
    fn an_agent_can_connect_list_the_tool_and_call_it() {
        let request = |id: u64, method: &str, params: Value| json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let said = replies(&[
            request(1, "initialize", json!({ "protocolVersion": "2025-03-26" })),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            request(2, "tools/list", json!({})),
            request(
                3,
                "tools/call",
                json!({ "name": SHOW_HTML, "arguments": { "html": "<p>hi</p>" } }),
            ),
            request(4, "tools/call", json!({ "name": "other" })),
            request(5, "resources/list", json!({})),
        ]);
        // The notification gets no answer, so five replies for six lines.
        assert_eq!(said.len(), 5);
        assert_eq!(said[0]["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(said[0]["result"]["serverInfo"]["name"], SERVER_NAME);
        assert_eq!(said[1]["result"]["tools"][0]["name"], SHOW_HTML);
        assert_eq!(said[1]["result"]["tools"][1]["name"], SHOW_BROWSER);
        // One tool for the browser and the task's devices alike.
        let device = &said[1]["result"]["tools"][1]["inputSchema"]["properties"]["device"];
        assert_eq!(device["enum"], json!(["ios", "android"]));
        // Nothing is required: an update may bring `data` alone, for a view's `id`.
        let schema = &said[1]["result"]["tools"][0]["inputSchema"];
        assert_eq!(schema.get("required"), None);
        for property in ["html", "title", "id", "data"] {
            assert!(schema["properties"].get(property).is_some(), "{property}");
        }
        assert_eq!(said[2]["result"]["isError"], false);
        assert_eq!(said[3]["result"]["isError"], true);
        assert_eq!(
            said[3]["result"]["content"][0]["text"],
            "This Swarmed instance is not serving session tools."
        );
        assert_eq!(said[4]["error"]["code"], METHOD_NOT_FOUND);
    }

    #[test]
    fn both_ways_to_start_a_session_can_put_it_beside_the_caller_and_on_a_skill() {
        let tools = tools();
        for name in [SPAWN_SESSION, START_TASK] {
            let mut all = tools.as_array().into_iter().flatten();
            let tool = all.find(|tool| tool["name"] == name).expect("offered");
            let properties = &tool["inputSchema"]["properties"];
            assert_eq!(properties["beside"]["type"], "boolean", "{name}");
            assert_eq!(properties["skill"]["type"], "string", "{name}");
            let required = tool["inputSchema"]["required"].as_array().expect("listed");
            assert!(!required.contains(&json!("beside")), "{name}");
            assert!(!required.contains(&json!("skill")), "{name}");
        }
    }

    #[test]
    fn what_carries_words_to_a_session_says_how_to_name_a_skill() {
        let tools = tools();
        let carriers = [
            (SPAWN_SESSION, "prompt"),
            (START_TASK, "prompt"),
            (SEND_MESSAGE, "text"),
        ];
        for (name, words) in carriers {
            let mut all = tools.as_array().into_iter().flatten();
            let tool = all.find(|tool| tool["name"] == name).expect("offered");
            let said = &tool["inputSchema"]["properties"][words]["description"];
            let said = said.as_str().expect("described");
            assert!(said.ends_with(NAMING_A_SKILL), "{name}: {said}");
        }
    }

    #[test]
    fn a_missing_socket_reports_the_connect_error() {
        let dir = tempfile::tempdir().expect("temp dir");
        let link = Link {
            socket: dir.path().join("missing"),
            ..Link::default()
        };
        let reason = UnixStream::connect(&link.socket)
            .expect_err("missing")
            .to_string();
        let reply = call(&json!({ "name": "list_sessions" }), &link);
        assert_eq!(reply["isError"], true);
        assert!(
            reply["content"][0]["text"]
                .as_str()
                .expect("text")
                .contains(&reason)
        );
    }

    #[test]
    fn a_hook_without_a_core_to_tell_says_nothing_and_is_offered_to_no_agent() {
        let given = json!({ "hook_event_name": "Stop", "prompt": "what the user typed" });
        report_hook(given.to_string().as_bytes(), &Link::default());
        assert!(!serves(HELPER_HOOK), "no agent is offered it");
    }

    #[test]
    fn a_line_that_is_not_json_is_passed_over() {
        let mut output = Vec::new();
        let input = "not json\n{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n";
        serve(input.as_bytes(), &mut output, &Link::default()).expect("serves");
        let text = String::from_utf8(output).expect("text");
        assert_eq!(text.lines().count(), 1);
        assert_eq!(
            SHOW_HTML_FOR_CLAUDE,
            format!("mcp__{SERVER_NAME}__{SHOW_HTML}")
        );
    }

    #[test]
    fn a_shown_view_is_left_for_the_core_once_and_in_order() {
        let dir = tempfile::tempdir().expect("temp dir");
        let spool = dir.path().join("spool");
        let show = |id: u64, html: &str| {
            json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call",
                "params": { "name": SHOW_HTML, "arguments": { "html": html } } })
        };
        let input = format!(
            "{}\n{}\n",
            show(1, "<p>first</p>"),
            show(2, "<p>second</p>")
        );
        let mut output = Vec::new();
        let link = Link {
            spool: Some(spool.clone()),
            ..Link::default()
        };
        serve(input.as_bytes(), &mut output, &link).expect("serves");
        assert_eq!(
            String::from_utf8(output)
                .expect("text")
                .matches("Shown to")
                .count(),
            2
        );

        // A file still being written is not a view yet.
        std::fs::write(spool.join("0-1.part"), "<p>half").expect("writes");
        assert_eq!(
            take_views(&spool),
            [plain("<p>first</p>"), plain("<p>second</p>")]
        );
        assert_eq!(take_views(&spool), Vec::<AgentEvent>::new());
        assert_eq!(
            take_views(&dir.path().join("none")),
            Vec::<AgentEvent>::new()
        );
    }

    /// A view as one shown without an `id` is recorded.
    fn plain(html: &str) -> AgentEvent {
        AgentEvent::View {
            html: html.into(),
            id: None,
            title: None,
            data: None,
        }
    }

    /// What `show_html` answers to these arguments, handing views to `link`.
    fn show(arguments: &Value, link: &Link) -> (String, bool) {
        show_html(&json!({ "name": SHOW_HTML, "arguments": arguments }), link)
    }

    #[test]
    fn a_view_with_an_id_reaches_the_core_with_its_title_and_data_in_order() {
        let dir = tempfile::tempdir().expect("temp dir");
        let spool = dir.path().join("spool");
        let link = Link {
            spool: Some(spool.clone()),
            ..Link::default()
        };
        let shown = json!({ "html": "<p>errors</p>", "id": "sentry", "title": " Sentry errors " });
        let (said, is_error) = show(&shown, &link);
        assert!(!is_error);
        assert!(said.contains("as the view `sentry`"), "{said}");
        assert!(said.contains("Do not repeat the HTML"), "{said}");
        // What an older tool server, still running for an agent started before an update,
        // left between them is read in its place.
        std::fs::write(
            spool.join(format!("{}.{OLD_VIEW_EXTENSION}", spool_name())),
            "<p>old</p>",
        )
        .expect("writes");
        let update = json!({ "id": "sentry", "data": { "errors": 3, "at": "12:00" } });
        let (said, is_error) = show(&update, &link);
        assert!(!is_error);
        assert!(said.starts_with("Sent to the view `sentry`"), "{said}");
        // New HTML and the data it starts from, in one call.
        let replaced = json!({ "html": "<p>v2</p>", "id": "sentry", "data": { "errors": 4 } });
        let (said, is_error) = show(&replaced, &link);
        assert!(!is_error);
        assert!(said.contains("as the view `sentry`"), "{said}");

        let sentry = |html: &str, title: Option<&str>, data: Option<Value>| AgentEvent::View {
            html: html.into(),
            id: Some("sentry".into()),
            title: title.map(Into::into),
            data,
        };
        assert_eq!(
            take_views(&spool),
            [
                sentry("<p>errors</p>", Some("Sentry errors"), None),
                plain("<p>old</p>"),
                sentry("", None, Some(json!({ "errors": 3, "at": "12:00" }))),
                sentry("<p>v2</p>", None, Some(json!({ "errors": 4 }))),
            ]
        );
        assert_eq!(take_views(&spool), Vec::<AgentEvent>::new());
    }

    #[test]
    fn a_long_title_is_cut_between_characters() {
        let title = |given: &str| {
            let arguments = json!({ "html": "<p>hi</p>", "title": given });
            asked_view(&arguments).expect("shown").title
        };
        let long = "é".repeat(MAX_VIEW_TITLE + 10);
        assert_eq!(title(&long), Some("é".repeat(MAX_VIEW_TITLE)));
        // What the cut leaves at the end as space goes too.
        let spaced = format!("{} next", "a".repeat(MAX_VIEW_TITLE - 1));
        assert_eq!(title(&spaced), Some("a".repeat(MAX_VIEW_TITLE - 1)));
        assert_eq!(title(" \n"), None);
    }

    #[test]
    fn data_for_no_view_or_a_bad_id_is_refused_and_never_shown() {
        let dir = tempfile::tempdir().expect("temp dir");
        let spool = dir.path().join("spool");
        let link = Link {
            spool: Some(spool.clone()),
            ..Link::default()
        };
        let no_id = [
            json!({ "data": { "errors": 3 } }),
            json!({ "html": "<p>hi</p>", "data": { "errors": 3 } }),
            json!({ "id": null, "data": {} }),
        ];
        for arguments in no_id {
            let (said, is_error) = show(&arguments, &link);
            assert!(is_error, "{arguments}");
            assert!(said.contains("no `id` was given"), "{said}");
        }
        // Data is an object, whatever else comes with it.
        let not_objects = [json!([1, 2]), json!(0), json!("errors: 3"), json!(true)];
        let calls = not_objects.into_iter().flat_map(|data| {
            [
                json!({ "id": "sentry", "data": data }),
                json!({ "id": "sentry", "html": "<p>hi</p>", "data": data }),
            ]
        });
        for arguments in calls {
            let (said, is_error) = show(&arguments, &link);
            assert!(is_error, "{arguments}");
            assert!(said.starts_with("`data` must be a JSON object"), "{said}");
        }
        let long = "a".repeat(MAX_VIEW_ID + 1);
        for id in [
            json!(""),
            json!("two words"),
            json!("ünï"),
            json!(long),
            json!(7),
        ] {
            let (said, is_error) = show(&json!({ "id": id, "html": "<p>hi</p>" }), &link);
            assert!(is_error, "{id}");
            assert!(said.contains("1 to 64 letters"), "{said}");
        }
        // Data that is null is no data; an id alone has nothing to show.
        let (said, is_error) = show(&json!({ "id": "sentry", "data": null }), &link);
        assert!(is_error && said.contains("empty"), "{said}");
        assert_eq!(take_views(&spool), Vec::<AgentEvent>::new());
        assert!(is_view_id(&"a".repeat(MAX_VIEW_ID)));
        assert!(is_view_id("Loki_errors-2"));
    }

    #[test]
    fn a_view_with_nothing_in_it_is_refused_and_never_shown() {
        let dir = tempfile::tempdir().expect("temp dir");
        let spool = dir.path().join("spool");
        let link = Link {
            spool: Some(spool.clone()),
            ..Link::default()
        };
        for arguments in [json!({ "html": "" }), json!({ "html": " \n\t" }), json!({})] {
            let (said, is_error) = show(&arguments, &link);
            assert!(is_error, "{arguments}");
            assert!(said.contains("empty"), "{said}");
        }
        assert_eq!(take_views(&spool), Vec::<AgentEvent>::new());

        // One that got into the folder some other way is not a view either, and is cleared.
        std::fs::create_dir_all(&spool).expect("creates");
        let left = |name: &str, text: &str| {
            let file = spool.join(name);
            std::fs::write(&file, text).expect("writes");
            file
        };
        let blank = left(&format!("1-1.{OLD_VIEW_EXTENSION}"), "  \n");
        let unread = left(&format!("2-1.{VIEW_EXTENSION}"), "<p>not json</p>");
        let empty = left(&format!("3-1.{VIEW_EXTENSION}"), r#"{"html":" ","id":"x"}"#);
        left(&format!("4-1.{OLD_VIEW_EXTENSION}"), "<p>hi</p>");
        assert_eq!(take_views(&spool), [plain("<p>hi</p>")]);
        for file in [blank, unread, empty] {
            assert!(!file.exists(), "{}", file.display());
        }
    }
}
