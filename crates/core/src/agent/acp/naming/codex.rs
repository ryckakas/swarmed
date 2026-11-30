//! A native ephemeral thread bypasses codex-acp's persistent session and secondary title turn.
//! Codex has no single no-tools switch. Remove its built-in tool sources and configured MCPs
//! before starting the thread, then check the acknowledged session and MCP state before inference.

mod policy;

use std::path::Path;

use serde_json::{Value, json};
use tokio::process::Command;

use super::{Client, env};
use crate::agent::naming::INSTRUCTIONS;

// The ACP adapter applies these settings itself. A login exchange or an unrecognised
// override could change the account used by the CLI, so decline that request.
fn adapter_settings(command: &Command) -> Option<Value> {
    if env(command, "DEFAULT_AUTH_REQUEST").is_some_and(|value| !value.is_empty()) {
        return None;
    }
    let mut config = match env(command, "CODEX_CONFIG").filter(|v| !v.is_empty()) {
        Some(raw) => serde_json::from_str(raw.to_str()?).ok()?,
        None => json!({}),
    };
    let allowed = [
        "model",
        "model_reasoning_effort",
        "model_provider",
        "model_providers",
    ];
    if !config
        .as_object()?
        .keys()
        .all(|key| allowed.contains(&key.as_str()))
    {
        return None;
    }
    if let Some(provider) = env(command, "MODEL_PROVIDER").filter(|v| !v.is_empty()) {
        config["model_provider"] = json!(provider.to_str()?);
    }
    Some(config)
}

pub(super) async fn title(
    mut command: Command,
    model: Option<&str>,
    prompt: &str,
    source: Option<&Path>,
) -> Option<String> {
    let adapter_settings = adapter_settings(&command)?;
    command.args(["cli", "app-server"]);
    if let Some(provider) = adapter_settings.get("model_provider") {
        // Codex checks the thread's provider against the server's startup provider. Only the
        // identifier goes in argv. Provider definitions, which can hold keys, stay on stdin.
        let id = provider.as_str()?;
        if !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        {
            return None;
        }
        command.args(["-c", &format!("model_provider={provider}")]);
    }
    let mut client = Client::start(&mut command)?;
    let cwd = client.process.directory.path().canonicalize().ok()?;
    initialize(&mut client).await?;
    let params = thread_params(&mut client, &cwd, source, model, &adapter_settings).await?;
    let model = params["model"].as_str().map(str::to_owned);
    let effort = params["config"]["model_reasoning_effort"]
        .as_str()
        .map(str::to_owned);
    let provider = params["modelProvider"].as_str().map(str::to_owned);
    let started = client.call("thread/start", params).await?;
    if provider.is_some_and(|provider| started["modelProvider"] != provider) {
        return None;
    }
    let thread = checked_thread(&started, model.as_deref(), effort.as_deref())?;
    policy::check(&mut client, thread).await?;
    let text = format!(
        "Title this quoted request. Use no tools.\n{}",
        Value::String(prompt.to_owned())
    );
    let params = json!({"threadId":thread,"environments":[],"input":[{"type":"text","text":text,"text_elements":[]}],
        "outputSchema":{"type":"object","properties":{"title":{"type":"string"}},"required":["title"],"additionalProperties":false}});
    let started = client.call("turn/start", params).await?;
    completed_title(&mut client, thread, started["turn"]["id"].as_str()?).await
}

async fn initialize(client: &mut Client) -> Option<()> {
    let init = json!({"clientInfo":{"name":"swarmed","version":env!("CARGO_PKG_VERSION")},
        "capabilities":{"experimentalApi":true}});
    let init = client.call("initialize", init).await?;
    if init["userAgent"].as_str()?.split_whitespace().next()? != "swarmed/0.166.0" {
        // This engine has no no-tools primitive. A new engine needs its tool policy verified.
        return None;
    }
    client.write(json!({"method":"initialized"})).await
}

