//! An ACP agent's own conversations of some folders, as it lists them (`session/list`), for
//! taking one in (`AgentBackend::listed`).
//!
//! Listing is optional in ACP: an agent offers it under `sessionCapabilities.list`, and one
//! that does not lists nothing, which is no error. The agent is started briefly
//! (`agent_models::Brief`), greeted as a session greets it (`initialize_params`), and asked
//! once for each folder, following `nextCursor` for at most [`PAGES`] pages. An agent that
//! passes over the folder asked for lists the same conversations for each, which are kept once.
//!
//! Each conversation gives its id, the folder it ran in, its title and when it last changed.
//! The protocol says nothing of its first message, how many messages it holds or whether it is
//! open elsewhere, so those stay unknown. Nothing is read from `_meta`, and nothing is told
//! apart by which agent it is.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{AcpBackend, initialize_params, str_of};
use crate::agent::Listed;
use crate::agent_models::Brief;
use crate::secrets::SecretEnv;

/// How many pages of one folder's conversations are read at most: an agent that never stops
/// handing on a cursor is not followed for ever.
const PAGES: usize = 20;

/// The conversations `backend`'s agent keeps of the folders `cwds`, asked with `env` as a
/// session is started with it, or why they could not be had, in words. An agent that cannot
/// list its conversations has none to list.
pub(super) async fn listed(
    backend: &AcpBackend,
    cwds: &[PathBuf],
    env: &SecretEnv,
) -> Result<Vec<Listed>, String> {
    if cwds.is_empty() {
        return Ok(Vec::new());
    }
    // What the user wrote for the agent in agents.toml wins over a stored key, as at a start.
    let pairs = env.0.iter().chain(&backend.env);
    let env: Vec<(&str, &str)> = pairs.map(|(name, value)| (&**name, &**value)).collect();
    let mut agent = Brief::start(&backend.program, &backend.args, &env)?;
    let greeted = agent.call("initialize", &initialize_params()).await?;
    let lists = greeted.pointer("/agentCapabilities/sessionCapabilities/list");
    if lists.is_none_or(Value::is_null) {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for cwd in cwds {
        of_folder(&mut agent, cwd, &mut found).await?;
    }
    Ok(found)
}

/// Adds the conversations the agent keeps of `cwd` to `found`, page by page.
async fn of_folder(agent: &mut Brief, cwd: &Path, found: &mut Vec<Listed>) -> Result<(), String> {
    let mut cursor: Option<String> = None;
    for _ in 0..PAGES {
        let mut params = json!({ "cwd": cwd });
        if let Some(cursor) = cursor.take() {
            params["cursor"] = Value::String(cursor);
        }
        let page = agent.call("session/list", &params).await?;
        add_new(found, &page, cwd);
        cursor = str_of(&page, "nextCursor")
            .filter(|next| !next.is_empty())
            .map(String::from);
        if cursor.is_none() {
            break;
        }
    }
    Ok(())
}

/// Adds the conversations on `page`, asked for under `asked`, to `found`, but for those found
/// already.
fn add_new(found: &mut Vec<Listed>, page: &Value, asked: &Path) {
    let sessions = page.get("sessions").and_then(Value::as_array);
    let listed = sessions.into_iter().flatten();
    for listed in listed.filter_map(|info| listed_of(info, asked)) {
        if !found.iter().any(|known| known.id == listed.id) {
            found.push(listed);
        }
    }
}

/// One conversation as the agent lists it (`SessionInfo`), asked for under `asked`: the folder
/// it names, else that one. One without an id is none.
fn listed_of(info: &Value, asked: &Path) -> Option<Listed> {
    let id = str_of(info, "sessionId").filter(|id| !id.is_empty())?;
    let cwd = str_of(info, "cwd").map_or_else(|| asked.to_path_buf(), PathBuf::from);
    let title = str_of(info, "title").filter(|title| !title.trim().is_empty());
    let updated = str_of(info, "updatedAt").and_then(|at| at.parse::<jiff::Timestamp>().ok());
    Some(Listed {
        id: id.to_string(),
        cwd,
        title: title.map(String::from),
        changed_at: updated.map(jiff::Timestamp::as_second),
        ..Listed::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_is_read_from_what_the_agent_lists() {
        let asked = Path::new("/work/a");
        let info = json!({
            "sessionId": "s-1", "cwd": "/work/a", "title": "Fix the login",
            "updatedAt": "2026-12-13T10:00:00Z", "_meta": { "messages": 12 },
        });
        let listed = listed_of(&info, asked).expect("is one");
        assert_eq!(listed.id, "s-1");
        assert_eq!(listed.cwd, PathBuf::from("/work/a"));
        assert_eq!(listed.title.as_deref(), Some("Fix the login"));
        assert_eq!(listed.changed_at, Some(1_797_156_000));
        // Nothing is read from `_meta`, and what the protocol does not say stays unknown.
        assert_eq!(listed.messages, None);
        assert_eq!(listed.first_message, None);
        assert_eq!(listed.open_elsewhere, None);
    }

    #[test]
    fn what_the_agent_leaves_out_is_unknown_or_the_folder_asked_for() {
        let asked = Path::new("/work/b");
        let bare = json!({ "sessionId": "s-2", "title": " ", "updatedAt": "yesterday" });
        let listed = listed_of(&bare, asked).expect("is one");
        assert_eq!(listed.cwd, PathBuf::from("/work/b"));
        assert_eq!(listed.title, None);
        assert_eq!(listed.changed_at, None);
        // With an offset, as some agents write it.
        let offset = json!({ "sessionId": "s-3", "updatedAt": "2026-12-13T11:00:00+01:00" });
        let listed = listed_of(&offset, asked).expect("is one");
        assert_eq!(listed.changed_at, Some(1_797_156_000));
        assert!(listed_of(&json!({ "title": "no id" }), asked).is_none());
        assert!(listed_of(&json!({ "sessionId": "" }), asked).is_none());
    }
}
