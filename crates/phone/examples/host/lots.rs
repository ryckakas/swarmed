//! What makes a conversation large, to see how the app and the page bear it: a long past, and a
//! great deal at once. All of it is made up here, in memory, and read from nowhere.

use serde_json::{Value, json};

/// How many turns a long past has. Each is five events and about 7 KB, so that all of them are
/// several megabytes, as of a session that was at work for days.
const TURNS: usize = 600;

/// How many lines a tool gave in each of them.
const LINES: usize = 100;

/// How many texts come at once.
pub(crate) const AT_ONCE: usize = 1000;

/// A long past, oldest first.
pub(crate) fn past() -> Vec<Value> {
    (1..=TURNS).flat_map(turn).collect()
}

fn turn(number: usize) -> [Value; 5] {
    let id = format!("made-up-past-{number}");
    let lines = (1..=LINES).map(|line| {
        format!("src/tides/table-{number}.txt:{line}: high water, low water and high water again")
    });
    let lines: Vec<String> = lines.collect();
    [
        json!({ "type": "user_message", "text": format!("Look at the tides of day {number}.") }),
        json!({
            "type": "tool_use", "id": id, "name": "Grep", "input": { "pattern": "high water" },
        }),
        json!({
            "type": "tool_result", "tool_use_id": id, "content": lines.join("\n"),
            "is_error": false,
        }),
        json!({
            "type": "text",
            "text": format!(
                "Day {number} of {TURNS} has **two high tides**.\n\n- The first is before noon.\n\
                 - The second is about twelve hours later."
            ),
        }),
        ended(),
    ]
}

/// Many texts, one after another.
pub(crate) fn burst() -> impl Iterator<Item = Value> {
    let said = |number| format!("Number {number} of {AT_ONCE}.");
    (1..=AT_ONCE).map(move |number| json!({ "type": "text", "text": said(number) }))
}

/// The end of a turn.
pub(crate) fn ended() -> Value {
    json!({
        "type": "turn_done", "is_error": false, "result": null, "cost_usd": null,
        "duration_ms": null,
    })
}
