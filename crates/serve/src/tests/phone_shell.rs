//! A phone is served no shell, whatever `remote_shell` says: not one command of terminals or of the
//! tasks' browsers and emulators, nothing a terminal prints, no picture, and Claude Code's screens
//! blank. A browser beside it gets all of it from the same host, so that there is something to get.
//!
//! That the setting ends no event stream of a phone is in `phone_beside.rs`, where both ways in go by
//! the settings.

use std::time::Duration;

use serde_json::{Value, json};
use swarmed_phone::{Events, Request};
use tokio::time::error::Elapsed;
use tokio::time::timeout;

use super::kept::assert_blank;
use super::shell::{ON_THE_SCREEN, last, of_shells, printed, stream, until};
use super::{Served, WAIT_LIMIT, served};
use crate::caller::Caller;
use crate::events::Following;
use crate::table::{SERVED, SHELL};

/// A host that serves shells, with a paired browser and a phone that is in, and a session.
struct Beside {
    served: Served,
    browser: String,
    phone: String,
    session: Value,
}

impl Beside {
    fn new() -> Self {
        let served = served();
        let mut settings = served.core.settings().expect("settings");
        settings.remote_shell = true;
        served.core.set_settings(&settings).expect("saves");
        served.shells(true);
        let browser = served.paired();
        let phone = served.phone();
        let session = served.session_in(&browser, "one");
        Self {
            served,
            browser,
            phone,
            session,
        }
    }

    /// Sends `text` to the session's agent, as the browser.
    fn says(&self, text: &str) {
        let message = json!({ "id": self.session, "text": text });
        self.served.ok(&self.browser, "session_send", message);
    }

    /// The phone's next line, if one comes within `wait`; none once its events are over.
    fn next(&self, events: &mut Events, wait: Duration) -> Result<Option<String>, Elapsed> {
        let next = async { timeout(wait, events.next()).await };
        self.served.runtime.block_on(next)
    }

    /// The lines the phone hears until one is `wanted`.
    fn heard(&self, events: &mut Events, wanted: impl Fn(&Value) -> bool) -> Vec<Value> {
        let mut heard = Vec::new();
        while !heard.last().is_some_and(&wanted) {
            let line = self.next(events, WAIT_LIMIT).ok().flatten();
            let line = line.unwrap_or_else(|| panic!("it never came: {heard:?}"));
            heard.push(serde_json::from_str(&line).expect("JSON"));
        }
        heard
    }

    /// Opens the session's terminal as the browser, and has it print the sum of 40 and 2 behind
    /// `word`, which its text alone does not show.
    fn types(&self, word: &str) {
        let size = json!({ "id": self.session, "cols": 80, "rows": 24 });
        self.served.ok(&self.browser, "terminal_open", size);
        let typed = json!({ "id": self.session, "data": format!("echo {word}-$((40 + 2))\n") });
        self.served.ok(&self.browser, "terminal_write", typed);
    }
}

/// Whether a line is an event of a session of the type `kind`.
fn is(kind: &str) -> impl Fn(&Value) -> bool {
    move |line| line["session"]["event"]["type"] == kind
}

/// The names of the commands in the listing `listing`.
fn names(listing: &Value) -> Vec<&str> {
    let commands = listing["commands"].as_array().expect("a list");
    let names = commands.iter().map(|command| command["name"].as_str());
    names.map(|name| name.expect("a name")).collect()
}

