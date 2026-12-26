//! A press over HTTP is done only once (`presses.rs`): it comes twice, while the first runs, after
//! whoever sent it has gone, for another run, under a key used for something else; and what a
//! browser is told that asks after one, before it arrives, while it runs and once it is done.

use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use super::client::{Answer, Asked};
use super::views::DOCUMENT;
use super::{Served, polled, served, served_remembering};
use crate::desk::forget;
use crate::presses::Limits;
use crate::server::MAX_BODY_BYTES;

/// A key as a page makes one up.
const KEY: &str = "0f8b6c1e-4a52-4d0e-9f7b";

/// A browser that names what it presses.
struct Pressing<'a> {
    served: &'a Served,
    token: String,
    run: String,
}

impl<'a> Pressing<'a> {
    /// One newly paired with `served`, for the run that is there.
    fn new(served: &'a Served) -> Self {
        let token = served.paired();
        let listing = served.send(&Asked::new("GET", "/api").token(&token)).json();
        let run = listing["run"].as_str().expect("a run").to_owned();
        Self { served, token, run }
    }

    /// A request for `path` that names the press `key`.
    fn named<'b>(&self, path: &'b str, key: &str) -> Asked<'b> {
        Asked::new("POST", path)
            .token(&self.token)
            .header("Swarmed-Press", key)
            .header("Swarmed-Run", &self.run)
    }

    /// Presses `command` with `arguments` as `key`.
    fn press(&self, key: &str, command: &str, arguments: &Value) -> Answer {
        let path = format!("/api/call/{command}");
        self.served.send(&self.named(&path, key).json(arguments))
    }

    /// Hands over a view as `key`: done again, it would be handed out under another id.
    fn view(&self, key: &str) -> Answer {
        self.press(key, "view_put", &json!({ "document": "<p>Chart</p>" }))
    }

    /// What came of `key`, as the host says.
    fn came_of(&self, key: &str) -> Value {
        let answer = self.served.send(&self.named("/api/press", key));
        assert_eq!(answer.status, 200, "{answer:?}");
        answer.json()
    }
}

/// Holds `answer` to be a refusal that says `why` nothing was started.
#[track_caller]
fn assert_not_started(answer: &Answer, why: &str) {
    assert_eq!(answer.status, 409, "{answer:?}");
    assert_eq!(answer.json()["press"], why, "{answer:?}");
    assert_ne!(answer.error(), "");
}

/// A task whose setup runs until it is let go, and leaves a mark each time it is run.
struct Slow {
    marks: PathBuf,
    go: PathBuf,
}

impl Slow {
    /// The task `one` of `demo`, made by the device with `token`.
    fn made(served: &Served, token: &str) -> Self {
        let task = json!({ "project": "demo", "name": "one", "branch": null });
        served.ok(token, "task_new", task);
        let root = served.repo.parent().expect("a folder");
        let (marks, go) = (root.join("marks"), root.join("go"));
        // It ends by itself should the test fail before it lets it go.
        let hook = format!(
            "echo ran >> {marks}; n=0; while [ ! -f {go} ] && [ $n -lt 200 ]; do sleep 0.05; \
             n=$((n+1)); done",
            marks = marks.display(),
            go = go.display()
        );
        let config = root.join("data/projects/demo.toml");
        std::fs::write(config, format!("[hooks]\nsetup = '{hook}'\n")).expect("config");
        Self { marks, go }
    }

    /// The arguments that set the task up.
    fn arguments() -> Value {
        json!({ "project": "demo", "name": "one" })
    }

    /// How often the setup has begun.
    fn times(&self) -> usize {
        let marks = std::fs::read_to_string(&self.marks).unwrap_or_default();
        marks.lines().count()
    }

    fn wait_until_it_runs(&self) {
        polled(|| (self.times() > 0).then_some(())).expect("the setup begins");
    }

    fn let_go(&self) {
        std::fs::write(&self.go, "").expect("lets it go");
    }
}

