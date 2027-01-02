//! Setting up agents, with stand-ins for Homebrew and for the agents' own programs.

use std::path::Path;
use std::sync::{Arc, Mutex};

use swarmed_core::agent::{FakeBackend, ModelsOffered};
use swarmed_core::{AgentSetup, CLAUDE, Core, Error, ModelInfo, ModelList};

use crate::common::{self, fixture};

/// An executable file at `path` that runs `script`.
fn executable(path: &Path, script: &str) {
    common::executable(path, &format!("#!/bin/sh\n{script}\n"));
}

/// A core that looks for programs in `tools` only. Its API keys are kept in memory, never in
/// the system's keychain: asking an agent for its models hands it the stored keys.
fn core_with_tools(fx: &common::Fixture, tools: &Path) -> Core {
    std::fs::create_dir_all(tools).expect("dir");
    let backend = Arc::new(FakeBackend::default());
    let mut core = Core::with_backend(fx.paths.clone(), backend).expect("opens");
    core.set_tool_dirs(vec![tools.to_path_buf()]);
    core
}

/// What the core says about setting up the agent `id`.
fn setup_of(core: &Core, id: &str) -> AgentSetup {
    let setups = core.agent_setups().expect("reads");
    let found = setups.into_iter().find(|setup| setup.id == id);
    found.expect("a known agent")
}

#[test]
fn claude_code_and_codex_can_be_set_up_like_any_other_agent() {
    let fx = fixture();
    let tools = fx.paths.data_dir.join("tools");
    let core = core_with_tools(&fx, &tools);
    let ids: Vec<String> = core
        .agent_setups()
        .expect("reads")
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(
        ids,
        [
            "claude",
            "codex",
            "opencode",
            "antigravity",
            "grok",
            "cursor"
        ]
    );

    // Claude Code is installed by its own installer, and needs nothing written down.
    let claude = setup_of(&core, "claude");
    assert_eq!((claude.installed.clone(), claude.configured), (None, false));
    assert!(claude.built_in);
    assert!(claude.install_command.contains("claude.ai/install.sh"));
    assert!(claude.sign_in.contains("/login"));
    executable(&tools.join("claude"), "exit 0");
    let claude = core.agent_configure("claude", None).expect("nothing to do");
    assert_eq!(claude.installed, Some(tools.join("claude")));
    assert!(claude.configured);
    assert!(!fx.paths.agents_config().exists());

    // Codex runs through its ACP adapter, started without arguments.
    let codex = setup_of(&core, "codex");
    assert_eq!(codex.install_command, "brew install codex-acp");
    assert!(!codex.built_in);
    executable(&tools.join("codex-acp"), "exit 0");
    let codex = core.agent_configure("codex", None).expect("configures");
    assert!(codex.configured);
    let written = std::fs::read_to_string(fx.paths.agents_config()).expect("written");
    let command = format!("command = \"{}\"", tools.join("codex-acp").display());
    assert!(written.contains(&command), "{written}");
    assert!(written.contains("args = []"), "{written}");
    assert!(core.agents().iter().any(|agent| agent.id == "codex"));
}

