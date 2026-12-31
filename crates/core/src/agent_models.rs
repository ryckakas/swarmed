//! Asking an ACP agent which models it offers, so nobody has to type them in.
//!
//! Most agents say what they can run on as they open a session. Cursor (2026.12.29) requires
//! workspace trust for that, even in the temporary folder. It identifies itself by the sign-in
//! method in its greeting and can list models without a session. Only a Cursor that does not
//! know that request is asked to open a session. Nothing is sent to a model.
//!
//! Starting an agent briefly to ask it something is [`Brief`], which listing its own
//! conversations uses too (`agent/acp/listed.rs`): it runs in the system's temporary folder, on
//! the user's shell's `PATH`, says nothing on stderr that anyone reads, and is killed when it
//! is dropped. What it is asked waits at most [`ANSWER_TIMEOUT`] (`in_time`).

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

/// How long an agent started briefly may take to answer all it is asked.
pub(crate) const ANSWER_TIMEOUT: Duration = Duration::from_secs(45);

/// JSON-RPC's code for a method the server does not have.
const METHOD_NOT_FOUND: i64 = -32601;

/// The models `program` offers when started with `args` and the variables `env`, as it names
/// them. An `Err` says, in words for the user, why they could not be had.
///
/// `env` is what Swarmed starts a known agent with, so that it is asked as it runs, never the
/// user's own variables for it.
pub(crate) async fn offered(
    program: &Path,
    args: &[String],
    env: &[(&str, &str)],
) -> Result<Vec<String>, String> {
    let models = in_time(ANSWER_TIMEOUT, ask(program, args, env)).await?;
    if models.is_empty() {
        return Err("it did not say which models it offers".to_string());
    }
    Ok(models)
}

async fn ask(program: &Path, args: &[String], env: &[(&str, &str)]) -> Result<Vec<String>, String> {
    let mut agent = Brief::start(program, args, env)?;
    let greeted = agent.call("initialize", &greeting()).await?;
    let methods = greeted.get("authMethods").and_then(Value::as_array);
    if methods.is_some_and(|methods| methods.iter().any(|m| m["id"] == "cursor_login")) {
        let reply = agent
            .request("cursor/list_available_models", &json!({}))
            .await?;
        if reply.pointer("/error/code").and_then(Value::as_i64) != Some(METHOD_NOT_FOUND) {
            return Ok(named(answer_of(&reply)?.get("models"), "value"));
        }
    }
    let session = json!({ "cwd": Brief::cwd(), "mcpServers": [] });
    let opened = agent.call("session/new", &session).await?;
    Ok(models_in(&opened))
}

/// What `asking` comes to, if it comes within `limit`; else that the agent did not answer in
/// time.
pub(crate) async fn in_time<T>(
    limit: Duration,
    asking: impl Future<Output = Result<T, String>>,
) -> Result<T, String> {
    let answer = tokio::time::timeout(limit, asking).await;
    answer.map_err(|_| "it did not answer in time".to_string())?
}

/// An ACP agent started briefly to be asked something, and killed when this is dropped.
pub(crate) struct Brief {
    /// Held only so that the agent lives as long as this, and no longer.
    _child: Child,
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
    /// The id of the last request, which each one counts on from.
    asked: u64,
}

impl Brief {
    /// Starts `program` with `args` and the variables `env`, in [`Brief::cwd`]. An `Err` says
    /// in words why it could not be.
    pub(crate) fn start(
        program: &Path,
        args: &[String],
        env: &[(&str, &str)],
    ) -> Result<Self, String> {
        let mut child = Command::new(program)
            .args(args)
            .current_dir(Self::cwd())
            .env("PATH", crate::shellenv::path())
            .envs(env.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| format!("it could not be started: {error}"))?;
        let pipes = child.stdin.take().zip(child.stdout.take());
        let (stdin, stdout) = pipes.ok_or("its pipes are missing")?;
        Ok(Self {
            _child: child,
            stdin,
            lines: BufReader::new(stdout).lines(),
            asked: 0,
        })
    }

    /// The folder the agent runs in: the system's temporary folder, which nothing is kept in.
    pub(crate) fn cwd() -> PathBuf {
        std::env::temp_dir()
    }

    /// One request to the agent, and the result of its answer, or the agent's own words for
    /// why there is none. What it says in between, to nobody in particular, is passed over, as
    /// is a request of its own that happens to carry the same id.
    pub(crate) async fn call(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        answer_of(&self.request(method, params).await?)
    }

