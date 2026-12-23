//! What the server notes each paired device shows of the tasks' browsers and emulators
//! (`watched.rs`): their pictures go only on that device's event streams, and every other line
//! on all; a hide it calls forgets the pane, and a show that failed notes none; and what it
//! showed is hidden once its last stream ends, or shells are no longer served.

use std::path::PathBuf;
use std::sync::{Arc, Weak};
use std::time::Duration;

use serde_json::json;
use swarmed_core::{BrowserEvent, BrowserState, DeviceEvent};

use super::client::Next;
use super::shell::stream;
use super::{Served, polled, served};
use crate::events::{Line, wanted};
use crate::watched::{Pane, Watched};

/// The id of the device paired with `token`.
fn device_of(served: &Served, token: &str) -> i64 {
    served.core.paired_device(token).expect("paired").id
}

/// A picture of task `task`'s browser.
fn browser_frame(task: i64) -> Line {
    Line::Browser(BrowserEvent::Frame {
        task_id: task,
        tab: "tab".to_owned(),
        data: String::new(),
        width: 1,
        height: 1,
    })
}

/// A picture of task `task`'s emulator.
fn device_frame(task: i64) -> Line {
    Line::Device(DeviceEvent::Frame {
        task_id: task,
        data: String::new(),
        width: 1,
        height: 1,
    })
}

#[test]
fn a_stream_is_sent_pictures_only_of_what_its_device_shows_and_every_other_line() {
    let watched = Arc::new(Watched::default());
    let phone = watched.opened(&Weak::new(), 1);
    let tablet = watched.opened(&Weak::new(), 2);
    watched.noted(2, Pane::Browser, 7, || true);
    watched.noted(2, Pane::Device, 7, || true);
    let state = Line::Browser(BrowserEvent::State(BrowserState {
        task_id: 7,
        running: true,
        name: None,
        endpoint: None,
        websocket: None,
        tabs: Vec::new(),
        shown: None,
        downloads: PathBuf::new(),
        windowed: false,
    }));
    let hidden = Line::Device(DeviceEvent::Hidden { task_id: 7 });
    // A phone that showed nothing is sent no picture, and still every other line.
    assert!(!wanted(&browser_frame(7), &phone));
    assert!(!wanted(&device_frame(7), &phone));
    assert!(wanted(&state, &phone));
    assert!(wanted(&hidden, &phone));
    // One that showed the task is sent its pictures, and none of another task's.
    assert!(wanted(&browser_frame(7), &tablet));
    assert!(wanted(&device_frame(7), &tablet));
    assert!(wanted(&state, &tablet));
    assert!(!wanted(&browser_frame(8), &tablet));
    assert!(!wanted(&device_frame(8), &tablet));
}

#[test]
fn a_hide_the_device_calls_forgets_its_pane_and_a_show_that_failed_notes_none() {
    let served = served();
    served.shells(true);
    // No browser of the machine's is ever started here: the one named is not there.
    let mut settings = served.core.settings().expect("settings");
    let missing = served.repo.with_file_name("no-chrome");
    settings.browser_program = missing.display().to_string();
    served.core.set_settings(&settings).expect("saves");
    let token = served.paired();
    let device = device_of(&served, &token);
    served.session_in(&token, "one");
    let overview = served.ok(&token, "overview", json!({}));
    let task = overview[0]["tasks"][0]["id"].as_i64().expect("a task");
    let viewport = json!({ "width": 640, "height": 480, "scale": 1.0 });
    let shows = |pane| served.watched().shows(device, pane, task);

    let browser = json!({ "taskId": task, "tab": null, "viewport": viewport });
    let answer = served.call(&token, "browser_show", &browser);
    assert_ne!(answer.status, 200, "{answer:?}");
    let emulator = json!({ "taskId": task, "viewport": viewport });
    let answer = served.call(&token, "device_show", &emulator);
    assert_ne!(answer.status, 200, "{answer:?}");
    assert!(!shows(Pane::Browser) && !shows(Pane::Device));

    // As a show that succeeded notes them. One refused then leaves them noted, as the pane
    // shows what it showed; the device's own hide forgets each.
    served.watched().noted(device, Pane::Browser, task, || true);
    served.watched().noted(device, Pane::Device, task, || true);
    let answer = served.call(&token, "browser_show", &browser);
    assert_ne!(answer.status, 200, "{answer:?}");
    assert!(shows(Pane::Browser));
    served.ok(&token, "browser_hide", json!({ "taskId": task }));
    assert!(!shows(Pane::Browser));
    assert!(shows(Pane::Device));
    served.ok(&token, "device_hide", json!({ "taskId": task }));
    assert!(!shows(Pane::Device));
}

#[test]
fn the_last_stream_of_a_device_ending_hides_what_it_showed_and_a_second_keeps_it() {
    let served = served();
    served.shells(true);
    let token = served.paired();
    let device = device_of(&served, &token);
    let mut first = stream(&served, &token);
    let mut second = stream(&served, &token);
    for lines in [&mut first, &mut second] {
        let pinged = lines.next(Duration::from_secs(5));
        assert!(
            matches!(&pinged, Next::Line(line) if line["ping"].is_u64()),
            "{pinged:?}"
        );
    }
    assert_eq!(served.watched().streams(device), 2);
    served.watched().noted(device, Pane::Browser, 7, || true);

    drop(first);
    let one_left = polled(|| (served.watched().streams(device) == 1).then_some(()));
    assert!(one_left.is_some(), "the first stream was never seen to end");
    // Given the time a hide would take to run: the second stream keeps the pane.
    std::thread::sleep(Duration::from_millis(200));
    assert!(served.watched().shows(device, Pane::Browser, 7));

    drop(second);
    let hidden = polled(|| (!served.watched().shows(device, Pane::Browser, 7)).then_some(()));
    assert!(hidden.is_some(), "what the device showed was never hidden");
    assert_eq!(served.watched().streams(device), 0);
}

#[test]
fn shells_no_longer_served_hide_every_pane_any_device_showed() {
    let served = served();
    served.shells(true);
    let token = served.paired();
    let device = device_of(&served, &token);
    let _lines = stream(&served, &token);
    served.watched().noted(device, Pane::Browser, 7, || true);
    served.watched().noted(device + 1, Pane::Device, 8, || true);
    served.shells(false);
    assert!(!served.watched().shows(device, Pane::Browser, 7));
    assert!(!served.watched().shows(device + 1, Pane::Device, 8));
    // The same value again takes nothing.
    served.watched().noted(device, Pane::Browser, 7, || true);
    served.shells(false);
    assert!(served.watched().shows(device, Pane::Browser, 7));
}