#[test]
fn the_same_press_twice_is_done_once_and_answered_alike() {
    let served = served();
    let browser = Pressing::new(&served);
    let first = browser.view(KEY);
    assert_eq!(first.status, 200, "{first:?}");
    let again = browser.view(KEY);
    assert_eq!((again.status, &again.body), (200, &first.body));
    assert_eq!(again.header("Content-Type"), Some("application/json"));
    // Pressed again on purpose, it is a new press.
    assert_ne!(browser.view("pressed-on-purpose").body, first.body);

    // A refusal is what came of a press too, though the same would be done by now.
    let id = json!({ "id": 1 });
    let refused = browser.press("refused-the-first", "session_reachable", &id);
    assert_eq!(refused.status, 422, "{refused:?}");
    let session = served.session_in(&browser.token, "one");
    assert_eq!(session, 1);
    let again = browser.press("refused-the-first", "session_reachable", &id);
    assert_eq!((again.status, &again.body), (422, &refused.body));
    served.ok(&browser.token, "session_reachable", id);
}

#[test]
fn a_press_that_comes_again_or_is_asked_after_while_it_runs_waits_for_what_comes_of_it() {
    let served = served();
    let browser = Pressing::new(&served);
    let slow = Slow::made(&served, &browser.token);
    let press = || browser.press(KEY, "task_setup", &Slow::arguments());
    // Each over a connection of its own, as after a lost link.
    let (first, again, came) = thread::scope(|scope| {
        let first = scope.spawn(press);
        slow.wait_until_it_runs();
        let again = scope.spawn(press);
        let came = scope.spawn(|| browser.came_of(KEY));
        thread::sleep(Duration::from_millis(200));
        assert!(!first.is_finished() && !again.is_finished() && !came.is_finished());
        slow.let_go();
        let answers = (first.join(), again.join(), came.join());
        (
            answers.0.expect("answered"),
            answers.1.expect("answered"),
            answers.2.expect("answered"),
        )
    });
    assert_eq!(first.status, 200, "{first:?}");
    assert_eq!((again.status, &again.body), (200, &first.body));
    let done = json!({ "press": "done", "status": 200, "answer": first.json() });
    assert_eq!(came, done);
    assert_eq!(slow.times(), 1);

    // Without its name it is set up again: the mark tells.
    served.ok(&browser.token, "task_setup", Slow::arguments());
    assert_eq!(slow.times(), 2);
}

#[test]
fn a_press_goes_on_and_its_answer_is_kept_once_its_sender_has_gone() {
    let served = served();
    let browser = Pressing::new(&served);
    let slow = Slow::made(&served, &browser.token);
    let sent = browser
        .named("/api/call/task_setup", KEY)
        .json(&Slow::arguments())
        .sent(served.address);
    slow.wait_until_it_runs();
    drop(sent);
    slow.let_go();
    let came = browser.came_of(KEY);
    assert_eq!(
        (&came["press"], &came["status"]),
        (&json!("done"), &json!(200))
    );
    assert_eq!(came["answer"]["name"], "one", "{came}");
    let again = browser.press(KEY, "task_setup", &Slow::arguments());
    assert_eq!((again.status, again.json()), (200, came["answer"].clone()));
    assert_eq!(slow.times(), 1);
}

#[test]
fn asked_after_before_it_arrives_a_press_is_never_done() {
    let served = served();
    let browser = Pressing::new(&served);
    let not_done = json!({ "press": "not_done" });
    assert_eq!(browser.came_of(KEY), not_done);
    assert_not_started(&browser.view(KEY), "void");
    assert_not_started(&browser.view(KEY), "void");
    assert_eq!(browser.came_of(KEY), not_done);
    assert_eq!(browser.view("pressed-on-purpose").status, 200);
}

#[test]
fn another_device_neither_learns_of_a_press_nor_takes_its_key() {
    let served = served();
    let (one, other) = (Pressing::new(&served), Pressing::new(&served));
    assert_eq!(one.run, other.run);
    let mine = one.view(KEY);
    let theirs = other.view(KEY);
    assert_eq!((mine.status, theirs.status), (200, 200));
    assert_ne!(mine.body, theirs.body);

    let key = "asked-by-another";
    let mine = one.view(key);
    assert_eq!(other.came_of(key), json!({ "press": "not_done" }));
    // Void for the other alone.
    assert_not_started(&other.view(key), "void");
    assert_eq!(one.came_of(key)["answer"], mine.json());
}

