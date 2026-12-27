//! That the stand-in is like the real host where it says so, read from the real host's own code, and
//! that the made-up answers in the repository are what they are said to be. Also what the tests of
//! several modules need.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tempfile::TempDir;

use crate::life::{Life, WAITING};
use crate::made_up::{MadeUp, by_argument};
use crate::page::ORDERED;

/// The source file at `path` within `crates`.
pub(crate) fn source(path: &str) -> String {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    fs::read_to_string(crates.join(path)).expect("a source file")
}

/// Where the repository's own answers are.
pub(crate) fn made_up() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/host/made-up")
}

/// A folder with a small UI, whose fingerprint is this digit over and over.
pub(crate) fn ui(digit: &str) -> TempDir {
    let folder = tempfile::tempdir().expect("a folder");
    let write = |name: &str, text: &str| {
        fs::write(folder.path().join(name), text).expect("a file");
    };
    fs::create_dir(folder.path().join("assets")).expect("a folder");
    write(
        "index.html",
        &format!("<!doctype html><title>{digit}</title>"),
    );
    write("assets/app.js", &format!("// {digit}\n").repeat(500));
    write("files.txt", "");
    write("fingerprint.txt", &digit.repeat(64));
    folder
}

/// Each command that a real host serves to a phone, and whether it is ordered.
fn served() -> Vec<(String, bool)> {
    let table = source("serve/src/table.rs");
    let (_, table) = table.split_once("static SERVED").expect("the table");
    let (table, _) = table.split_once("static SHELL").expect("the table's end");
    let commands = table.split("Command { name: \"").skip(1).map(|command| {
        let (name, rest) = command.split_once('"').expect("a name");
        let (_, runs) = rest.split_once("Run::").expect("how it runs");
        let ordered = runs.starts_with("Ordered") || runs.starts_with("Shown");
        (name.to_owned(), ordered)
    });
    commands.collect()
}

#[test]
fn the_same_commands_are_ordered_as_at_the_real_host() {
    let served = served();
    let ordered = served.iter().filter(|(_, ordered)| *ordered);
    let ordered: BTreeSet<&str> = ordered.map(|(name, _)| name.as_str()).collect();
    assert_eq!(ordered, BTreeSet::from(ORDERED));
}

/// So that a phone misses events only where it would at a real host.
#[test]
fn as_many_events_wait_as_at_the_real_host() {
    let sessions = source("core/src/sessions.rs");
    let line = format!("pub const EVENT_BUFFER: usize = {WAITING};");
    assert!(sessions.contains(&line), "{line}");
}

#[test]
fn only_what_a_real_host_serves_is_made_up() {
    let served = served();
    let made_up = MadeUp::read(&made_up(), 0).expect("the made-up answers");
    for command in made_up.commands() {
        assert!(served.iter().any(|(name, _)| name == command), "{command}");
    }
}

/// So that a phone that opens any session finds something to show.
#[test]
fn every_made_up_session_has_a_conversation() {
    let mut made_up = MadeUp::read(&made_up(), 0).expect("the made-up answers");
    let closed = made_up.takes("sessions_closed");
    let histories = made_up.takes("session_events");
    let life = Life::new(made_up.takes("overview"), &histories).expect("sessions");
    let (_, closed) = by_argument(&closed).expect("the closed ones by task");
    let mut ids: Vec<i64> = closed.values().flat_map(ids_of).collect();
    for project in life.overview().as_array().expect("projects") {
        let tasks = project["tasks"].as_array().expect("tasks").iter();
        ids.extend(tasks.flat_map(|task| ids_of(&task["sessions"])));
    }
    assert!(ids.len() > 3, "{ids:?}");
    for id in ids {
        let history = life.history(id, false).expect("a conversation");
        assert_ne!(history["events"], json!([]), "{id}");
    }
}

fn ids_of(sessions: &Value) -> Vec<i64> {
    let sessions = sessions.as_array().into_iter().flatten();
    sessions
        .filter_map(|session| session["id"].as_i64())
        .collect()
}

/// Every path in them is one below `/sample`, or within a repository. A link leads to
/// `example.org`, which is nobody's: it is reserved for examples.
#[test]
fn what_is_made_up_names_no_real_place() {
    for file in fs::read_dir(made_up()).expect("the folder") {
        let path = file.expect("a file").path();
        let text = fs::read_to_string(&path).expect("text");
        let text = text.replace("https://example.org/", "");
        for real in ["/Users/", "/home/", "/private/", "://"] {
            assert!(!text.contains(real), "{real} is in {}", path.display());
        }
    }
}
