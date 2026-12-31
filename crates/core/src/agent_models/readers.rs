//! How to ask for models is decided by what the agent says at startup. A user can run the
//! same program under another name, or put a different program in a known agent's place.

mod cursor;

use async_trait::async_trait;
use serde_json::{Value, json};

use super::{Brief, models_in};

/// One way of asking an already initialized ACP agent for the models it offers.
#[async_trait]
pub(super) trait ModelReader: Sync {
    /// Ask for the models in the order the agent offers them.
    async fn read(&self, agent: &mut Brief) -> Result<Vec<String>, String>;
}

/// Use the session's list unless the greeting identifies a more direct way.
pub(super) fn for_greeting(greeting: &Value) -> &'static dyn ModelReader {
    cursor::reader(greeting).unwrap_or(&Session)
}

struct Session;

#[async_trait]
impl ModelReader for Session {
    async fn read(&self, agent: &mut Brief) -> Result<Vec<String>, String> {
        let session = json!({ "cwd": Brief::cwd(), "mcpServers": [] });
        let opened = agent.call("session/new", &session).await?;
        Ok(models_in(&opened))
    }
}