#[test]
fn a_press_for_another_run_starts_nothing_and_nothing_is_said_of_it() {
    let mut served = served();
    let first = Pressing::new(&served);
    let (token, run) = (first.token.clone(), first.run.clone());
    let pressed = first.view(KEY);
    let earlier = Pressing {
        served: &served,
        token: token.clone(),
        run: "the run before".to_owned(),
    };
    assert_not_started(&earlier.view(KEY), "another_run");
    assert_not_started(&earlier.view("a-key-of-its-own"), "another_run");
    let another = json!({ "press": "another_run" });
    assert_eq!(earlier.came_of(KEY), another);
    assert_eq!(earlier.came_of("a-key-of-its-own"), another);
    // Nor did that use the key up.
    assert_eq!(first.view("a-key-of-its-own").status, 200);

    // Listening anew, as at another port, the server is of the same run.
    served.moves();
    let moved = Pressing {
        served: &served,
        token,
        run,
    };
    assert_eq!(moved.view(KEY).body, pressed.body);
}

#[test]
fn a_key_used_for_something_else_starts_nothing() {
    let served = served();
    let browser = Pressing::new(&served);
    let first = browser.view(KEY);
    let other = json!({ "document": "<p>Another</p>" });
    assert_not_started(&browser.press(KEY, "view_put", &other), "not_this");
    let same = json!({ "document": "<p>Chart</p>" });
    assert_not_started(&browser.press(KEY, "app_put", &same), "not_this");
    assert_eq!(browser.view(KEY).body, first.body);
}

#[test]
fn what_is_refused_before_its_command_runs_leaves_the_key_unused() {
    let served = served();
    let browser = Pressing::new(&served);
    let refused = |asked: &Asked<'_>, status: u16| {
        let answer = served.send(asked);
        assert_eq!(answer.status, status, "{answer:?}");
        assert!(answer.json().get("press").is_none(), "{answer:?}");
    };
    let path = "/api/call/view_put";
    refused(&browser.named("/api/call/nonsense", KEY), 404);
    refused(&browser.named("/api/call/terminal_open", KEY), 404);
    let mut broken = browser.named(path, KEY);
    broken.body = Some(b"{".to_vec());
    refused(&broken, 400);
    let long = (MAX_BODY_BYTES + 1).to_string();
    refused(
        &browser.named(path, KEY).header("Content-Length", long),
        413,
    );
    // From a page elsewhere, or from a browser not paired, the names are not even read.
    let elsewhere = browser.named(path, KEY);
    refused(&elsewhere.header("Origin", "http://example.com"), 403);
    for path in [path, "/api/press"] {
        let stranger = Asked::new("POST", path)
            .header("Swarmed-Press", KEY)
            .header("Swarmed-Run", &browser.run);
        refused(&stranger, 401);
        refused(&stranger.token("made up"), 401);
    }
    assert_eq!(served.desk.presses().devices(), 0);
    assert_eq!(browser.view(KEY).status, 200);
}

