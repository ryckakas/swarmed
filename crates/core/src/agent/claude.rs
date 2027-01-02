//! Drives the installed Claude Code CLI over its line-delimited JSON protocol.
//!
//! The protocol has no published specification, so this is the only module that knows its
//! shapes. A headless run is started with Claude Code's `Artifact` tools turned on
//! ([`ARTIFACT_ENV`]), which it otherwise offers only with its own screen; the artifacts a
//! session works with are reported for its header (`artifacts.rs`). Parsing is deliberately
//! loose: unknown message types become [`AgentEvent::Other`] and missing fields fall back to
//! defaults, because the CLI changes often.

use std::collections::{HashMap, VecDeque};
use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use tokio::process::{ChildStdin, Command};
use tokio::sync::mpsc;

use super::process::AgentProcess;
use super::{
    AgentBackend, AgentCommand, AgentEvent, AgentHandle, Answering, Auth, BackgroundState,
    HelperHeard, HelperLaunch, McpCall, McpServerInfo, ModelsAsking, RemoteState, SessionSpec,
    Supervision, TextAsked, TextKind, TextWay, UsageLimit,
};
use crate::accounts::CONFIG_DIR_ENV;
use crate::agent_setup::{default_tool_dirs, find_program};
use crate::error::{Error, Result};
use crate::mcp::{McpServer, McpTransport};
use crate::returned::Taking;

mod apps;
mod artifacts;
mod commands;
mod context;
mod models;
mod screens;
mod tokens;
// Read to take in a conversation started outside Swarmed (`outside.rs`).
pub(crate) mod transcripts;

pub(crate) use self::commands::CLAUDE_COMMANDS;

/// Runs sessions with the Claude Code CLI.
#[derive(Debug, Clone)]
pub struct ClaudeBackend {
    /// The `claude` executable; a bare name is looked up on `PATH`.
    pub program: PathBuf,
}

impl Default for ClaudeBackend {
    /// Uses `claude` from `PATH`, or the executable named by `SWARMED_CLAUDE_BIN`.
    fn default() -> Self {
        let program = std::env::var_os("SWARMED_CLAUDE_BIN");
        Self {
            program: program.map_or_else(|| PathBuf::from("claude"), PathBuf::from),
        }
    }
}

/// The model commit messages and pull requests are written on: Claude Code's smallest.
const WRITING_MODEL: &str = "haiku";

/// How long writing a commit message may take: the changes take longer to read than a prompt.
const COMMIT_TIMEOUT: Duration = Duration::from_secs(60);

/// The sign-in of a call on the account whose configuration directory is `account`: Claude
/// Code's own for none.
fn account_auth(account: Option<PathBuf>) -> Auth {
    account.map_or(Auth::Subscription, Auth::ConfigDir)
}

/// One call of Claude Code for a short text: all that its kind decides.
struct OneCall {
    command: Command,
    /// What it reads on its standard input, if anything.
    input: Option<String>,
    limit: Duration,
}

/// How Claude Code is asked for a short text: in one call, which uses the stored login of the
/// account it is made on, the CLI's own or one of `accounts.rs`, and nothing else of the user's
/// setup: no settings, no MCP servers, no tools, and no session is saved.
impl ClaudeBackend {
    /// What `asked` comes to, on the account whose configuration directory is `account`.
    fn written(&self, asked: TextAsked, account: Option<PathBuf>) -> Answering {
        let OneCall {
            command,
            input,
            limit,
        } = self.text_call(asked, &account_auth(account));
        match input {
            Some(input) => Box::pin(answer_to(command, input, limit)),
            None => Box::pin(answer(command, limit)),
        }
    }

    /// The call for `asked`, signed in as `auth` says. Commit messages and pull requests are
    /// written on Claude Code's smallest model, in the time that takes, whatever is asked for.
    ///
    /// What a guide or a side question is about comes on its standard input, with only a short
    /// prompt among its arguments: a pull request's diff or a long conversation can be far longer
    /// than one argument may be (128 KiB on Linux), and Claude Code reads up to 10 MB from its
    /// standard input.
    fn text_call(&self, asked: TextAsked, auth: &Auth) -> OneCall {
        let TextAsked {
            kind,
            instructions,
            input,
            model,
            limit,
        } = asked;
        let on = (model.as_deref(), auth);
        match kind {
            TextKind::Title => OneCall {
                command: self.asking(instructions, &input, on),
                input: None,
                limit,
            },
            TextKind::CommitMessage | TextKind::PullRequest => OneCall {
                command: self.asking(instructions, &input, (Some(WRITING_MODEL), auth)),
                input: None,
                limit: COMMIT_TIMEOUT,
            },
            TextKind::Guide => OneCall {
                command: self.asking(instructions, GUIDE_PROMPT, on),
                input: Some(input),
                limit,
            },
            TextKind::SideQuestion => OneCall {
                command: self.asking(instructions, SIDE_PROMPT, on),
                input: Some(input),
                limit,
            },
        }
    }

    /// One call under `instructions`, with nothing of the user's setup, on `model` or else on
    /// Claude Code's own default, signed in as `auth` says. No skill or command runs either:
    /// Claude Code reads a prompt that starts with `/` as one, even with no settings, and the
    /// model then answers with a stand-in for a tool call.
    fn asking(
        &self,
        instructions: &str,
        prompt: &str,
        (model, auth): (Option<&str>, &Auth),
    ) -> Command {
        let mut command = Command::new(self.resolved());
        command
            .arg("-p")
            .args(model.into_iter().flat_map(|model| ["--model", model]))
            .args(["--output-format", "text"])
            .args(["--setting-sources", "", "--strict-mcp-config"])
            .args(["--no-session-persistence", "--tools", ""])
            .arg("--disable-slash-commands")
            .args(["--system-prompt", instructions])
            .arg(prompt)
            .current_dir(std::env::temp_dir())
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        apply_auth(&mut command, auth, inherited());
        command
    }
}

/// What the call that writes a guide is asked in its arguments; the pull request comes on its
/// standard input.
const GUIDE_PROMPT: &str = "Write the guided reading of the pull request given on standard \
                            input, as your instructions say.";

/// What the call that answers a side question is asked in its arguments; the conversation, the
/// side chat and the question come on its standard input.
const SIDE_PROMPT: &str = "Answer the side question given on standard input, as your \
                           instructions say.";

/// What `command` printed, if it ended well within `limit`.
async fn answer(mut command: Command, limit: Duration) -> Option<String> {
    let output = tokio::time::timeout(limit, command.output()).await;
    let output = output.ok()?.ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// What `command` printed when given `input` on its standard input, if it ended well within
/// `limit`. The input is written while the output is read, so that a program that answers
/// before it has read everything is heard rather than waited on.
async fn answer_to(mut command: Command, input: String, limit: Duration) -> Option<String> {
    command.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut child = command.spawn().ok()?;
    let stdin = child.stdin.take();
    let writing = async move {
        if let Some(mut stdin) = stdin {
            // One that stopped reading fails on its own, and says nothing worth keeping.
            stdin.write_all(input.as_bytes()).await.ok();
        }
    };
    let output = tokio::time::timeout(limit, async move {
        let ((), output) = tokio::join!(writing, child.wait_with_output());
        output
    })
    .await;
    let output = output.ok()?.ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// How many commands and sub-agents in the foreground are kept, the latest: a turn waits on a
/// few at most, and Claude Code may say nothing of one that ends there.
const FOREGROUND_KEPT: usize = 256;

/// What is pending between messages: the inputs of permission requests, which have to be
/// echoed back when allowing, and the commands and sub-agents a call waits on, by task id,
/// each with the report of its start, which is told only if it moves to the background.
#[derive(Debug, Clone, Default)]
struct Pending {
    requests: Arc<Mutex<HashMap<String, Value>>>,
    foreground: Arc<Mutex<VecDeque<(String, AgentEvent)>>>,
    /// What is known of the MCP apps of the run (`apps.rs`).
    apps: Arc<Mutex<apps::Apps>>,
}

impl Pending {
    fn apps(&self) -> std::sync::MutexGuard<'_, apps::Apps> {
        self.apps.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn insert(&self, request_id: String, input: Value) {
        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(request_id, input);
    }

    fn take(&self, request_id: &str) -> Option<Value> {
        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(request_id)
    }

    /// Keeps the report of a task that started in the foreground.
    fn in_foreground(&self, task_id: &str, started: AgentEvent) {
        let mut kept = self
            .foreground
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        kept.push_back((task_id.to_string(), started));
        while kept.len() > FOREGROUND_KEPT {
            kept.pop_front();
        }
    }

    /// The report of task `task_id`'s start, if it started in the foreground and has not left
    /// it until now. It has now: it is forgotten.
    fn out_of_foreground(&self, task_id: &str) -> Option<AgentEvent> {
        let mut kept = self
            .foreground
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let at = kept.iter().position(|(id, _)| id == task_id)?;
        kept.remove(at).map(|(_, started)| started)
    }
}

fn permission_mode(supervision: Supervision) -> &'static str {
    match supervision {
        Supervision::Ask => "acceptEdits",
        Supervision::Auto => "auto",
        Supervision::Bypass => "bypassPermissions",
        Supervision::Plan => "plan",
    }
}

/// The arguments Claude Code is started with. `mcp_config` is the file its MCP servers are
/// written in: never the servers themselves, since anyone on the machine can read a
/// process's arguments and the servers come with their secrets.
fn args(spec: &SessionSpec, mcp_config: Option<&Path>) -> Vec<String> {
    let mut args: Vec<String> = [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        // Replies arrive piece by piece, as well as whole once finished.
        "--include-partial-messages",
        // After a turn, what the user is likely to say next, if Claude Code has a guess.
        "--prompt-suggestions",
        // Each message of the user's said back as Claude Code takes it in, which for one
        // written in the middle of a turn is where it was heard.
        "--replay-user-messages",
        "--permission-prompt-tool",
        "stdio",
        // Always explicit: the user's own default mode must not override the task's setting.
        "--permission-mode",
        permission_mode(spec.supervision),
    ]
    .map(String::from)
    .to_vec();
    let resumed = [
        spec.resume.clone().map(|id| ["--resume".to_string(), id]),
        // Claude Code takes it only with the conversation it is in.
        spec.resume
            .as_ref()
            .and_then(|_| spec.resume_at.clone())
            .map(|at| ["--resume-session-at".to_string(), at]),
    ];
    args.extend(resumed.into_iter().flatten().flatten());
    // A copy under a new id, which the `init` brings; the conversation resumed stays as it
    // was. Claude Code takes it only with the conversation it copies.
    if spec.fork && spec.resume.is_some() {
        args.push("--fork-session".to_string());
    }
    args.extend(session_flags(spec, mcp_config));
    args
}

/// The flags of what `spec` holds that every start of Claude Code takes, headless or with its
/// own screen: the model and effort, the compact window, the tool rules, Swarmed's guidance and
/// the file the MCP servers are written in, `mcp_config`, last, since that flag takes every
/// word after it that is no flag. The compact window goes as `--autocompact`, which holds for
/// this start alone and saves nothing to the user's settings (`compacting.rs`); none leaves
/// Claude Code on its own `auto`.
fn session_flags(spec: &SessionSpec, mcp_config: Option<&Path>) -> Vec<String> {
    let mut flags = vec![];
    let mut flag = |name: &str, value: Option<String>| {
        if let Some(value) = value {
            flags.extend([name.to_string(), value]);
        }
    };
    let joined = |rules: &[String]| (!rules.is_empty()).then(|| rules.join(","));
    flag("--model", spec.model.clone());
    flag(
        "--effort",
        spec.effort.map(|effort| effort.as_str().to_string()),
    );
    flag(
        "--autocompact",
        spec.compact_window.map(|tokens| tokens.to_string()),
    );
    flag("--allowedTools", joined(&spec.allowed_tools));
    flag("--disallowedTools", joined(&spec.disallowed_tools));
    flag("--append-system-prompt", spec.append_system_prompt.clone());
    flag(
        "--mcp-config",
        mcp_config.map(|file| file.to_string_lossy().into_owned()),
    );
    flags
}

/// The arguments Claude Code is started with as an interactive helper (`helpers.rs`): with its
/// own screen, not `-p`, which every flag of the headless protocol needs. What `spec` holds
/// goes in as for a headless start, `mcp_config` being the file its MCP servers are written
/// in, with the id Swarmed chose for its conversation (`SessionSpec::new_conversation`);
/// `hooks` is the settings that hold the hooks that say how its work stands, and `prompt` its
/// first message, after `--` so that one starting with `-` is no option.
fn helper_args(
    spec: &SessionSpec,
    mcp_config: Option<&Path>,
    hooks: &str,
    prompt: &str,
) -> Vec<String> {
    let mut args: Vec<String> = [
        // Always explicit: the user's own default mode must not override the task's setting.
        "--permission-mode",
        permission_mode(spec.supervision),
        "--settings",
        hooks,
    ]
    .map(String::from)
    .to_vec();
    let id = spec.new_conversation.clone();
    args.extend(
        id.map(|id| ["--session-id".to_string(), id])
            .into_iter()
            .flatten(),
    );
    args.extend(session_flags(spec, mcp_config));
    args.extend(["--".to_string(), prompt.to_string()]);
    args
}

/// The hooks that say how an interactive helper's work stands, each running `command`, as
/// the `--settings` JSON Claude Code takes. Claude Code adds them to the user's own. Each tells
/// the command which it is on its input (`hook_event_name`): it started, a turn began, it
/// waits for the user (a permission prompt, a question or a plan to approve), it works on, or
/// its turn ended.
fn helper_hooks(command: &str) -> String {
    let run = json!([{ "type": "command", "command": command, "timeout": 10 }]);
    let on = |matcher: Option<&str>| match matcher {
        Some(matcher) => json!([{ "matcher": matcher, "hooks": run }]),
        None => json!([{ "hooks": run }]),
    };
    json!({
        "hooks": {
            "SessionStart": on(None),
            "UserPromptSubmit": on(None),
            "PermissionRequest": on(None),
            "PreToolUse": on(Some("AskUserQuestion|ExitPlanMode")),
            "PostToolUse": on(None),
            "PostToolUseFailure": on(None),
            "Notification": on(Some(
                "permission_prompt|idle_prompt|elicitation_dialog|elicitation_url_dialog",
            )),
            "Stop": on(None),
            "StopFailure": on(None),
        }
    })
    .to_string()
}

/// What of one of its hooks' input, `given`, Swarmed's tool server passes on to the core: the
/// hook's name, and for a notification its kind and for a tool its name. Nothing else: not the
/// prompt, a tool's input, or where the transcript is.
pub(crate) fn hook_said(given: &Value) -> Value {
    let field = |key: &str| given.get(key).and_then(Value::as_str);
    json!({
        "event": field("hook_event_name"),
        "notification": field("notification_type"),
        "tool": field("tool_name"),
    })
}

/// What a hook says of a helper's work, from what `hook_said` passed on of it. Hooks
/// `helper_hooks` does not ask for, and kinds Swarmed does not know, say nothing.
fn hook_heard(said: &Value) -> Option<HelperHeard> {
    let word = |key: &str| said.get(key).and_then(Value::as_str);
    match word("event")? {
        "SessionStart" => Some(HelperHeard::Started),
        "UserPromptSubmit" => Some(HelperHeard::TurnBegan),
        "PermissionRequest" => Some(HelperHeard::Waits),
        // Its question and its plan are put to the user on its screen.
        "PreToolUse" => matches!(word("tool"), Some("AskUserQuestion" | "ExitPlanMode"))
            .then_some(HelperHeard::Waits),
        "PostToolUse" | "PostToolUseFailure" => Some(HelperHeard::Works),
        "Notification" => match word("notification")? {
            "permission_prompt" | "elicitation_dialog" | "elicitation_url_dialog" => {
                Some(HelperHeard::Waits)
            }
            // A turn the user stopped runs no `Stop` hook: this says it is over.
            "idle_prompt" => Some(HelperHeard::TurnEnded),
            _ => None,
        },
        "Stop" | "StopFailure" => Some(HelperHeard::TurnEnded),
        _ => None,
    }
}

/// What the files written for an agent are called, before a number that tells them apart.
const PRIVATE_FILE_PREFIX: &str = "swarmed-mcp-";

/// A file written for an agent to read, which holds secrets: only the user can read it, and
/// it is removed when this is dropped, which is when the agent's process is. Never handed over
/// on the command line instead, where `ps` shows it to anyone.
#[derive(Debug)]
struct PrivateFile(PathBuf);

impl PrivateFile {
    /// Writes `contents` to a new file for one run of an agent. In `folder`, which is the
    /// session's own, the files earlier runs left behind are removed first; without one the
    /// file goes among the system's temporary ones.
    fn write(folder: Option<&Path>, contents: &str) -> std::io::Result<Self> {
        static WRITTEN: AtomicU64 = AtomicU64::new(0);
        if let Some(folder) = folder {
            let mut private = std::fs::DirBuilder::new();
            private.recursive(true).mode(0o700).create(folder)?;
            remove_private_files(folder);
        }
        let number = WRITTEN.fetch_add(1, Ordering::Relaxed);
        let name = format!("{PRIVATE_FILE_PREFIX}{}-{number}.json", std::process::id());
        let file = Self(
            folder
                .map_or_else(std::env::temp_dir, Path::to_path_buf)
                .join(name),
        );
        // One of this name is left from a process long gone. Created anew, so that it is
        // never readable by anyone else, not even until its mode is set.
        std::fs::remove_file(&file.0).ok();
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true).mode(0o600);
        options.open(&file.0)?.write_all(contents.as_bytes())?;
        Ok(file)
    }
}

impl Drop for PrivateFile {
    fn drop(&mut self) {
        std::fs::remove_file(&self.0).ok();
    }
}

/// Removes the files written for earlier runs of an agent from a session's own `folder`.
fn remove_private_files(folder: &Path) {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let ours = |name: &OsStr| name.to_string_lossy().starts_with(PRIVATE_FILE_PREFIX);
    for entry in entries.filter(|entry| ours(&entry.file_name())) {
        std::fs::remove_file(entry.path()).ok();
    }
}

/// The servers as the `--mcp-config` JSON Claude Code takes, or `None` if there are none.
fn mcp_config(servers: &[McpServer]) -> Option<String> {
    let definition = |server: &McpServer| match &server.transport {
        McpTransport::Stdio { command, args, env } => {
            json!({ "type": "stdio", "command": command, "args": args, "env": env })
        }
        McpTransport::Http { url, headers } => {
            json!({ "type": "http", "url": url, "headers": headers })
        }
    };
    let by_name: serde_json::Map<String, Value> = servers
        .iter()
        .map(|server| (server.name.clone(), definition(server)))
        .collect();
    (!by_name.is_empty()).then(|| json!({ "mcpServers": by_name }).to_string())
}

/// The variable that has a headless Claude Code offer its `Artifact` tools (`Artifact`,
/// `ArtifactComments`, `ArtifactData`), which read, comment on and publish claude.ai artifacts
/// by their link, where the user's account allows them. Without it they come only with its own
/// screen, which is what interactive helpers were first made for (`helpers.rs`).
const ARTIFACT_ENV: &str = "CLAUDE_CODE_ARTIFACT";

/// The value of [`ARTIFACT_ENV`] a headless Claude Code is given: `own`, the one Swarmed itself
/// was started with, if any, which wins over the setting; else `1` where the user `wanted` the
/// tools (`Settings::claude_artifacts`); else none, which leaves them off. The child gets it set
/// explicitly, since `apply_auth` takes every inherited `CLAUDE` variable away.
fn artifact_flag(own: Option<OsString>, wanted: bool) -> Option<OsString> {
    own.or_else(|| wanted.then(|| OsString::from("1")))
}

/// Whether `value` of [`ARTIFACT_ENV`] turns the tools on, as Claude Code reads a variable that
/// switches something on: `1`, `true`, `yes` or `on`, whatever their case.
fn artifacts_on(value: &OsStr) -> bool {
    let value = value.to_string_lossy().trim().to_ascii_lowercase();
    matches!(value.as_str(), "1" | "true" | "yes" | "on")
}

/// What a Claude Code session started with its `Artifact` tools on is told of them: to use
/// them before anything else.
const ARTIFACTS: &str = "# claude.ai artifacts

Swarmed turns on Claude Code's `Artifact` tools in this session, where the user's account and \
Claude Code's version offer them. Read, comment on and publish a `claude.ai/artifact/…` link \
with `Artifact`, `ArtifactComments` and `ArtifactData`: not with the browser, which claude.ai \
turns away, nor with a connector.";

