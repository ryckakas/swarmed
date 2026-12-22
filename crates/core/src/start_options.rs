//! How a front end asks for a session or a task to be started, read in one shape by every front
//! end: the app's commands and the server for a paired browser (`swarmed-serve`) take these
//! same types, as the window sends them, and turn them into the core's options here. A field
//! added later then reaches both, or the compiler says where it is missing; it is never dropped
//! by one of them without anyone noticing.
//!
//! The field names are the window's own, in `snake_case`: they arrive inside an argument, where
//! Tauri renames nothing.

use std::path::PathBuf;

use serde::Deserialize;

use crate::accounts::AccountChoice;
use crate::agent::{Effort, Supervision};
use crate::environments::EnvironmentChoice;
use crate::issues::TrackerIssue;
use crate::sessions::{SessionOptions, SessionSettings};
use crate::starting::FirstSession;
use crate::tasks::NewTaskOptions;

/// What a session runs with, as a front end chooses it.
#[derive(Debug, Clone, Deserialize)]
pub struct Running {
    /// The model to run on; `None` is the agent's default.
    pub model: Option<String>,
    /// How much the agent may do without asking.
    pub supervision: Supervision,
    /// How hard the model thinks; `None` is the agent's default.
    pub effort: Option<Effort>,
    /// Absent from a front end that knows nothing of it, which is the same as off.
    #[serde(default)]
    pub fast: bool,
    /// The compact window, in tokens, `None` for Claude Code's `auto` (`compacting.rs`). Read
    /// only by [`Running::settings`]: a new session starts on `auto`. Absent from a front end
    /// that knows nothing of it, which is the same as `auto`.
    #[serde(default)]
    pub compact_window: Option<u64>,
}

impl Running {
    /// The settings a session is changed to, as [`Core::session_configure`] takes them.
    ///
    /// [`Core::session_configure`]: crate::Core::session_configure
    #[must_use]
    pub fn settings(self) -> SessionSettings {
        SessionSettings {
            model: self.model,
            supervision: self.supervision,
            effort: self.effort,
            fast: self.fast,
            compact_window: self.compact_window,
        }
    }

    /// The options of a new session of `agent` with `role`, untitled, on the task's account.
    #[must_use]
    pub fn options(self, agent: Option<String>, role: Option<String>) -> SessionOptions {
        SessionOptions {
            agent,
            title: None,
            model: self.model,
            supervision: self.supervision,
            effort: self.effort,
            fast: self.fast,
            role,
            interactive: false,
            account: AccountChoice::Default,
        }
    }
}

/// What a front end chooses of a new task: where its branch comes from, its environment and
/// account, and what it is for.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct TaskChoice {
    /// An existing branch to check out instead of making one.
    pub branch: Option<String>,
    /// The environment to set it up in; `None` is the project's default.
    pub environment: Option<EnvironmentChoice>,
    /// The task's account; `None` is the project's default.
    #[serde(default)]
    pub account: Option<AccountChoice>,
    /// The number of the repository's GitHub issue the task is started for, if any.
    #[serde(default)]
    pub issue: Option<u64>,
    /// The Linear or Jira issue the task is started for, by its key, if any.
    #[serde(default)]
    pub tracker_issue: Option<TrackerIssue>,
    /// The number of the repository's pull request the task is made on, if any: its branch,
    /// or a copy of a fork's.
    #[serde(default)]
    pub pull: Option<u64>,
}

impl TaskChoice {
    /// The options [`Core::task_new`] and [`Core::task_start`] take for it. The window makes
    /// the name up, from the prompt or a branch: one that is taken, by a task or a branch here
    /// or on a remote, gives way to the first free one, which the task returned has.
    ///
    /// [`Core::task_new`]: crate::Core::task_new
    /// [`Core::task_start`]: crate::Core::task_start
    #[must_use]
    pub fn options(&self) -> NewTaskOptions<'_> {
        NewTaskOptions {
            existing_branch: self.branch.as_deref(),
            from: None,
            at: None,
            environment: self.environment.clone().unwrap_or_default(),
            account: self.account.clone().unwrap_or_default(),
            free_name: true,
            issue: self.issue,
            tracker_issue: self.tracker_issue.clone(),
            pull: self.pull,
        }
    }
}