async fn thread_params(
    client: &mut Client,
    cwd: &Path,
    source: Option<&Path>,
    model: Option<&str>,
    adapter: &Value,
) -> Option<Value> {
    let config = client
        .call("config/read", json!({"cwd":cwd,"includeLayers":false}))
        .await?;
    let effective = &config["config"];
    let project = match source {
        Some(path) => Some(
            client
                .call("config/read", json!({"cwd":path,"includeLayers":false}))
                .await?,
        ),
        None => None,
    };
    let project = project.as_ref().map(|r| &r["config"]);
    if project.is_some_and(|config| !config.is_object()) {
        return None;
    }
    if project.is_some_and(|project| {
        [
            "model_provider",
            "model_providers",
            "forced_login_method",
            "forced_chatgpt_workspace_id",
        ]
        .iter()
        .any(|key| project[*key] != effective[*key])
    }) {
        // A different provider can use different credentials. Never silently charge the default.
        return None;
    }
    let model = model
        .or_else(|| adapter["model"].as_str())
        .or_else(|| project.and_then(|project| project["model"].as_str()));
    let mut config = policy::restrictions(client, effective).await?;
    for (key, value) in adapter.as_object()? {
        config[key] = value.clone();
    }
    let (model, effort) = model.map_or((None, None), split_model);
    let mut params = json!({"ephemeral":true,"cwd":cwd,"approvalPolicy":"never","sandbox":"read-only",
        "environments":[],"runtimeWorkspaceRoots":[],"selectedCapabilityRoots":[],"dynamicTools":[],
        "allowProviderModelFallback":false,"baseInstructions":INSTRUCTIONS,"developerInstructions":"",
        "config":config});
    if let Some(provider) = adapter.get("model_provider") {
        params["modelProvider"] = json!(provider.as_str()?);
    }
    if let Some(model) = model {
        params["model"] = json!(model);
    }
    if let Some(effort) = effort {
        params["config"]["model_reasoning_effort"] = json!(effort);
    }
    Some(params)
}

// Codex ACP also advertises model[effort] choices. The native protocol takes separate fields.
fn split_model(value: &str) -> (Option<&str>, Option<&str>) {
    let both = value
        .strip_suffix(']')
        .and_then(|value| value.rsplit_once('['));
    both.map_or((Some(value), None), |(model, effort)| {
        (Some(model), Some(effort))
    })
}

fn checked_thread<'a>(
    response: &'a Value,
    model: Option<&str>,
    effort: Option<&str>,
) -> Option<&'a str> {
    let thread = &response["thread"];
    let isolated = thread["ephemeral"] == true
        && thread.get("path")?.is_null()
        && thread["environments"].as_array()?.is_empty()
        && response["runtimeWorkspaceRoots"].as_array()?.is_empty()
        && response["approvalPolicy"] == "never"
        && response["sandbox"]["type"] == "readOnly"
        && response["sandbox"]["networkAccess"] == false;
    let selected = response["model"].as_str()?;
    (isolated
        && model.is_none_or(|wanted| wanted == selected)
        && effort.is_none_or(|wanted| response["reasoningEffort"] == wanted))
    .then(|| thread["id"].as_str())
    .flatten()
}

async fn completed_title(client: &mut Client, thread: &str, turn: &str) -> Option<String> {
    let mut title = None;
    loop {
        let message = match client.early.pop_front() {
            Some(early) => early,
            None => client.read().await?,
        };
        let params = &message["params"];
        if message.get("id").is_some() || params.get("threadId").is_some_and(|id| id != thread) {
            return None;
        }
        match message["method"].as_str()? {
            "item/started" | "item/completed" if params["turnId"] == turn => {
                update_title(
                    &mut title,
                    &params["item"],
                    message["method"] == "item/completed",
                )?;
            }
            "turn/completed"
                if params["threadId"] == thread
                    && params["turn"]["id"] == turn
                    && params["turn"]["status"] == "completed"
                    && params["turn"]["error"].is_null() =>
            {
                return title.filter(|s| !s.is_empty());
            }
            "turn/started" if params["threadId"] == thread && params["turn"]["id"] == turn => {}
            "warning"
            | "configWarning"
            | "deprecationNotice"
            | "thread/status/changed"
            | "thread/tokenUsage/updated"
            | "item/agentMessage/delta"
            | "item/reasoning/summaryTextDelta"
            | "item/reasoning/textDelta"
            | "item/reasoning/summaryPartAdded"
            | "account/rateLimits/updated" => {}
            _ => return None,
        }
    }
}

fn update_title(title: &mut Option<String>, item: &Value, completed: bool) -> Option<()> {
    // Older models omit the phase. A completed turn can use their last whole message.
    let final_answer = item["phase"].is_null() || item["phase"] == "final_answer";
    match item["type"].as_str()? {
        "agentMessage" if completed && final_answer => {
            let answer: Value = serde_json::from_str(item["text"].as_str()?).ok()?;
            *title = Some(answer["title"].as_str()?.trim().to_owned());
        }
        "agentMessage" | "userMessage" | "reasoning" => {}
        _ => return None,
    }
    Some(())
}
