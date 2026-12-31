//! Cursor (2026.12.29) requires workspace trust to open a session even in a temporary folder.
//! Only an older Cursor that does not know the direct request needs to open one.
//!
//! A missing, non-string or blank ID invalidates the whole list. Keeping just the readable
//! entries could silently discard the user's chosen default.

use async_trait::async_trait;
use serde_json::{Value, json};

use super::{Brief, ModelReader, Session};
use crate::agent_models::answer_of;

/// JSON-RPC's code for a method the server does not have.
const METHOD_NOT_FOUND: i64 = -32601;

struct Cursor;

/// Cursor identifies itself by the sign-in method it advertises.
pub(super) fn reader(greeting: &Value) -> Option<&'static dyn ModelReader> {
    let methods = greeting.get("authMethods")?.as_array()?;
    let recognized = methods.iter().any(|method| method["id"] == "cursor_login");
    recognized.then_some(&Cursor)
}

#[async_trait]
impl ModelReader for Cursor {
    async fn read(&self, agent: &mut Brief) -> Result<Vec<String>, String> {
        let reply = agent
            .request("cursor/list_available_models", &json!({}))
            .await?;
        if reply.pointer("/error/code").and_then(Value::as_i64) == Some(METHOD_NOT_FOUND) {
            return Session.read(agent).await;
        }
        models(&answer_of(&reply)?)
    }
}

fn models(result: &Value) -> Result<Vec<String>, String> {
    let models = result["models"]
        .as_array()
        .ok_or("Cursor did not return a list of models")?;
    let mut ids = Vec::with_capacity(models.len());
    for model in models {
        let id = model["value"]
            .as_str()
            .filter(|id| !id.trim().is_empty())
            .ok_or("Cursor listed a model without a valid ID")?;
        ids.push(id.to_string());
    }
    Ok(ids)
}