    /// Keep the error code when an older agent might not know the request.
    async fn request(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        self.asked += 1;
        let id = self.asked;
        let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        self.stdin
            .write_all(format!("{request}\n").as_bytes())
            .await
            .map_err(|_| "it stopped before answering".to_string())?;
        answer_to(&mut self.lines, id).await
    }
}

/// The whole reply, ignoring notifications and the agent's own requests.
async fn answer_to(lines: &mut Lines<BufReader<ChildStdout>>, id: u64) -> Result<Value, String> {
    let gone = |_| "it stopped before answering".to_string();
    while let Some(line) = lines.next_line().await.map_err(gone)? {
        let message: Value = serde_json::from_str(&line).unwrap_or_default();
        let answers = message.get("method").is_none();
        if answers && message.get("id").and_then(Value::as_u64) == Some(id) {
            return Ok(message);
        }
    }
    Err("it stopped before answering".to_string())
}

/// What the agent is greeted with. `parameterizedModelPicker` has Cursor list its models by
/// their plain names (`gpt-5.5`), with effort and speed as options of their own, as sessions
/// are greeted too (`agent/acp.rs`), rather than one id for each combination of them.
fn greeting() -> Value {
    json!({
        "protocolVersion": 1,
        "clientCapabilities": {
            "fs": { "readTextFile": false, "writeTextFile": false },
            "_meta": { "parameterizedModelPicker": true },
        },
        "clientInfo": { "name": "swarmed", "version": env!("CARGO_PKG_VERSION") },
    })
}

/// The result in an answer, or the agent's own words for why there is none.
fn answer_of(message: &Value) -> Result<Value, String> {
    if let Some(result) = message.get("result") {
        return Ok(result.clone());
    }
    let reason = message.pointer("/error/message").and_then(Value::as_str);
    Err(reason.unwrap_or("it refused").to_string())
}

fn named(list: Option<&Value>, key: &str) -> Vec<String> {
    let items = list.and_then(Value::as_array);
    let name = |item: &Value| item.get(key)?.as_str().map(String::from);
    items.map_or_else(Vec::new, |items| items.iter().filter_map(name).collect())
}

/// The models named in what an agent answers to opening a session: the values of its `model`
/// option, or, for agents that have no such option, its list of available models.
pub(crate) fn models_in(opened: &Value) -> Vec<String> {
    let options = opened.get("configOptions").and_then(Value::as_array);
    let is_model = |option: &&Value| option.get("id").and_then(Value::as_str) == Some("model");
    let model = options.and_then(|options| options.iter().find(is_model));
    let chosen = named(model.and_then(|model| model.get("options")), "value");
    if !chosen.is_empty() {
        return chosen;
    }
    named(opened.pointer("/models/availableModels"), "modelId")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_are_read_from_the_model_option_or_else_from_the_list() {
        let both = json!({
            "models": { "availableModels": [{ "modelId": "a[low]" }, { "modelId": "a[high]" }] },
            "configOptions": [
                { "id": "mode", "options": [{ "value": "agent" }] },
                { "id": "model", "options": [{ "value": "a", "name": "A" }, { "value": "b" }] },
            ],
        });
        assert_eq!(models_in(&both), ["a", "b"]);
        let listed = json!({ "models": { "availableModels": [{ "modelId": "x" }] } });
        assert_eq!(models_in(&listed), ["x"]);
        assert_eq!(
            models_in(&json!({ "sessionId": "s" })),
            Vec::<String>::new()
        );
    }

    #[test]
    fn the_greeting_asks_for_models_by_their_plain_names() {
        let greeting = greeting();
        let picker = "/clientCapabilities/_meta/parameterizedModelPicker";
        assert_eq!(greeting.pointer(picker), Some(&json!(true)));
        let fs = greeting.pointer("/clientCapabilities/fs/readTextFile");
        assert_eq!(fs, Some(&json!(false)));
        assert_eq!(greeting["protocolVersion"], 1);
    }

    #[test]
    fn a_refusal_is_given_in_the_agents_own_words() {
        let refused = json!({ "id": 2, "error": { "code": -32000, "message": "sign in first" } });
        assert_eq!(answer_of(&refused), Err("sign in first".to_string()));
        assert_eq!(
            answer_of(&json!({ "id": 2 })),
            Err("it refused".to_string())
        );
        assert_eq!(answer_of(&json!({ "id": 1, "result": {} })), Ok(json!({})));
    }
}
