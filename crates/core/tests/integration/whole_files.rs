//! Files of the user's that Swarmed changes, and whoever reads one of them just then.

use std::fs::File;
use std::path::PathBuf;
use std::sync::Arc;

use swarmed_core::agent::FakeBackend;
use swarmed_core::{Action, Core, McpServerInput};

use crate::common::{core_with_project, executable, fixture};

/// A file, and what changes it: called with another word each time.
type Changed<'a> = (PathBuf, Box<dyn Fn(&str) + 'a>);

fn action(word: &str) -> Action {
    Action {
        name: "Test".to_string(),
        icon: String::new(),
        prompt: word.to_string(),
        command: String::new(),
        background: false,
        of_project: false,
    }
}

/// Were a file emptied and then filled, whoever has it open would read on in the new text, and
/// whoever comes in between would find none.
#[tokio::test]
async fn whoever_reads_a_file_as_it_is_changed_has_the_text_before_whole() {
    let fx = fixture();
    let tools = fx.paths.data_dir.join("tools");
    drop(core_with_project(&fx).await);
    let backend = Arc::new(FakeBackend::default());
    let mut core = Core::with_backend(fx.paths.clone(), backend).expect("opens");
    core.set_tool_dirs(vec![tools.clone()]);
    std::fs::create_dir_all(&tools).expect("dir");
    executable(&tools.join("codex-acp"), "#!/bin/sh\nexit 0\n");
    let core = &core;
    let data = &fx.paths.data_dir;

    let save_action = |project: Option<&str>, word: &str| {
        core.action_save(project, &action(word)).expect("saves");
    };
    let files: Vec<Changed<'_>> = vec![
        (
            fx.paths.agents_config(),
            Box::new(|word| {
                let models = Some(vec![word.to_string()]);
                core.agent_configure("codex", models).expect("saves");
            }),
        ),
        (
            fx.paths.mcp_config(),
            Box::new(|word| {
                let server = McpServerInput {
                    name: "demo".to_string(),
                    command: format!("run {word}"),
                    ..McpServerInput::default()
                };
                core.mcp_save(&server).expect("saves");
            }),
        ),
        (
            fx.paths.custom_layout(),
            Box::new(|word| {
                let layout = format!(r#"{{"font": "{word}"}}"#);
                core.set_custom_layout(&layout).expect("saves");
            }),
        ),
        (
            fx.paths.terminal_config(),
            Box::new(|word| {
                let config = format!(r#"{{"font": "{word}"}}"#);
                core.set_terminal_config(&config).expect("saves");
            }),
        ),
        (
            fx.paths.templates(),
            Box::new(|word| drop(core.template_save("demo", word, None).expect("saves"))),
        ),
        (
            fx.paths.stylesheet(),
            Box::new(|word| drop(core.stylesheet_save(word).expect("saves"))),
        ),
        (
            data.join("actions.toml"),
            Box::new(|word| save_action(None, word)),
        ),
        (
            fx.paths.project_actions("demo"),
            Box::new(|word| save_action(Some("demo"), word)),
        ),
        (
            data.join("skills.toml"),
            Box::new(|word| core.skill_share("claude", word, false).expect("saves")),
        ),
    ];
    for (file, change) in files {
        let name = file.display();
        change("before");
        let before = std::fs::read_to_string(&file).expect("is there");
        assert!(before.contains("before"), "{name}: {before}");
        let open = File::open(&file).expect("opens");
        change("after");
        let read = std::io::read_to_string(open).expect("reads on");
        assert_eq!(read, before, "{name}");
        let after = std::fs::read_to_string(&file).expect("is there");
        assert!(after.contains("after"), "{name}: {after}");
    }
}
