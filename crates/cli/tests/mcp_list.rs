//! `swarmed mcp` as it is typed in a folder: the built command, with a home folder, a data
//! directory and a variable of its own, and nothing else of the environment the tests run in.

use std::path::Path;
use std::process::{Command, Stdio};

use tempfile::TempDir;

const SWARMED: &str = env!("CARGO_BIN_EXE_swarmed");

/// A home folder whose Claude Code has the servers `servers`, with an empty folder `here` in it.
fn home_with(servers: &str) -> TempDir {
    let home = tempfile::tempdir().expect("temp dir");
    let config = format!("{{ \"mcpServers\": {servers} }}");
    std::fs::write(home.path().join(".claude.json"), config).expect("writes");
    std::fs::create_dir(home.path().join("here")).expect("creates");
    home
}

/// What `swarmed mcp` prints in the folder `here` of `home`, where `PLACE` is `/opt/tools`.
fn listed(home: &Path) -> Vec<String> {
    let ran = Command::new(SWARMED)
        .arg("mcp")
        .current_dir(home.join("here"))
        .env_clear()
        .env("HOME", home)
        .env("SWARMED_DATA_DIR", home.join("data"))
        .env("SWARMED_FAKE_AGENT", "1")
        .env("PLACE", "/opt/tools")
        .stdin(Stdio::null())
        .output()
        .expect("runs");
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success() && said.is_empty(), "{said}");
    let printed = String::from_utf8_lossy(&ran.stdout);
    printed.lines().map(String::from).collect()
}

#[test]
fn a_server_is_listed_as_its_file_has_it() {
    let home = home_with(
        r#"{
            "docs": { "type": "http", "url": "https://docs.test/${PLACE}" },
            "files": { "command": "${PLACE}/files", "args": ["--in", "${PLACE:-/usr}"] }
        }"#,
    );
    assert_eq!(
        listed(home.path()),
        [
            "docs\tclaude\ton\t-\thttps://docs.test/${PLACE}",
            "files\tclaude\ton\t-\t${PLACE}/files --in ${PLACE:-/usr}",
        ]
    );
}

#[test]
fn the_list_reads_no_file_of_the_folder_it_is_asked_for_in() {
    let home = home_with(r#"{ "files": { "command": "files" } }"#);
    let of_the_folder = r#"{ "mcpServers": { "team": { "command": "team" } } }"#;
    std::fs::write(home.path().join("here/.mcp.json"), of_the_folder).expect("writes");
    assert_eq!(listed(home.path()), ["files\tclaude\ton\t-\tfiles"]);
}
