//! Asking Claude Code which models it offers an account: what its `/model` picker lists for
//! that account, with an organisation's `availableModels` applied, pinned versions such as
//! `claude-fable-5-1` among them.
//!
//! Claude Code is started briefly in its stream-json mode, as [`super::ClaudeBackend`] starts it
//! for a title, on the account it is asked for (`CLAUDE_CONFIG_DIR`, `apply_auth`), in the
//! system's temporary folder, on the user's shell's `PATH`, saying nothing on stderr that
//! anyone reads. Unlike a title's call, its settings are read, since `availableModels` is one
//! of them; no MCP server is started (`--strict-mcp-config`) and nothing of the run is kept
//! (`--no-session-persistence`). It is sent one `initialize` control request, which it answers
//! without calling a model, and is killed once it has answered, or after
//! [`ANSWER_TIMEOUT`].
//!
//! Of the answer only `models` is read, and of each entry only `value` (what `--model` takes),
//! `displayName`, `description`, `resolvedModel` and `supportedEffortLevels` (with
//! `supportsEffort`, which says whether an entry without levels takes any), with the version
//! of Claude Code that gave it: `claude_code_version` in the answer, else the first word of
//! what `claude --version` prints. Everything else the answer holds, such as the account signed
//! in, its organisation, commands and agents, is never kept, passed on or logged.
//!
//! The `default` entry is what a session that leaves the model open runs on: Swarmed's own
//! "Default model", kept apart ([`ModelList::default`]) rather than offered as a model. An
//! entry is pinned when it runs on itself (`value` is its `resolvedModel`); an alias names a
//! newer model than itself. Checked on Claude Code 2.1.348.

use std::path::Path;
use std::process::Stdio;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

use super::{apply_auth, inherited, kind_of};
use crate::agent::{Auth, Effort, ModelsOffered};
use crate::agent_models::{ANSWER_TIMEOUT, in_time};
use crate::agents::{ModelInfo, ModelList};

/// The id of the one request Claude Code is sent.
const MODELS_REQUEST: &str = "swarmed-models";

/// Claude Code's value for what a session that leaves the model open runs on.
const DEFAULT: &str = "default";

/// Why there is no answer, when Claude Code ends or closes its output first.
const STOPPED: &str = "it stopped before answering";

/// What Claude Code's answer says: the models, if it gave them in a known shape, and its
/// version, if it said it.
type Said = (Option<ModelList>, Option<String>);

/// The models the Claude Code at `program` offers the account `auth` signs in with, and its
/// version. An `Err` says, in words for the user, why they could not be had.
pub(super) async fn offered(program: &Path, auth: &Auth) -> Result<ModelsOffered, String> {
    let (list, version) = in_time(ANSWER_TIMEOUT, ask(program, auth)).await?;
    let list = list.ok_or("it did not say which models it offers")?;
    let version = match version {
        Some(version) => Some(version),
        None => version_of(program).await,
    };
    Ok(ModelsOffered { list, version })
}

/// Starts Claude Code, sends it the request and reads its answer: the models, if it gave
/// them in a known shape, and its version, if it said it. It is killed when this returns.
async fn ask(program: &Path, auth: &Auth) -> Result<Said, String> {
    let mut child = command(program, auth)
        .spawn()
        .map_err(|error| format!("it could not be started: {error}"))?;
    let pipes = child.stdin.take().zip(child.stdout.take());
    let (mut stdin, stdout) = pipes.ok_or("its pipes are missing")?;
    stdin
        .write_all(format!("{}\n", request()).as_bytes())
        .await
        .map_err(|_| STOPPED.to_string())?;
    // Its standard input stays open until the answer is read: closed, it would end first.
    let mut lines = BufReader::new(stdout).lines();
    while let Some(line) = lines.next_line().await.map_err(|_| STOPPED.to_string())? {
        let message: Value = serde_json::from_str(&line).unwrap_or_default();
        if let Some(read) = read_answer(&message) {
            return read;
        }
    }
    Err(STOPPED.to_string())
}