#[tokio::test]
async fn an_agent_that_knows_its_models_is_asked_for_them() {
    let fx = fixture();
    let tools = fx.paths.data_dir.join("tools");
    let core = core_with_tools(&fx, &tools);
    // A stand-in that answers the greeting, chatters, then says what it offers.
    let answers = r#"read greeting
echo '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1}}'
read session
echo '{"jsonrpc":"2.0","method":"_auth/status_update","params":{}}'
echo '{"jsonrpc":"2.0","id":2,"result":{"sessionId":"s","configOptions":[{"id":"model","options":[{"value":"gpt-a"},{"value":"gpt-b"}]}]}}'
sleep 5"#;
    executable(&tools.join("codex-acp"), answers);

    core.models_refresh("codex", None).await.expect("asks");
    let setup = setup_of(&core, "codex");
    assert_eq!(setup.models, ["gpt-a", "gpt-b"]);
    assert_eq!(setup.model_source, "agent");
    let codex = core.agents().into_iter().find(|agent| agent.id == "codex");
    // Offered by their names alone.
    let offered = codex.expect("offered").models;
    assert_eq!(
        offered,
        [ModelInfo::plain("gpt-a"), ModelInfo::plain("gpt-b")]
    );
    // What kept Claude Code's MCP servers from it is no longer written.
    let written = std::fs::read_to_string(fx.paths.agents_config()).expect("written");
    assert!(!written.contains("mcp_servers"), "{written}");

    // An agent that will not say leaves the models as they were, and says why.
    let unwilling = r#"read greeting
echo '{"jsonrpc":"2.0","id":1,"result":{}}'
read session
echo '{"jsonrpc":"2.0","id":2,"error":{"code":-32000,"message":"sign in first"}}'"#;
    executable(&tools.join("codex-acp"), unwilling);
    let refused = core.models_refresh("codex", None).await;
    assert!(
        matches!(&refused, Err(Error::Install { reason, .. }) if reason.ends_with("sign in first")),
        "{refused:?}"
    );
    assert_eq!(setup_of(&core, "codex").models, ["gpt-a", "gpt-b"]);
    // Nothing to ask of an agent whose models the user picks.
    executable(&tools.join("opencode"), "exit 0");
    core.models_refresh("opencode", None).await.expect("keeps");
    let picked = setup_of(&core, "opencode");
    assert_eq!(picked.model_source, "openrouter");
    assert_eq!(picked.models.len(), 3);
}

#[tokio::test]
async fn grok_build_is_started_in_ask_mode() {
    let fx = fixture();
    let tools = fx.paths.data_dir.join("tools");
    let core = core_with_tools(&fx, &tools);
    let grok = setup_of(&core, "grok");
    assert_eq!(grok.name, "Grok Build");
    assert_eq!(
        grok.install_command,
        "curl -fsSL https://x.ai/cli/install.sh | bash"
    );
    assert!(grok.sign_in.contains("grok login"), "{}", grok.sign_in);
    assert_eq!(grok.model_source, "agent");

    // A variable the user gave it by hand stays, and an entry without the one Swarmed starts
    // it with gets it.
    let config = fx.paths.agents_config();
    std::fs::write(
        &config,
        "[grok]\ncommand = \"grok\"\n[grok.env]\nGROK_LOG = \"debug\"\n",
    )
    .expect("writes");
    // A stand-in that names its one model after what it was started with.
    let answers = r#"read greeting
echo '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1}}'
read session
echo '{"jsonrpc":"2.0","id":2,"result":{"sessionId":"s","configOptions":[{"id":"model","options":[{"value":"grok-'"$GROK_AUTO_PERMISSION_MODE-$GROK_LOG"'"}]}]}}'
sleep 5"#;
    executable(&tools.join("grok"), answers);
    core.models_refresh("grok", None).await.expect("asks");
    let setup = setup_of(&core, "grok");
    // Asked with what it is started with, and nothing of the user's.
    assert_eq!(setup.models, ["grok-false-"]);

    let written = std::fs::read_to_string(&config).expect("written");
    let table: toml::Table = toml::from_str(&written).expect("toml");
    let entry = table["grok"].as_table().expect("an entry");
    let command = tools.join("grok").to_string_lossy().into_owned();
    assert_eq!(entry["command"].as_str(), Some(command.as_str()));
    let args: Vec<&str> = entry["args"]
        .as_array()
        .expect("args")
        .iter()
        .filter_map(toml::Value::as_str)
        .collect();
    assert_eq!(args, ["--no-auto-update", "agent", "--no-leader", "stdio"]);
    let env = entry["env"].as_table().expect("env");
    let env: Vec<(&str, &str)> = env
        .iter()
        .filter_map(|(name, value)| Some((name.as_str(), value.as_str()?)))
        .collect();
    assert_eq!(
        env,
        [
            ("GROK_AUTO_PERMISSION_MODE", "false"),
            ("GROK_LOG", "debug"),
        ]
    );
    assert!(core.agents().iter().any(|agent| agent.id == "grok"));

    // A value the user set for it is theirs: configuring again keeps it.
    let changed = written.replace(
        "GROK_AUTO_PERMISSION_MODE = \"false\"",
        "GROK_AUTO_PERMISSION_MODE = \"true\"",
    );
    assert_ne!(changed, written, "{written}");
    std::fs::write(&config, changed).expect("writes");
    core.agent_configure("grok", None).expect("configures");
    let written = std::fs::read_to_string(&config).expect("written");
    let table: toml::Table = toml::from_str(&written).expect("toml");
    let env = table["grok"]["env"].as_table().expect("env");
    assert_eq!(env["GROK_AUTO_PERMISSION_MODE"].as_str(), Some("true"));
    assert_eq!(env["GROK_LOG"].as_str(), Some("debug"));
}

