//! A task that a phone starts, made like one that is there: only what tells the two apart is new.

use serde_json::{Value, json};

/// The first id of what is started. The made-up answers have lower ones.
const FIRST: i64 = 1000;

/// A task called `name` with one session, which has nothing said in it yet, and the session's id. It
/// is made like the first task of `project`, whose tasks have other names, at the time `at`.
/// `started` is how many there were before it.
pub(crate) fn task(
    project: &Value,
    name: &str,
    started: i64,
    at: i64,
) -> Result<(Value, i64), String> {
    let tasks = project["tasks"]
        .as_array()
        .ok_or("There is no such project.")?;
    if name.is_empty() || tasks.iter().any(|task| task["name"] == name) {
        return Err(format!("There can be no task called `{name}`."));
    }
    let like = tasks.first().filter(|task| task["sessions"][0].is_object());
    let mut task = like
        .ok_or("There is no task to make another like it.")?
        .clone();
    let id = FIRST + started;
    let mut session = task["sessions"][0].clone();
    for (field, value) in [
        ("id", json!(id)),
        ("task_id", json!(id)),
        ("title", json!(name)),
        ("agent_session_id", Value::Null),
        ("status", json!("idle")),
        ("active_at", json!(at)),
        ("status_since", json!(at)),
    ] {
        session[field] = value;
    }
    for (field, value) in [
        ("id", json!(id)),
        ("name", json!(name)),
        ("branch", json!(format!("sample/{name}"))),
        ("worktree_path", json!(format!("/sample/worktrees/{name}"))),
        ("sessions", json!([session])),
        ("running", json!([])),
        ("closed", json!(0)),
    ] {
        task[field] = value;
    }
    Ok((task, id))
}
