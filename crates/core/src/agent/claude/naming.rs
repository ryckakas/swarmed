//! One title from Claude Code, with the CLI's model resolution, outside any workspace.
//! The final result alone cannot distinguish a turn that quietly switched to another model.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

use super::apply_auth;
use crate::agent::naming::{INSTRUCTIONS, NamingProcess, TIMEOUT};
use crate::agent::{Auth, Naming};

pub(super) fn name(
    program: PathBuf,
    prompt: String,
    model: Option<String>,
    auth: &Auth,
    env: &crate::secrets::SecretEnv,
    source: Option<PathBuf>,
) -> Naming {
    let mut command = Command::new(program);
    command
        .args([
            "-p",
            "--verbose",
            "--output-format",
            "stream-json",
            "--safe-mode",
        ])
        .args(["--setting-sources", "user", "--strict-mcp-config"])
        .args([
            "--no-session-persistence",
            "--tools",
            "",
            "--disable-slash-commands",
        ])
        .args(["--system-prompt", INSTRUCTIONS])
        .env("PATH", crate::shellenv::path());
    let default_from = source.filter(|_| model.is_none());
    if let Some(model) = model {
        command.arg("--model").arg(model);
    }
    command.envs(super::task_env(env).map(|(key, value)| (key, value)));
    apply_auth(&mut command, auth);
    Box::pin(async move {
        tokio::time::timeout(TIMEOUT, answer(command, prompt, default_from))
            .await
            .ok()?
    })
}

// Copy only the model value from the normal local and shared Claude project settings.
fn project_model(root: &Path) -> std::io::Result<Option<String>> {
    let root = root.canonicalize()?;
    for name in ["settings.local.json", "settings.json"] {
        let path = root.join(".claude").join(name);
        let path = match path.canonicalize() {
            Ok(path) if path.starts_with(&root) => path,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            _ => return Err(std::io::ErrorKind::InvalidInput.into()),
        };
        let settings = read_settings(&path)?;
        if let Some(model) = settings.get("model").filter(|value| !value.is_null()) {
            return Ok(Some(
                model
                    .as_str()
                    .ok_or(std::io::ErrorKind::InvalidData)?
                    .to_owned(),
            ));
        }
    }
    Ok(None)
}

fn read_settings(path: &Path) -> std::io::Result<Value> {
    const LIMIT: usize = 1024 * 1024;
    let metadata = path.metadata()?;
    if !metadata.is_file() || metadata.len() > LIMIT as u64 {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > LIMIT {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    Ok(serde_json::from_slice(&bytes)?)
}

async fn answer(mut command: Command, prompt: String, source: Option<PathBuf>) -> Option<String> {
    command.args(["--settings", &title_settings(source).await?]);
    let mut process = NamingProcess::start(&mut command)?;
    let mut input = process.child.stdin.take()?;
    input.write_all(prompt.as_bytes()).await.ok()?;
    drop(input);
    let output = process.child.stdout.take()?.take(1024 * 1024);
    let mut lines = BufReader::new(output).lines();
    let mut opened_on = None;
    let mut answered = false;
    while let Some(line) = lines.next_line().await.ok()? {
        let event: Value = serde_json::from_str(&line).ok()?;
        match (event["type"].as_str(), event["subtype"].as_str()) {
            (Some("system"), Some("init")) => {
                event["tools"].as_array().filter(|tools| tools.is_empty())?;
                opened_on = Some(event["model"].as_str()?.to_owned());
            }
            (Some("system"), Some(kind)) if kind.contains("fallback") => return None,
            (Some("assistant"), _) => {
                check_assistant(&event["message"], opened_on.as_deref()?)?;
                answered = true;
            }
            (Some("result"), _) if answered => {
                let title = result_text(&event)?;
                return process
                    .child
                    .wait()
                    .await
                    .ok()?
                    .success()
                    .then(|| title.to_owned());
            }
            _ => {}
        }
    }
    None
}

fn result_text(event: &Value) -> Option<&str> {
    let complete = event["subtype"] == "success"
        && event["is_error"] == false
        && event["stop_reason"] == "end_turn";
    event["result"]
        .as_str()
        .filter(|text| complete && !text.trim().is_empty())
}

fn check_assistant(message: &Value, model: &str) -> Option<()> {
    let tool_use = message["content"]
        .as_array()?
        .iter()
        .any(|block| block["type"] == "tool_use");
    (message["model"] == model && !tool_use).then_some(())
}

async fn title_settings(source: Option<PathBuf>) -> Option<String> {
    let mut settings = json!({"disableAllHooks":true,"fallbackModel":[]});
    if let Some(root) = source
        && let Some(model) = tokio::task::spawn_blocking(move || project_model(&root))
            .await
            .ok()?
            .ok()?
    {
        // Keep the project model at settings precedence. An inherited ANTHROPIC_MODEL or an
        // explicit --model still takes precedence as in a normal session.
        settings["model"] = Value::String(model);
    }
    Some(settings.to_string())
}