#[test]
fn no_shell_command_is_listed_to_a_phone_or_run_for_it_while_a_browser_has_them_all() {
    let beside = Beside::new();
    let Beside {
        served,
        browser,
        phone,
        session,
    } = &beside;
    let of_browser = super::client::Asked::new("GET", "/api").token(browser);
    let of_browser = served.send(&of_browser).json();
    let of_phone = served.phone_asks(&Request::listing()).json();
    assert_eq!(names(&of_phone).len(), SERVED.len());

    let mut lines = stream(served, browser);
    beside.types("before");
    for command in SHELL {
        let name = command.name;
        assert!(names(&of_browser).contains(&name), "{name}");
        assert!(!names(&of_phone).contains(&name), "{name}");
        let typed = "echo phone-$((40 + 2))\n";
        let arguments = json!({ "id": session, "cols": 80, "rows": 24, "data": typed });
        let refused = served.call(phone, name, &arguments);
        assert_eq!(refused.status, 404, "{name}: {refused:?}");
        // Never how to turn it on: that would change nothing for a phone.
        assert_eq!(
            refused.error(),
            format!("`{name}` is not served to a phone: it is done only on the Mac itself.")
        );
    }
    // The terminal is there and takes what is typed. Nothing of the phone's was.
    beside.types("after");
    let shown = |heard: &[Value]| printed(heard, "terminal", session).contains("after-42");
    let heard = until(&mut lines, shown).expect("the browser's own came");
    let printed = printed(&heard, "terminal", session);
    assert!(printed.contains("before-42"), "{printed}");
    assert!(!printed.contains("phone"), "{printed}");
}

#[test]
fn what_terminals_print_reaches_a_browser_and_never_the_phone_beside_it() {
    let beside = Beside::new();
    let Beside {
        served,
        browser,
        session,
        ..
    } = &beside;
    let mut events = served.phone_listens();
    let mut lines = stream(served, browser);
    beside.types("shell");
    let open = json!({ "id": session, "cols": 80, "rows": 24, "command": "vim" });
    served.ok(browser, "claude_terminal_open", open);
    let shown = |heard: &[Value]| {
        printed(heard, "terminal", session).contains("shell-42")
            && printed(heard, "claude_terminal", session).contains("/vim")
    };
    let to_browser = until(&mut lines, shown);
    assert!(to_browser.is_ok(), "{to_browser:?}");

    // Whatever was on its way to the phone before this comes before this.
    beside.says("hello");
    let to_phone = beside.heard(&mut events, is("turn_done"));
    assert!(!to_phone.iter().any(of_shells), "{to_phone:?}");
    if let Ok(more) = beside.next(&mut events, Duration::from_millis(300)) {
        let more = serde_json::from_str(&more.expect("the events go on")).expect("JSON");
        assert!(!of_shells(&more), "{more}");
    }
}

/// No browser and no emulator runs in the tests, so no picture could come. What is not followed
/// brings none.
#[test]
fn the_events_of_a_phone_follow_no_terminal_no_browser_and_no_emulator() {
    let served = served();
    let _runtime = served.runtime.enter();
    let follows = |caller| {
        let hooks = served.desk.hook_lines();
        Following::new(&served.core, hooks, caller, |_| true, None).follows_shells()
    };
    let browser = |shell| Caller::Browser { device: 1, shell };
    assert_eq!(follows(browser(true)), [true; 4]);
    assert_eq!(follows(browser(false)), [false; 4]);
    assert_eq!(follows(Caller::Phone { device: 1 }), [false; 4]);
}

#[test]
fn a_screen_reaches_a_phone_by_its_name_alone_both_ways_and_a_browser_whole() {
    let beside = Beside::new();
    let Beside {
        served,
        browser,
        phone,
        session,
    } = &beside;
    let mut events = served.phone_listens();
    let mut lines = stream(served, browser);
    beside.says("/usage");
    let to_phone = beside.heard(&mut events, is("screen"));
    assert_blank(&to_phone[to_phone.len() - 1]["session"]["event"]);
    let said = |line: &Value| line.to_string().contains(ON_THE_SCREEN);
    assert!(!to_phone.iter().any(said), "{to_phone:?}");
    let to_browser = until(&mut lines, last(said));
    assert!(to_browser.is_ok(), "{to_browser:?}");

    let history = |token: &str| {
        let events = served.ok(token, "session_events", json!({ "id": session }))["events"].take();
        let screens = events.as_array().expect("a list").iter();
        let mut screens = screens.filter(|event| event["type"] == "screen");
        let screen = screens.next().expect("a screen").clone();
        (screen, events.to_string())
    };
    let (screen, all) = history(phone);
    assert_blank(&screen);
    assert!(!all.contains(ON_THE_SCREEN), "{all}");
    let (screen, _) = history(browser);
    assert!(said(&screen), "{screen}");
}
