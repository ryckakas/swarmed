//! What agents are given Swarmed's own tool server as, and what they are told of it.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use swarmed_core::agent::{AgentBackend, AgentHandle, FakeBackend, SessionSpec};
use swarmed_core::{CLAUDE, Core, NewTaskOptions, hooks};

use crate::common::{self, fixture, started_on};

/// A stand-in for an agent, with what each of its starts was given.
#[derive(Debug, Default)]
struct Observed {
    agent: FakeBackend,
    started: Mutex<Vec<SessionSpec>>,
}

impl Observed {
    /// What the last start was given.
    fn last(&self) -> SessionSpec {
        let started = self.started.lock().expect("not poisoned");
        started.last().expect("was started").clone()
    }
}

impl AgentBackend for Observed {
    fn start(&self, spec: SessionSpec) -> swarmed_core::Result<AgentHandle> {
        self.started
            .lock()
            .expect("not poisoned")
            .push(spec.clone());
        self.agent.start(spec)
    }
}

/// A core with one task and Swarmed's tools, whose Claude Code is `claude`, and which has a skill
/// of Swarmed's own to offer.
async fn core_with(fx: &common::Fixture, claude: Arc<dyn AgentBackend>) -> Core {
    let mut core = Core::with_backend(fx.paths.clone(), claude).expect("opens");
    core.set_tool_server(PathBuf::from("/usr/local/bin/swarmed"));
    core.project_add(&fx.repo, None).await.expect("test setup");
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    core.skill_save("house-style", "How we write commits.", "Be brief.")
        .expect("saves");
    core
}

/// To the byte, since a rule in the user's own settings for Claude Code goes by the server's name.
#[tokio::test]
async fn claude_code_is_given_and_told_of_the_server_as_swarmed() {
    let fx = fixture();
    let claude = Arc::new(Observed::default());
    let core = core_with(&fx, claude.clone()).await;
    started_on(&core, CLAUDE);

    let given = claude.last();
    let servers: Vec<&str> = given.mcp_servers.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(servers, ["swarmed"]);
    assert_eq!(given.allowed_tools, ["mcp__swarmed__show_html"]);
    let told = given.append_system_prompt.expect("is told");
    for text in [
        include_str!("../fixtures/instructions/other_sessions.txt"),
        include_str!("../fixtures/instructions/skills.txt"),
        include_str!("../fixtures/instructions/views.txt"),
    ] {
        assert!(told.contains(text), "{text}\n\nis not in\n\n{told}");
    }
    assert_eq!(told.matches("`swarmed`").count(), 3, "{told}");
}
