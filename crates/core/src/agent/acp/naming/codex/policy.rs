//! Codex does not declare an exhaustive tool list to its app-server client. On the tested
//! engine turn off all features except authentication and transport and check the result.
//! `unified_exec` selects a shell implementation and remains on even with the shell tool off.

use serde_json::{Value, json};

use super::Client;

fn transport(name: &str) -> bool {
    matches!(
        name,
        "api_key_model_discovery"
            | "api_key_cyber_access_programs"
            | "content_item_kinds"
            | "enable_request_compression"
            | "system_proxy_fallback"
            | "secret_auth_storage"
            | "responses_websockets"
            | "responses_websockets_v2"
            | "remote_models"
    )
}

async fn features(client: &mut Client, thread: Option<&str>) -> Option<Vec<String>> {
    let list = client
        .call(
            "experimentalFeature/list",
            json!({"threadId":thread,"limit":1000}),
        )
        .await?;
    if !list["nextCursor"].is_null() {
        return None;
    }
    let items = list["data"].as_array()?;
    if !["shell_tool", "hooks", "plugins", "apps"]
        .iter()
        .all(|name| items.iter().any(|item| item["name"] == *name))
    {
        return None;
    }
    let mut enabled = Vec::new();
    for item in items {
        let name = item["name"].as_str()?;
        if item["enabled"].as_bool()? && item["stage"].as_str()? != "removed" && !transport(name) {
            enabled.push(name.to_owned());
        }
    }
    Some(enabled)
}

pub(super) async fn restrictions(client: &mut Client, effective: &Value) -> Option<Value> {
    effective.as_object()?;
    let mut config = json!({
        "web_search":"disabled","tools.update_plan.enabled":false,
        "tools.experimental_request_user_input.enabled":false,"project_doc_max_bytes":0,
        "include_apps_instructions":false,"apps._default.enabled":false,"notify":[],
        "features.skip_host_skill_discovery":true
    });
    for feature in features(client, None).await? {
        if feature != "skip_host_skill_discovery" {
            config[format!("features.{feature}")] = Value::Bool(false);
        }
    }
    let Some(servers) = effective.get("mcp_servers") else {
        return Some(config);
    };
    for name in servers.as_object()?.keys() {
        // Codex interprets dots in override keys as TOML path separators.
        if !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        {
            return None;
        }
        config[format!("mcp_servers.{name}.enabled")] = Value::Bool(false);
    }
    Some(config)
}

pub(super) async fn check(client: &mut Client, thread: &str) -> Option<()> {
    let active = features(client, Some(thread)).await?;
    if !active
        .iter()
        .all(|name| matches!(name.as_str(), "unified_exec" | "skip_host_skill_discovery"))
    {
        return None;
    }
    let servers = client
        .call(
            "mcpServerStatus/list",
            json!({"threadId":thread,"limit":1000}),
        )
        .await?;
    let disabled = |server: &Value| {
        server["runtimeStatus"] == "disabled"
            && server["tools"]
                .as_object()
                .is_some_and(serde_json::Map::is_empty)
    };
    (servers["nextCursor"].is_null() && servers["data"].as_array()?.iter().all(disabled))
        .then_some(())
}