/// What a session is told of its `Artifact` tools when it is started with [`ARTIFACT_ENV`] at
/// `value`: [`ARTIFACTS`], or nothing when that value turns them off.
fn artifact_guidance_at(value: &OsStr) -> Option<&'static str> {
    artifacts_on(value).then_some(ARTIFACTS)
}

/// What the names of the variables start with that are kept from Claude Code
/// ([`kept_from_claude`], `Capabilities::never_given`).
pub(crate) const KEPT_FROM_CLAUDE: &[&str] = &["ANTHROPIC_", "CLAUDE"];

/// Whether a variable of `name` is kept from Claude Code: one that decides what it signs in
/// with or how it behaves, which stays as the chosen credentials and the user's own setup have
/// it. Neither a task's variables nor a repository's secrets of such a name reach it
/// (`configure/secret.rs` refuses to keep one for it).
pub(crate) fn kept_from_claude(name: &str) -> bool {
    KEPT_FROM_CLAUDE.iter().any(|start| name.starts_with(start))
}

/// The folder Claude Code keeps its temporary files in, such as what a background command
/// printed, when user `owner` runs it: one of each user's own.
pub(crate) fn temporary_folder(owner: u32) -> PathBuf {
    PathBuf::from(format!("/tmp/claude-{owner}"))
}

/// The names of the variables this process has, which a child would inherit.
pub(crate) fn inherited() -> impl Iterator<Item = OsString> {
    std::env::vars_os().map(|(name, _)| name)
}

/// Shapes the child's environment for the chosen credentials, `inherited` being the names of
/// the variables it would inherit: for an account's login (`accounts.rs`), its configuration
/// directory is set once every inherited one is taken away, `CLAUDE_CONFIG_DIR` among them.
pub(crate) fn apply_auth(
    command: &mut Command,
    auth: &Auth,
    inherited: impl Iterator<Item = OsString>,
) {
    if matches!(auth, Auth::Inherit) {
        return;
    }
    // Remove credentials and the markers of an enclosing Claude Code session, so the child
    // behaves the same whether Swarmed was started from a shell or from inside an agent.
    for name in inherited.filter(|name| kept_from_claude(&name.to_string_lossy())) {
        command.env_remove(name);
    }
    match auth {
        Auth::ApiKey(key) => {
            command.env("ANTHROPIC_API_KEY", key);
        }
        Auth::ConfigDir(dir) => {
            command.env(CONFIG_DIR_ENV, dir);
        }
        Auth::Subscription | Auth::Inherit => {}
    }
}

impl ClaudeBackend {
    /// The executable to start. A bare name is looked for where installers put programs as
    /// well as on the `PATH`, each time: an app started from the Dock has a shorter `PATH`
    /// than a shell, and Claude Code may have been installed since Swarmed was started.
    fn resolved(&self) -> PathBuf {
        let bare = self.program.components().count() == 1;
        let name = self.program.to_string_lossy();
        bare.then(|| find_program(&name, &default_tool_dirs()))
            .flatten()
            .unwrap_or_else(|| self.program.clone())
    }

    /// Why Claude Code could not be started, said so that someone who never installed it knows
    /// what is missing and what to do.
    fn not_started(&self, error: std::io::Error) -> Error {
        if error.kind() == std::io::ErrorKind::NotFound {
            return Error::ClaudeMissing(self.program.to_string_lossy().into_owned());
        }
        error.into()
    }
}

impl AgentBackend for ClaudeBackend {
    fn text_way(&self) -> TextWay {
        let claude = self.clone();
        TextWay::OwnCall(Box::new(move |asked, account| {
            claude.written(asked, account)
        }))
    }

    /// Asked with the account's stored login, as the call for a short text is (`models.rs`). Unlike
    /// that one it reads the account's settings, which hold an organisation's `availableModels`,
    /// and calls no model.
    fn models(&self, account: Option<PathBuf>) -> Option<ModelsAsking> {
        let program = self.resolved();
        let auth = account_auth(account);
        Some(Box::pin(
            async move { models::offered(&program, &auth).await },
        ))
    }

    fn interactive(&self) -> Option<PathBuf> {
        Some(self.resolved())
    }

    fn offers_helpers(&self) -> bool {
        true
    }

    fn artifact_guidance(&self, wanted: bool) -> Option<&'static str> {
        let flag = artifact_flag(std::env::var_os(ARTIFACT_ENV), wanted)?;
        artifact_guidance_at(&flag)
    }

    fn helper_heard(&self, said: &Value) -> Option<HelperHeard> {
        hook_heard(said)
    }

    fn helper(&self, spec: &SessionSpec, prompt: &str, hook: &str) -> Option<Result<HelperLaunch>> {
        let written = mcp_config(&spec.mcp_servers)
            .map(|servers| PrivateFile::write(spec.private_dir.as_deref(), &servers))
            .transpose();
        let servers = match written {
            Ok(servers) => servers,
            Err(error) => return Some(Err(error.into())),
        };
        let hooks = helper_hooks(hook);
        let args = helper_args(
            spec,
            servers.as_ref().map(|file| file.0.as_path()),
            &hooks,
            prompt,
        );
        // The task's own variables, except any that would decide what Claude Code signs in
        // with or how it behaves: it signs in as the user's own does in a terminal.
        let given = spec
            .env
            .0
            .iter()
            .filter(|(name, _)| !kept_from_claude(name));
        Some(Ok(HelperLaunch {
            program: self.resolved(),
            args,
            env: given.cloned().collect(),
            held: Box::new(servers),
        }))
    }

    fn start(&self, spec: SessionSpec) -> Result<AgentHandle> {
        let servers = mcp_config(&spec.mcp_servers)
            .map(|servers| PrivateFile::write(spec.private_dir.as_deref(), &servers))
            .transpose()?;
        let mut command = Command::new(self.resolved());
        command
            .args(args(&spec, servers.as_ref().map(|file| file.0.as_path())))
            .current_dir(&spec.cwd)
            .env("PATH", crate::shellenv::path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        // The task's own variables, except any that would decide what Claude Code signs in
        // with or how it behaves: those stay as `auth` and the user's own setup have them.
        let given = spec
            .env
            .0
            .iter()
            .filter(|(name, _)| !kept_from_claude(name));
        command.envs(given.map(|(name, value)| (name, value)));
        apply_auth(&mut command, &spec.auth, inherited());
        if let Some(flag) = artifact_flag(std::env::var_os(ARTIFACT_ENV), spec.artifacts) {
            command.env(ARTIFACT_ENV, flag);
        }

        let child = command.spawn().map_err(|error| self.not_started(error))?;
        let pid = child.id();
        let (process, stdin) = AgentProcess::follow(child)?;

        let (event_tx, events) = mpsc::unbounded_channel();
        let (commands, command_rx) = mpsc::unbounded_channel();
        let pending = Pending::default();
        // Requests of Swarmed's own, which the reading side raises and the writing side sends.
        let (asks, ask_rx) = mpsc::unbounded_channel();
        let writing = tokio::spawn(write_commands(
            stdin,
            (command_rx, ask_rx),
            (pending.clone(), event_tx.clone()),
        ));
        let reading = tokio::spawn(read_events((process, servers), event_tx, pending, asks));
        Ok(AgentHandle {
            events,
            commands,
            pid,
            tasks: vec![reading.abort_handle(), writing.abort_handle()],
        })
    }
}

/// Forwards the process's output as events until it exits, then reports the exit
/// (`process.rs`).
///
/// The process and the file its MCP servers are written in are held here, so both go when
/// this ends, however it ends: the process is killed if it still runs, the file removed.
async fn read_events(
    (mut process, _servers): (AgentProcess, Option<PrivateFile>),
    events: mpsc::UnboundedSender<AgentEvent>,
    pending: Pending,
    asks: mpsc::UnboundedSender<Value>,
) {
    let mut point = None;
    let mut started = false;
    let mut counts = tokens::Counts::default();
    let mut artifacts = artifacts::Calls::default();
    while let Some(line) = process.next_line().await {
        let parsed = serde_json::from_str::<Value>(&line).ok();
        let questions = parsed
            .as_ref()
            .map_or_else(Vec::new, |message| questions_after(message, &mut started));
        for question in questions {
            asks.send(question).ok();
        }
        let mut new_events = parsed.as_ref().map_or_else(Vec::new, |message| {
            let mut said: Vec<AgentEvent> = resume_point(message, &mut point).into_iter().collect();
            said.extend(parse_message(message, &pending));
            artifacts.read(message, &mut said);
            counts.read(message, &mut said);
            said
        });
        let (app_questions, app_events) = parsed
            .as_ref()
            .map_or_else(Default::default, |message| pending.apps().after(message));
        for question in app_questions {
            asks.send(question).ok();
        }
        new_events.extend(app_events);
        if new_events
            .into_iter()
            .any(|event| events.send(event).is_err())
        {
            // Nobody is listening any more; dropping `process` kills it.
            return;
        }
    }
    events.send(process.exited().await).ok();
}

/// Turns commands into protocol lines. Ends, closing stdin and so the process, when the
/// command channel is dropped.
async fn write_commands(
    mut stdin: ChildStdin,
    (mut commands, mut asks): (
        mpsc::UnboundedReceiver<AgentCommand>,
        mpsc::UnboundedReceiver<Value>,
    ),
    (pending, answers): (Pending, mpsc::UnboundedSender<AgentEvent>),
) {
    let mut requests = 0_u64;
    loop {
        let line = tokio::select! {
            command = commands.recv() => command.map(|c| command_line(c, &pending, &mut requests)),
            Some(ask) = asks.recv() => Some(Ok(ask)),
        };
        let Some(line) = line else {
            break;
        };
        // A command this Claude Code cannot be sent safely is answered here instead.
        let line = match line {
            Ok(line) => line,
            Err(answer) => {
                answers.send(*answer).ok();
                continue;
            }
        };
        let mut bytes = line.to_string().into_bytes();
        bytes.push(b'\n');
        if stdin.write_all(&bytes).await.is_err() || stdin.flush().await.is_err() {
            break;
        }
    }
}

/// What to ask the CLI once it has sent `message`. As a turn starts (Claude Code says `init`
/// with every one), which model and effort it really runs with, since a default says neither,
/// and what extra usage stands at; at the first of the run, `started` still false, how full
/// the context window is too (`context.rs`). After a turn, the model and effort again, as
/// either can have changed, and how full the context window has become; after a compaction,
/// how full it is now, which an automatic one in the middle of a turn changes long before the
/// turn ends. Extra usage again whenever a usage report says it pays for this turn, which is
/// when its amount moves.
fn questions_after(message: &Value, started: &mut bool) -> Vec<Value> {
    match (kind_of(message, "type"), kind_of(message, "subtype")) {
        (Some("system"), Some("init")) => {
            let mut asked = vec![settings_request(), usage_request()];
            if !std::mem::replace(started, true) {
                asked.push(context::request());
            }
            asked
        }
        (Some("system"), Some("compact_boundary")) => vec![context::request()],
        (Some("result"), _) => vec![context::request(), settings_request()],
        (Some("rate_limit_event"), _) if on_extra_usage(message) => vec![usage_request()],
        _ => vec![],
    }
}

/// Whether a usage report says the turn is paid for by extra usage.
fn on_extra_usage(message: &Value) -> bool {
    let flag = |name: &str| {
        message
            .pointer(&format!("/rate_limit_info/{name}"))
            .and_then(Value::as_bool)
            == Some(true)
    };
    flag("isUsingOverage") || flag("overageInUse")
}

/// The id of the request that asks what the account's usage stands at.
const USAGE_REQUEST: &str = "swarmed-usage";

/// Asks for the account's usage without the scan of local transcripts that would come with
/// it otherwise: only the plan's figures are wanted, and the scan reads a week of them.
fn usage_request() -> Value {
    json!({
        "type": "control_request",
        "request_id": USAGE_REQUEST,
        "request": { "subtype": "get_usage", "skip_behaviors": true },
    })
}

/// What Claude Code answered to one of Swarmed's own requests: the state of the context
/// window, the settings in use, the account's usage, or a screen. The `/usage` screen carries
/// the account's usage too, which is read from it as well, so that what the user last saw
/// is what the context card shows. The `/memory` screen names the auto-memory folder, which
/// comes before the screen, so that it is kept by the time the screen is shown.
fn parse_answer(message: &Value) -> Vec<AgentEvent> {
    let known = context::answer(message)
        .or_else(|| parse_applied(message))
        .or_else(|| parse_remote_answer(message))
        .or_else(|| parse_background_answer(message));
    if let Some(event) = known {
        return vec![event];
    }
    if answers(message, USAGE_REQUEST) {
        return usage_figures(message);
    }
    let Some(screen) = screens::parse(message) else {
        return vec![];
    };
    let command = match &screen {
        AgentEvent::Screen { command, .. } => command.as_str(),
        _ => "",
    };
    let (before, after) = match command {
        "usage" => (vec![], usage_figures(message)),
        "memory" => (memory_folder(message).into_iter().collect(), vec![]),
        _ => (vec![], vec![]),
    };
    before
        .into_iter()
        .chain(std::iter::once(screen))
        .chain(after)
        .collect()
}

/// The auto-memory folder the `/memory` screen names: the one of kind `auto`, or, from a Claude
/// Code that gives no kinds, the one its label calls so. Only a whole path is taken.
fn memory_folder(message: &Value) -> Option<AgentEvent> {
    let folders = message.pointer("/response/response/folders")?.as_array()?;
    let kinded = folders.iter().any(|folder| folder.get("kind").is_some());
    let (key, wanted) = if kinded {
        ("kind", "auto")
    } else {
        ("label", AUTO_MEMORY_LABEL)
    };
    let folder = folders
        .iter()
        .find(|folder| str_of(folder, key) == wanted)?;
    let path = str_of(folder, "path");
    let whole = Path::new(&path).is_absolute();
    whole.then_some(AgentEvent::MemoryFolder { path })
}

/// What Claude Code labels its auto-memory folder with on the `/memory` screen.
const AUTO_MEMORY_LABEL: &str = "Open auto-memory folder";

/// Whether `message` is the answer to the request `id`.
fn answers(message: &Value, id: &str) -> bool {
    message
        .get("response")
        .is_some_and(|response| kind_of(response, "request_id") == Some(id))
}

/// The plan's usage limits and the extra usage in an answer to `get_usage`, those it gives in
/// a shape known here. An answer that gives neither, such as an error, gives nothing.
///
/// Claude Code marks this request experimental, so a shape it does not have is no answer.
/// Only these figures are read: the rest of the answer, such as the plan and what the
/// account's sessions cost, is not kept, passed on or logged.
fn usage_figures(message: &Value) -> Vec<AgentEvent> {
    let Some(rate_limits) = message.pointer("/response/response/rate_limits") else {
        return vec![];
    };
    [parse_limits(rate_limits), parse_extra_usage(rate_limits)]
        .into_iter()
        .flatten()
        .collect()
}

/// The plan's usage limits, as `/usage` lists them; `None` without one in a known shape.
fn parse_limits(rate_limits: &Value) -> Option<AgentEvent> {
    let limits: Vec<UsageLimit> = rate_limits
        .get("limits")?
        .as_array()?
        .iter()
        .filter_map(parse_limit)
        .collect();
    (!limits.is_empty()).then_some(AgentEvent::UsageLimits { limits })
}

fn parse_limit(row: &Value) -> Option<UsageLimit> {
    Some(UsageLimit {
        kind: kind_of(row, "kind")?.to_string(),
        model: row
            .pointer("/scope/model/display_name")
            .and_then(Value::as_str)
            .map(str::to_string),
        percent: u32::from(screens::percent(row.get("percent"))?),
        resets_at: kind_of(row, "resets_at").map(str::to_string),
        severity: kind_of(row, "severity").unwrap_or("normal").to_string(),
    })
}

/// The extra usage in a known shape, or that there is none: a plan without it has `null`, and an
/// account it is off for has no amounts, or no currency to show one in. That is said, and not
/// passed over, since the figures of the subscription signed in to before would stand otherwise.
/// Extra usage that is on in a shape not known here is nothing.
fn parse_extra_usage(rate_limits: &Value) -> Option<AgentEvent> {
    let extra = rate_limits.get("extra_usage")?;
    let off = extra.get("is_enabled").and_then(Value::as_bool) == Some(false);
    extra_usage_figures(extra)
        .or_else(|| (extra.is_null() || off).then_some(AgentEvent::NoExtraUsage))
}

/// What is spent on extra usage and its cap, if `extra` gives them.
fn extra_usage_figures(extra: &Value) -> Option<AgentEvent> {
    Some(AgentEvent::ExtraUsage {
        enabled: extra.get("is_enabled").and_then(Value::as_bool)?,
        used: extra.get("used_credits").and_then(Value::as_u64)?,
        limit: extra.get("monthly_limit").and_then(Value::as_u64),
        currency: kind_of(extra, "currency")?.to_string(),
        decimals: extra
            .get("decimal_places")
            .and_then(Value::as_u64)
            .and_then(|digits| u32::try_from(digits).ok())
            .unwrap_or(2),
        limit_reached: extra.get("spend_limit_reached").and_then(Value::as_bool) == Some(true),
    })
}

/// The id of the request that asks which settings the CLI runs with.
const SETTINGS_REQUEST: &str = "swarmed-settings";

fn settings_request() -> Value {
    json!({
        "type": "control_request",
        "request_id": SETTINGS_REQUEST,
        "request": { "subtype": "get_settings" },
    })
}

/// The next message Claude Code suggests, unless it is blank.
fn parse_suggestion(message: &Value) -> Option<AgentEvent> {
    let text = kind_of(message, "suggestion")?.trim();
    (!text.is_empty()).then(|| AgentEvent::Suggestion {
        text: text.to_string(),
    })
}

/// The answer to [`settings_request`], if `message` is one.
///
/// Only the model and the effort are read. The rest of the answer is the user's whole Claude
/// Code configuration, environment included: it is not kept, passed on or logged.
fn parse_applied(message: &Value) -> Option<AgentEvent> {
    let response = message.get("response")?;
    if kind_of(response, "request_id") != Some(SETTINGS_REQUEST) {
        return None;
    }
    let applied = response.pointer("/response/applied")?;
    Some(AgentEvent::Applied {
        model: kind_of(applied, "model")?.to_string(),
        effort: kind_of(applied, "effort").map(String::from),
    })
}

/// What a Claude Code that cannot call a tool for an app with its own check says to one.
const CANNOT_CALL: &str = "this version of Claude Code cannot call a tool for an app; \
    update it to call one";

/// The line that tells Claude Code `command`, or, for one it cannot be told, the answer to
/// it: a tool called for an app, by a Claude Code that would not check it as the agent's own
/// call, is refused at once rather than left waiting.
fn command_line(
    command: AgentCommand,
    pending: &Pending,
    requests: &mut u64,
) -> std::result::Result<Value, Box<AgentEvent>> {
    let AgentCommand::CallTool {
        call,
        server,
        tool,
        arguments,
    } = &command
    else {
        return Ok(protocol_line(command, pending, requests));
    };
    let refused = || {
        Box::new(AgentEvent::AppCalled {
            call: *call,
            result: None,
            error: Some(CANNOT_CALL.to_string()),
        })
    };
    pending
        .apps()
        .call(*call, (server, tool), arguments)
        .ok_or_else(refused)
}

