//! One question to an agent, outside every session: a conversation of its own that Swarmed
//! does not keep, for the small things an agent can write for the user.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc::UnboundedReceiver;
use tokio::task::AbortHandle;

use crate::agent::{AgentBackend, AgentCommand, AgentEvent, SessionSpec, Supervision};

/// What the agent is told when it wants to use a tool: it was asked for words only.
const NO_TOOLS: &str = "Answer from what you were given, without using tools.";

/// Reads the agent's reply to the end of its turn, refusing every tool on the way. `None` if
/// the turn failed or the agent went away.
async fn reply(
    events: &mut UnboundedReceiver<AgentEvent>,
    commands: &tokio::sync::mpsc::UnboundedSender<AgentCommand>,
) -> Option<String> {
    let mut said = String::new();
    while let Some(event) = events.recv().await {
        match event {
            AgentEvent::Text { text } => said.push_str(&text),
            AgentEvent::PermissionRequest { request_id, .. } => {
                let reason = NO_TOOLS.to_string();
                commands
                    .send(AgentCommand::Deny { request_id, reason })
                    .ok();
            }
            AgentEvent::TurnDone { is_error, .. } => return (!is_error).then_some(said),
            AgentEvent::Exited { .. } => return None,
            _ => {}
        }
    }
    None
}

/// Ends the tasks that drive an agent and hold its process when it is dropped: when the answer
/// came, when the time ran out, or when whoever waited for the answer went away, as a side
/// question that is stopped does (`side.rs`).
struct Ending(Vec<AbortHandle>);

impl Drop for Ending {
    fn drop(&mut self) {
        for task in &self.0 {
            task.abort();
        }
    }
}

/// Starts `backend` as `spec` says, asks it `question` and returns what it answered, if it
/// did within `limit`. The agent is gone again when this returns, or when the future is
/// dropped before it does.
///
/// What it is asked about may be anything, a diff somebody else wrote for one, so it is held
/// to words whatever `spec` says of supervision: put into the mode of its own that plans or
/// only reads, and refused every tool it asks for. An agent with modes none of which holds it
/// back would run tools without asking; it is not started, and there is no answer.
pub(crate) async fn ask(
    backend: Arc<dyn AgentBackend>,
    spec: SessionSpec,
    question: String,
    limit: Duration,
) -> Option<String> {
    let spec = SessionSpec {
        supervision: Supervision::Plan,
        words_only: true,
        ..spec
    };
    let mut handle = backend.start(spec).ok()?;
    // Nobody listens to it once this ends, however it ends. An agent that took too long, or
    // was refused a tool and waits, would otherwise stay: it is ended for certain.
    let _ending = Ending(handle.tasks.clone());
    handle
        .commands
        .send(AgentCommand::UserMessage(question))
        .ok()?;
    let answer = tokio::time::timeout(limit, reply(&mut handle.events, &handle.commands)).await;
    answer.ok().flatten()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use tokio::sync::mpsc;

    use super::*;
    use crate::agent::AgentHandle;
    use crate::error::Result;

    /// Says so when it is dropped: when the task that holds it has ended.
    struct Ended(Arc<AtomicBool>);

    impl Drop for Ended {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    /// An agent that takes a message and never answers, as one that hangs does.
    #[derive(Debug, Default)]
    struct Silent {
        ended: Arc<AtomicBool>,
    }

    impl AgentBackend for Silent {
        fn start(&self, _spec: SessionSpec) -> Result<AgentHandle> {
            let (said, events) = mpsc::unbounded_channel::<AgentEvent>();
            let (commands, heard) = mpsc::unbounded_channel();
            let ended = Ended(Arc::clone(&self.ended));
            let hangs = tokio::spawn(hang((said, heard, ended)));
            Ok(AgentHandle {
                events,
                commands,
                pid: None,
                tasks: vec![hangs.abort_handle()],
            })
        }
    }

    /// Keeps `held` and never ends by itself.
    async fn hang<T>(held: T) {
        std::future::pending::<()>().await;
        drop(held);
    }

    #[tokio::test]
    async fn an_agent_that_does_not_answer_in_time_gives_none_and_is_ended() {
        let silent = Silent::default();
        let ended = Arc::clone(&silent.ended);
        let limit = Duration::from_millis(20);
        let spec = SessionSpec::default();
        let answer = ask(Arc::new(silent), spec, "name this".into(), limit).await;
        assert_eq!(answer, None);
        // Aborted, which takes effect once the task is next looked at.
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(ended.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn an_agent_whose_answer_nobody_waits_for_any_more_is_ended() {
        let silent = Silent::default();
        let ended = Arc::clone(&silent.ended);
        let limit = Duration::from_secs(600);
        let spec = SessionSpec::default();
        let asking = ask(Arc::new(silent), spec, "name this".into(), limit);
        // Whoever waited went away long before the limit: the future is dropped mid-wait.
        let gone = tokio::time::timeout(Duration::from_millis(20), asking).await;
        assert!(gone.is_err(), "the silent agent answered");
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(ended.load(Ordering::SeqCst));
    }
}