/// How Claude Code is started to be asked: see the module's doc.
fn command(program: &Path, auth: &Auth) -> Command {
    let mut command = Command::new(program);
    command
        .arg("-p")
        .args([
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
        ])
        .args([
            "--verbose",
            "--strict-mcp-config",
            "--no-session-persistence",
        ])
        .current_dir(std::env::temp_dir())
        .env("PATH", crate::shellenv::path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    apply_auth(&mut command, auth, inherited());
    command
}

/// The request Claude Code is sent.
fn request() -> Value {
    json!({
        "type": "control_request",
        "request_id": MODELS_REQUEST,
        "request": { "subtype": "initialize" },
    })
}

/// What Claude Code's answer to the request says, if `message` is that answer: the models and
/// the version, or its own words for why there are none. `None` for any other message.
fn read_answer(message: &Value) -> Option<Result<Said, String>> {
    let response = message.get("response")?;
    let ours = kind_of(message, "type") == Some("control_response")
        && kind_of(response, "request_id") == Some(MODELS_REQUEST);
    if !ours {
        return None;
    }
    if kind_of(response, "subtype") == Some("error") {
        let reason = kind_of(response, "error").unwrap_or("it refused");
        return Some(Err(reason.to_string()));
    }
    let answer = response.get("response").unwrap_or(&Value::Null);
    let version = kind_of(answer, "claude_code_version").map(String::from);
    Some(Ok((list_in(answer), version)))
}

/// The models in an answer to `initialize`, the `default` entry apart; `None` without a list
/// of at least one entry in a known shape.
fn list_in(answer: &Value) -> Option<ModelList> {
    let entries = answer.get("models")?.as_array()?;
    // A Claude Code that says nothing of effort for any entry says nothing of it at all: its
    // models take what they take, and every effort is offered.
    let said = |entry: &Value| {
        entry.get("supportsEffort").is_some() || entry.get("supportedEffortLevels").is_some()
    };
    let efforts_said = entries.iter().any(said);
    let mut list = ModelList::default();
    for entry in entries
        .iter()
        .filter_map(|entry| entry_of(entry, efforts_said))
    {
        if entry.value == DEFAULT {
            list.default = Some(entry);
        } else {
            list.models.push(entry);
        }
    }
    let any = list.default.is_some() || !list.models.is_empty();
    any.then_some(list)
}

/// One entry of the list, if it has a value; with `efforts_said`, the answer says which
/// efforts its models take.
fn entry_of(entry: &Value, efforts_said: bool) -> Option<ModelInfo> {
    let value = text(entry, "value")?;
    let resolved = text(entry, "resolvedModel");
    // Without a model it runs on, a full id is a version of its own and a short word an alias.
    let pinned = resolved.as_deref().map_or_else(
        || value.starts_with("claude-"),
        |resolved| resolved == value,
    );
    Some(ModelInfo {
        name: text(entry, "displayName").unwrap_or_else(|| value.clone()),
        description: text(entry, "description"),
        efforts: efforts_said.then(|| efforts_of(entry)).flatten(),
        resolved,
        pinned,
        value,
    })
}

/// The efforts an entry takes, those Swarmed knows, the least first: its levels; else every
/// one for an entry that says it takes effort; else none, as Haiku 4.5 takes none. `None`
/// for an entry that takes effort without saying which.
fn efforts_of(entry: &Value) -> Option<Vec<String>> {
    if let Some(levels) = entry.get("supportedEffortLevels").and_then(Value::as_array) {
        let named = |effort: &Effort| levels.iter().any(|level| level == effort.as_str());
        let known = Effort::ALL.iter().filter(|effort| named(effort));
        return Some(known.map(|effort| effort.as_str().to_string()).collect());
    }
    let takes = entry.get("supportsEffort").and_then(Value::as_bool) == Some(true);
    (!takes).then(Vec::new)
}

/// A string field of an entry, trimmed, unless it is blank.
fn text(entry: &Value, key: &str) -> Option<String> {
    let text = kind_of(entry, key)?.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// The version the Claude Code at `program` says it is: the first word of what
/// `claude --version` prints, such as `2.1.348`. `None` if it says nothing in time.
async fn version_of(program: &Path) -> Option<String> {
    let mut command = Command::new(program);
    command
        .arg("--version")
        .current_dir(std::env::temp_dir())
        .env("PATH", crate::shellenv::path())
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let output = tokio::time::timeout(ANSWER_TIMEOUT, command.output()).await;
    let output = output.ok()?.ok().filter(|output| output.status.success())?;
    let printed = String::from_utf8_lossy(&output.stdout);
    printed.split_whitespace().next().map(String::from)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// Claude Code 2.1.348's answer to `initialize`, cut down: some of its aliases and pinned
    /// versions as it gave them, with the default entry, an entry that takes no effort (Haiku
    /// 4.5), one with fewer levels (Opus 4.6) and one with no description. The account, its
    /// organisation, commands and agents are left as field names with made-up values, to show
    /// that nothing of them is read.
    const ANSWER: &str = r#"{"type":"control_response","response":{"subtype":"success","request_id":"swarmed-models","response":{
        "account":{"email":"someone@example.com","organization":"An organisation","subscriptionType":"max"},
        "commands":[{"name":"made-up-command"}],
        "agents":[{"name":"made-up-agent"}],
        "stored_login_organization_uuid":"made-up",
        "claude_code_version":"2.1.348",
        "models":[
            {"value":"default","resolvedModel":"claude-opus-5-5","displayName":"Default (recommended)","description":"Opus 5.5 · For complex work and everyday tasks","supportsEffort":true,"supportedEffortLevels":["low","medium","high","xhigh","max"],"supportsFastMode":true},
            {"value":"opus","resolvedModel":"claude-opus-5-5","displayName":"Opus 5.5","description":"For complex work and everyday tasks","supportsEffort":true,"supportedEffortLevels":["low","medium","high","xhigh","max"]},
            {"value":"fable","resolvedModel":"claude-fable-5-2","displayName":"Fable 5.2","description":"For your toughest challenges","supportsEffort":true,"supportedEffortLevels":["low","medium","high","xhigh","max"]},
            {"value":"claude-fable-5-1","resolvedModel":"claude-fable-5-1","displayName":"Fable 5.1","description":"For your toughest challenges","overflow":true,"supportsEffort":true,"supportedEffortLevels":["low","medium","high","xhigh","max"]},
            {"value":"claude-haiku-4-5-20251001","resolvedModel":"claude-haiku-4-5-20251001","displayName":"Haiku 4.5","description":"Fastest for quick answers","overflow":true,"supportsThinkingOff":true},
            {"value":"claude-opus-4-6","resolvedModel":"claude-opus-4-6","displayName":"Opus 4.6","description":"For complex work and everyday tasks","overflow":true,"supportsEffort":true,"supportedEffortLevels":["low","medium","high","max"]},
            {"value":"claude-mythos-5-1","resolvedModel":"claude-mythos-5-1","displayName":"Mythos 5.1","description":"","overflow":true,"supportsEffort":true,"supportedEffortLevels":["low","medium","high","xhigh","max"]}
        ]}}}"#;

    fn answer() -> Value {
        serde_json::from_str(ANSWER).expect("the fixture is JSON")
    }

    fn levels(names: &[&str]) -> Vec<String> {
        names.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn the_answer_gives_the_models_apart_from_the_default_and_the_version() {
        let read = read_answer(&answer()).expect("ours").expect("an answer");
        let (list, version) = read;
        assert_eq!(version.as_deref(), Some("2.1.348"));
        let list = list.expect("models");
        let default = list.default.as_ref().expect("the default entry");
        assert_eq!(default.name, "Default (recommended)");
        assert_eq!(default.resolved.as_deref(), Some("claude-opus-5-5"));
        assert!(!default.pinned);
        let values: Vec<&str> = list.models.iter().map(|m| m.value.as_str()).collect();
        assert_eq!(
            values,
            [
                "opus",
                "fable",
                "claude-fable-5-1",
                "claude-haiku-4-5-20251001",
                "claude-opus-4-6",
                "claude-mythos-5-1",
            ]
        );
        let fable = &list.models[1];
        assert_eq!(
            (fable.name.as_str(), fable.resolved.as_deref(), fable.pinned),
            ("Fable 5.2", Some("claude-fable-5-2"), false)
        );
        assert_eq!(
            fable.description.as_deref(),
            Some("For your toughest challenges")
        );
        let pinned = &list.models[2];
        assert_eq!((pinned.name.as_str(), pinned.pinned), ("Fable 5.1", true));
        // Efforts as each takes them: all, none, or fewer; a blank description is none.
        let all = Some(levels(&["low", "medium", "high", "xhigh", "max"]));
        assert_eq!(pinned.efforts, all);
        assert_eq!(list.models[3].efforts, Some(vec![]));
        assert_eq!(
            list.models[4].efforts,
            Some(levels(&["low", "medium", "high", "max"]))
        );
        assert_eq!(list.models[5].description, None);
    }

    #[test]
    fn nothing_but_the_models_and_the_version_is_read() {
        let (list, _) = read_answer(&answer()).expect("ours").expect("an answer");
        let kept = serde_json::to_string(&list.expect("models")).expect("writes");
        for left in [
            "account",
            "someone@example.com",
            "organisation",
            "subscriptionType",
            "made-up",
            "overflow",
            "supportsFastMode",
        ] {
            assert!(!kept.contains(left), "{left} in {kept}");
        }
    }

    #[test]
    fn efforts_are_offered_as_known_where_the_answer_says_nothing_of_them() {
        let older = json!({ "models": [
            { "value": "opus", "displayName": "Opus" },
            { "value": "claude-opus-4-8" },
        ]});
        let list = list_in(&older).expect("models");
        assert!(list.models.iter().all(|model| model.efforts.is_none()));
        // Without the model it runs on, a full id is pinned and a short word an alias.
        assert_eq!(
            (list.models[0].pinned, list.models[1].pinned),
            (false, true)
        );
        assert_eq!(list.models[1].name, "claude-opus-4-8");
        // A level Swarmed does not know is left out; one that takes effort without levels
        // takes what it takes.
        let newer = json!({ "models": [
            { "value": "a", "supportedEffortLevels": ["low", "ultra"] },
            { "value": "b", "supportsEffort": true },
        ]});
        let list = list_in(&newer).expect("models");
        assert_eq!(list.models[0].efforts, Some(levels(&["low"])));
        assert_eq!(list.models[1].efforts, None);
    }

    #[test]
    fn no_list_an_error_and_other_messages_are_told_apart() {
        assert_eq!(list_in(&json!({ "models": [] })), None);
        assert_eq!(
            list_in(&json!({ "models": [{ "displayName": "x" }] })),
            None
        );
        assert_eq!(list_in(&json!({})), None);
        let refused = json!({ "type": "control_response", "response": {
            "subtype": "error", "request_id": MODELS_REQUEST, "error": "not signed in",
        }});
        assert_eq!(
            read_answer(&refused),
            Some(Err("not signed in".to_string()))
        );
        let other = json!({ "type": "control_response", "response": {
            "subtype": "success", "request_id": "swarmed-usage", "response": {},
        }});
        assert_eq!(read_answer(&other), None);
        assert_eq!(read_answer(&json!({ "type": "system" })), None);
    }

    /// A stand-in for Claude Code at `dir/claude`: it notes what it was started with and
    /// asked, then answers with `answer`, made with the variables it has, and waits to be
    /// killed. `--version` prints `version`.
    fn stand_in(dir: &Path, answer: &str, version: &str) -> PathBuf {
        let body = format!(
            "#!/bin/sh\n\
             if [ \"$1\" = --version ]; then echo '{version} (Claude Code)'; exit 0; fi\n\
             printf '%s\\n' \"$@\" > '{args}'\n\
             read -r line\n\
             printf '%s\\n' \"$line\" > '{asked}'\n\
             echo '{{\"type\":\"system\",\"subtype\":\"hook_started\"}}'\n\
             echo \"{answer}\"\n\
             sleep 30\n",
            args = dir.join("args").display(),
            asked = dir.join("asked").display(),
        );
        runnable(&dir.join("claude"), &body)
    }

    /// A shell script at `path` that runs `body`.
    fn runnable(path: &Path, body: &str) -> PathBuf {
        std::fs::write(path, body).expect("written");
        let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        std::fs::set_permissions(path, mode).expect("made runnable");
        path.to_path_buf()
    }

    #[tokio::test]
    async fn claude_code_is_asked_once_on_the_account_and_its_answer_read_before_it_ends() {
        let dir = tempfile::tempdir().expect("temp dir");
        let answer = r#"{\"type\":\"control_response\",\"response\":{\"subtype\":\"success\",\"request_id\":\"swarmed-models\",\"response\":{\"claude_code_version\":\"9.9.9\",\"models\":[{\"value\":\"claude-fable-5-1\",\"resolvedModel\":\"claude-fable-5-1\",\"displayName\":\"$CLAUDE_CONFIG_DIR\"}]}}}"#;
        let program = stand_in(dir.path(), answer, "1.0.0");
        let account = Auth::ConfigDir(dir.path().join("work"));
        let offered = offered(&program, &account).await.expect("answers");
        // The answer's version wins over `--version`'s.
        assert_eq!(offered.version.as_deref(), Some("9.9.9"));
        let model = &offered.list.models[0];
        let work = dir.path().join("work").display().to_string();
        assert_eq!(
            (model.value.as_str(), model.name.as_str()),
            ("claude-fable-5-1", work.as_str())
        );
        let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).expect("noted");
        let args = read("args");
        let given = |flag: &str| args.lines().any(|arg| arg == flag);
        let flags = [
            "-p",
            "stream-json",
            "--verbose",
            "--strict-mcp-config",
            "--no-session-persistence",
        ];
        assert!(flags.into_iter().all(given), "{args}");
        // Its settings are read: `availableModels` is one of them.
        assert!(!args.contains("--setting-sources"), "{args}");
        let asked: Value = serde_json::from_str(read("asked").trim()).expect("JSON");
        assert_eq!(asked, request());
    }

    #[tokio::test]
    async fn the_version_comes_from_claude_code_itself_when_the_answer_has_none() {
        let dir = tempfile::tempdir().expect("temp dir");
        let answer = r#"{\"type\":\"control_response\",\"response\":{\"subtype\":\"success\",\"request_id\":\"swarmed-models\",\"response\":{\"models\":[{\"value\":\"opus\"}]}}}"#;
        let program = stand_in(dir.path(), answer, "2.1.400");
        let offered = offered(&program, &Auth::Subscription)
            .await
            .expect("answers");
        assert_eq!(offered.version.as_deref(), Some("2.1.400"));
        // One that ends without answering says so.
        let gone = runnable(&dir.path().join("gone"), "#!/bin/sh\nexit 0\n");
        let failed = super::offered(&gone, &Auth::Subscription).await;
        assert_eq!(failed, Err(STOPPED.to_string()));
    }
}