/// `asked` with one more header.
fn with<'a>(asked: Asked<'a>, (name, value): &(&'a str, &str)) -> Asked<'a> {
    asked.header(name, *value)
}

#[test]
fn a_press_named_wrongly_is_refused_and_not_run_as_one_without_a_name() {
    let served = served();
    let browser = Pressing::new(&served);
    let slow = Slow::made(&served, &browser.token);
    slow.let_go();
    let long = "k".repeat(65);
    let named: [&[(&'static str, &str)]; 7] = [
        &[("Swarmed-Press", KEY)],
        &[("Swarmed-Run", &browser.run)],
        &[("Swarmed-Press", ""), ("Swarmed-Run", &browser.run)],
        &[
            ("Swarmed-Press", "too-short"),
            ("Swarmed-Run", &browser.run),
        ],
        &[("Swarmed-Press", &long), ("Swarmed-Run", &browser.run)],
        &[
            ("Swarmed-Press", "a key with some spaces"),
            ("Swarmed-Run", &browser.run),
        ],
        &[
            ("Swarmed-Press", KEY),
            ("Swarmed-Press", KEY),
            ("Swarmed-Run", &browser.run),
        ],
    ];
    for headers in named {
        for path in ["/api/call/task_setup", "/api/press"] {
            let asked = Asked::new("POST", path)
                .token(&browser.token)
                .json(&Slow::arguments());
            let asked = headers.iter().fold(asked, with);
            let answer = served.send(&asked);
            assert_eq!(answer.status, 400, "{headers:?}: {answer:?}");
            assert!(answer.error().contains("16 to 64"), "{answer:?}");
        }
    }
    let unnamed = Asked::new("POST", "/api/press").token(&browser.token);
    assert_eq!(served.send(&unnamed).status, 400);
    assert_eq!(slow.times(), 0);
}

#[test]
fn past_the_limits_an_answer_goes_and_its_press_is_still_not_done_again() {
    let limits = Limits {
        answer: 100,
        answers: 60,
        ..Limits::default()
    };
    let served = served_remembering(limits);
    let browser = Pressing::new(&served);
    // An id is 34 bytes as JSON, so there is room for one.
    assert_eq!(browser.view("the-first-of-all").status, 200);
    let second = browser.view("the-second-of-all");
    let gone = json!({ "press": "answer_gone" });
    assert_eq!(browser.came_of("the-first-of-all"), gone);
    assert_not_started(&browser.view("the-first-of-all"), "answer_gone");
    assert_eq!(
        browser.came_of("the-second-of-all")["answer"],
        second.json()
    );
    // Too large to be kept at all, it still reaches whoever pressed.
    let large = browser.press("a-large-answer-1", "overview", &json!({}));
    assert_eq!(large.status, 200, "{large:?}");
    assert!(large.body.len() > limits.answer, "{large:?}");
    assert_eq!(browser.came_of("a-large-answer-1"), gone);
    assert_eq!(
        browser.came_of("the-second-of-all")["answer"],
        second.json()
    );
}

#[test]
fn what_a_terminal_held_is_not_given_out_once_shells_are_no_longer_served() {
    let served = served();
    served.shells(true);
    let browser = Pressing::new(&served);
    let id = served.session_in(&browser.token, "one");
    let size = json!({ "id": id, "cols": 80, "rows": 24 });
    let opened = browser.press(KEY, "terminal_open", &size);
    assert_eq!(opened.status, 200, "{opened:?}");
    assert_eq!(browser.came_of(KEY)["answer"], opened.json());
    let read = json!({ "id": id });
    let events = browser.press("read-with-shells", "session_events", &read);
    assert_eq!(events.status, 200, "{events:?}");

    served.shells(false);
    let gone = json!({ "press": "answer_gone" });
    assert_eq!(browser.came_of(KEY), gone);
    assert_eq!(browser.came_of("read-with-shells"), gone);
    let again = browser.press("read-with-shells", "session_events", &read);
    assert_not_started(&again, "answer_gone");
    let refused = browser.press(KEY, "terminal_open", &size);
    assert_eq!(refused.status, 404, "{refused:?}");
}

#[test]
fn what_a_revoked_device_pressed_and_was_handed_is_forgotten_and_no_others() {
    let served = served();
    let (one, other) = (Pressing::new(&served), Pressing::new(&served));
    let looking = Arc::clone(&served.desk);
    let looking = served.runtime.spawn(async move { forget(&looking).await });
    let kept = other.view(KEY);
    one.view(KEY);
    // One that names no press is still handed what it asks for.
    let nameless = served.paired();
    served.view_put(&nameless, DOCUMENT);
    let (presses, documents) = (served.desk.presses(), served.desk.documents());
    assert_eq!((presses.devices(), documents.count()), (2, 3));
    for token in [&nameless, &one.token] {
        let device = served.core.paired_device(token).expect("is paired");
        served.core.pairing_revoke(device.id).expect("revokes");
    }
    let kept_still = || (presses.devices(), documents.count());
    let forgotten = polled(|| (kept_still() == (1, 1)).then_some(()));
    assert!(forgotten.is_some(), "{:?}", kept_still());
    assert_eq!(other.view(KEY).body, kept.body);
    looking.abort();
}
