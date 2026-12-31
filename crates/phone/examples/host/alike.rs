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
use crate::views::{self, VIEW_POLICY};
use crate::{push_door, pushes};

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

/// The text of a constant in `source`, without the breaks of its lines.
fn text_of(source: &str, constant: &str) -> String {
    let (_, text) = source.split_once(constant).expect("the constant");
    let (text, _) = text.split_once("\";").expect("its end");
    let lines: Vec<&str> = text.split("\\\n").map(str::trim_start).collect();
    lines.concat()
}

/// So that the app is tried with what it hears from a real host about its notices.
#[test]
fn notices_are_refused_in_the_words_of_the_real_host_and_by_its_limits() {
    let errors = source("core/src/error.rs");
    let errors: String = errors.split("\\\n").map(str::trim_start).collect();
    let ends = |words: &str| words.rsplit(": ").next().map(str::to_owned);
    for words in [
        pushes::OFF,
        pushes::ANOTHER_KEY,
        pushes::NOT_REGISTERED,
        pushes::TOO_SOON,
    ] {
        assert!(errors.contains(&format!("\"{words}\"")), "{words}");
    }
    let judges = source("core/src/phone_push.rs");
    for words in [pushes::NO_ADDRESS, pushes::NO_KEY] {
        let end = ends(words).expect("why");
        assert_eq!(words, format!("this phone cannot get notices: {end}"));
        assert!(judges.contains(&format!("\"{end}\"")), "{end}");
    }
    assert!(errors.contains("\"this phone cannot get notices: {0}\""));

    let door = source("serve/src/phone/requests/push.rs");
    assert!(door.contains(pushes::COULD_NOT));
    for (source, limit) in [
        (
            door,
            format!("LONGEST: usize = {} * 1024;", push_door::LONGEST / 1024),
        ),
        (
            source("core/src/phone_push/address.rs"),
            format!("LONGEST: usize = {};", pushes::LONGEST_ADDRESS),
        ),
        (
            source("core/src/phone_push/due.rs"),
            format!(
                "SAMPLE_EVERY: Duration = Duration::from_secs({});",
                pushes::SAMPLE_EVERY.as_secs()
            ),
        ),
    ] {
        assert!(source.contains(&limit), "{limit}");
    }
}

/// So that a view and an app can do here what they can with a real host, and no more.
#[test]
fn documents_have_the_policies_of_the_real_host() {
    let of_a_view = text_of(
        &source("core/src/views.rs"),
        "pub const VIEW_POLICY: &str = \"",
    );
    assert_eq!(VIEW_POLICY, of_a_view);
    let of_every_app = text_of(&source("core/src/apps.rs"), "const ALWAYS: &str = \"");
    let apps = MadeUp::read(&made_up(), 0)
        .expect("answers")
        .takes("app_put");
    let (_, apps) = by_argument(&apps).expect("the apps by their file");
    for (file, app) in apps {
        let policy = app["policy"].as_str().expect("a policy");
        assert!(policy.starts_with(&of_every_app), "{file}: {policy}");
        let reaches = app["reaches"].as_array().expect("a list");
        let mut named = policy.split([' ', ';']).filter(|word| word.contains("//"));
        assert!(named.all(|word| reaches.contains(&json!(word))), "{file}");
    }
}

#[test]
fn as_many_documents_are_kept_as_at_the_real_host() {
    let line = format!("pub(crate) const MAX_SHOWN: usize = {};", views::MOST);
    assert!(source("serve/src/views.rs").contains(&line), "{line}");
}

/// So that each app in a conversation can be shown.
#[test]
fn every_made_up_app_has_an_answer_and_calls_what_there_is() {
    let mut answers = MadeUp::read(&made_up(), 0).expect("the made-up answers");
    let histories = answers.takes("session_events");
    let (_, histories) = by_argument(&histories).expect("the conversations by session");
    let events = histories
        .values()
        .filter_map(|one| one["events"].as_array());
    let apps = events.flatten().filter(|event| event["type"] == "app");
    let mut shown_ones = 0;
    for app in apps {
        shown_ones += 1;
        let shown = answers.answer("app_put", &json!({ "document": app["document"] }));
        assert!(matches!(shown, Some(Ok(_))), "{app}");
        for tool in app["callable"].as_array().expect("a list") {
            let called = views::called(tool.as_str().expect("a name"), true);
            assert!(called.is_ok(), "{tool}");
        }
    }
    assert!(
        shown_ones > 1,
        "one that reaches an address, and one that does not"
    );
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

/// Every path in them is one below `/sample`, or within a repository. A link leads to `example.org`,
/// which is reserved for examples and still has a server, so nothing is loaded from there. The app
/// loads from two names below `.example`, which no server has.
#[test]
fn what_is_made_up_names_no_real_place() {
    let files = fs::read_dir(made_up()).expect("the folder");
    let files = files.map(|file| file.expect("a file").path());
    for path in files.chain([made_up().with_file_name("app.html")]) {
        let mut text = fs::read_to_string(&path).expect("text");
        // Each with what ends it, so that none passes as the beginning of another. The last one is what
        // an MCP server calls its app by, which leads nowhere.
        for known in [
            "https://example.org/",
            "https://tides.example/",
            "https://tides.example\"",
            "https://tides.example;",
            "https://elsewhere.example/",
            "ui://tides/",
        ] {
            text = text.replace(known, "");
        }
        for real in ["/Users/", "/home/", "/private/", "://"] {
            assert!(!text.contains(real), "{real} is in {}", path.display());
        }
    }
}