fn protocol_line(command: AgentCommand, pending: &Pending, requests: &mut u64) -> Value {
    match command {
        AgentCommand::UserMessage(text) => json!({
            "type": "user",
            "message": { "role": "user", "content": text },
        }),
        AgentCommand::Allow { request_id } => {
            let input = pending.take(&request_id).unwrap_or_else(|| json!({}));
            control_response(
                &request_id,
                &json!({ "behavior": "allow", "updatedInput": input }),
            )
        }
        AgentCommand::Answer {
            request_id,
            answers,
        } => {
            // The questions go back as they came, with the answers beside them.
            let mut input = pending.take(&request_id).unwrap_or_else(|| json!({}));
            if let Some(input) = input.as_object_mut() {
                input.insert("answers".to_string(), json!(answers));
            }
            control_response(
                &request_id,
                &json!({ "behavior": "allow", "updatedInput": input }),
            )
        }
        AgentCommand::Deny { request_id, reason } => {
            pending.take(&request_id);
            control_response(
                &request_id,
                &json!({ "behavior": "deny", "message": reason }),
            )
        }
        AgentCommand::Interrupt => control_request(requests, &json!({ "subtype": "interrupt" })),
        // A null model puts the CLI back on its own default.
        AgentCommand::SetModel(model) => {
            control_request(requests, &json!({ "subtype": "set_model", "model": model }))
        }
        AgentCommand::SetSupervision(supervision) => {
            let mode = permission_mode(supervision);
            control_request(
                requests,
                &json!({ "subtype": "set_permission_mode", "mode": mode }),
            )
        }
        AgentCommand::StopBackground { task_id } => control_request(
            requests,
            &json!({ "subtype": "stop_task", "task_id": task_id }),
        ),
        AgentCommand::SendToBackground { tool_use_id } => {
            background_request(tool_use_id.as_deref())
        }
        AgentCommand::Show(kind) => screens::request(kind),
        AgentCommand::AskUsage => usage_request(),
        AgentCommand::RemoteControl { on, name, reattach } => {
            remote_control_request(on, &name, reattach.as_deref())
        }
        // Told by `command_line`, which knows whether it can be.
        AgentCommand::CallTool { .. } => Value::Null,
    }
}

/// The id of a request that sends work to the background. One for a single call is followed
/// by `:` and the call's id, so that its answer says which call it is about.
const BACKGROUND_REQUEST: &str = "swarmed-background";

/// Sends the command or sub-agent that call `tool_use_id` waits on to the background, or with
/// `None` every one that a call waits on, as Ctrl+B does in Claude Code's terminal.
fn background_request(tool_use_id: Option<&str>) -> Value {
    let (request_id, request) = match tool_use_id {
        Some(id) => (
            format!("{BACKGROUND_REQUEST}:{id}"),
            json!({ "subtype": "background_tasks", "tool_use_id": id }),
        ),
        None => (
            BACKGROUND_REQUEST.to_string(),
            json!({ "subtype": "background_tasks" }),
        ),
    };
    json!({
        "type": "control_request",
        "request_id": request_id,
        "request": request,
    })
}

/// Claude Code's answer to [`background_request`], if `message` is one. Asked about one call,
/// it says whether that call's work went; asked about every call, it only takes the request.
/// What it says when it refuses is passed on, except where only its version is to blame.
fn parse_background_answer(message: &Value) -> Option<AgentEvent> {
    let response = message.get("response")?;
    let rest = kind_of(response, "request_id")?.strip_prefix(BACKGROUND_REQUEST)?;
    let tool_use_id = match rest {
        "" => None,
        call => Some(call.strip_prefix(':')?.to_string()),
    };
    if kind_of(response, "subtype") != Some("success") {
        let said = kind_of(response, "error").unwrap_or("Claude Code gave no reason");
        let refused = if said.contains("Unsupported control request subtype") {
            "this version of Claude Code cannot send work to the background: update it".to_string()
        } else {
            said.to_string()
        };
        return Some(AgentEvent::SentToBackground {
            tool_use_id,
            moved: false,
            refused: Some(refused),
        });
    }
    let went = response
        .pointer("/response/backgrounded")
        .and_then(Value::as_bool);
    Some(AgentEvent::SentToBackground {
        moved: went.unwrap_or_else(|| tool_use_id.is_none()),
        tool_use_id,
        refused: None,
    })
}

/// The id of the request that turns Remote Control on, which its answer is known by.
const REMOTE_ON_REQUEST: &str = "swarmed-remote-control";

/// The id of the request that turns it off, whose answer says nothing worth hearing.
const REMOTE_OFF_REQUEST: &str = "swarmed-remote-control-off";

/// Turns Remote Control on or off, which Claude Code offers a host that runs it without its
/// screen, as the Agent SDK's `enableRemoteControl` does. Its session on claude.ai is kept when
/// the process ends (`keep_session_on_exit`), so that the next run can attach to it again
/// (`reattach_session_id`) instead of listing the same session there twice.
fn remote_control_request(on: bool, name: &str, reattach: Option<&str>) -> Value {
    if !on {
        return json!({
            "type": "control_request",
            "request_id": REMOTE_OFF_REQUEST,
            "request": { "subtype": "remote_control", "enabled": false },
        });
    }
    let mut request = json!({
        "subtype": "remote_control",
        "enabled": true,
        "name": name,
        "keep_session_on_exit": true,
    });
    if let (Some(id), Some(fields)) = (reattach, request.as_object_mut()) {
        fields.insert("reattach_session_id".to_string(), json!(id));
    }
    json!({
        "type": "control_request",
        "request_id": REMOTE_ON_REQUEST,
        "request": request,
    })
}

/// Claude Code's answer to turning Remote Control on, if `message` is one: where the session
/// is on claude.ai, or why it could not be turned on.
fn parse_remote_answer(message: &Value) -> Option<AgentEvent> {
    let response = message.get("response")?;
    if kind_of(response, "request_id") != Some(REMOTE_ON_REQUEST) {
        return None;
    }
    if kind_of(response, "subtype") != Some("success") {
        let said = kind_of(response, "error").unwrap_or("Claude Code gave no reason");
        return Some(remote(RemoteState::Failed, Some(said)));
    }
    let answer = response.get("response");
    let field = |name: &str| {
        answer
            .and_then(|answer| kind_of(answer, name))
            .map(String::from)
    };
    Some(AgentEvent::RemoteControl {
        state: RemoteState::On,
        url: field("session_url"),
        remote_id: field("bridge_session_id"),
        detail: None,
    })
}

/// How Remote Control stands, as Claude Code reports each change: `ready` and `connected`
/// when it can be reached; `failed`, which is for good unless its kind says it is not and it
/// tries again; `policy_disabled` when the organisation's policy turned it off; anything else
/// is a connection it is trying to get back.
fn parse_bridge_state(message: &Value) -> Option<AgentEvent> {
    let detail = kind_of(message, "detail").filter(|detail| !detail.is_empty());
    let for_good = message
        .get("failure_kind")
        .and_then(Value::as_str)
        .is_none_or(|kind| kind == "terminal");
    let state = match kind_of(message, "state")? {
        "ready" | "connected" => RemoteState::On,
        "failed" if for_good => RemoteState::Failed,
        "policy_disabled" => RemoteState::Failed,
        _ => RemoteState::Reconnecting,
    };
    Some(remote(state, detail))
}

fn remote(state: RemoteState, detail: Option<&str>) -> AgentEvent {
    AgentEvent::RemoteControl {
        state,
        url: None,
        remote_id: None,
        detail: detail.map(String::from),
    }
}

/// A request of our own to the CLI; each needs an id it has not seen.
fn control_request(requests: &mut u64, request: &Value) -> Value {
    *requests += 1;
    json!({
        "type": "control_request",
        "request_id": format!("swarmed-{requests}"),
        "request": request,
    })
}

fn control_response(request_id: &str, response: &Value) -> Value {
    json!({
        "type": "control_response",
        "response": { "subtype": "success", "request_id": request_id, "response": response },
    })
}