#[tokio::test]
async fn cursor_is_started_as_cursor_agent_on_the_first_model_it_lists() {
    let fx = fixture();
    let tools = fx.paths.data_dir.join("tools");
    let core = core_with_tools(&fx, &tools);
    let cursor = setup_of(&core, "cursor");
    assert_eq!(cursor.name, "Cursor");
    assert_eq!(
        cursor.install_command,
        "curl https://cursor.com/install -fsS | bash"
    );
    assert!(
        cursor.sign_in.contains("cursor-agent login"),
        "{}",
        cursor.sign_in
    );
    assert_eq!(cursor.model_source, "agent");

    // Cursor 2026.12.29 refuses a session in the temporary folder. Asking for the list alone
    // needs no workspace trust, but still needs the key and the plain-name picker.
    let answers = r#"[ "$*" = acp ] || exit 1
read greeting
case "$greeting" in
  *'"parameterizedModelPicker":true'*) model=gpt-5.5 ;;
  *) model='gpt-5.5[context=272k,reasoning=medium,fast=false]' ;;
esac
echo '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1,"authMethods":[{"id":"cursor_login"}]}}'
read -r request
case "$request" in
  *'"method":"cursor/list_available_models"'*) ;;
  *) echo '{"jsonrpc":"2.0","id":2,"error":{"code":-32600,"message":"Workspace Trust Required"}}'; exit 0 ;;
esac
if [ "$CURSOR_API_KEY" != cursor-key-test ]; then
  echo '{"jsonrpc":"2.0","id":2,"error":{"code":-32000,"message":"not signed in"}}'
  exit 0
fi
echo '{"jsonrpc":"2.0","id":2,"result":{"models":[{"value":"auto-smart","name":"Auto"},{"value":"'"$model"'","configOptions":[]}]}}'
sleep 5"#;
    executable(&tools.join("cursor-agent"), answers);
    let unsigned = core.models_refresh("cursor", None).await;
    let refused =
        matches!(&unsigned, Err(Error::Install { reason, .. }) if reason.contains("not signed in"));
    assert!(refused, "{unsigned:?}");
    core.set_api_key("CURSOR_API_KEY", "cursor-key-test")
        .expect("stores");
    core.models_refresh("cursor", None).await.expect("asks");
    let setup = setup_of(&core, "cursor");
    assert_eq!(setup.models, ["auto-smart", "gpt-5.5"]);

    let written = std::fs::read_to_string(fx.paths.agents_config()).expect("written");
    let table: toml::Table = toml::from_str(&written).expect("toml");
    let entry = table["cursor"].as_table().expect("an entry");
    let command = tools.join("cursor-agent").to_string_lossy().into_owned();
    assert_eq!(entry["command"].as_str(), Some(command.as_str()));
    let args: Vec<&str> = entry["args"]
        .as_array()
        .expect("args")
        .iter()
        .filter_map(toml::Value::as_str)
        .collect();
    assert_eq!(args, ["acp"]);
    assert!(!entry.contains_key("env"), "{written}");

    // Cursor's own default is the model chosen last anywhere: a session runs on Auto instead.
    let agents = core.agents();
    let cursor = agents.iter().find(|agent| agent.id == "cursor");
    let cursor = cursor.expect("offered");
    assert_eq!(cursor.default_model.as_deref(), Some("auto-smart"));
    assert_eq!(setup.default_model.as_deref(), Some("auto-smart"));
}