/// How a task is started from a prompt, as the new-task view asks for it.
#[derive(Debug, Deserialize)]
pub struct Start {
    /// An existing branch to check out instead of making one.
    pub branch: Option<String>,
    /// The environment to set the task up in; `None` is the project's default.
    pub environment: Option<EnvironmentChoice>,
    /// The task's account; `None` is the project's default. The first session takes it when
    /// it is for its agent.
    #[serde(default)]
    pub account: Option<AccountChoice>,
    /// The first session's agent; `None` is Claude Code.
    pub agent: Option<String>,
    /// The name of the first session's role; `None` for no role.
    #[serde(default)]
    pub role: Option<String>,
    /// What the first session runs with.
    pub how: Running,
    /// The first session's title, if a model named the task.
    pub title: Option<String>,
    /// What the first session is sent once the task is set up.
    pub prompt: String,
    /// The files the prompt points the agent at.
    #[serde(default)]
    pub files: Vec<PathBuf>,
    /// Images pasted into the prompt, each in base64.
    #[serde(default)]
    pub images: Vec<String>,
    /// The sessions the prompt mentions, by id.
    #[serde(default)]
    pub sessions: Vec<i64>,
    /// The pull requests and issues the prompt mentions, by number.
    #[serde(default)]
    pub github: Vec<u64>,
    /// The number of the repository's GitHub issue the task is started for, if any.
    #[serde(default)]
    pub issue: Option<u64>,
    /// The Linear or Jira issue the task is started for, by its key, if any.
    #[serde(default)]
    pub tracker_issue: Option<TrackerIssue>,
    /// The number of the repository's pull request the task is made on, if any: its branch,
    /// or a copy of a fork's.
    #[serde(default)]
    pub pull: Option<u64>,
}

impl Start {
    /// The task asked for, and its first session, as [`Core::task_start`] takes them (the task
    /// through [`TaskChoice::options`]).
    ///
    /// [`Core::task_start`]: crate::Core::task_start
    #[must_use]
    pub fn split(self) -> (TaskChoice, FirstSession) {
        let task = TaskChoice {
            branch: self.branch,
            environment: self.environment,
            account: self.account,
            issue: self.issue,
            tracker_issue: self.tracker_issue,
            pull: self.pull,
        };
        let first = FirstSession {
            options: SessionOptions {
                title: self.title,
                ..self.how.options(self.agent, self.role)
            },
            prompt: self.prompt,
            files: self.files,
            sessions: self.sessions,
            github: self.github,
            images: self.images,
        };
        (task, first)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_start_as_the_window_sends_it_is_split_into_its_task_and_first_session() {
        let start: Start = serde_json::from_value(json!({
            "branch": "fix-login", "environment": null, "agent": "codex", "role": "planner",
            "how": { "model": "opus", "supervision": "auto", "effort": null, "fast": true },
            "title": "Fix the login", "prompt": "fix it", "files": ["src/a.rs"], "images": [],
            "sessions": [3], "github": [12], "issue": 7, "pull": null,
        }))
        .expect("the window's start");
        let (task, first) = start.split();
        let options = task.options();
        assert_eq!(options.existing_branch, Some("fix-login"));
        assert!(options.free_name);
        assert_eq!(options.issue, Some(7));
        assert_eq!(first.options.agent.as_deref(), Some("codex"));
        assert_eq!(first.options.role.as_deref(), Some("planner"));
        assert_eq!(first.options.title.as_deref(), Some("Fix the login"));
        assert_eq!(first.options.model.as_deref(), Some("opus"));
        assert!(first.options.fast);
        assert_eq!(first.prompt, "fix it");
        assert_eq!(first.files, [PathBuf::from("src/a.rs")]);
        assert_eq!((first.sessions, first.github), (vec![3], vec![12]));
    }

    #[test]
    fn what_a_front_end_leaves_out_is_the_default() {
        let how: Running =
            serde_json::from_value(json!({ "model": null, "supervision": "ask", "effort": null }))
                .expect("an older front end's");
        let settings = how.clone().settings();
        assert!(!settings.fast);
        assert_eq!(settings.compact_window, None);
        let options = how.options(None, None);
        assert_eq!(
            (options.agent, options.role, options.title),
            (None, None, None)
        );
        let task = TaskChoice::default();
        let options = task.options();
        assert_eq!(options.existing_branch, None);
        assert!(options.free_name);
    }
}