fn str_of(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn kind_of<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

/// Where Claude Code's record of the conversation stands as a turn ends. `point` holds the id
/// of the latest message of the session's own agent in the turn under way: an answer, or the
/// result of one of its tools. The turn's end says it, before the end itself, so that it is
/// recorded in the turn it ends and never after a message sent the moment that turn is over.
/// A turn in which nothing was kept, such as one that failed before a word, says none.
fn resume_point(message: &Value, point: &mut Option<String>) -> Option<AgentEvent> {
    let kind = kind_of(message, "type")?;
    if kind == "result" {
        return point.take().map(|uuid| AgentEvent::ResumePoint { uuid });
    }
    let own = message.get("parent_tool_use_id").is_none_or(Value::is_null);
    // A message of the user's said back comes before the turn's own, and is not the agent's.
    let replay = message.get("isReplay").and_then(Value::as_bool) == Some(true);
    let kept = matches!(kind, "assistant" | "user") && own && !replay;
    if let Some(uuid) = kind_of(message, "uuid").filter(|_| kept) {
        *point = Some(uuid.to_string());
    }
    None
}

/// Maps one protocol message to zero or more events.
fn parse_message(message: &Value, pending: &Pending) -> Vec<AgentEvent> {
    match kind_of(message, "type").unwrap_or_default() {
        "system" => parse_system(message, pending),
        "assistant" => terminal_only(message).map_or_else(
            || {
                let said = content_blocks(message).filter_map(parse_assistant_block);
                said.map(|event| of_sub_agent(message, event)).collect()
            },
            |refused| vec![refused],
        ),
        "user" if message.get("isReplay").and_then(Value::as_bool) == Some(true) => {
            heard(message).into_iter().collect()
        }
        "user" => {
            let results = content_blocks(message).filter_map(parse_tool_result);
            let mut events = Vec::new();
            for result in results {
                let output = started_in_background(&result);
                events.push(of_sub_agent(message, result));
                events.extend(output);
            }
            events
        }
        "control_request" => vec![parse_control_request(message, pending)],
        "control_cancel_request" => withdraw(message, pending),
        "stream_event" => text_delta(message)
            .into_iter()
            .chain(context::now(message))
            .collect(),
        "rate_limit_event" => vec![parse_rate_limit(message)],
        "result" => vec![AgentEvent::TurnDone {
            is_error: message
                .get("is_error")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            result: kind_of(message, "result").map(String::from),
            cost_usd: message.get("total_cost_usd").and_then(Value::as_f64),
            duration_ms: None,
            // What the turn's requests used is counted as they stream (`tokens`).
            tokens: None,
        }],
        "prompt_suggestion" => parse_suggestion(message).into_iter().collect(),
        // The replies to our own control requests that are of use.
        "control_response" => parse_answer(message),
        _ => vec![AgentEvent::Other {
            raw: message.clone(),
        }],
    }
}

/// What one of Claude Code's `system` messages says: that it started, how Remote Control
/// stands, that it compacts or compacted the conversation, or what became of a task it runs.
/// Hook activity, thinking-token counters and the like are not shown.
fn parse_system(message: &Value, pending: &Pending) -> Vec<AgentEvent> {
    let said = match kind_of(message, "subtype") {
        Some("init") => Some(parse_init(message)),
        Some("bridge_state") => parse_bridge_state(message),
        Some("compact_boundary") => Some(compacted(message)),
        Some("status") => compacting(message),
        _ => parse_background(message, pending),
    };
    said.into_iter().collect()
}

/// The compaction a `compact_boundary` reports: whether Claude Code compacted by itself
/// (`trigger` `auto`) or was asked to (`manual`), with `pre_tokens`, the whole context before,
/// and, where it says them, `post_tokens`, the conversation's messages alone after: the two
/// count different things, and the context figure asked for after the boundary is the one to
/// compare.
fn compacted(message: &Value) -> AgentEvent {
    let metadata = message.get("compact_metadata");
    let tokens = |key: &str| metadata.and_then(|said| said.get(key)?.as_u64());
    AgentEvent::Compacted {
        auto: metadata.and_then(|said| kind_of(said, "trigger")) == Some("auto"),
        before: tokens("pre_tokens"),
        after: tokens("post_tokens"),
    }
}

/// Whether Claude Code compacts the conversation now, from its `status` message: `compacting`
/// while it does, none once it is done. A status of another kind says nothing of it. A
/// `status: null` that ends something else also gives `Compacting { running: false }`, which
/// is harmless: it is only shown, and says nothing compacts.
fn compacting(message: &Value) -> Option<AgentEvent> {
    let running = match message.get("status") {
        None | Some(Value::Null) => false,
        Some(status) if status.as_str() == Some("compacting") => true,
        Some(_) => return None,
    };
    Some(AgentEvent::Compacting { running })
}

/// A command sent to Claude Code that only opens a screen in its terminal, such as `/vim`.
/// Run without one, Claude Code answers for the command itself, with no model, and marks the
/// answer `unavailable_headless`. Its words start with the command as it was typed, so that
/// any such command is known, and none needs naming here. `None` for any other message.
fn terminal_only(message: &Value) -> Option<AgentEvent> {
    let outcome = message.pointer("/local_command_outcome/kind");
    if outcome.and_then(Value::as_str) != Some("unavailable_headless") {
        return None;
    }
    let said = content_blocks(message).find_map(|block| kind_of(block, "text"))?;
    let command = said.strip_prefix('/')?.split_whitespace().next()?;
    Some(AgentEvent::TerminalOnly {
        command: command.to_string(),
    })
}

/// `event` as it is, or marked as a sub-agent's if the message it came in belongs to one:
/// Claude Code names the tool call that started the sub-agent on each of its messages.
fn of_sub_agent(message: &Value, event: AgentEvent) -> AgentEvent {
    match kind_of(message, "parent_tool_use_id") {
        Some(parent) => AgentEvent::Sub {
            parent: parent.to_string(),
            event: Box::new(event),
        },
        None => event,
    }
}

/// What Claude Code says of the commands and sub-agents it runs as tasks: that one started,
/// moved to the background, or ended. One that a call waits on, in the foreground, is no work
/// left running: its start is kept here and told only if it moves to the background, and its
/// end in the foreground, which that call's result says, is not told at all. Its other system
/// messages, hooks and counters, are not shown.
fn parse_background(message: &Value, pending: &Pending) -> Option<AgentEvent> {
    let task_id = kind_of(message, "task_id")?;
    match kind_of(message, "subtype")? {
        "task_started" => {
            let started = task_report(message, BackgroundState::Running);
            let waited_on = message.get("is_backgrounded").and_then(Value::as_bool) == Some(false);
            if !waited_on {
                return Some(started);
            }
            pending.in_foreground(task_id, started);
            None
        }
        "task_updated" => moved_to_background(task_id, message.get("patch")?, pending),
        "task_notification" => {
            let state = match kind_of(message, "status")? {
                "completed" => BackgroundState::Completed,
                "stopped" | "killed" => BackgroundState::Stopped,
                _ => BackgroundState::Failed,
            };
            let in_foreground = pending.out_of_foreground(task_id).is_some();
            (!in_foreground).then(|| task_report(message, state))
        }
        _ => None,
    }
}

/// A report of a task as Claude Code describes it in `message`.
fn task_report(message: &Value, state: BackgroundState) -> AgentEvent {
    AgentEvent::Background {
        task_id: str_of(message, "task_id"),
        description: str_of(message, "description"),
        kind: str_of(message, "task_type"),
        state,
        summary: kind_of(message, "summary").map(String::from),
        tool_use_id: kind_of(message, "tool_use_id").map(String::from),
        // Claude Code names an empty file for a task that writes none.
        output_file: kind_of(message, "output_file")
            .filter(|file| !file.is_empty())
            .map(String::from),
        moved: false,
        unstoppable: false,
    }
}

/// A task that ran in the foreground and now runs in the background, if `patch`, a change to
/// task `task_id`, says it moved there: reported as it started, now running in the
/// background. Any other change is not told.
fn moved_to_background(task_id: &str, patch: &Value, pending: &Pending) -> Option<AgentEvent> {
    if patch.get("is_backgrounded").and_then(Value::as_bool) != Some(true) {
        return None;
    }
    let started = pending.out_of_foreground(task_id);
    let bare = || AgentEvent::Background {
        task_id: task_id.to_string(),
        description: str_of(patch, "description"),
        kind: String::new(),
        state: BackgroundState::Running,
        summary: None,
        tool_use_id: None,
        output_file: None,
        moved: true,
        unstoppable: false,
    };
    let mut report = started.unwrap_or_else(bare);
    if let AgentEvent::Background { moved, .. } = &mut report {
        *moved = true;
    }
    Some(report)
}

/// How Claude Code starts a `Bash` call's result when the command goes on in the background,
/// each with whether it ran in the foreground first and was moved there.
const IN_BACKGROUND: [(&str, bool); 2] = [
    ("Command running in background with ID: ", false),
    ("Command was manually backgrounded by user with ID: ", true),
];

/// Claude Code's word, in a `Bash` call's result, that the command goes on in the background
/// and where what it prints goes: "Command running in background with ID: bzufoxos3. Output
/// is being written to: /private/tmp/claude-501/.../bzufoxos3.output", or the same after
/// "Command was manually backgrounded by user with ID: " for one sent there while it ran. Read
/// as a report of it running, since its own report of the start does not say where its output
/// goes. Other wording is passed over: such a command shows what it printed only once it has
/// ended. So is a result that only holds those words further in: a file or a page that quotes
/// them would otherwise report a command that never ran, writing wherever the quote says.
fn started_in_background(result: &AgentEvent) -> Option<AgentEvent> {
    let AgentEvent::ToolResult {
        tool_use_id,
        content,
        ..
    } = result
    else {
        return None;
    };
    let said = content.trim_start();
    let (rest, moved) = IN_BACKGROUND
        .iter()
        .find_map(|(words, moved)| Some((said.strip_prefix(words)?, *moved)))?;
    let (task_id, rest) = rest.split_once(". Output is being written to: ")?;
    let named = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if task_id.is_empty() || !task_id.chars().all(named) {
        return None;
    }
    let file = rest.lines().next()?.trim().trim_end_matches('.');
    (!file.is_empty()).then(|| AgentEvent::Background {
        task_id: task_id.to_string(),
        description: String::new(),
        kind: "local_bash".to_string(),
        state: BackgroundState::Running,
        summary: None,
        tool_use_id: Some(tool_use_id.clone()),
        output_file: Some(file.to_string()),
        moved,
        unstoppable: false,
    })
}

fn parse_init(message: &Value) -> AgentEvent {
    let servers = message.get("mcp_servers").and_then(Value::as_array);
    let server_info = |s: &Value| McpServerInfo {
        name: str_of(s, "name"),
        status: str_of(s, "status"),
    };
    AgentEvent::Init {
        agent_session_id: str_of(message, "session_id"),
        model: str_of(message, "model"),
        permission_mode: str_of(message, "permissionMode"),
        api_key_source: str_of(message, "apiKeySource"),
        mcp_servers: servers.map_or_else(Vec::new, |s| s.iter().map(server_info).collect()),
        skills: message
            .get("skills")
            .and_then(Value::as_array)
            .map_or(0, Vec::len),
        slash_commands: strings(message.get("slash_commands")),
        capabilities: strings(message.get("capabilities")),
        agent_version: kind_of(message, "claude_code_version").map(String::from),
    }
}

/// The strings of a JSON array; anything else in it is skipped.
fn strings(value: Option<&Value>) -> Vec<String> {
    let items = value.and_then(Value::as_array).into_iter().flatten();
    items.filter_map(Value::as_str).map(String::from).collect()
}

fn parse_assistant_block(block: &Value) -> Option<AgentEvent> {
    match kind_of(block, "type")? {
        "text" => Some(AgentEvent::Text {
            text: str_of(block, "text"),
        }),
        // Mostly empty: Claude Code passes on the thinking itself only where the model shows it.
        "thinking" => Some(str_of(block, "thinking"))
            .filter(|text| !text.trim().is_empty())
            .map(|text| AgentEvent::Thinking { text }),
        "tool_use" => Some(AgentEvent::ToolUse {
            id: str_of(block, "id"),
            name: str_of(block, "name"),
            input: block.get("input").cloned().unwrap_or(Value::Null),
        }),
        _ => None,
    }
}

fn parse_tool_result(block: &Value) -> Option<AgentEvent> {
    if kind_of(block, "type") != Some("tool_result") {
        return None;
    }
    let mut taking = Taking::default();
    let content = flatten_content(block.get("content"), &mut taking);
    Some(AgentEvent::ToolResult {
        tool_use_id: str_of(block, "tool_use_id"),
        content,
        is_error: block
            .get("is_error")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        images: Vec::new(),
        returned: taking.images(),
    })
}

/// What a permission request for a tool an app called says it is.
const APP_ASKS: &str = "An app shown in the conversation asks to run this tool of its server.";

fn parse_control_request(message: &Value, pending: &Pending) -> AgentEvent {
    let request = message.get("request").unwrap_or(&Value::Null);
    if kind_of(request, "subtype") != Some("can_use_tool") {
        return AgentEvent::Other {
            raw: message.clone(),
        };
    }
    let request_id = str_of(message, "request_id");
    let input = request.get("input").cloned().unwrap_or_else(|| json!({}));
    pending.insert(request_id.clone(), input.clone());
    let tool_name = str_of(request, "tool_name");
    // Claude Code asks about a tool an app called as about the agent's own call of it: the
    // user is told it is the app's.
    let by_app = pending.apps().asked_by_app(
        kind_of(request, "tool_use_id").unwrap_or_default(),
        &tool_name,
    );
    let description = if by_app {
        Some(APP_ASKS.to_string())
    } else {
        kind_of(request, "description").map(String::from)
    };
    AgentEvent::PermissionRequest {
        mcp_call: McpCall::named(&tool_name, &input),
        request_id,
        tool_name,
        input,
        description,
    }
}

/// The text in a piece of a message that is still being written. Pieces of thinking, of tool
/// arguments and of a sub-agent's messages are not shown.
fn text_delta(message: &Value) -> Option<AgentEvent> {
    let own = message.get("parent_tool_use_id").is_none_or(Value::is_null);
    let delta = message.pointer("/event/delta")?;
    let text = (own && kind_of(delta, "type") == Some("text_delta")).then(|| str_of(delta, "text"));
    text.map(|text| AgentEvent::TextDelta { text })
}

/// The CLI takes back a permission request, for example because the turn was interrupted.
fn withdraw(message: &Value, pending: &Pending) -> Vec<AgentEvent> {
    let request_id = str_of(message, "request_id");
    let known = pending.take(&request_id).is_some();
    let withdrawn = AgentEvent::PermissionWithdrawn { request_id };
    known.then_some(withdrawn).into_iter().collect()
}

fn parse_rate_limit(message: &Value) -> AgentEvent {
    let info = message
        .get("rate_limit_info")
        .cloned()
        .unwrap_or(Value::Null);
    AgentEvent::RateLimit {
        status: str_of(&info, "status"),
        resets_at: info.get("resetsAt").and_then(Value::as_i64),
        raw: info,
    }
}

/// A message of the user's that Claude Code repeats as it takes it in: its text as sent, which
/// is a string or, for a message with more than text, its text blocks. One it made up itself
/// (`isSynthetic`), such as a reminder or a summary, or keeps for itself beside the
/// conversation (`isMeta`), such as what a skill of its own says, is nobody's message.
fn heard(message: &Value) -> Option<AgentEvent> {
    let marked = |key: &str| message.get(key).and_then(Value::as_bool) == Some(true);
    if marked("isSynthetic") || marked("isMeta") {
        return None;
    }
    let content = message.pointer("/message/content")?;
    let text = content.as_str().map_or_else(
        || {
            let texts =
                content_blocks(message).filter(|block| kind_of(block, "type") == Some("text"));
            texts
                .map(|block| str_of(block, "text"))
                .collect::<Vec<_>>()
                .join("\n")
        },
        String::from,
    );
    (!text.is_empty()).then_some(AgentEvent::Heard { text })
}

fn content_blocks(message: &Value) -> impl Iterator<Item = &Value> {
    message
        .pointer("/message/content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

/// Tool results are either a string or a list of blocks. Text is kept as text, and an image
/// given in base64 is taken to be kept apart, with `[image]` in its place; anything else is
/// named by its kind.
fn flatten_content(content: Option<&Value>, taking: &mut Taking) -> String {
    match content {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(blocks)) => blocks
            .iter()
            .map(|block| block_text(block, taking))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// What one block of a tool result says as text. An image is
/// `{"type": "image", "source": {"type": "base64", "media_type": …, "data": …}}`, as the
/// Messages API has it; one given any other way stays the word `[image]`.
fn block_text(block: &Value, taking: &mut Taking) -> String {
    if let Some(text) = kind_of(block, "text") {
        return text.to_string();
    }
    let kind = kind_of(block, "type").unwrap_or("content");
    let source = block.get("source").unwrap_or(&Value::Null);
    match (kind, kind_of(source, "type"), kind_of(source, "data")) {
        ("image", Some("base64"), Some(data)) => {
            taking.image(kind_of(source, "media_type").unwrap_or_default(), data)
        }
        _ => format!("[{kind}]"),
    }
}

/// Waits until the agent of `handle` has said it exited, or said nothing more.
#[cfg(test)]
async fn until_exited(handle: &mut AgentHandle) {
    while let Some(event) = handle.events.recv().await {
        if matches!(event, AgentEvent::Exited { .. }) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::agent::{
        ACTED_ON, COMMIT_INSTRUCTIONS, ContextCategory, GUIDE_INSTRUCTIONS, NAMING_INSTRUCTIONS,
        PULL_INSTRUCTIONS, SIDE_INSTRUCTIONS,
    };
    use crate::roles::{Role, find, uses_unasked};

    /// The line `command` is told as, for a command that is told.
    fn line_of(command: AgentCommand, pending: &Pending, requests: &mut u64) -> Value {
        command_line(command, pending, requests).expect("a line")
    }

    #[test]
    fn a_tool_call_for_an_app_is_refused_at_once_by_a_claude_code_that_cannot_check_it() {
        let call = AgentCommand::CallTool {
            call: 4,
            server: "demo".into(),
            tool: "refresh".into(),
            arguments: json!({}),
        };
        assert_eq!(
            command_line(call, &Pending::default(), &mut 0),
            Err(Box::new(AgentEvent::AppCalled {
                call: 4,
                result: None,
                error: Some(CANNOT_CALL.to_string()),
            }))
        );
    }

    fn parse(value: &Value) -> Vec<AgentEvent> {
        parse_message(value, &Pending::default())
    }

    #[test]
    fn init_lists_what_the_session_loaded() {
        let events = parse(&json!({
            "type": "system", "subtype": "init", "session_id": "abc", "model": "claude-haiku-5-5",
            "permissionMode": "acceptEdits", "apiKeySource": "none",
            "mcp_servers": [{ "name": "context7", "status": "connected" }],
            "skills": ["a", "b"], "slash_commands": ["review", "context"],
            "capabilities": ["mcp_read_resource_v1", 3, "interrupt_receipt_v1"],
            "claude_code_version": "2.1.348",
        }));
        let expected = AgentEvent::Init {
            agent_session_id: "abc".into(),
            model: "claude-haiku-5-5".into(),
            permission_mode: "acceptEdits".into(),
            api_key_source: "none".into(),
            mcp_servers: vec![McpServerInfo {
                name: "context7".into(),
                status: "connected".into(),
            }],
            skills: 2,
            slash_commands: vec!["review".into(), "context".into()],
            capabilities: vec!["mcp_read_resource_v1".into(), "interrupt_receipt_v1".into()],
            agent_version: Some("2.1.348".into()),
        };
        assert_eq!(events, vec![expected]);
    }

    #[test]
    fn thinking_the_model_shows_is_passed_on_before_what_it_says() {
        let events = parse(&json!({
            "type": "assistant",
            "message": { "content": [
                { "type": "thinking", "thinking": "The test is flaky, not wrong." },
                { "type": "text", "text": "Rerunning it." },
            ]},
        }));
        assert_eq!(
            events,
            vec![
                AgentEvent::Thinking {
                    text: "The test is flaky, not wrong.".into()
                },
                AgentEvent::Text {
                    text: "Rerunning it.".into()
                },
            ]
        );
    }

    #[test]
    fn assistant_blocks_become_text_and_tool_use() {
        let events = parse(&json!({
            "type": "assistant",
            "message": { "content": [
                { "type": "thinking", "thinking": "" },
                { "type": "text", "text": "On it." },
                { "type": "tool_use", "id": "t1", "name": "Bash", "input": { "command": "ls" } },
            ]},
        }));
        let tool_use = AgentEvent::ToolUse {
            id: "t1".into(),
            name: "Bash".into(),
            input: json!({ "command": "ls" }),
        };
        assert_eq!(
            events,
            vec![
                AgentEvent::Text {
                    text: "On it.".into()
                },
                tool_use
            ]
        );
    }

    #[test]
    fn tool_results_are_flattened_to_text() {
        let events = parse(&json!({
            "type": "user",
            "message": { "content": [
                { "type": "tool_result", "tool_use_id": "t1",
                  "content": [{ "type": "text", "text": "a" }, { "type": "image" }] },
                { "type": "tool_result", "tool_use_id": "t2", "content": "boom", "is_error": true },
            ]},
        }));
        let result = |id: &str, content: &str, is_error| AgentEvent::ToolResult {
            tool_use_id: id.into(),
            content: content.into(),
            is_error,
            images: Vec::new(),
            returned: Vec::new(),
        };
        assert_eq!(
            events,
            vec![
                result("t1", "a\n[image]", false),
                result("t2", "boom", true)
            ]
        );
    }

    /// What Claude Code 2.1.332 said when its `Read` tool read a PNG of two by two pixels.
    fn read_an_image() -> Value {
        json!({
            "type": "user",
            "message": { "role": "user", "content": [{
                "tool_use_id": "toolu_01CCfD9eVzVK1A4cLhAVMFVy",
                "type": "tool_result",
                "content": [{ "type": "image", "source": {
                    "type": "base64",
                    "data": DOT,
                    "media_type": "image/png",
                }}],
            }]},
            "parent_tool_use_id": null,
            "session_id": "6919d355-6991-4ce1-8f71-fa53d6f1aea1",
            "uuid": "b71c38c4-9add-4c88-9f62-c82f4e62690a",
            "tool_use_result": { "type": "image", "file": {
                "base64": DOT, "type": "image/png", "originalSize": 76,
            }},
        })
    }

    const DOT: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAE0lEQVR42mPQiDoBRAxA/OHDBwAlUgav0sDuFwAAAABJRU5ErkJggg==";

    #[test]
    fn an_image_a_tool_returned_is_taken_with_a_word_in_its_place() {
        let [result] = parse(&read_an_image()).try_into().expect("one event");
        let AgentEvent::ToolResult {
            tool_use_id,
            content,
            images,
            returned,
            ..
        } = result
        else {
            panic!("not a result: {result:?}");
        };
        assert_eq!(tool_use_id, "toolu_01CCfD9eVzVK1A4cLhAVMFVy");
        assert_eq!(content, "[image]");
        // Kept by the core, which lists the paths: the backend only reads.
        assert_eq!(images, Vec::<PathBuf>::new());
        assert_eq!(returned.len(), 1);
        assert!(!format!("{returned:?}").contains(DOT));
        // A screenshot as browser tools return it: words, then the image. A kind not shown is
        // named, and one given by address is never fetched.
        let events = parse(&json!({
            "type": "user",
            "parent_tool_use_id": "toolu_agent",
            "message": { "content": [{ "type": "tool_result", "tool_use_id": "t1", "content": [
                { "type": "text", "text": "Took the viewport screenshot" },
                { "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": DOT } },
                { "type": "image", "source": { "type": "base64", "media_type": "image/tiff", "data": "SUkqAA==" } },
                { "type": "image", "source": { "type": "url", "url": "https://example.com/a.png" } },
            ]}]},
        }));
        let [AgentEvent::Sub { event, .. }] = events.as_slice() else {
            panic!("not a sub-agent's: {events:?}");
        };
        let AgentEvent::ToolResult {
            content, returned, ..
        } = event.as_ref()
        else {
            panic!("not a result: {event:?}");
        };
        assert_eq!(
            content,
            "Took the viewport screenshot\n[image]\n[image not shown: image/tiff]\n[image]"
        );
        assert_eq!(returned.len(), 1);
    }

    #[test]
    fn allowing_a_request_echoes_its_input() {
        let pending = Pending::default();
        let events = parse_message(
            &json!({
                "type": "control_request", "request_id": "r1",
                "request": { "subtype": "can_use_tool", "tool_name": "Bash",
                             "input": { "command": "git push" }, "description": "Push" },
            }),
            &pending,
        );
        assert!(matches!(
            events.first(),
            Some(AgentEvent::PermissionRequest { request_id, tool_name, .. })
                if request_id == "r1" && tool_name == "Bash"
        ));

        let allow = AgentCommand::Allow {
            request_id: "r1".into(),
        };
        let line = line_of(allow, &pending, &mut 0);
        assert_eq!(line.pointer("/response/request_id"), Some(&json!("r1")));
        assert_eq!(
            line.pointer("/response/response"),
            Some(&json!({ "behavior": "allow", "updatedInput": { "command": "git push" } }))
        );
        assert_eq!(pending.take("r1"), None);
    }

    /// The line on which Claude Code asks about a call of the tool `name` with `input`, where the
    /// line has one. For a tool of an MCP server's it also names that server in `mcp_server`, as
    /// seen with Claude Code 2.1.358. Swarmed does not read that.
    fn asking(name: &str, input: Option<&Value>) -> Value {
        let mut request = json!({ "subtype": "can_use_tool", "tool_name": name });
        request["tool_use_id"] = json!("toolu_1");
        let of_server = name
            .strip_prefix("mcp__")
            .and_then(|of| of.split_once("__"));
        if let Some((server, _)) = of_server {
            request["mcp_server"] = json!({ "name": server, "source": "dynamic" });
        }
        if let Some(input) = input {
            request["input"] = input.clone();
        }
        json!({ "type": "control_request", "request_id": "r1", "request": request })
    }

    #[test]
    fn claude_code_s_plans_and_questions_keep_their_names() {
        let input = json!({
            "plan": "1. Look it up.",
            "questions": [{ "question": "Which one?" }],
            "note": "Kept whole.",
        });
        for name in ACTED_ON {
            let request = parse(&asking(name, Some(&input)));
            assert!(
                matches!(
                    request.as_slice(),
                    [AgentEvent::PermissionRequest { tool_name, input: asked, .. }]
                        if tool_name == name && *asked == input
                ),
                "{request:?}"
            );
            let call = parse(&json!({
                "type": "assistant", "parent_tool_use_id": null,
                "message": { "content": [
                    { "type": "tool_use", "id": "toolu_1", "name": name, "input": input },
                ] },
            }));
            let shown = AgentEvent::ToolUse {
                id: "toolu_1".into(),
                name: name.into(),
                input: input.clone(),
            };
            assert_eq!(call, [shown]);
        }
    }

    const UNASKED: bool = true;
    const ASKED: bool = false;

    /// Some tools, the inputs each of them is tried with, and whether such a call goes ahead
    /// with nobody asked in a session with a role: in Ask, in Auto, in plan mode and in Bypass.
    type Row = (Vec<String>, Vec<Option<Value>>, [bool; 4]);

    /// What holds for Claude Code, written out.
    fn session_tools_on_claude_code() -> Vec<Row> {
        let of = |server: &str, tools: &[&str]| -> Vec<String> {
            let named = tools.iter().map(|tool| format!("mcp__{server}__{tool}"));
            named.collect()
        };
        let ours = |tools: &[&str]| of("swarmed", tools);
        let session_tools = [
            "list_sessions",
            "read_session",
            "send_message",
            "spawn_session",
            "start_task",
            "close_session",
        ];
        let any = || vec![Some(json!({ "session_id": 7, "text": "done" })), None];
        let asked = [ASKED, ASKED, ASKED, ASKED];
        vec![
            (
                ours(&["list_sessions", "read_session", "close_session"]),
                any(),
                [UNASKED, UNASKED, UNASKED, UNASKED],
            ),
            (
                ours(&["send_message"]),
                vec![
                    Some(json!({ "session_id": 7, "text": "done" })),
                    Some(json!({ "session_id": 7, "text": "done", "reopen": false })),
                    Some(json!({})),
                    None,
                ],
                [UNASKED, UNASKED, UNASKED, UNASKED],
            ),
            (
                ours(&["send_message"]),
                vec![Some(json!({ "session_id": 7, "reopen": true }))],
                [UNASKED, UNASKED, ASKED, UNASKED],
            ),
            (
                ours(&["send_message"]),
                vec![
                    Some(json!({ "session_id": 7, "request": "r", "decision": "allow" })),
                    Some(json!({ "session_id": 7, "request": "r", "answers": ["SQLite"] })),
                    Some(json!({ "session_id": 7, "request": "" })),
                    Some(json!({ "session_id": 7, "decision": "allow", "reopen": true })),
                    Some(json!({ "session_id": 7, "answers": ["SQLite"], "reopen": true })),
                ],
                [ASKED, UNASKED, ASKED, UNASKED],
            ),
            (
                ours(&["spawn_session", "start_task"]),
                any(),
                [UNASKED, UNASKED, ASKED, UNASKED],
            ),
            (
                ours(&["configure", "delegate_to_cloud", "show_browser"]),
                any(),
                asked,
            ),
            (vec!["Bash".to_string()], any(), asked),
            (of("other", &session_tools), any(), asked),
            (of("not-swarmed", &session_tools), any(), asked),
            (of("swarmed_read", &session_tools), any(), asked),
            (of("Swarmed", &session_tools), any(), asked),
            // Names close to those of Swarmed's own.
            (
                vec![
                    "mcp__swarmed__x__read_session".to_string(),
                    "mcp__plugin_swarmed__read_session".to_string(),
                    "mcp__swarmed___read_session".to_string(),
                    "mcp__swarmed__read_session ".to_string(),
                    "mcp__swarmed__send_message_x".to_string(),
                    "MCP__swarmed__read_session".to_string(),
                    "mcp__swarmed__".to_string(),
                    "mcp____read_session".to_string(),
                ],
                any(),
                asked,
            ),
        ]
    }

    /// Whether the call that Claude Code asks about on `line` goes ahead with nobody asked, in a
    /// session with `role`: in Ask, in Auto, in plan mode and in Bypass.
    fn goes_unasked(role: Option<&Role>, line: &Value) -> [bool; 4] {
        use AgentEvent::PermissionRequest;
        let said = parse(line);
        let [asked @ PermissionRequest { .. }] = said.as_slice() else {
            panic!("not one request: {said:?}");
        };
        [
            Supervision::Ask,
            Supervision::Auto,
            Supervision::Plan,
            Supervision::Bypass,
        ]
        .map(|under| {
            matches!(asked, PermissionRequest { mcp_call, .. } if uses_unasked(role, under, "swarmed", mcp_call.as_ref()))
        })
    }

    /// Each call of `row` as the line Claude Code asks about it on, with what holds for it.
    fn lines_of((names, inputs, expected): Row) -> Vec<(Value, [bool; 4])> {
        let calls = names
            .iter()
            .flat_map(|name| inputs.iter().map(move |input| (name, input)));
        calls
            .map(|(name, input)| (asking(name, input.as_ref()), expected))
            .collect()
    }

    /// A match means that the user is not asked, so what matches is held cell by cell, from the
    /// line Claude Code writes on.
    #[test]
    fn a_role_s_session_tools_go_unasked_on_claude_code_and_nothing_else_does() {
        let rows = session_tools_on_claude_code().into_iter();
        for (line, expected) in rows.flat_map(lines_of) {
            let roles = ["architect", "planner", "implementer", "reviewer"];
            let with_a_role = roles.map(|name| goes_unasked(find(name), &line));
            assert_eq!(with_a_role, [expected; 4], "{line}");
            assert_eq!(goes_unasked(None, &line), [ASKED; 4], "{line}");
        }
    }

    #[test]
    fn what_a_sub_agent_says_and_does_is_kept_apart_under_the_call_that_started_it() {
        let pending = Pending::default();
        let said = parse_message(
            &json!({
                "type": "assistant", "parent_tool_use_id": "toolu_agent",
                "message": { "content": [
                    { "type": "text", "text": "Looking." },
                    { "type": "tool_use", "id": "t1", "name": "Grep", "input": {} },
                ] },
            }),
            &pending,
        );
        let inner: Vec<&AgentEvent> = said
            .iter()
            .filter_map(|event| match event {
                AgentEvent::Sub { parent, event } if parent == "toolu_agent" => Some(&**event),
                _ => None,
            })
            .collect();
        assert!(matches!(
            inner.as_slice(),
            [AgentEvent::Text { text }, AgentEvent::ToolUse { name, .. }]
                if text == "Looking." && name == "Grep"
        ));
        let result = parse_message(
            &json!({
                "type": "user", "parent_tool_use_id": "toolu_agent",
                "message": { "content": [
                    { "type": "tool_result", "tool_use_id": "t1", "content": "found" },
                ] },
            }),
            &pending,
        );
        assert!(matches!(result.as_slice(), [AgentEvent::Sub { .. }]));
        // The agent's own messages name no such call, or name none, and stay as they are.
        let own = parse_message(
            &json!({
                "type": "assistant", "parent_tool_use_id": null,
                "message": { "content": [{ "type": "text", "text": "Mine." }] },
            }),
            &pending,
        );
        assert!(matches!(own.as_slice(), [AgentEvent::Text { text }] if text == "Mine."));
    }

    #[test]
    fn answering_questions_hands_them_back_with_what_was_chosen() {
        let pending = Pending::default();
        let questions = json!([{ "question": "Which one?", "header": "Pick", "multiSelect": false,
            "options": [{ "label": "A", "description": "" }, { "label": "B", "description": "" }] }]);
        parse_message(
            &json!({
                "type": "control_request", "request_id": "q1",
                "request": { "subtype": "can_use_tool", "tool_name": "AskUserQuestion",
                             "input": { "questions": questions } },
            }),
            &pending,
        );
        let answer = AgentCommand::Answer {
            request_id: "q1".into(),
            answers: BTreeMap::from([("Which one?".to_string(), "B".to_string())]),
        };
        let line = line_of(answer, &pending, &mut 0);
        assert_eq!(
            line.pointer("/response/response"),
            Some(&json!({ "behavior": "allow", "updatedInput": {
                "questions": questions, "answers": { "Which one?": "B" } } }))
        );
        assert_eq!(pending.take("q1"), None);
    }

    /// A text of `kind` about `input` on `model`, asked for as the core asks for it.
    fn text(kind: TextKind, input: &str, model: Option<&str>) -> TextAsked {
        let (instructions, limit) = match kind {
            TextKind::Title => (NAMING_INSTRUCTIONS, 30),
            TextKind::CommitMessage => (COMMIT_INSTRUCTIONS, 90),
            TextKind::PullRequest => (PULL_INSTRUCTIONS, 90),
            TextKind::Guide => (GUIDE_INSTRUCTIONS, 240),
            TextKind::SideQuestion => (SIDE_INSTRUCTIONS, 180),
        };
        TextAsked {
            kind,
            instructions,
            input: input.to_string(),
            model: model.map(str::to_string),
            limit: Duration::from_secs(limit),
        }
    }

    /// The call for `asked`, signed in as `auth` says.
    fn call(asked: &TextAsked, auth: &Auth) -> Command {
        ClaudeBackend::default()
            .text_call(asked.clone(), auth)
            .command
    }

    #[test]
    fn naming_uses_the_model_chosen_for_it_and_none_of_the_users_setup() {
        let title = |model| text(TextKind::Title, "fix the login", model);
        // No model chosen: Claude Code's own default, so none is named.
        let open = call(&title(None), &Auth::Subscription);
        let is_model = |arg: &OsStr| arg == "--model";
        assert!(!open.as_std().get_args().any(is_model));
        let command = call(&title(Some("haiku")), &Auth::Subscription);
        let args: Vec<_> = command
            .as_std()
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let line = args.join(" ");
        assert!(line.starts_with("-p --model haiku"), "{line}");
        assert!(
            line.contains("--strict-mcp-config --no-session-persistence"),
            "{line}"
        );
        // A prompt such as `/code-review 123` would otherwise run the user's skill.
        assert!(
            args.iter().any(|arg| arg == "--disable-slash-commands"),
            "{line}"
        );
        assert_eq!(args.last().map(String::as_str), Some("fix the login"));
    }

    #[test]
    fn a_guide_is_asked_for_with_no_tools_and_the_pull_request_on_standard_input() {
        let guide = |model| text(TextKind::Guide, "the pull request", model);
        let command = call(&guide(Some("sonnet")), &Auth::Subscription);
        let args: Vec<_> = command
            .as_std()
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let line = args.join(" ");
        assert!(line.starts_with("-p --model sonnet"), "{line}");
        let tools = args.iter().position(|arg| arg == "--tools");
        assert_eq!(
            tools.and_then(|at| args.get(at + 1)).map(String::as_str),
            Some("")
        );
        assert!(
            line.contains("--setting-sources  --strict-mcp-config"),
            "{line}"
        );
        assert!(line.contains("--no-session-persistence"), "{line}");
        let prompt = args.iter().position(|arg| arg == "--system-prompt");
        let told = prompt.and_then(|at| args.get(at + 1)).map(String::as_str);
        assert_eq!(told, Some(GUIDE_INSTRUCTIONS));
        // Only the short prompt is an argument: the pull request goes on standard input.
        assert_eq!(args.last().map(String::as_str), Some(GUIDE_PROMPT));
        let open = call(&guide(None), &Auth::Subscription);
        assert!(!open.as_std().get_args().any(|arg| arg == "--model"));
    }

    #[test]
    fn a_side_question_is_asked_with_no_tools_and_the_conversation_on_standard_input() {
        let side = |model| text(TextKind::SideQuestion, "the conversation", model);
        let command = call(&side(Some("opus")), &Auth::Subscription);
        let args: Vec<_> = command
            .as_std()
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let line = args.join(" ");
        assert!(line.starts_with("-p --model opus"), "{line}");
        let tools = args.iter().position(|arg| arg == "--tools");
        assert_eq!(
            tools.and_then(|at| args.get(at + 1)).map(String::as_str),
            Some("")
        );
        assert!(
            line.contains("--setting-sources  --strict-mcp-config"),
            "{line}"
        );
        // Claude Code keeps nothing of it, and a question such as `/btw` runs no command.
        assert!(line.contains("--no-session-persistence"), "{line}");
        assert!(
            args.iter().any(|arg| arg == "--disable-slash-commands"),
            "{line}"
        );
        let prompt = args.iter().position(|arg| arg == "--system-prompt");
        let told = prompt.and_then(|at| args.get(at + 1)).map(String::as_str);
        assert_eq!(told, Some(SIDE_INSTRUCTIONS));
        // Only the short prompt is an argument: the conversation goes on standard input.
        assert_eq!(args.last().map(String::as_str), Some(SIDE_PROMPT));
        let std = command.as_std();
        assert_eq!(std.get_current_dir(), Some(std::env::temp_dir().as_path()));
        let open = call(&side(None), &Auth::Subscription);
        assert!(!open.as_std().get_args().any(|arg| arg == "--model"));
    }

    #[tokio::test]
    async fn what_a_guide_is_written_from_goes_whole_on_standard_input() {
        // Longer than one argument may be on Linux.
        let pull = "diff --git a/a b/a\n".repeat(20_000);
        let cat = Command::new("cat");
        let answer = answer_to(cat, pull.clone(), Duration::from_secs(10)).await;
        assert_eq!(answer.as_deref(), Some(pull.as_str()));
        let failing = Command::new("false");
        assert_eq!(
            answer_to(failing, pull, Duration::from_secs(10)).await,
            None
        );
    }

    /// Has the `claude` at `program` write a text of `kind` about `input`, on `model` and on the
    /// account whose directory is given: how every test below asks for one.
    fn asked(
        program: &Path,
        (kind, input): (TextKind, &str),
        (model, account): (Option<&str>, Option<&Path>),
    ) -> Answering {
        let claude = ClaudeBackend {
            program: program.to_path_buf(),
        };
        let TextWay::OwnCall(call) = claude.text_way() else {
            panic!("Claude Code has a call of its own");
        };
        call(text(kind, input, model), account.map(Path::to_path_buf))
    }

    /// `script` in `folder`, to be run in place of `claude`. Put there by a child process: a file
    /// this process had open for writing could not be run on Linux while a process another test
    /// started has it open too, and a call that cannot be started gives no answer and no reason.
    fn standing_in(folder: &Path, script: &str) -> PathBuf {
        let (source, program) = (folder.join("source"), folder.join("claude"));
        std::fs::write(&source, script).expect("written");
        let installed = std::process::Command::new("install")
            .args(["-m", "755"])
            .args([&source, &program])
            .status();
        assert!(installed.expect("installs").success());
        program
    }

    /// A `claude` that prints each of its arguments in brackets, the folder it runs in, where its
    /// account's files are, and all it reads on its standard input.
    const PRINTS: &str = "#!/bin/sh\nprintf '[%s]\\n' \"$@\"\nprintf 'in %s\\n' \"$(pwd -P)\"\n\
        printf 'on %s\\n' \"${CLAUDE_CONFIG_DIR-its own sign-in}\"\n\
        printf 'reads <'\ncat\nprintf '>'\n";

    /// What [`PRINTS`] prints for a call on `model` under `instructions`, as they are in their
    /// file, with `prompt` as its last argument, `account` and what it `reads`.
    fn printed(
        model: Option<&str>,
        (instructions, prompt): (&str, &str),
        (account, reads): (&str, &str),
    ) -> String {
        let model = model.map_or_else(String::new, |model| format!("[--model]\n[{model}]\n"));
        let instructions = instructions.trim_end();
        let folder = std::env::temp_dir().canonicalize().expect("there");
        format!(
            "[-p]\n{model}[--output-format]\n[text]\n[--setting-sources]\n[]\n\
             [--strict-mcp-config]\n[--no-session-persistence]\n[--tools]\n[]\n\
             [--disable-slash-commands]\n[--system-prompt]\n[{instructions}]\n[{prompt}]\n\
             in {}\non {account}\nreads <{reads}>",
            folder.display()
        )
    }

    /// The instructions of `kind`, what the last argument is for one about `input`, and what is
    /// read on the standard input.
    fn told(kind: TextKind, input: &'static str) -> ((&'static str, &'static str), &'static str) {
        match kind {
            TextKind::Title => {
                let told = include_str!("../../tests/fixtures/instructions/title.txt");
                ((told, input), "")
            }
            TextKind::CommitMessage => {
                let told = include_str!("../../tests/fixtures/instructions/commit_message.txt");
                ((told, input), "")
            }
            TextKind::PullRequest => {
                let told = include_str!("../../tests/fixtures/instructions/pull_request.txt");
                ((told, input), "")
            }
            TextKind::Guide => {
                let told = include_str!("../../tests/fixtures/instructions/guide.txt");
                let prompt = "Write the guided reading of the pull request given on standard \
                              input, as your instructions say.";
                ((told, prompt), input)
            }
            TextKind::SideQuestion => {
                let told = include_str!("../../tests/fixtures/instructions/side_question.txt");
                let prompt = "Answer the side question given on standard input, as your \
                              instructions say.";
                ((told, prompt), input)
            }
        }
    }

    /// Has a `claude` that prints what it is called with asked for a text of `kind`: with the
    /// model `opus` chosen and on an account, where it is called on `chosen`, then with neither,
    /// where it is called on `open`, or on its own default for none.
    async fn is_called(kind: TextKind, chosen: &str, open: Option<&str>) {
        let dir = tempfile::tempdir().expect("temp dir");
        let program = standing_in(dir.path(), PRINTS);
        let account = dir.path().join("claude-work");
        // Of several lines, and starting as a command does, which it must not be read as.
        let input = "/review what is here\n\n  and \"here\"\n";
        let (arguments, reads) = told(kind, input);

        let on = (Some("opus"), Some(account.as_path()));
        let said = asked(&program, (kind, input), on).await;
        let on = account.to_string_lossy();
        let expected = printed(Some(chosen), arguments, (&on, reads));
        assert_eq!(said.as_deref(), Some(expected.as_str()), "{kind:?}");

        let said = asked(&program, (kind, input), (None, None)).await;
        let expected = printed(open, arguments, ("its own sign-in", reads));
        assert_eq!(said.as_deref(), Some(expected.as_str()), "{kind:?}");
    }

    #[tokio::test]
    async fn claude_code_is_called_word_for_word_for_each_kind_of_text() {
        is_called(TextKind::Title, "opus", None).await;
        // On its smallest model, whatever is chosen.
        is_called(TextKind::CommitMessage, "haiku", Some("haiku")).await;
        is_called(TextKind::PullRequest, "haiku", Some("haiku")).await;
        is_called(TextKind::Guide, "opus", None).await;
        is_called(TextKind::SideQuestion, "opus", None).await;
    }

    /// A `claude` that notes its process beside itself and never answers.
    const HANGS: &str = "#!/bin/sh\nhere=$(dirname \"$0\")\necho $$ > \"$here/noting\"\n\
        mv \"$here/noting\" \"$here/pid\"\nexec sleep 600\n";

    /// A call to a `claude` that hangs, which runs by now.
    struct Hanging<Answer> {
        answer: Answer,
        pid: u32,
        /// When it was first waited for, which is when its time began.
        began: tokio::time::Instant,
    }

    /// Calls a `claude` in `folder` that hangs for a text of `kind`.
    async fn hanging(
        folder: &Path,
        kind: TextKind,
    ) -> Hanging<impl Future<Output = Option<String>> + use<>> {
        let program = standing_in(folder, HANGS);
        let mut answer = asked(&program, (kind, "anything"), (None, None));
        let began = tokio::time::Instant::now();
        let pid = tokio::select! {
            answer = &mut answer => panic!("{kind:?} was answered: {answer:?}"),
            pid = noted(folder.join("pid")) => pid,
        };
        assert!(crate::stacks::alive(pid).await, "{kind:?}: {pid} ended");
        Hanging { answer, pid, began }
    }

    /// The process noted in `file`, once it is.
    async fn noted(file: PathBuf) -> u32 {
        while !file.exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let pid = std::fs::read_to_string(file).expect("reads");
        pid.trim().parse().expect("a process")
    }

    /// Whether process `pid` ends within a few seconds.
    async fn gone(pid: u32) -> bool {
        let mut waited = 0;
        while waited < 100 && crate::stacks::alive(pid).await {
            tokio::time::sleep(Duration::from_millis(50)).await;
            waited += 1;
        }
        !crate::stacks::alive(pid).await
    }

    /// Has a `claude` that hangs asked for a text of `kind`, which is to be given up, and
    /// `claude` ended, `limit` seconds later.
    async fn is_ended_after(kind: TextKind, limit: u64) {
        let dir = tempfile::tempdir().expect("temp dir");
        let Hanging { answer, pid, began } = hanging(dir.path(), kind).await;
        // It runs and never answers, so nothing is left to do but to wait: a paused clock goes
        // straight on to when that is over.
        tokio::time::pause();
        assert_eq!(answer.await, None, "{kind:?}");
        let took = began.elapsed();
        tokio::time::resume();
        assert_eq!(took.as_secs(), limit, "{kind:?}");
        assert!(gone(pid).await, "{kind:?}: {pid} still runs");
    }

    #[tokio::test]
    async fn claude_code_gets_its_time_for_each_kind_of_text_and_is_ended_once_that_is_over() {
        is_ended_after(TextKind::Title, 30).await;
        is_ended_after(TextKind::CommitMessage, 60).await;
        is_ended_after(TextKind::PullRequest, 60).await;
        is_ended_after(TextKind::Guide, 240).await;
        is_ended_after(TextKind::SideQuestion, 180).await;
    }

    /// Has a `claude` that hangs asked for a text of `kind`, which then nobody waits for.
    async fn is_ended_unheard(kind: TextKind) {
        let dir = tempfile::tempdir().expect("temp dir");
        let Hanging { answer, pid, .. } = hanging(dir.path(), kind).await;
        drop(answer);
        assert!(gone(pid).await, "{kind:?}: {pid} still runs");
    }

    #[tokio::test]
    async fn claude_code_is_ended_once_nobody_waits_for_its_answer_any_more() {
        is_ended_unheard(TextKind::Title).await;
        is_ended_unheard(TextKind::CommitMessage).await;
        is_ended_unheard(TextKind::PullRequest).await;
        is_ended_unheard(TextKind::Guide).await;
        is_ended_unheard(TextKind::SideQuestion).await;
    }

    #[test]
    fn settings_change_through_control_requests() {
        let mut requests = 0;
        let mut line = |command| line_of(command, &Pending::default(), &mut requests);
        let model = line(AgentCommand::SetModel(Some("opus".into())));
        assert_eq!(
            model.get("request"),
            Some(&json!({ "subtype": "set_model", "model": "opus" }))
        );
        let default_model = line(AgentCommand::SetModel(None));
        assert_eq!(default_model.pointer("/request/model"), Some(&Value::Null));
        let mode = line(AgentCommand::SetSupervision(Supervision::Auto));
        assert_eq!(
            mode.get("request"),
            Some(&json!({ "subtype": "set_permission_mode", "mode": "auto" }))
        );
        let plan = line(AgentCommand::SetSupervision(Supervision::Plan));
        assert_eq!(plan["request"]["mode"], "plan");
        assert_eq!(mode.get("request_id"), Some(&json!("swarmed-3")));
    }

    #[test]
    fn only_the_main_agents_text_is_streamed() {
        let delta = |delta: Value, parent: Value| {
            parse(&json!({
                "type": "stream_event", "parent_tool_use_id": parent,
                "event": { "type": "content_block_delta", "index": 0, "delta": delta },
            }))
        };
        let text = json!({ "type": "text_delta", "text": "Rain fal" });
        let piece = AgentEvent::TextDelta {
            text: "Rain fal".into(),
        };
        assert_eq!(delta(text.clone(), Value::Null), vec![piece]);
        assert_eq!(delta(text, json!("toolu_1")), vec![]);
        let arguments = json!({ "type": "input_json_delta", "partial_json": "{" });
        assert_eq!(delta(arguments, Value::Null), vec![]);
        let start = json!({ "type": "stream_event", "event": { "type": "message_start" } });
        assert_eq!(parse(&start), vec![]);
    }

    #[test]
    fn a_suggested_next_message_is_read_unless_it_is_blank() {
        let suggested = |text: &str| {
            parse(&json!({ "type": "prompt_suggestion", "suggestion": text, "uuid": "u" }))
        };
        let expected = AgentEvent::Suggestion {
            text: "run the tests".into(),
        };
        assert_eq!(suggested(" run the tests\n"), vec![expected]);
        assert_eq!(suggested("  "), vec![]);
        assert_eq!(parse(&json!({ "type": "prompt_suggestion" })), vec![]);
    }

    #[test]
    fn the_model_and_effort_in_use_are_read_from_the_settings_answer_and_nothing_else() {
        let answer = |request_id: &str| {
            json!({ "type": "control_response", "response": {
                "subtype": "success", "request_id": request_id,
                "response": {
                    "effective": { "env": { "SOME_TOKEN": "secret" }, "effortLevel": "xhigh" },
                    "applied": { "model": "claude-opus-5-5", "effort": "xhigh", "advisor": null },
                },
            }})
        };
        let applied = AgentEvent::Applied {
            model: "claude-opus-5-5".into(),
            effort: Some("xhigh".into()),
        };
        let events = parse(&answer(SETTINGS_REQUEST));
        assert_eq!(events, vec![applied]);
        assert!(!format!("{events:?}").contains("secret"));
        // Somebody else's answer, and one without the part we read, are nothing.
        assert_eq!(parse(&answer("other")), vec![]);
        let bare = json!({ "type": "control_response", "response": {
            "subtype": "success", "request_id": SETTINGS_REQUEST, "response": {},
        }});
        assert_eq!(parse(&bare), vec![]);

        let asked = |message: Value| questions_after(&message, &mut true).len();
        assert_eq!(asked(json!({ "type": "system", "subtype": "init" })), 2);
        assert_eq!(asked(json!({ "type": "result" })), 2);
        assert_eq!(asked(json!({ "type": "assistant" })), 0);
    }

    #[test]
    fn how_full_the_context_is_is_asked_as_a_runs_first_turn_starts_and_not_at_every_start() {
        let subtypes = |message: &Value, started: &mut bool| -> Vec<Value> {
            questions_after(message, started)
                .iter()
                .filter_map(|question| question.pointer("/request/subtype").cloned())
                .collect()
        };
        let init = json!({ "type": "system", "subtype": "init" });
        let mut started = false;
        assert!(subtypes(&init, &mut started).contains(&json!("get_context_usage")));
        assert!(started);
        // Claude Code says `init` with every turn: the next turns' ends have said it since.
        assert!(!subtypes(&init, &mut started).contains(&json!("get_context_usage")));
        let end = json!({ "type": "result" });
        assert!(subtypes(&end, &mut started).contains(&json!("get_context_usage")));
    }

    #[test]
    fn a_request_of_the_agents_own_moves_the_context_figure_while_its_turn_runs() {
        let started = json!({
            "type": "stream_event", "parent_tool_use_id": null,
            "event": { "type": "message_start", "message": { "usage": {
                "input_tokens": 3, "cache_creation_input_tokens": 1_200,
                "cache_read_input_tokens": 52_000, "output_tokens": 1,
            } } },
        });
        assert_eq!(
            parse(&started),
            vec![AgentEvent::ContextNow { used: 53_203 }]
        );
    }

    #[test]
    fn extra_usage_is_asked_at_the_start_and_whenever_it_pays_for_a_turn() {
        let subtypes = |message: Value| -> Vec<Value> {
            questions_after(&message, &mut true)
                .iter()
                .filter_map(|question| question.pointer("/request/subtype").cloned())
                .collect()
        };
        let report = |info: Value| json!({ "type": "rate_limit_event", "rate_limit_info": info });
        assert!(
            subtypes(json!({ "type": "system", "subtype": "init" })).contains(&json!("get_usage"))
        );
        assert_eq!(
            subtypes(report(
                json!({ "status": "allowed", "isUsingOverage": false })
            )),
            Vec::<Value>::new()
        );
        assert_eq!(
            subtypes(report(
                json!({ "status": "rejected", "isUsingOverage": true })
            )),
            vec![json!("get_usage")]
        );
        assert_eq!(
            subtypes(report(
                json!({ "status": "rejected", "overageInUse": true })
            )),
            vec![json!("get_usage")]
        );
        // Only the plan's figures are wanted: the scan of a week of transcripts is skipped.
        assert_eq!(
            usage_request().pointer("/request/skip_behaviors"),
            Some(&json!(true))
        );
    }

    #[test]
    fn extra_usage_is_read_from_the_answer_and_nothing_else_is_kept() {
        // The shape Claude Code 2.1.330 answers with, cut down; the session and the plan's
        // other figures are there too, and none of them may come through.
        let answer = |request_id: &str, extra: Value| {
            json!({ "type": "control_response", "response": {
                "subtype": "success", "request_id": request_id,
                "response": {
                    "session": { "total_cost_usd": 0 },
                    "subscription_type": "max-secret",
                    "rate_limits": {
                        "five_hour": { "utilization": 36, "resets_at": "2026-11-21T19:59:59Z" },
                        "extra_usage": extra,
                    },
                    "behaviors": null,
                },
            }})
        };
        let extra = json!({
            "is_enabled": true, "monthly_limit": 40_000, "used_credits": 3871,
            "utilization": 9.6775, "currency": "EUR", "decimal_places": 2,
            "spend_limit_reached": false, "user_disabled": false,
        });
        let events = parse(&answer(USAGE_REQUEST, extra.clone()));
        assert_eq!(
            events,
            vec![AgentEvent::ExtraUsage {
                enabled: true,
                used: 3871,
                limit: Some(40_000),
                currency: "EUR".into(),
                decimals: 2,
                limit_reached: false,
            }]
        );
        assert!(!format!("{events:?}").contains("secret"));
        // Somebody else's answer, and shapes it does not know, are nothing.
        assert_eq!(parse(&answer("other", extra)), vec![]);
        for unknown in [
            json!({ "used_credits": "?" }),
            json!({ "is_enabled": true, "used_credits": null, "currency": null }),
        ] {
            assert_eq!(parse(&answer(USAGE_REQUEST, unknown)), vec![]);
        }
        // A plan without extra usage, and an account it is off for, as 2.1.358 gives it: said,
        // so that an amount heard before does not stand.
        let off = json!({
            "is_enabled": false, "monthly_limit": null, "used_credits": null,
            "utilization": null, "currency": null, "decimal_places": null,
            "spend_limit_reached": false, "user_disabled": false,
        });
        for none in [Value::Null, off] {
            assert_eq!(
                parse(&answer(USAGE_REQUEST, none)),
                vec![AgentEvent::NoExtraUsage]
            );
        }
        // No cap, and a cap reached.
        let uncapped = json!({ "is_enabled": false, "used_credits": 0, "currency": "USD", "spend_limit_reached": true });
        assert_eq!(
            parse(&answer(USAGE_REQUEST, uncapped)),
            vec![AgentEvent::ExtraUsage {
                enabled: false,
                used: 0,
                limit: None,
                currency: "USD".into(),
                decimals: 2,
                limit_reached: true,
            }]
        );
    }

    /// Claude Code's answer to `get_usage`, as 2.1.330 gives it, cut down: three limits, one
    /// of them a single model's, one row it cannot have, extra usage, and figures that must
    /// not come through.
    fn usage_answer(request_id: &str) -> Value {
        json!({ "type": "control_response", "response": {
            "subtype": "success", "request_id": request_id,
            "response": {
                "session": { "total_cost_usd": 0 },
                "subscription_type": "max-secret",
                "rate_limits": {
                    "limits": [
                        { "kind": "session", "group": "session", "percent": 36,
                          "severity": "normal", "resets_at": "2026-11-21T19:59:59.723480+00:00",
                          "scope": null, "is_active": false },
                        { "kind": "weekly_all", "group": "weekly", "percent": 30,
                          "severity": "normal", "resets_at": "2026-11-27T20:59:59+00:00" },
                        { "kind": "weekly_scoped", "group": "weekly", "percent": 92,
                          "severity": "warning", "resets_at": null,
                          "scope": { "model": { "id": null, "display_name": "Fable" } } },
                        { "kind": "broken", "percent": "lots" },
                    ],
                    "extra_usage": { "is_enabled": true, "monthly_limit": 50_000,
                        "used_credits": 1000, "currency": "USD", "decimal_places": 2,
                        "spend_limit_reached": false },
                    "spend": { "used": { "amount_minor": 1000, "currency": "USD" } },
                },
            },
        }})
    }

    /// Claude Code 2.1.330's answer to a command that only opens a screen in its terminal.
    fn refused(text: &str, outcome: Option<&str>) -> Value {
        let mut message = json!({
            "type": "assistant", "parent_tool_use_id": null,
            "message": { "model": "<synthetic>", "role": "assistant",
                "content": [{ "type": "text", "text": text }] },
            "local_command_source": format!("<local-command-stdout>{text}</local-command-stdout>"),
        });
        if let Some(kind) = outcome {
            message["local_command_outcome"] = json!({ "kind": kind });
        }
        message
    }

    #[test]
    fn a_command_with_only_a_terminal_screen_is_told_apart_from_a_reply() {
        let theme = refused(
            "/theme isn't available in this environment.",
            Some("unavailable_headless"),
        );
        let only = |command: &str| AgentEvent::TerminalOnly {
            command: command.to_string(),
        };
        assert_eq!(parse(&theme), vec![only("theme")]);
        // Claude Code's other wording for it, with the command as typed, alias and all.
        let panel = refused(
            "/allowed-tools opens an interactive panel and isn't available in this environment. \
             Run it from the Claude Code terminal instead.",
            Some("unavailable_headless"),
        );
        assert_eq!(parse(&panel), vec![only("allowed-tools")]);
        // Without the mark, or with another, the same words are a reply like any other.
        let said = "/theme isn't available in this environment.";
        for outcome in [None, Some("failed")] {
            let text = AgentEvent::Text {
                text: said.to_string(),
            };
            assert_eq!(parse(&refused(said, outcome)), vec![text]);
        }
        // Marked words that name no command are kept as they are.
        let unnamed = refused("Not here.", Some("unavailable_headless"));
        let text = AgentEvent::Text {
            text: "Not here.".to_string(),
        };
        assert_eq!(parse(&unnamed), vec![text]);
    }

    #[test]
    fn a_limit_whose_share_is_not_a_whole_number_is_still_read() {
        let limit = parse_limit(&json!({ "kind": "session", "percent": 46.4 })).expect("is read");
        assert_eq!(limit.percent, 46);
    }

    /// The figures [`usage_answer`] gives.
    fn usage_read() -> Vec<AgentEvent> {
        let limit = |kind: &str, model: Option<&str>, percent, resets: Option<&str>| UsageLimit {
            kind: kind.into(),
            model: model.map(Into::into),
            percent,
            resets_at: resets.map(Into::into),
            severity: if percent > 90 { "warning" } else { "normal" }.into(),
        };
        vec![
            AgentEvent::UsageLimits {
                limits: vec![
                    limit(
                        "session",
                        None,
                        36,
                        Some("2026-11-21T19:59:59.723480+00:00"),
                    ),
                    limit("weekly_all", None, 30, Some("2026-11-27T20:59:59+00:00")),
                    limit("weekly_scoped", Some("Fable"), 92, None),
                ],
            },
            AgentEvent::ExtraUsage {
                enabled: true,
                used: 1000,
                limit: Some(50_000),
                currency: "USD".into(),
                decimals: 2,
                limit_reached: false,
            },
        ]
    }

    #[test]
    fn usage_asked_for_is_read_as_figures_and_put_nowhere_in_the_conversation() {
        assert_eq!(
            line_of(AgentCommand::AskUsage, &Pending::default(), &mut 0),
            usage_request()
        );
        let events = parse(&usage_answer(USAGE_REQUEST));
        assert_eq!(events, usage_read());
        assert!(!format!("{events:?}").contains("secret"));
        // An error is no figures.
        let error = json!({ "type": "control_response", "response": {
            "subtype": "error", "request_id": USAGE_REQUEST, "error": "not signed in",
        }});
        assert_eq!(parse(&error), vec![]);
    }

    #[test]
    fn the_usage_screen_brings_the_figures_up_to_date_as_well() {
        let screen = screens::request(crate::agent::ScreenKind::Usage);
        let id = screen["request_id"].as_str().expect("an id");
        let events = parse(&usage_answer(id));
        assert!(matches!(&events[0], AgentEvent::Screen { command, .. } if command == "usage"));
        assert_eq!(events[1..], usage_read());
        // Other screens are only themselves.
        let status = screens::request(crate::agent::ScreenKind::Status);
        let id = status["request_id"].as_str().expect("an id");
        assert_eq!(parse(&usage_answer(id)).len(), 1);
    }

    /// The `/memory` screen's answer, naming `folders`.
    fn memory_answer(folders: &Value) -> Value {
        let screen = screens::request(crate::agent::ScreenKind::Memory);
        let id = screen["request_id"].as_str().expect("an id");
        control_response(id, &json!({ "files": [], "folders": folders }))
    }

    fn folder_of(events: &[AgentEvent]) -> Option<&str> {
        events.iter().find_map(|event| match event {
            AgentEvent::MemoryFolder { path } => Some(path.as_str()),
            _ => None,
        })
    }

    #[test]
    fn the_memory_screen_names_the_auto_memory_folder_before_it_is_shown() {
        let events = parse(&memory_answer(&json!([
            { "kind": "team", "path": "/home/a/team", "label": "Open team memory folder" },
            { "kind": "auto", "path": "/home/a/memory", "label": "Open auto-memory folder" },
        ])));
        assert_eq!(
            events[0],
            AgentEvent::MemoryFolder {
                path: "/home/a/memory".into()
            }
        );
        assert!(matches!(&events[1], AgentEvent::Screen { command, .. } if command == "memory"));
        assert_eq!(events.len(), 2);

        // A Claude Code that gives no kinds names it by its label.
        let labelled = json!([
            { "path": "/home/a/team", "label": "Open team memory folder" },
            { "path": "/home/a/memory", "label": "Open auto-memory folder" },
        ]);
        assert_eq!(
            folder_of(&parse(&memory_answer(&labelled))),
            Some("/home/a/memory")
        );
        let team_labelled_auto = json!([
            { "kind": "team", "path": "/home/a/team", "label": "Open auto-memory folder" },
        ]);
        // No folders, no auto one, or a path that is not whole: the screen alone.
        for folders in [
            json!([]),
            json!(null),
            // With kinds, the label alone is not taken for one.
            team_labelled_auto,
            json!([{ "kind": "auto", "path": "memory" }]),
            json!([{ "kind": "auto", "path": "" }]),
            json!([{ "kind": "auto" }]),
        ] {
            let events = parse(&memory_answer(&folders));
            assert_eq!(folder_of(&events), None, "{folders}");
            assert_eq!(events.len(), 1, "{folders}");
        }
    }

    #[test]
    fn the_context_windows_state_is_read_from_the_answer_to_our_own_request() {
        let answer = |request_id: &str| {
            json!({ "type": "control_response", "response": {
                "subtype": "success", "request_id": request_id,
                "response": {
                    "totalTokens": 29_629, "maxTokens": 1_000_000, "percentage": 3,
                    "categories": [
                        { "id": "messages", "name": "Messages", "tokens": 9171, "kind": "used" },
                        { "id": "free_space", "name": "Free space", "tokens": 937_371, "kind": "free" },
                    ],
                },
            }})
        };
        let category = |name: &str, tokens, kind: &str| ContextCategory {
            name: name.into(),
            tokens,
            kind: kind.into(),
        };
        let usage = AgentEvent::ContextUsage {
            used: 29_629,
            max: 1_000_000,
            categories: vec![
                category("Messages", 9171, "used"),
                category("Free space", 937_371, "free"),
            ],
            compact_at: None,
            auto_compact: None,
        };
        assert_eq!(parse(&answer(context::REQUEST_ID)), vec![usage]);
        // The answer to an interrupt, or to anything else, is not shown.
        assert_eq!(parse(&answer("swarmed-1")), vec![]);
        assert_eq!(
            context::request().pointer("/request/subtype"),
            Some(&json!("get_context_usage"))
        );
    }

    #[test]
    fn where_the_context_compacts_is_read_only_while_auto_compact_is_on() {
        let answer = |usage: Value| {
            json!({ "type": "control_response", "response": {
                "subtype": "success", "request_id": context::REQUEST_ID, "response": usage,
            }})
        };
        let read = |usage: Value| match parse(&answer(usage)).as_slice() {
            [
                AgentEvent::ContextUsage {
                    max,
                    compact_at,
                    auto_compact,
                    ..
                },
            ] => (*max, *compact_at, *auto_compact),
            other => panic!("{other:?}"),
        };
        let usage = |threshold: Value, on: Value| {
            json!({ "totalTokens": 120_000, "maxTokens": 400_000,
                    "autoCompactThreshold": threshold, "isAutoCompactEnabled": on })
        };
        // On: the window it compacts at is the size, and the threshold is said beside it.
        let on = usage(json!(367_000), json!(true));
        assert_eq!(read(on), (400_000, Some(367_000), Some(true)));
        // Off: a threshold it would not act on is not said.
        let off = usage(json!(367_000), json!(false));
        assert_eq!(read(off), (400_000, None, Some(false)));
        // An older Claude Code says neither.
        let older = json!({ "totalTokens": 120_000, "maxTokens": 400_000 });
        assert_eq!(read(older), (400_000, None, None));
        // Stored as before when neither is known.
        let bare = AgentEvent::ContextUsage {
            used: 1,
            max: 2,
            categories: vec![],
            compact_at: None,
            auto_compact: None,
        };
        let json = serde_json::to_value(&bare).expect("serialises");
        assert_eq!(json.get("compact_at"), None);
        assert_eq!(json.get("auto_compact"), None);
    }

    #[test]
    fn a_compact_boundary_is_a_compaction_and_asks_how_full_the_context_is_now() {
        let boundary = |metadata: Value| {
            json!({ "type": "system", "subtype": "compact_boundary",
                    "session_id": "abc", "compact_metadata": metadata })
        };
        let asked = |message: &Value| -> Vec<Value> {
            questions_after(message, &mut true)
                .iter()
                .filter_map(|question| question.pointer("/request/subtype").cloned())
                .collect()
        };
        let manual = boundary(json!({ "trigger": "manual", "pre_tokens": 120_000 }));
        assert_eq!(
            parse(&manual),
            vec![AgentEvent::Compacted {
                auto: false,
                before: Some(120_000),
                after: None,
            }]
        );
        assert_eq!(asked(&manual), vec![json!("get_context_usage")]);
        // `before` is the whole context, `after` the messages alone, as Claude Code counts them.
        let auto =
            boundary(json!({ "trigger": "auto", "pre_tokens": 367_412, "post_tokens": 41_007 }));
        assert_eq!(
            parse(&auto),
            vec![AgentEvent::Compacted {
                auto: true,
                before: Some(367_412),
                after: Some(41_007),
            }]
        );
        // One without its figures is still a compaction, by hand unless it says otherwise.
        assert_eq!(
            parse(&json!({ "type": "system", "subtype": "compact_boundary" })),
            vec![AgentEvent::Compacted {
                auto: false,
                before: None,
                after: None,
            }]
        );
        // As stored: the figures it does not have are left out.
        let stored = serde_json::to_value(AgentEvent::Compacted {
            auto: false,
            before: Some(5),
            after: None,
        })
        .expect("serialises");
        assert_eq!(
            stored,
            json!({ "type": "compacted", "auto": false, "before": 5 })
        );
    }

    #[test]
    fn compacting_is_told_from_claude_codes_status() {
        let status =
            |status: Value| json!({ "type": "system", "subtype": "status", "status": status });
        assert_eq!(
            parse(&status(json!("compacting"))),
            vec![AgentEvent::Compacting { running: true }]
        );
        assert_eq!(
            parse(&status(Value::Null)),
            vec![AgentEvent::Compacting { running: false }]
        );
        // A status of another kind says nothing of compacting.
        assert_eq!(parse(&status(json!("requesting"))), vec![]);
        assert_eq!(
            serde_json::to_value(AgentEvent::Compacting { running: true }).expect("serialises"),
            json!({ "type": "compacting", "running": true })
        );
        // Asks nothing: the boundary that follows does.
        assert_eq!(
            questions_after(&status(json!("compacting")), &mut true),
            Vec::<Value>::new()
        );
    }

    #[test]
    fn nothing_to_compact_ends_the_turn_with_why_and_no_compaction() {
        // What Claude Code 2.1.348 sends for `/compact` on an empty conversation: its own reply
        // says why, and the turn ends without a boundary.
        const WHY: &str = "Error: No messages to compact";
        let reply = json!({ "type": "assistant", "session_id": "abc",
                            "message": { "content": [{ "type": "text", "text": WHY }] } });
        assert_eq!(parse(&reply), vec![AgentEvent::Text { text: WHY.into() }]);
        let result = json!({ "type": "result", "subtype": "success", "is_error": false,
                             "result": WHY, "session_id": "abc" });
        let events = parse(&result);
        assert!(
            matches!(
                events.as_slice(),
                [AgentEvent::TurnDone { is_error: false, result: Some(said), .. }]
                    if said == WHY
            ),
            "{events:?}"
        );
    }

    #[test]
    fn a_cancelled_request_is_withdrawn_once() {
        let pending = Pending::default();
        pending.insert("r1".into(), json!({}));
        let cancel = json!({ "type": "control_cancel_request", "request_id": "r1" });
        let withdrawn = AgentEvent::PermissionWithdrawn {
            request_id: "r1".into(),
        };
        assert_eq!(parse_message(&cancel, &pending), vec![withdrawn]);
        assert_eq!(parse_message(&cancel, &pending), vec![]);
    }

    #[test]
    fn unknown_messages_are_kept_not_dropped() {
        let raw = json!({ "type": "brand_new_thing", "x": 1 });
        assert_eq!(parse(&raw), vec![AgentEvent::Other { raw: raw.clone() }]);
        assert_eq!(
            parse(&json!({ "type": "system", "subtype": "hook_started" })),
            vec![]
        );
    }

    #[test]
    fn ask_supervision_maps_to_accept_edits_and_passes_rules() {
        let spec = SessionSpec {
            model: Some("haiku".into()),
            effort: Some(crate::agent::Effort::High),
            resume: Some("abc".into()),
            allowed_tools: vec!["Bash(git add:*)".into(), "Bash(git commit:*)".into()],
            disallowed_tools: vec!["Bash(git push --force:*)".into()],
            mcp_servers: vec![McpServer {
                name: "swarmed".into(),
                transport: McpTransport::Http {
                    url: "http://127.0.0.1:1".into(),
                    headers: BTreeMap::new(),
                },
            }],
            ..SessionSpec::default()
        };
        let args = args(&spec, Some(Path::new("/private/servers.json"))).join(" ");
        assert!(args.contains("--permission-mode acceptEdits"), "{args}");
        assert!(args.contains("--prompt-suggestions"), "{args}");
        assert!(args.contains("--replay-user-messages"), "{args}");
        assert!(args.contains("--resume abc"), "{args}");
        assert!(args.contains("--model haiku --effort high"), "{args}");
        assert!(
            args.contains("--allowedTools Bash(git add:*),Bash(git commit:*)"),
            "{args}"
        );
        assert!(
            args.contains("--disallowedTools Bash(git push --force:*)"),
            "{args}"
        );
        // The servers are named by the file they are in, never written out.
        assert!(
            args.contains("--mcp-config /private/servers.json"),
            "{args}"
        );
        assert!(!args.contains("mcpServers"), "{args}");
        assert!(!args.contains("--append-system-prompt"), "{args}");
    }

    #[test]
    fn the_compact_window_goes_as_autocompact_on_every_start_and_auto_passes_nothing() {
        let mcp = Some(Path::new("/private/servers.json"));
        let on = SessionSpec {
            effort: Some(crate::agent::Effort::High),
            compact_window: Some(1_000_000),
            ..SessionSpec::default()
        };
        // A plain number of tokens, beside the effort, and before the servers' file.
        let headless = args(&on, mcp).join(" ");
        assert!(
            headless.contains("--effort high --autocompact 1000000 --mcp-config"),
            "{headless}"
        );
        let helper = helper_args(&on, mcp, "{}", "hi").join(" ");
        assert!(helper.contains("--autocompact 1000000"), "{helper}");
        // Claude Code's own `auto`: no flag at all, which leaves it to choose.
        let auto = SessionSpec::default();
        assert!(!args(&auto, mcp).iter().any(|arg| arg == "--autocompact"));
        let helper = helper_args(&auto, mcp, "{}", "hi");
        assert!(!helper.iter().any(|arg| arg == "--autocompact"));
    }

    #[test]
    fn artifacts_are_on_where_wanted_and_swarmed_itself_was_started_saying_nothing_else() {
        let zero = || Some(OsString::from("0"));
        assert_eq!(artifact_flag(None, true), Some(OsString::from("1")));
        assert_eq!(artifact_flag(None, false), None);
        // What Swarmed itself was started with wins over the setting, either way.
        assert_eq!(artifact_flag(zero(), true), zero());
        let one = Some(OsString::from("1"));
        assert_eq!(artifact_flag(one.clone(), false), one);
        // The session is told of the tools only where they are on.
        for on in ["1", "true", "YES", " on "] {
            assert_eq!(
                artifact_guidance_at(OsStr::new(on)),
                Some(ARTIFACTS),
                "{on}"
            );
        }
        for off in ["0", "false", "", "no"] {
            assert_eq!(artifact_guidance_at(OsStr::new(off)), None, "{off}");
        }
    }

    #[tokio::test]
    async fn a_headless_claude_code_is_started_with_its_artifact_tools_on() {
        let dir = tempfile::tempdir().expect("temp dir");
        let said = dir.path().join("flag");
        let script = dir.path().join("claude");
        let body = format!(
            "#!/bin/sh\nprintf '%s' \"${{CLAUDE_CODE_ARTIFACT-unset}}\" > '{}'\n",
            said.display()
        );
        std::fs::write(&script, body).expect("written");
        let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        std::fs::set_permissions(&script, mode).expect("made runnable");
        let backend = ClaudeBackend { program: script };
        let given = || OsString::from(std::fs::read_to_string(&said).expect("the child wrote"));
        let flag = flag_given(&backend, dir.path(), true).await;
        assert_eq!(given(), flag, "wanted");
        let flag = flag_given(&backend, dir.path(), false).await;
        assert_eq!(given(), flag, "not wanted");
    }

    #[tokio::test]
    async fn what_has_git_run_the_hooks_reaches_claude_code() {
        let dir = tempfile::tempdir().expect("temp dir");
        let program = dir.path().join("claude");
        let said = dir.path().join("said");
        let body = format!(
            "#!/bin/sh\nenv | grep GIT_CONFIG | sort > '{0}.new'\nmv '{0}.new' '{0}'\n",
            said.display()
        );
        std::fs::write(&program, body).expect("written");
        let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        std::fs::set_permissions(&program, mode).expect("made runnable");
        let mut env = crate::secrets::SecretEnv(vec![
            ("GIT_CONFIG_COUNT".to_string(), "0".to_string()),
            ("CLAUDE_CODE_NEVER".to_string(), "passed on".to_string()),
        ]);
        let pairs = [("core.hooksPath", "/run/hooks".to_string())];
        crate::publish_hooks::environment::config_added(&mut env.0, &pairs);
        let spec = SessionSpec {
            cwd: dir.path().to_path_buf(),
            env,
            ..SessionSpec::default()
        };
        let mut handle = start_noting(&ClaudeBackend { program }, &spec).await;
        let exited = tokio::time::timeout(Duration::from_secs(10), until_exited(&mut handle));
        exited.await.expect("the child exits");
        let said = std::fs::read_to_string(&said).expect("the child wrote");
        // Whatever else of git's these tests were started with.
        let mut missing = vec![
            "GIT_CONFIG_COUNT=1",
            "GIT_CONFIG_KEY_0=core.hooksPath",
            "GIT_CONFIG_VALUE_0=/run/hooks",
            "SWARMED_GIT_CONFIG_BEFORE=0",
        ];
        missing.retain(|given| !said.lines().any(|line| line == *given));
        assert!(missing.is_empty(), "{missing:?}");
    }

    /// What `command` is told of each variable: its value, or `None` for one taken away.
    fn envs_of(command: &Command) -> BTreeMap<String, Option<String>> {
        let text = |value: &OsStr| value.to_string_lossy().into_owned();
        let envs = command.as_std().get_envs();
        envs.map(|(name, value)| (text(name), value.map(text)))
            .collect()
    }

    #[test]
    fn an_accounts_login_takes_every_inherited_claude_variable_away_then_sets_its_directory() {
        let inherited = [
            "CLAUDE_CONFIG_DIR",
            "CLAUDECODE",
            "ANTHROPIC_API_KEY",
            "HOME",
        ];
        let given = |auth: &Auth| {
            let mut command = Command::new("claude");
            apply_auth(
                &mut command,
                auth,
                inherited.into_iter().map(OsString::from),
            );
            envs_of(&command)
        };
        let account = given(&Auth::ConfigDir(PathBuf::from("/Users/me/.claude-work")));
        let dir = Some("/Users/me/.claude-work".to_string());
        assert_eq!(account.get(CONFIG_DIR_ENV), Some(&dir));
        assert_eq!(account.get("CLAUDECODE"), Some(&None));
        assert_eq!(account.get("ANTHROPIC_API_KEY"), Some(&None));
        assert!(!account.contains_key("HOME"), "{account:?}");
        // Claude Code's own sign-in: one in the shell Swarmed came from is taken away too.
        let main = given(&Auth::Subscription);
        assert_eq!(main.get(CONFIG_DIR_ENV), Some(&None));
        let key = given(&Auth::ApiKey("sk-test".to_string())); // gitleaks:allow
        assert_eq!(key.get(CONFIG_DIR_ENV), Some(&None));
        assert_eq!(given(&Auth::Inherit), BTreeMap::new());
    }

    #[test]
    fn what_claude_code_is_asked_by_itself_runs_on_the_account_it_is_for() {
        let dir = PathBuf::from("/Users/me/.claude-work");
        let on = |command: Command| envs_of(&command).remove(CONFIG_DIR_ENV);
        let account = account_auth(Some(dir.clone()));
        let titling = call(&text(TextKind::Title, "fix the login", None), &account);
        assert_eq!(on(titling), Some(Some(dir.to_string_lossy().into_owned())));
        let guide = call(&text(TextKind::Guide, "", Some("opus")), &account);
        assert_eq!(on(guide), Some(Some(dir.to_string_lossy().into_owned())));
        // Claude Code's own sign-in sets none: one inherited is taken away (above).
        let main = text(TextKind::SideQuestion, "", None);
        let main = call(&main, &account_auth(None));
        assert_eq!(on(main).flatten(), None);
    }

    #[tokio::test]
    async fn a_session_on_an_account_is_started_with_its_directory() {
        let dir = tempfile::tempdir().expect("temp dir");
        let said = dir.path().join("dir");
        let script = dir.path().join("claude");
        let body = format!(
            "#!/bin/sh\nprintf '%s' \"${{CLAUDE_CONFIG_DIR-unset}}\" > '{}'\n",
            said.display()
        );
        std::fs::write(&script, body).expect("written");
        let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        std::fs::set_permissions(&script, mode).expect("made runnable");
        let backend = ClaudeBackend { program: script };
        let work = dir.path().join("claude-work");
        let account = dir_given(&backend, dir.path(), Auth::ConfigDir(work.clone())).await;
        assert_eq!(account, work.to_string_lossy());
        assert_eq!(read(&said), account);
        let main = dir_given(&backend, dir.path(), Auth::Subscription).await;
        assert_eq!(main, "unset");
    }

    /// What the stand-in for `claude` in `folder` wrote of its configuration directory when
    /// started on `auth`.
    async fn dir_given(backend: &ClaudeBackend, folder: &Path, auth: Auth) -> String {
        let spec = SessionSpec {
            cwd: folder.to_path_buf(),
            auth,
            ..SessionSpec::default()
        };
        let mut handle = start_noting(backend, &spec).await;
        let exited = tokio::time::timeout(Duration::from_secs(10), until_exited(&mut handle));
        exited.await.expect("the child exits");
        read(&folder.join("dir"))
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).expect("the child wrote")
    }

    #[tokio::test]
    async fn an_artifact_a_call_published_is_reported_after_its_result() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("temp dir");
        let url = "https://claude.ai/artifact/SamplePricingTable";
        let call = json!({ "type": "assistant", "message": { "content": [{
            "type": "tool_use", "id": "t1", "name": "Artifact",
            "input": { "file_path": "/tmp/pricing.html" },
        }]}});
        let result = json!({
            "type": "user",
            "message": { "content": [{ "type": "tool_result", "tool_use_id": "t1",
                "content": format!("Published /tmp/pricing.html at {url} (Version 1)") }]},
            "tool_use_result": { "url": url, "title": "Pricing table", "owned": true },
        });
        std::fs::write(dir.path().join("said"), format!("{call}\n{result}\n")).expect("written");
        let program = dir.path().join("claude");
        std::fs::write(&program, "#!/bin/sh\ncat \"$(dirname \"$0\")/said\"\n").expect("written");
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))
            .expect("made runnable");
        let spec = SessionSpec {
            cwd: dir.path().to_path_buf(),
            ..SessionSpec::default()
        };
        let mut handle = start_noting(&ClaudeBackend { program }, &spec).await;
        let events = tokio::time::timeout(Duration::from_secs(10), until_exit(&mut handle))
            .await
            .expect("the child exits");
        let at = events
            .iter()
            .position(|event| matches!(event, AgentEvent::ToolResult { .. }))
            .expect("the result");
        assert_eq!(
            events.get(at + 1),
            Some(&AgentEvent::Artifact {
                url: url.to_string(),
                title: Some("Pricing table".to_string()),
            })
        );
    }

    /// What `handle` reports until its agent exits, the exit left out.
    async fn until_exit(handle: &mut AgentHandle) -> Vec<AgentEvent> {
        let mut events = Vec::new();
        while let Some(event) = handle.events.recv().await
            && !matches!(event, AgentEvent::Exited { .. })
        {
            events.push(event);
        }
        events
    }

    /// Starts `backend` in `cwd` with the artifact tools `wanted` or not, waits for its end, and
    /// says what its child should have been given, `unset` for nothing.
    async fn flag_given(backend: &ClaudeBackend, cwd: &Path, wanted: bool) -> OsString {
        let spec = SessionSpec {
            cwd: cwd.to_path_buf(),
            artifacts: wanted,
            ..SessionSpec::default()
        };
        let mut handle = start_noting(backend, &spec).await;
        let exited = tokio::time::timeout(Duration::from_secs(10), until_exited(&mut handle));
        exited.await.expect("the child exits");
        let expected = artifact_flag(std::env::var_os(ARTIFACT_ENV), wanted);
        expected.unwrap_or_else(|| OsString::from("unset"))
    }

    #[test]
    fn a_helper_runs_with_its_screen_its_hooks_and_its_prompt_last() {
        let private = tempfile::tempdir().expect("temp dir");
        let spec = SessionSpec {
            model: Some("opus".into()),
            effort: Some(crate::agent::Effort::Low),
            supervision: Supervision::Auto,
            allowed_tools: vec!["mcp__swarmed__show_html".into()],
            append_system_prompt: Some("Swarmed's guidance".into()),
            mcp_servers: vec![McpServer {
                name: "swarmed".into(),
                transport: McpTransport::Http {
                    url: "http://127.0.0.1:1".into(),
                    headers: BTreeMap::new(),
                },
            }],
            env: crate::secrets::SecretEnv(vec![
                ("SWARMED_SESSION".into(), "7".into()),
                ("ANTHROPIC_API_KEY".into(), "not passed on".into()), // gitleaks:allow
            ]),
            private_dir: Some(private.path().to_path_buf()),
            new_conversation: Some("0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d".into()),
            ..SessionSpec::default()
        };
        let backend = ClaudeBackend {
            program: PathBuf::from("/opt/claude"),
        };
        let launch = backend
            .helper(&spec, "-read the artifact", "the hook")
            .expect("offered")
            .expect("written");
        let args = &launch.args;
        // With its own screen: none of the headless protocol's flags.
        assert!(
            !args
                .iter()
                .any(|arg| arg == "-p" || arg == "--input-format")
        );
        let joined = args.join(" ");
        assert!(
            joined.starts_with("--permission-mode auto --settings "),
            "{joined}"
        );
        assert!(joined.contains("--model opus --effort low"), "{joined}");
        // On the id Swarmed chose, which its session holds.
        assert!(
            joined.contains("--session-id 0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d --model"),
            "{joined}"
        );
        assert!(
            joined.contains("--allowedTools mcp__swarmed__show_html"),
            "{joined}"
        );
        assert!(
            joined.contains("--append-system-prompt Swarmed's guidance"),
            "{joined}"
        );
        // The prompt comes last, after `--`, so that one starting with `-` is no option.
        assert_eq!(args[args.len() - 2..], ["--", "-read the artifact"]);
        // The servers are in a file only the user can read, held while the helper runs.
        let at = args
            .iter()
            .position(|arg| arg == "--mcp-config")
            .expect("given");
        let file = PathBuf::from(&args[at + 1]);
        assert!(file.starts_with(private.path()));
        assert!(
            std::fs::read_to_string(&file)
                .expect("written")
                .contains("mcpServers")
        );
        assert_eq!(
            launch.env,
            [("SWARMED_SESSION".to_string(), "7".to_string())]
        );
        // Every hook runs the command, and says which it is on its input.
        let settings: Value = serde_json::from_str(&args[3]).expect("json");
        let hooks = settings["hooks"].as_object().expect("hooks");
        for event in [
            "SessionStart",
            "UserPromptSubmit",
            "PermissionRequest",
            "Stop",
        ] {
            assert_eq!(
                hooks[event][0]["hooks"][0]["command"], "the hook",
                "{event}"
            );
        }
        assert_eq!(
            hooks["PreToolUse"][0]["matcher"],
            "AskUserQuestion|ExitPlanMode"
        );
        drop(launch);
        assert!(!file.exists(), "removed with the helper");
    }

    #[test]
    fn a_hook_passes_on_which_it_is_and_nothing_of_what_it_was_given() {
        let given = json!({
            "hook_event_name": "PreToolUse",
            "tool_name": "AskUserQuestion",
            "tool_input": { "questions": ["the card number?"] },
            "prompt": "what the user typed",
            "transcript_path": "/Users/someone/.claude/projects/x.jsonl",
            "session_id": "abc",
        });
        assert_eq!(
            hook_said(&given),
            json!({ "event": "PreToolUse", "notification": null, "tool": "AskUserQuestion" })
        );
    }

    #[test]
    fn each_hook_swarmed_asks_for_says_how_the_work_stands() {
        let heard = |event: &str, notification: Option<&str>, tool: Option<&str>| {
            hook_heard(&json!({ "event": event, "notification": notification, "tool": tool }))
        };
        assert_eq!(
            heard("SessionStart", None, None),
            Some(HelperHeard::Started)
        );
        assert_eq!(
            heard("UserPromptSubmit", None, None),
            Some(HelperHeard::TurnBegan)
        );
        let prompt = heard("PermissionRequest", None, Some("Bash"));
        assert_eq!(prompt, Some(HelperHeard::Waits));
        let asks = heard("PreToolUse", None, Some("AskUserQuestion"));
        assert_eq!(asks, Some(HelperHeard::Waits));
        assert_eq!(heard("PreToolUse", None, Some("Bash")), None);
        assert_eq!(
            heard("PostToolUse", None, Some("Bash")),
            Some(HelperHeard::Works)
        );
        let notified = heard("Notification", Some("permission_prompt"), None);
        assert_eq!(notified, Some(HelperHeard::Waits));
        let idle = heard("Notification", Some("idle_prompt"), None);
        assert_eq!(idle, Some(HelperHeard::TurnEnded));
        assert_eq!(heard("Notification", Some("auth_success"), None), None);
        assert_eq!(heard("Notification", None, None), None);
        assert_eq!(heard("Stop", None, None), Some(HelperHeard::TurnEnded));
        assert_eq!(heard("SessionEnd", None, None), None);
        assert_eq!(hook_heard(&json!({})), None);
    }

    #[test]
    fn a_session_taken_back_resumes_at_the_message_it_keeps_and_only_in_its_conversation() {
        let at = |resume: Option<&str>| {
            let spec = SessionSpec {
                resume: resume.map(String::from),
                resume_at: Some("u-7".into()),
                ..SessionSpec::default()
            };
            args(&spec, None).join(" ")
        };
        assert!(
            at(Some("abc")).contains("--resume abc --resume-session-at u-7"),
            "{}",
            at(Some("abc"))
        );
        // Without the conversation it is in, Claude Code would refuse to start.
        assert!(!at(None).contains("--resume-session-at"));
    }

    #[test]
    fn a_copy_forks_the_conversation_it_resumes_before_the_mcp_config_which_stays_last() {
        let started = |resume: Option<&str>, resume_at: Option<&str>, fork: bool| {
            let spec = SessionSpec {
                resume: resume.map(String::from),
                resume_at: resume_at.map(String::from),
                fork,
                append_system_prompt: Some("guidance".into()),
                ..SessionSpec::default()
            };
            args(&spec, Some(Path::new("/private/servers.json")))
        };
        let forked = started(Some("/home/a/.claude/projects/-a/abc.jsonl"), None, true);
        let joined = forked.join(" ");
        assert!(
            joined.contains("--resume /home/a/.claude/projects/-a/abc.jsonl --fork-session"),
            "{joined}"
        );
        assert_eq!(
            forked[forked.len() - 2..],
            ["--mcp-config", "/private/servers.json"]
        );
        let at = started(Some("abc"), Some("u-7"), true).join(" ");
        assert!(
            at.contains("--resume abc --resume-session-at u-7 --fork-session --append"),
            "{at}"
        );
        // Unasked, or with nothing to copy, Claude Code is not told to fork.
        let fork = "--fork-session".to_string();
        assert!(!started(Some("abc"), None, false).contains(&fork));
        assert!(!started(None, None, true).contains(&fork));
    }

    #[test]
    fn a_turn_ends_with_where_claude_codes_record_of_it_stands() {
        let mut point = None;
        let mut said = |message: Value| resume_point(&message, &mut point);
        let replayed = json!({ "type": "user", "isReplay": true, "uuid": "u-said-back",
            "message": { "role": "user", "content": "hi" } });
        assert_eq!(said(replayed), None);
        // A turn that kept nothing has nothing to say.
        assert_eq!(said(json!({ "type": "result", "is_error": true })), None);
        let answer = json!({ "type": "assistant", "parent_tool_use_id": null, "uuid": "u-1",
            "message": { "content": [{ "type": "tool_use", "id": "t", "name": "Bash" }] } });
        let result = json!({ "type": "user", "parent_tool_use_id": null, "uuid": "u-2",
            "message": { "content": [{ "type": "tool_result", "tool_use_id": "t" }] } });
        let sub = json!({ "type": "assistant", "parent_tool_use_id": "t", "uuid": "u-sub",
            "message": { "content": [] } });
        for message in [answer, result, sub] {
            assert_eq!(said(message), None);
        }
        // The last of the agent's own, not its sub-agent's, and once.
        let ended = json!({ "type": "result", "is_error": false });
        assert_eq!(
            said(ended.clone()),
            Some(AgentEvent::ResumePoint {
                uuid: "u-2".to_string()
            })
        );
        assert_eq!(said(ended), None);
    }

    /// A stand-in for `claude` in `folder`: it notes its arguments, copies the file it is
    /// given for its MCP servers and notes who may read that, then waits for its input to end.
    fn noting_program(folder: &Path) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let program = folder.join("claude");
        let script = "#!/bin/sh\nout=$(dirname \"$0\")\nprintf '%s\\n' \"$@\" > \"$out/args\"\n\
            while [ $# -gt 0 ]; do\n  if [ \"$1\" = --mcp-config ]; then\n    \
            cp \"$2\" \"$out/servers\"\n    ls -l \"$2\" | cut -c1-10 > \"$out/mode\"\n  fi\n  \
            shift\ndone\ncat > /dev/null\n";
        std::fs::write(&program, script).expect("writes");
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))
            .expect("makes it a program");
        program
    }

    /// Starts `backend`, trying again while the system still counts its program as being
    /// written, which it can for a moment when another test starts a process meanwhile.
    async fn start_noting(backend: &ClaudeBackend, spec: &SessionSpec) -> AgentHandle {
        let mut started = backend.start(spec.clone());
        let mut tries = 0;
        while started.is_err() && tries < 50 {
            tokio::time::sleep(Duration::from_millis(20)).await;
            started = backend.start(spec.clone());
            tries += 1;
        }
        started.expect("starts")
    }

    /// Whether `folder` is empty, or becomes so within a couple of seconds.
    async fn emptied(folder: &Path) -> bool {
        let left = || std::fs::read_dir(folder).expect("reads").count();
        let mut waited = 0;
        while left() != 0 && waited < 100 {
            tokio::time::sleep(Duration::from_millis(20)).await;
            waited += 1;
        }
        left() == 0
    }

    #[tokio::test]
    async fn mcp_servers_reach_claude_code_in_a_private_file_that_goes_with_it() {
        let dir = tempfile::tempdir().expect("temp dir");
        let private = dir.path().join("run").join("7");
        let secret = BTreeMap::from([("TOKEN".to_string(), "hunter2".to_string())]);
        let spec = SessionSpec {
            cwd: dir.path().to_path_buf(),
            auth: Auth::Inherit,
            mcp_servers: vec![McpServer {
                name: "db".into(),
                transport: McpTransport::Stdio {
                    command: "npx".into(),
                    args: vec![],
                    env: secret,
                },
            }],
            private_dir: Some(private.clone()),
            ..SessionSpec::default()
        };
        // What a run that never cleaned up left in the session's folder goes at the start.
        std::fs::create_dir_all(&private).expect("creates");
        let stale = private.join(format!("{PRIVATE_FILE_PREFIX}1-1.json"));
        std::fs::write(&stale, "{}").expect("writes");
        let backend = ClaudeBackend {
            program: noting_program(dir.path()),
        };
        let mut handle = start_noting(&backend, &spec).await;
        drop(handle.commands);
        let ended = tokio::time::timeout(Duration::from_secs(10), handle.events.recv()).await;
        assert!(
            matches!(ended, Ok(Some(AgentEvent::Exited { code: Some(0), .. }))),
            "{ended:?}"
        );

        let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).expect("noted");
        let args = read("args");
        assert!(!args.contains("hunter2"), "{args}");
        assert!(args.contains(&*private.to_string_lossy()), "{args}");
        assert!(read("servers").contains(r#""TOKEN":"hunter2""#));
        assert_eq!(read("mode").trim(), "-rw-------");
        assert!(!stale.exists());
        // The agent has gone, and its file with it.
        assert!(emptied(&private).await, "the file was left behind");
    }

    #[tokio::test]
    async fn a_missing_claude_code_says_what_to_install() {
        let backend = ClaudeBackend {
            program: "/nonexistent/claude".into(),
        };
        let error = backend
            .start(SessionSpec::default())
            .expect_err("started without a program");
        assert!(
            matches!(&error, Error::ClaudeMissing(program) if program == "/nonexistent/claude")
        );
        let said = error.to_string();
        assert!(
            said.contains("Settings, under Agents") && said.contains("sign in"),
            "{said}"
        );
    }

    #[test]
    fn a_sub_agent_in_the_background_is_tied_to_the_call_that_started_it() {
        let pending = Pending::default();
        let started = json!({
            "type": "system", "subtype": "task_started", "task_id": "a1",
            "description": "Code review of PR 258", "task_type": "local_agent",
            "tool_use_id": "toolu_agent",
        });
        let ended = json!({
            "type": "system", "subtype": "task_notification", "task_id": "a1",
            "status": "completed", "summary": "Agent completed", "tool_use_id": "toolu_agent",
        });
        for (message, state) in [
            (started, BackgroundState::Running),
            (ended, BackgroundState::Completed),
        ] {
            let parsed = parse_message(&message, &pending);
            let tied = matches!(
                parsed.as_slice(),
                [AgentEvent::Background { tool_use_id: Some(id), state: read, .. }]
                    if id == "toolu_agent" && *read == state
            );
            assert!(tied, "{parsed:?}");
        }
        // One recorded before the field was there still reads, as tied to nothing.
        let old = r#"{"type":"background","task_id":"b1","description":"d","kind":"local_bash","state":"running","summary":null}"#;
        let read: AgentEvent = serde_json::from_str(old).expect("reads");
        assert!(matches!(
            read,
            AgentEvent::Background {
                tool_use_id: None,
                ..
            }
        ));
    }

    #[test]
    fn where_a_background_command_writes_is_read_from_its_start_and_its_end() {
        let pending = Pending::default();
        let file = "/private/tmp/claude-501/p/s/tasks/bzufoxos3.output";
        let result = json!({
            "type": "user",
            "message": { "content": [{
                "type": "tool_result", "tool_use_id": "toolu_1",
                "content": format!("Command running in background with ID: bzufoxos3. Output is being written to: {file}."),
            }]},
        });
        let events = parse_message(&result, &pending);
        let running = matches!(
            events.as_slice(),
            [AgentEvent::ToolResult { .. }, AgentEvent::Background { task_id, state: BackgroundState::Running, output_file: Some(named), tool_use_id: Some(call), .. }]
                if task_id == "bzufoxos3" && named == file && call == "toolu_1"
        );
        assert!(running, "{events:?}");
        let ended = json!({
            "type": "system", "subtype": "task_notification", "task_id": "bzufoxos3",
            "status": "completed", "output_file": file,
        });
        let events = parse_message(&ended, &pending);
        let named = matches!(events.as_slice(), [AgentEvent::Background { output_file: Some(named), .. }] if named == file);
        assert!(named, "{events:?}");
        // A command sent there while its call waited on it is worded as Claude Code 2.1.330
        // words it, and marked as moved.
        let manual = json!({
            "type": "user",
            "message": { "content": [{
                "type": "tool_result", "tool_use_id": "toolu_2",
                "content": format!("Command was manually backgrounded by user with ID: b7. Output is being written to: {file}."),
            }]},
        });
        let events = parse_message(&manual, &pending);
        let moved = matches!(
            events.as_slice(),
            [AgentEvent::ToolResult { .. }, AgentEvent::Background { task_id, moved: true, output_file: Some(named), .. }]
                if task_id == "b7" && named == file
        );
        assert!(moved, "{events:?}");
        // Other wording says nothing about where output goes.
        let other = json!({
            "type": "user",
            "message": { "content": [{ "type": "tool_result", "tool_use_id": "t", "content": "Running." }]},
        });
        assert_eq!(parse_message(&other, &pending).len(), 1);
        // Nor does a result that quotes the words, as a file read back or a page would.
        let quoted = json!({
            "type": "user",
            "message": { "content": [{
                "type": "tool_result", "tool_use_id": "t",
                "content": format!("12\tCommand running in background with ID: made-up. Output is being written to: {file}."),
            }]},
        });
        assert_eq!(parse_message(&quoted, &pending).len(), 1);
    }

    #[test]
    fn a_message_said_back_as_claude_code_takes_it_in_is_heard() {
        let pending = Pending::default();
        // As Claude Code 2.1.330 says back a message written in the middle of a turn.
        let replayed = json!({
            "type": "user", "isReplay": true,
            "message": { "role": "user", "content": "Also, at the very end, add the word SECOND." },
        });
        assert_eq!(
            parse_message(&replayed, &pending),
            [AgentEvent::Heard {
                text: "Also, at the very end, add the word SECOND.".into()
            }]
        );
        let blocks = json!({
            "type": "user", "isReplay": true,
            "message": { "content": [{ "type": "text", "text": "a hint" }] },
        });
        let heard = parse_message(&blocks, &pending);
        assert_eq!(
            heard,
            [AgentEvent::Heard {
                text: "a hint".into()
            }]
        );
        // A tool's result is not the user's: it is read as before.
        let result = json!({
            "type": "user",
            "message": { "content": [{ "type": "tool_result", "tool_use_id": "t1", "content": "ok" }] },
        });
        assert!(matches!(
            parse_message(&result, &pending).as_slice(),
            [AgentEvent::ToolResult { .. }]
        ));
        // One Claude Code made up itself is nobody's message.
        let made_up = json!({
            "type": "user", "isReplay": true, "isSynthetic": true,
            "message": { "role": "user", "content": "This session is being continued." },
        });
        assert_eq!(parse_message(&made_up, &pending), []);
        // Nor is one it keeps beside the conversation, such as what a skill of its own says.
        let beside = json!({
            "type": "user", "isReplay": true, "isMeta": true,
            "message": { "role": "user", "content": "Base directory for this skill: /skills/x" },
        });
        assert_eq!(parse_message(&beside, &pending), []);
    }

    #[test]
    fn remote_control_is_asked_for_as_the_agent_sdk_asks_and_its_session_is_kept() {
        let line = |on, reattach: Option<&str>| {
            let command = AgentCommand::RemoteControl {
                on,
                name: "Fix the login".into(),
                reattach: reattach.map(String::from),
            };
            line_of(command, &Pending::default(), &mut 0)
        };
        let fresh = line(true, None);
        assert_eq!(fresh.get("request_id"), Some(&json!(REMOTE_ON_REQUEST)));
        assert_eq!(
            fresh.get("request"),
            Some(&json!({ "subtype": "remote_control", "enabled": true,
                "name": "Fix the login", "keep_session_on_exit": true }))
        );
        let again = line(true, Some("cse_1"));
        assert_eq!(
            again.pointer("/request/reattach_session_id"),
            Some(&json!("cse_1"))
        );
        let off = line(false, Some("cse_1"));
        assert_eq!(
            off.get("request"),
            Some(&json!({ "subtype": "remote_control", "enabled": false }))
        );
        assert_ne!(off.get("request_id"), Some(&json!(REMOTE_ON_REQUEST)));
    }

    #[test]
    fn claude_code_says_where_the_session_is_or_why_it_could_not_be_reached() {
        let pending = Pending::default();
        // As Claude Code 2.1.330 answers: the addresses, and its ids for the session.
        let on = json!({ "type": "control_response", "response": {
            "subtype": "success", "request_id": REMOTE_ON_REQUEST, "response": {
                "session_url": "https://claude.ai/code/cse_1",
                "connect_url": "https://claude.ai/code?environment=env_1",
                "environment_id": "env_1", "bridge_epoch": 1, "bridge_session_id": "cse_1" } } });
        assert_eq!(
            parse_message(&on, &pending),
            [AgentEvent::RemoteControl {
                state: RemoteState::On,
                url: Some("https://claude.ai/code/cse_1".into()),
                remote_id: Some("cse_1".into()),
                detail: None,
            }]
        );
        let refused = json!({ "type": "control_response", "response": {
            "subtype": "error", "request_id": REMOTE_ON_REQUEST,
            "error": "Remote Control requires a claude.ai subscription",
            "error_code": "remote_control_auth" } });
        assert_eq!(
            parse_message(&refused, &pending),
            [remote(
                RemoteState::Failed,
                Some("Remote Control requires a claude.ai subscription")
            )]
        );
        // Turning it off is answered with nothing worth hearing.
        let off = json!({ "type": "control_response", "response": {
            "subtype": "success", "request_id": REMOTE_OFF_REQUEST } });
        assert_eq!(parse_message(&off, &pending), []);
    }

    #[test]
    fn each_change_of_the_connection_to_claude_ai_is_reported() {
        let state = |fields: Value| {
            let message = with_fields(
                json!({ "type": "system", "subtype": "bridge_state",
                    "bridge_epoch": 1, "uuid": "u", "session_id": "s" }),
                fields,
            );
            match parse_message(&message, &Pending::default()).as_slice() {
                [AgentEvent::RemoteControl { state, detail, .. }] => (*state, detail.clone()),
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(state(json!({ "state": "ready" })).0, RemoteState::On);
        assert_eq!(
            state(json!({ "state": "connected", "recovered": true })).0,
            RemoteState::On
        );
        assert_eq!(
            state(json!({ "state": "reconnecting", "detail": "network" })),
            (RemoteState::Reconnecting, Some("network".to_string()))
        );
        // A failure is for good unless its kind says otherwise.
        assert_eq!(
            state(json!({ "state": "failed", "detail": "gone", "failure_kind": "terminal" })),
            (RemoteState::Failed, Some("gone".to_string()))
        );
        assert_eq!(
            state(json!({ "state": "failed", "failure_kind": "transient" })).0,
            RemoteState::Reconnecting
        );
        assert_eq!(
            state(json!({ "state": "policy_disabled", "detail": "" })),
            (RemoteState::Failed, None)
        );
    }

    /// `message` with the fields of `more` added.
    fn with_fields(mut message: Value, more: Value) -> Value {
        if let (Some(message), Value::Object(more)) = (message.as_object_mut(), more) {
            message.extend(more);
        }
        message
    }

    /// How Claude Code's report of an end with this status is read.
    fn ended_as(status: &str) -> Option<BackgroundState> {
        let ended = json!({
            "type": "system", "subtype": "task_notification", "task_id": "b1",
            "status": status, "summary": "it ended",
        });
        match parse_message(&ended, &Pending::default()).first() {
            Some(AgentEvent::Background { state, summary, .. }) if summary.is_some() => {
                Some(*state)
            }
            _ => None,
        }
    }

    #[test]
    fn what_claude_code_leaves_running_is_reported_at_its_start_and_its_end() {
        let pending = Pending::default();
        let started = json!({
            "type": "system", "subtype": "task_started", "task_id": "b1",
            "description": "Run the dev server", "task_type": "local_bash",
        });
        assert_eq!(
            parse_message(&started, &pending),
            [AgentEvent::Background {
                task_id: "b1".into(),
                description: "Run the dev server".into(),
                kind: "local_bash".into(),
                state: BackgroundState::Running,
                summary: None,
                tool_use_id: None,
                output_file: None,
                moved: false,
                unstoppable: false,
            }]
        );
        assert_eq!(ended_as("completed"), Some(BackgroundState::Completed));
        assert_eq!(ended_as("stopped"), Some(BackgroundState::Stopped));
        assert_eq!(ended_as("failed"), Some(BackgroundState::Failed));
        // The other things it says about them are not events of their own.
        let changed = json!({ "type": "system", "subtype": "background_tasks_changed" });
        assert_eq!(parse_message(&changed, &pending), []);
    }

    /// Claude Code's report of the start of task `id`, which call `call` started; in the
    /// foreground, its call waiting on it, unless `background`.
    fn task_started(id: &str, call: &str, kind: &str, background: bool) -> Value {
        json!({
            "type": "system", "subtype": "task_started", "task_id": id,
            "description": format!("run {id}"), "task_type": kind, "tool_use_id": call,
            "is_backgrounded": background,
        })
    }

    /// Claude Code's report of a change to task `id`, as Claude Code 2.1.330 sends it.
    fn task_updated(id: &str, patch: &Value) -> Value {
        json!({ "type": "system", "subtype": "task_updated", "task_id": id, "patch": patch })
    }

    #[test]
    fn work_a_call_waits_on_is_reported_only_once_it_moves_to_the_background() {
        let pending = Pending::default();
        let started = task_started("a1", "toolu_agent", "local_agent", false);
        assert_eq!(parse_message(&started, &pending), []);
        // A change that is no move says nothing either.
        let running = task_updated("a1", &json!({ "status": "running" }));
        assert_eq!(parse_message(&running, &pending), []);
        let moved = task_updated("a1", &json!({ "is_backgrounded": true }));
        assert_eq!(
            parse_message(&moved, &pending),
            [AgentEvent::Background {
                task_id: "a1".into(),
                description: "run a1".into(),
                kind: "local_agent".into(),
                state: BackgroundState::Running,
                summary: None,
                tool_use_id: Some("toolu_agent".into()),
                output_file: None,
                moved: true,
                unstoppable: false,
            }]
        );
        // From there on it is work left running, whose end is told.
        let ended = json!({
            "type": "system", "subtype": "task_notification", "task_id": "a1",
            "status": "completed", "summary": "done", "output_file": "",
        });
        let told = parse_message(&ended, &pending);
        let end = matches!(
            told.as_slice(),
            [AgentEvent::Background {
                state: BackgroundState::Completed,
                output_file: None,
                ..
            }]
        );
        assert!(end, "{told:?}");
    }

    #[test]
    fn work_that_ends_where_its_call_waited_is_never_listed_as_left_running() {
        let pending = Pending::default();
        let started = task_started("b1", "toolu_bash", "local_bash", false);
        let finished = task_updated("b1", &json!({ "status": "completed" }));
        let ended = json!({
            "type": "system", "subtype": "task_notification", "task_id": "b1",
            "status": "completed", "summary": "exit code 0",
        });
        for message in [started, finished, ended] {
            assert_eq!(parse_message(&message, &pending), [], "{message}");
        }
        // One that started in the background is reported as before, end and all.
        let background = task_started("b2", "toolu_2", "local_bash", true);
        assert_eq!(parse_message(&background, &pending).len(), 1);
        // A move nobody saw start is still a move, if a bare one.
        let unseen = task_updated("b3", &json!({ "is_backgrounded": true }));
        let bare = matches!(
            parse_message(&unseen, &pending).as_slice(),
            [AgentEvent::Background { task_id, moved: true, state: BackgroundState::Running, .. }]
                if task_id == "b3"
        );
        assert!(bare);
    }

    #[test]
    fn a_call_is_sent_to_the_background_as_the_agent_sdk_sends_it_and_the_answer_is_read() {
        let one = AgentCommand::SendToBackground {
            tool_use_id: Some("toolu_1".into()),
        };
        let line = line_of(one, &Pending::default(), &mut 0);
        assert_eq!(
            line,
            json!({
                "type": "control_request", "request_id": "swarmed-background:toolu_1",
                "request": { "subtype": "background_tasks", "tool_use_id": "toolu_1" },
            })
        );
        let every = AgentCommand::SendToBackground { tool_use_id: None };
        let line = line_of(every, &Pending::default(), &mut 0);
        assert_eq!(line["request"], json!({ "subtype": "background_tasks" }));

        let answer = |request_id: &str, response: Value| {
            let message = json!({ "type": "control_response", "response": with_fields(
                json!({ "request_id": request_id }), response) });
            parse_message(&message, &Pending::default())
        };
        let sent = |call: Option<&str>, moved: bool, refused: Option<&str>| {
            vec![AgentEvent::SentToBackground {
                tool_use_id: call.map(String::from),
                moved,
                refused: refused.map(String::from),
            }]
        };
        let success = |response: Value| json!({ "subtype": "success", "response": response });
        let call = "swarmed-background:toolu_1";
        let went = success(json!({ "backgrounded": true }));
        assert_eq!(answer(call, went), sent(Some("toolu_1"), true, None));
        // Ended already, or in the background already: it did not go.
        let stayed = success(json!({ "backgrounded": false }));
        assert_eq!(answer(call, stayed), sent(Some("toolu_1"), false, None));
        // Asked for every call, Claude Code answers with nothing but that it took the request.
        let taken = answer("swarmed-background", success(json!({})));
        assert_eq!(taken, sent(None, true, None));

        let error = |said: &str| json!({ "subtype": "error", "error": said });
        let disabled = "Background tasks are disabled in this session.";
        assert_eq!(
            answer(call, error(disabled)),
            sent(Some("toolu_1"), false, Some(disabled))
        );
        let older = answer(
            call,
            error("Unsupported control request subtype: background_tasks"),
        );
        let update = matches!(
            older.as_slice(),
            [AgentEvent::SentToBackground { refused: Some(said), .. }] if said.contains("update it")
        );
        assert!(update, "{older:?}");
        // An answer to another request of Swarmed's own is not taken for one.
        assert_eq!(answer("swarmed-backgroundx", success(json!({}))), []);
    }

    #[test]
    fn stopping_what_runs_in_the_background_names_it_to_claude_code() {
        let stop = AgentCommand::StopBackground {
            task_id: "b1".into(),
        };
        let line = line_of(stop, &Pending::default(), &mut 0);
        assert_eq!(
            line.get("request"),
            Some(&json!({ "subtype": "stop_task", "task_id": "b1" }))
        );
    }
}