#[tokio::test]
async fn cursor_falls_back_to_a_session_only_for_the_numeric_method_not_found_code() {
    let fx = fixture();
    let tools = fx.paths.data_dir.join("tools");
    let core = core_with_tools(&fx, &tools);
    let answers = r#"read -r greeting
echo '{"jsonrpc":"2.0","id":1,"result":{"authMethods":[{"id":"cursor_login"}]}}'
read -r request
case "$request" in *'"method":"cursor/list_available_models"'*) ;; *) exit 1 ;; esac
echo '{"jsonrpc":"2.0","id":2,"error":{"code":-32601,"message":"Method not found"}}'
read -r request
case "$request" in *'"method":"session/new"'*) ;; *) exit 1 ;; esac
echo '{"jsonrpc":"2.0","id":3,"result":{"configOptions":[{"id":"model","options":[{"value":"auto"}]}]}}'"#;
    let text_code = answers.replace("-32601", r#""-32601""#);
    executable(&tools.join("cursor-agent"), &text_code);
    let refused = core.models_refresh("cursor", None).await;
    assert!(
        matches!(&refused, Err(Error::Install { reason, .. }) if reason.ends_with("Method not found")),
        "{refused:?}"
    );

    executable(&tools.join("cursor-agent"), answers);
    core.models_refresh("cursor", None).await.expect("asks");
    let setup = setup_of(&core, "cursor");
    assert_eq!(setup.models, ["auto"]);
}

/// The model a session on Cursor that picks none starts on, as the agent menu says it; `None`
/// also while Cursor is not offered.
fn cursor_default(core: &Core) -> Option<String> {
    let agents = core.agents();
    let cursor = agents.into_iter().find(|agent| agent.id == "cursor");
    cursor?.default_model
}

