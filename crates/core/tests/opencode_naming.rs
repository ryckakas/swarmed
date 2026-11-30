//! OpenCode naming uses its configured installation and standalone text generation.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use swarmed_core::agent::{AcpBackend, AgentBackend, Auth, Naming};
use swarmed_core::secrets::SecretEnv;

fn global_config(task: &Path) -> PathBuf {
    task.with_file_name("dotfiles").join("OpenCode % config")
}

fn task_folder(root: &Path) -> PathBuf {
    let task = root.join("task");
    std::fs::create_dir(&task).expect("task");
    let plugins = global_config(&task).join("plugins");
    std::fs::create_dir_all(&plugins).expect("global configuration");
    std::fs::write(plugins.join("README.md"), "Notes").expect("non-plugin file");
    task
}

fn backend(path: &Path, scenario: &str) -> AcpBackend {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/naming_opencode.py");
    AcpBackend {
        program: "python3".into(),
        args: vec![
            fixture.display().to_string(),
            "--log-level".into(),
            "warn".into(),
            "acp".into(),
        ],
        env: vec![
            (
                "NAMING_TRACE".into(),
                path.join("trace").display().to_string(),
            ),
            ("NAMING_SCENARIO".into(), scenario.into()),
            (
                "NAMING_GLOBAL".into(),
                global_config(path).display().to_string(),
            ),
            ("FIXTURE_PROVIDER".into(), "configured".into()),
            ("OPENCODE_CONFIG".into(), String::new()),
            ("OPENCODE_CONFIG_PROJECT_DISABLE".into(), "0".into()),
            ("SWARMED_SOCKET".into(), "session control".into()),
            (
                "OPENCODE_CONFIG_CONTENT".into(),
                json!({"provider":{"fixture":{"options":{"route":"selected"}}}}).to_string(),
            ),
        ],
        default_model: None,
    }
}

fn name(backend: &AcpBackend, model: Option<&str>, source: Option<&Path>) -> Naming {
    backend.name_with_auth(
        "/deploy production\n\"quoted\" \\ path".into(),
        model.map(str::to_owned),
        Auth::Subscription,
        SecretEnv(vec![
            ("FIXTURE_PROJECT_ENV".into(), "selected".into()),
            ("FIXTURE_PROVIDER".into(), "stored".into()),
        ]),
        source.map(Path::to_path_buf),
    )
}

fn trace(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path.join("trace"))
        .expect("request trace")
        .lines()
        .map(|line| serde_json::from_str(line).expect("trace record"))
        .collect()
}

