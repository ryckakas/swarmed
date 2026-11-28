//! The `watch` kind of `configure`: an agent lists the watches it can reach at once, and only
//! proposes adding or removing one (`watches.rs`). A watch starts work, unattended, on what a
//! stranger wrote on GitHub, so it is made only once the user accepts it, as they see it.
//!
//! A watch an agent proposes looks at the agent's own repository, and sends where a schedule
//! the agent proposes would (`schedule_target`): its session, another session it can reach, a
//! new session in one of the repository's tasks, or a new task of it.

use serde_json::Value;

use super::{Asked, Change, listed, refused, setup_said};
use crate::error::Error;
use crate::peers::Reach;
use crate::{Core, NewWatch, PER_HOUR, Result, ScheduleTarget, Watch, WatchFor};

/// What a watch needs to be told, for an agent that gave none or one that cannot be read.
const WATCH_HELP: &str = "give `watch`: {\"kind\": \"failed_runs\", \"branch\": \"main\", \
    \"workflow\": \"CI\"} (both optional), {\"kind\": \"issues\", \"label\": \"bug\"} (optional) \
    or {\"kind\": \"pulls\", \"not_mine\": true}";

/// What a watch looks for, as a `configure` call gives it.
fn looks_for_asked(asked: &Asked<'_>) -> Result<WatchFor> {
    let given = asked.0.get("watch").filter(|watch| watch.is_object());
    let given = given.cloned().ok_or_else(|| refused(WATCH_HELP))?;
    serde_json::from_value(given)
        .map_err(|error| refused(format!("`watch`: {error}; {WATCH_HELP}")))
}

/// How many runs an hour a `configure` call lets a watch start; three if it does not say.
fn per_hour_asked(asked: &Asked<'_>) -> u32 {
    let given = asked.0.get("per_hour").and_then(Value::as_u64);
    // One past what fits is refused as out of range when the watch is checked.
    given.map_or(PER_HOUR, |n| u32::try_from(n).unwrap_or(u32::MAX))
}

/// A watch as an agent lists it.
fn watch_line(watch: &Watch) -> String {
    let state = watch
        .paused
        .as_deref()
        .map_or_else(|| "looking".to_string(), |why| format!("paused: {why}"));
    format!(
        "{}: {} in {} → {}, up to {} an hour ({state}): {}",
        watch.id,
        watch.looks_for.said(),
        watch.project,
        watch.place,
        watch.per_hour,
        watch.prompt
    )
}

/// Whether a watch on repository `project` is within `reach`.
const fn watch_reached(reach: Reach, project: i64) -> bool {
    match reach {
        Reach::Project { project: own, .. } => own == project,
        Reach::All => true,
    }
}

impl Core {
    /// Lists the watches session `from` can reach at once, or proposes adding or removing one.
    pub(super) fn configure_watch(&self, from: i64, op: &str, asked: &Asked<'_>) -> Result<String> {
        let reach = self.reach_of(&self.session(from)?)?;
        match op {
            "list" => {
                let watches = self.watches()?;
                let lines: Vec<String> = watches
                    .iter()
                    .filter(|watch| watch_reached(reach, watch.project_id))
                    .map(watch_line)
                    .collect();
                Ok(listed(&lines, "No watches you can reach."))
            }
            "remove" => self.configure_watch_remove(from, reach, asked),
            _ => self.configure_watch_save(from, reach, asked),
        }
    }

    /// Proposes a watch on session `from`'s repository, as a `configure` call asks for it.
    fn configure_watch_save(&self, from: i64, reach: Reach, asked: &Asked<'_>) -> Result<String> {
        let project = self.project_of_session(from)?;
        if project.chats {
            return Err(refused(
                "a watch looks at a repository on GitHub, and a chat has none: ask from a \
                 session of a repository's task",
            ));
        }
        let new = NewWatch {
            project_id: project.id,
            looks_for: looks_for_asked(asked)?,
            prompt: asked.word("text").to_string(),
            target: self.schedule_target(from, reach, asked)?,
            per_hour: per_hour_asked(asked),
        };
        // Checked now, so the user is not asked about something that cannot be kept.
        let watch = self.watch_checked(&new)?;
        let detail = self.watch_detail(&watch, &project.name);
        self.propose(from, Change::WatchAdd { watch, detail })
    }

    /// Proposes deleting the watch a `configure` call names by `id`, one within `reach`.
    fn configure_watch_remove(&self, from: i64, reach: Reach, asked: &Asked<'_>) -> Result<String> {
        let id = asked.0.get("id").and_then(Value::as_i64);
        let id = id.ok_or_else(|| refused("give the watch's `id`, as listed"))?;
        let watch = self.watch(id)?;
        if !watch_reached(reach, watch.project_id) {
            return Err(Error::WatchNotFound(id));
        }
        let new = NewWatch {
            project_id: watch.project_id,
            looks_for: watch.looks_for.clone(),
            prompt: watch.prompt.clone(),
            target: watch.target.clone(),
            per_hour: watch.per_hour,
        };
        let detail = self.watch_detail(&new, &watch.project);
        self.propose(from, Change::WatchRemove { id, detail })
    }

    /// A watch as the user is shown it in a proposal, as it will be made: what it looks for
    /// and in which repository, where it sends (with what a new session runs on), its limit,
    /// and its prompt.
    fn watch_detail(&self, watch: &NewWatch, project: &str) -> String {
        let place = self.target_said(&watch.target);
        let place = match &watch.target {
            ScheduleTarget::Session { .. } => place,
            ScheduleTarget::NewSession { start, .. } | ScheduleTarget::NewTask { start, .. } => {
                format!("{place} ({})", setup_said(start))
            }
        };
        format!(
            "Looks for: {} in {project}\nWhere: {place}\nAt most: {} runs an hour\nPrompt: {}",
            watch.looks_for.said(),
            watch.per_hour,
            watch.prompt
        )
    }
}