#[tokio::test]
async fn the_user_chooses_the_default_model_and_reading_the_models_again_keeps_it() {
    let fx = fixture();
    let tools = fx.paths.data_dir.join("tools");
    let core = core_with_tools(&fx, &tools);
    // A stand-in that offers `models`, named with spaces between, in that order.
    let offering = |models: &str| {
        let options: Vec<String> = models
            .split(' ')
            .map(|model| format!(r#"{{"value":"{model}"}}"#))
            .collect();
        let answers = format!(
            r#"read greeting
echo '{{"jsonrpc":"2.0","id":1,"result":{{"protocolVersion":1}}}}'
read session
echo '{{"jsonrpc":"2.0","id":2,"result":{{"sessionId":"s","configOptions":[{{"id":"model","options":[{}]}}]}}}}'
sleep 5"#,
            options.join(",")
        );
        executable(&tools.join("cursor-agent"), &answers);
    };
    offering("auto-smart gpt-5.5 grok-4.7");
    core.models_refresh("cursor", None).await.expect("asks");
    assert_eq!(cursor_default(&core).as_deref(), Some("auto-smart"));

    // Chosen, it is listed first, and the rest keep the agent's order.
    let setup = core
        .agent_default_model("cursor", "grok-4.7")
        .expect("chooses");
    assert_eq!(setup.models, ["grok-4.7", "auto-smart", "gpt-5.5"]);
    assert_eq!(setup.default_model.as_deref(), Some("grok-4.7"));
    assert_eq!(cursor_default(&core).as_deref(), Some("grok-4.7"));
    let written = std::fs::read_to_string(fx.paths.agents_config()).expect("written");
    let table: toml::Table = toml::from_str(&written).expect("toml");
    let first = table["cursor"]["models"][0].as_str();
    assert_eq!(first, Some("grok-4.7"), "no key of its own: {written}");

    // Reading the models again keeps it first while the agent still offers it.
    offering("auto-smart gpt-5.6 grok-4.7");
    core.models_refresh("cursor", None).await.expect("asks");
    let again = setup_of(&core, "cursor");
    assert_eq!(again.models, ["grok-4.7", "auto-smart", "gpt-5.6"]);
    assert_eq!(cursor_default(&core).as_deref(), Some("grok-4.7"));
    // Gone from what it offers, the agent's own order is taken as it is.
    offering("auto-smart gpt-5.6");
    core.models_refresh("cursor", None).await.expect("asks");
    let gone = setup_of(&core, "cursor");
    assert_eq!(gone.models, ["auto-smart", "gpt-5.6"]);
    assert_eq!(cursor_default(&core).as_deref(), Some("auto-smart"));

    // Only a model offered for it, and only for an agent whose default Swarmed decides.
    let unknown = core.agent_default_model("cursor", "grok-4.7");
    let not_offered =
        matches!(&unknown, Err(Error::Install { reason, .. }) if reason.contains("not among"));
    assert!(not_offered, "{unknown:?}");
    executable(&tools.join("codex-acp"), "exit 0");
    core.agent_configure("codex", Some(vec!["gpt-a".into(), "gpt-b".into()]))
        .expect("configures");
    assert_eq!(setup_of(&core, "codex").default_model, None);
    let own = core.agent_default_model("codex", "gpt-b");
    let refused =
        matches!(&own, Err(Error::Install { reason, .. }) if reason.contains("its own default"));
    assert!(refused, "{own:?}");
    assert_eq!(setup_of(&core, "codex").models, ["gpt-a", "gpt-b"]);
}

#[test]
fn an_installed_agent_is_configured_without_editing_the_file() {
    let fx = fixture();
    let tools = fx.paths.data_dir.join("tools");
    let core = core_with_tools(&fx, &tools);

    let before = setup_of(&core, "opencode");
    assert_eq!((before.installed.clone(), before.configured), (None, false));
    assert!(before.install_command.starts_with("brew install "));

    // Something the user wrote by hand must survive.
    let config = fx.paths.agents_config();
    std::fs::write(&config, "[goose]\ncommand = \"goose\"\nargs = [\"acp\"]\n").expect("writes");
    // Configured, but with no program to start: not something to offer.
    let ids = |core: &Core| -> Vec<String> { core.agents().into_iter().map(|a| a.id).collect() };
    assert_eq!(ids(&core), ["claude"]);
    executable(&tools.join("opencode"), "exit 0");
    executable(&tools.join("goose"), "exit 0");

    let setup = core.agent_configure("opencode", None).expect("configures");
    assert_eq!(setup.installed, Some(tools.join("opencode")));
    assert!(setup.configured);
    assert_ne!(setup.models, Vec::<String>::new());
    // It is usable at once, started by its whole path, and the other entry is still there.
    assert_eq!(ids(&core), ["claude", "goose", "opencode"]);
    // Uninstalled again, it leaves the menu, though its entry stays.
    std::fs::remove_file(tools.join("goose")).expect("removes");
    assert_eq!(ids(&core), ["claude", "opencode"]);
    let written = std::fs::read_to_string(&config).expect("reads");
    assert!(written.contains(&format!(
        "command = \"{}\"",
        tools.join("opencode").display()
    )));
    assert!(written.contains("[goose]"));
}

#[test]
fn the_models_offered_are_the_users_to_choose() {
    let fx = fixture();
    let tools = fx.paths.data_dir.join("tools");
    let core = core_with_tools(&fx, &tools);
    executable(&tools.join("opencode"), "exit 0");

    let chosen = vec!["openrouter/x-ai/grok-4.7".to_string()];
    let setup = core
        .agent_configure("opencode", Some(chosen.clone()))
        .expect("configures");
    assert_eq!(setup.models, chosen);
    let opencode = core
        .agents()
        .into_iter()
        .find(|agent| agent.id == "opencode");
    let listed = opencode.expect("listed").models;
    let values: Vec<String> = listed.into_iter().map(|model| model.value).collect();
    assert_eq!(values, chosen);
    // Configuring again without naming models leaves the choice alone.
    let again = core.agent_configure("opencode", None).expect("configures");
    assert_eq!(again.models, chosen);
    assert_eq!(again.default_model, chosen.first().cloned());

    // A model named in OpenCode's own configuration is its default, which Swarmed leaves be.
    let own = &fx.paths.opencode_config_dir;
    std::fs::create_dir_all(own).expect("dir");
    std::fs::write(own.join("opencode.json"), r#"{"model":"anthropic/x"}"#).expect("writes");
    assert_eq!(setup_of(&core, "opencode").default_model, None);
    assert!(
        core.agent_default_model("opencode", &chosen[0]).is_err(),
        "its own default"
    );

    assert!(matches!(
        core.agent_configure("nope", None),
        Err(Error::AgentNotFound(id)) if id == "nope"
    ));
}

#[tokio::test]
async fn an_agent_added_by_hand_offers_what_its_entry_lists_and_is_never_asked() {
    let fx = fixture();
    let tools = fx.paths.data_dir.join("tools");
    let core = core_with_tools(&fx, &tools);
    let started = fx.paths.data_dir.join("started");
    let logs = format!("echo started >>'{}'", started.display());
    executable(&tools.join("goose"), &logs);
    let config = fx.paths.agents_config();
    let goose = "[goose]\ncommand = \"goose\"\nmodels = [\"own\", \"gpt-a\"]\n";
    std::fs::write(&config, goose).expect("writes");
    core.agent_configure("codex", Some(vec!["gpt-a".into(), "gpt-b".into()]))
        .expect("configures");

    // By their names alone, in its order, whatever the account: only Claude Code has accounts.
    let plain = |names: &[&str]| ModelList {
        default: None,
        models: names.iter().copied().map(ModelInfo::plain).collect(),
    };
    let expected = [
        ("goose", plain(&["own", "gpt-a"])),
        ("codex", plain(&["gpt-a", "gpt-b"])),
        ("nobody", plain(&[])),
    ];
    for (id, offered) in &expected {
        assert_eq!(core.models_offered(id, None), *offered, "{id}");
        assert_eq!(core.models_offered(id, Some("work")), *offered, "{id}");
    }

    let written = || std::fs::read_to_string(&config).expect("reads");
    let before = written();
    let refused = core.models_refresh("goose", None).await;
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(written(), before);
    assert_eq!(core.models_offered("goose", None), expected[0].1);
    assert!(!started.exists());
}

/// Puts a stand-in for each agent but Claude Code into `tools`, which notes in `started` that it ran,
/// and says as an ACP agent does that it offers two models, named after its program.
fn with_every_program(tools: &Path, started: &Path) {
    for program in ["codex-acp", "opencode", "agy", "grok", "cursor-agent"] {
        let answers = r#"echo PROGRAM >>'STARTED'
read greeting
echo '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1}}'
read session
echo '{"jsonrpc":"2.0","id":2,"result":{"configOptions":[{"id":"model","options":[{"value":"PROGRAM-a"},{"value":"PROGRAM-b"}]}]}}'"#;
        let answers = answers.replace("STARTED", &started.to_string_lossy());
        executable(&tools.join(program), &answers.replace("PROGRAM", program));
    }
}

#[tokio::test]
async fn reading_any_agent_s_models_again_returns_what_it_offers_from_then_on() {
    let fx = fixture();
    let tools = fx.paths.data_dir.join("tools");
    let mut core = core_with_tools(&fx, &tools);
    let started = fx.paths.data_dir.join("started");
    with_every_program(&tools, &started);
    let claude = |names: [&str; 2]| ModelList {
        default: Some(ModelInfo::plain("default")),
        models: names.map(ModelInfo::plain).to_vec(),
    };
    let (main, work) = (claude(["opus", "fable"]), claude(["opus", "haiku"]));
    let lists = [main.clone(), work.clone()];
    common::lists(&mut core, move |account| {
        let list = lists[usize::from(account.is_some())].clone();
        let version = None;
        Box::pin(std::future::ready(Ok(ModelsOffered { list, version })))
    });
    core.account_add("work", CLAUDE, &fx.paths.data_dir.join("work"))
        .expect("adds");

    let told = |program: &str| ModelList {
        default: None,
        models: ["a", "b"]
            .map(|name| ModelInfo::plain(&format!("{program}-{name}")))
            .to_vec(),
    };
    // The user picks OpenCode's: these are what a new entry starts with.
    let picked = [
        "openrouter/openai/gpt-6.2-sol",
        "openrouter/google/gemini-3.8-flash",
        "openrouter/anthropic/claude-sonnet-5.5",
    ];
    let picked = ModelList {
        default: None,
        models: picked.map(ModelInfo::plain).to_vec(),
    };
    let expected = [
        (CLAUDE, main),
        ("codex", told("codex-acp")),
        ("opencode", picked),
        ("antigravity", told("agy")),
        ("grok", told("grok")),
        ("cursor", told("cursor-agent")),
    ];
    let setups = core.agent_setups().expect("reads");
    let ids: Vec<&str> = setups.iter().map(|setup| setup.id.as_str()).collect();
    assert_eq!(ids, expected.each_ref().map(|(id, _)| *id));
    for (id, offered) in expected {
        let read = core.models_refresh(id, None).await.expect("reads");
        assert_eq!(read, offered, "{id}");
        assert_eq!(core.models_offered(id, None), offered, "{id}");
    }
    let read = core.models_refresh(CLAUDE, Some("work")).await;
    assert_eq!(read.expect("reads"), work);
    assert_eq!(core.models_offered(CLAUDE, Some("work")), work);
    // Each once, and OpenCode never.
    let started = std::fs::read_to_string(started).expect("reads");
    let started: Vec<&str> = started.lines().collect();
    assert_eq!(started, ["codex-acp", "agy", "grok", "cursor-agent"]);
}

/// What is said to whoever has the models of agent `id` read for `account`, which it cannot have.
async fn account_refused(core: &Core, id: &str, account: &str) -> String {
    let refused = core.models_refresh(id, Some(account)).await;
    let refused = refused.expect_err("refused");
    assert!(matches!(refused, Error::AccountInvalid(_)), "{refused:?}");
    refused.to_string()
}

#[tokio::test]
async fn an_account_named_for_an_agent_that_has_none_is_refused_before_anything_is_started() {
    let fx = fixture();
    let tools = fx.paths.data_dir.join("tools");
    let core = core_with_tools(&fx, &tools);
    let started = fx.paths.data_dir.join("started");
    with_every_program(&tools, &started);
    let dir = fx.paths.data_dir.join("work");
    core.account_add("work", CLAUDE, &dir).expect("adds");
    for id in ["codex", "opencode", "antigravity", "grok", "cursor"] {
        let words = format!("accounts are for Claude Code only for now, not for `{id}`");
        assert_eq!(account_refused(&core, id, "work").await, words);
        assert_eq!(account_refused(&core, id, "nope").await, words);
        // As it is said to whoever adds one for it.
        let added = core.account_add("more", id, &fx.paths.data_dir.join("more"));
        assert_eq!(added.expect_err("refused").to_string(), words);
    }
    // Nothing is known of this one, its accounts neither.
    let unknown = core.models_refresh("nobody", Some("work")).await;
    assert!(
        matches!(&unknown, Err(Error::AgentNotFound(id)) if id == "nobody"),
        "{unknown:?}"
    );
    assert!(!started.exists());
    assert!(!fx.paths.agents_config().exists());
}

#[tokio::test]
async fn an_agent_that_is_not_here_is_neither_asked_for_its_models_nor_set_up() {
    let fx = fixture();
    let core = core_with_tools(&fx, &fx.paths.data_dir.join("tools"));
    for (id, program) in [
        ("codex", "codex-acp"),
        ("opencode", "opencode"),
        ("antigravity", "agy"),
        ("grok", "grok"),
        ("cursor", "cursor-agent"),
    ] {
        let refused = core.models_refresh(id, None).await;
        assert!(
            matches!(&refused, Err(Error::AgentMissing(missing)) if missing == program),
            "{refused:?}"
        );
    }
    assert!(!fx.paths.agents_config().exists());
}

#[tokio::test]
async fn an_agent_is_installed_with_homebrew_and_set_up_in_one_go() {
    let fx = fixture();
    let tools = fx.paths.data_dir.join("tools");
    let core = core_with_tools(&fx, &tools);

    // Without Homebrew there is nothing to install with, and the error says so.
    let none = core
        .agent_install("opencode", &swarmed_core::hooks::discard)
        .await;
    assert!(matches!(none, Err(Error::Install { reason, .. }) if reason.contains("Homebrew")));

    // A stand-in that "installs" by putting the program next to itself.
    let installs = format!(
        "echo \"Installing $2\"; printf '#!/bin/sh\\n' > '{0}'; chmod +x '{0}'",
        tools.join("opencode").display()
    );
    executable(&tools.join("brew"), &installs);
    let printed = Mutex::new(Vec::new());
    let sink = |line: &str| printed.lock().expect("lock").push(line.to_string());
    let setup = core
        .agent_install("opencode", &sink)
        .await
        .expect("installs");
    assert_eq!(setup.installed, Some(tools.join("opencode")));
    assert!(setup.configured);
    let printed = printed.into_inner().expect("lock");
    assert_eq!(printed, ["Installing anomalyco/tap/opencode-v2"]);
    assert!(core.agents().iter().any(|agent| agent.id == "opencode"));

    // An installer that fails, or leaves nothing behind, is an error and not a silent success.
    std::fs::remove_file(tools.join("opencode")).expect("removes");
    executable(&tools.join("brew"), "echo nope >&2; exit 1");
    let failed = core
        .agent_install("opencode", &swarmed_core::hooks::discard)
        .await;
    assert!(matches!(failed, Err(Error::Install { .. })));
    executable(&tools.join("brew"), "exit 0");
    let empty = core
        .agent_install("opencode", &swarmed_core::hooks::discard)
        .await;
    assert!(matches!(empty, Err(Error::Install { reason, .. }) if reason.contains("nowhere")));
}

#[test]
fn opencodes_default_is_its_own_where_it_names_a_model_as_often_as_the_agents_are_read() {
    let fx = fixture();
    let core = core_with_tools(&fx, &fx.paths.data_dir.join("tools"));
    let own = &fx.paths.opencode_config_dir;
    std::fs::create_dir_all(own).expect("dir");
    let file = own.join("opencode.json");
    let models = ["openrouter/a/one", "openrouter/b/two"];
    let read_again = || {
        let setup = core.agent_configure("opencode", Some(models.map(String::from).to_vec()));
        setup.expect("configures").default_model
    };
    // What a session that leaves the model open runs on, as Swarmed has read the agents: this one,
    // and one that opens on the same files.
    let run_on = |core: &Core| {
        let mut agents = core.agents().into_iter();
        let opencode = agents.find(|agent| agent.id == "opencode");
        opencode.expect("listed").default_model
    };
    executable(&fx.paths.data_dir.join("tools/opencode"), "exit 0");
    let opened = || Core::open(fx.paths.clone()).expect("opens");
    for (config, default) in [
        (None, Some(models[0])),
        (Some(r#"{ "model": "anthropic/x" }"#), None),
        (Some(r#"{ "model": " " }"#), Some(models[0])),
    ] {
        if let Some(config) = config {
            std::fs::write(&file, config).expect("writes");
        }
        let default = default.map(String::from);
        assert_eq!(read_again(), default, "{config:?}");
        assert_eq!(run_on(&core), default, "{config:?}");
        assert_eq!(run_on(&opened()), default, "{config:?}");
    }
}