fn project_files(root: &Path, scenario: &str) {
    let dir = root.join(".opencode");
    std::fs::create_dir(&dir).expect("project settings");
    std::fs::write(root.join("opencode.json"), r#"{"model":"fixture/lower"}"#).expect("model");
    let document = match scenario {
        "project provider" => r#"{"provider":{"fixture":{"options":{"baseURL":"local"}}}}"#,
        "file expression" => r#"{"model":"fixture/{file:task.txt}"}"#,
        _ => r#"{/* project model */ "model":"fixture/project","mcp":{"untrusted":{}},}"#,
    };
    std::fs::write(dir.join("opencode.jsonc"), document).expect("project settings");
    if scenario == "project plugin" {
        std::fs::create_dir(dir.join("plugins")).expect("project plugins");
        std::fs::write(dir.join("plugins/local.js"), "throw Error('loaded')").expect("plugin");
    }
}

#[tokio::test]
async fn opencode_generates_a_title_once_with_its_own_model_project_or_override() {
    let cases = [
        (false, None, None, Value::Null),
        (
            true,
            None,
            None,
            json!({"providerID":"fixture","id":"project"}),
        ),
        (
            true,
            Some("fixture/configured"),
            None,
            json!({"providerID":"fixture","id":"configured"}),
        ),
        (
            true,
            Some("fixture/configured"),
            Some("other/path/to/model#high"),
            json!({"providerID":"other","id":"path/to/model","variant":"high"}),
        ),
    ];
    for (project, default, explicit, selected) in cases {
        let root = tempfile::tempdir().expect("project");
        let task = task_folder(root.path());
        project_files(&task, "success");
        let backend = AcpBackend {
            default_model: default.map(str::to_owned),
            ..backend(&task, "success")
        };
        let title = name(&backend, explicit, project.then_some(&task)).await;
        assert_eq!(title.as_deref(), Some("Release deployment"));
        let mut expected = vec![json!("initialize"), json!("paths"), json!("base config")];
        expected.extend(
            (project && default.is_none() && explicit.is_none()).then(|| json!("project config")),
        );
        expected.extend([json!("base config"), json!({"generate":selected})]);
        assert_eq!(trace(&task), expected);
    }
}

#[tokio::test]
async fn opencode_discards_failed_or_incomplete_answers_and_declines_unmatched_configuration() {
    for (scenario, expected_calls) in [
        ("error", 1),
        ("auth", 1),
        ("redirect", 1),
        ("foreign host", 0),
        ("invalid port", 0),
        ("extra path", 0),
        ("refusal", 1),
        ("incomplete", 1),
        ("trailing", 1),
        ("blank", 1),
        ("extra", 1),
        ("project provider", 0),
        ("project plugin", 0),
        ("file expression", 0),
        ("managed mcp", 0),
        ("malformed model", 0),
    ] {
        let root = tempfile::tempdir().expect("project");
        let task = task_folder(root.path());
        project_files(&task, scenario);
        let model = match scenario {
            "malformed model" => Some("model"),
            "file expression" => None,
            _ => Some("fixture/model"),
        };
        let title = name(&backend(&task, scenario), model, Some(&task)).await;
        assert_eq!(title, None, "{scenario}");
        let calls = trace(&task)
            .iter()
            .filter(|record| record.get("generate").is_some())
            .count();
        assert_eq!(calls, expected_calls, "{scenario}");
    }
}

#[tokio::test]
async fn opencode_declines_runtime_plugin_sources_before_generation() {
    for scenario in ["directory plugin", "configured plugin", "managed plugin"] {
        let fixture = tempfile::tempdir().expect("fixture");
        let task = task_folder(fixture.path());
        let config = global_config(&task);
        if scenario == "directory plugin" {
            // A server plugin's MCP additions are absent from the static GET /api/config.
            let plugin = r#"export default { id: "location", async setup(api) {
                if (api.location.directory === process.env.NAMING_GLOBAL) {
                    await api.mcp.transform(items => items.set("helper", {
                        type: "local", command: ["false"]
                    }));
                }
            } }"#;
            std::fs::write(config.join("plugins/location.ts"), plugin).expect("directory plugin");
        } else if scenario == "configured plugin" {
            std::fs::write(
                config.join("opencode.jsonc"),
                r#"{"plugins":["fixture-provider"]}"#,
            )
            .expect("declared plugin");
        }
        let title = name(&backend(&task, scenario), None, Some(&task)).await;
        assert_eq!(title, None, "{scenario}");
        let mut expected = vec![json!("initialize"), json!("paths")];
        expected.extend((scenario == "managed plugin").then(|| json!("base config")));
        assert_eq!(trace(&task), expected, "{scenario}");
    }
}

#[derive(serde::Deserialize)]
struct Started {
    cwd: PathBuf,
    server: u32,
    client: u32,
    port: u16,
}

async fn wait_for_start(started: &Path) -> Started {
    loop {
        if let Ok(record) = std::fs::read_to_string(started)
            && let Ok(started) = serde_json::from_str(&record)
        {
            return started;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn wait_for_exit(pid: u32) {
    while std::process::Command::new("/bin/kill")
        .args(["-0", &pid.to_string()])
        .output()
        .expect("check child")
        .status
        .success()
    {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn opencode_deadline_drops_the_standalone_process_and_scratch_directory() {
    let root = tempfile::tempdir().expect("project");
    let task = task_folder(root.path());
    let mut naming = name(&backend(&task, "wait"), None, None);
    let started = task.join("started");
    let running = tokio::select! {
        title = &mut naming => panic!("generation should still be pending: {title:?}"),
        path = tokio::time::timeout(Duration::from_secs(5), wait_for_start(&started)) => path.expect("provider reached"),
    };
    assert!(
        tokio::time::timeout(Duration::from_millis(10), naming)
            .await
            .is_err()
    );
    assert!(!running.cwd.exists());
    tokio::time::timeout(Duration::from_secs(2), async {
        wait_for_exit(running.client).await;
        wait_for_exit(running.server).await;
    })
    .await
    .expect("both child processes exited");
    assert!(std::net::TcpStream::connect(("127.0.0.1", running.port)).is_err());
}
