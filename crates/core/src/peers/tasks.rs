//! A session starting a new task for work that needs a branch of its own: a separate change, a
//! fix to another pull request, the next pull request of a stack. Without a tool for it, an
//! agent asked for such work finds no way to make a task and switches its own worktree instead.
//! A group's task's session starts one in its group: a worktree of each member on one new
//! branch, each started from its own branch named `from` if asked, which a member without
//! such a branch refuses for all, naming its repository.
//!
//! The task is made as the window's New task makes one ([`Core::task_start`]): the setup runs
//! in this process and shows in the task's setup panel, and the prompt goes once it finished
//! well. Its session is the app's from the start, so the user can watch it, stop it and answer
//! it like any other. A command ends with its turn and would take the setup along, so the tool
//! is answered only by a process that stays ([`Core::set_stays`]).

use std::sync::Arc;

use serde_json::Value;

use super::{Starting, asks_beside, left_by, refused};
use crate::accounts::AccountChoice;
use crate::agent::{AgentEvent, Auth};
use crate::environments::EnvironmentChoice;
use crate::error::{Error, Result};
use crate::sessions::{Origin, SessionOptions, title_from};
use crate::skills::calling;
use crate::starting::Handed;
use crate::store::Task;
use crate::{Core, FirstSession, NewTaskOptions, TaskStarted, hooks};

/// What a session asks for in a task it starts.
#[derive(Debug, Clone, Copy, Default)]
pub struct PeerTask<'a> {
    /// The task's name. One that is taken gives way to the first free one, as a name the
    /// window makes up does.
    pub name: &'a str,
    /// What the task's first session is to do.
    pub prompt: &'a str,
    /// The skill it starts on, by name, with the prompt as what is asked of it (`skills.rs`).
    pub skill: Option<&'a str>,
    /// What its first session is called; named after the prompt if left out.
    pub title: Option<&'a str>,
    /// An existing branch to check out instead of a new one.
    pub branch: Option<&'a str>,
    /// A branch to start the new one from instead of the repository's base.
    pub from: Option<&'a str>,
    /// The role of its first session; without one, the role the asking session's starts by
    /// default (`roles.rs`).
    pub role: Option<&'a str>,
    /// The model its first session runs on, one the agent offers; without one, its role's
    /// default from the user's settings, else the asking session's.
    pub model: Option<&'a str>,
    /// How hard its first session thinks, by name (`medium`); without one, its role's
    /// default, else the asking session's.
    pub effort: Option<&'a str>,
    /// Whether to show its first session beside the asking one where the user sees it
    /// ([`AgentEvent::Beside`]).
    pub beside: bool,
}

impl<'a> PeerTask<'a> {
    /// The task asked for in the arguments of a `start_task` call.
    fn from_call(arguments: &'a Value) -> Self {
        let word = |key: &str| {
            arguments
                .get(key)
                .and_then(Value::as_str)
                .filter(|word| !word.trim().is_empty())
        };
        Self {
            name: word("name").unwrap_or_default(),
            prompt: word("prompt").unwrap_or_default(),
            skill: word("skill"),
            title: word("title"),
            branch: word("branch"),
            from: word("from"),
            role: word("role"),
            model: word("model"),
            effort: word("effort"),
            beside: asks_beside(arguments),
        }
    }
}

impl Core {
    /// Starts a new task in the repository of session `from`'s task, or in its group, with a
    /// session on the same agent and settings as `from`'s, whose prompt goes once the task is
    /// set up. The
    /// prompt is marked as `from`'s words, and tells the new session to report back to it.
    ///
    /// The new session works for `from`, but is not one `from` spawned: it is the first of a
    /// task of its own, and can start sessions and tasks itself, as the next link of a chain of
    /// pull requests does. It is kept as started by `from`, which may close it once it is idle
    /// (`peer_close`), leaving the task as it is. It has the role asked for, or the one
    /// `from`'s own starts by default, and starts under the supervision that role holds, if it
    /// holds one. It runs on the model and effort asked for, which the agent has to offer
    /// (`started_on`), else its role's defaults, else `from`'s own, written with the session
    /// before its setup begins, so a quick setup cannot outrun them. Who may start what is
    /// `may_start`'s: a role `from`'s may not start is refused, and so is a task asked for by
    /// a session with no role that another session's agent started, and one more while as
    /// many open sessions work for `from` as the settings allow (`room_for_another`). A chat
    /// starts none, having no repository. A group's task's session starts a task in the same
    /// group, a worktree of each member on one new branch (`groups.rs`), each started from its
    /// own branch named `from` if asked; an existing `branch` is refused there. With `beside`,
    /// front ends are asked to show its session beside `from` once the task is made
    /// (`put_beside`). With `skill`, its first message calls that skill, if `from` may hand it
    /// on (`skill_to_start`); its agent is told the call without the line that says who wrote
    /// it, which is recorded. Must be called from within a tokio runtime.
    pub async fn peer_start_task(
        self: &Arc<Self>,
        from: i64,
        asked: PeerTask<'_>,
    ) -> Result<TaskStarted> {
        let asking = self.session(from)?;
        let role = self.may_start(&asking, asked.role, Starting::Task)?;
        let own = self.task_of(&asking)?;
        // The repository's default account pays, as below: the model is checked against it.
        let account = self.store().project_default_account(own.project_id)?;
        let on = (role, account.as_deref());
        let (model, effort) = self.started_on(&asking, on, asked.model, asked.effort)?;
        self.room_for_another(from)?;
        if asked.prompt.trim().is_empty() {
            return Err(Error::EmptyMessage);
        }
        let skill = self.skill_to_start(&asking, asked.skill, asked.prompt)?;
        let project = self
            .store()
            .project_by_id(own.project_id)?
            .ok_or(Error::SessionNotFound(from))?;
        if project.chats {
            return Err(refused(
                "a chat has no repository to start a task in; ask the user to start one",
            ));
        }
        let options = NewTaskOptions {
            existing_branch: asked.branch,
            from: asked.from,
            at: None,
            environment: EnvironmentChoice::Default,
            // `start_task` takes no account: the repository's default pays (`accounts.rs`).
            account: AccountChoice::Default,
            free_name: true,
            issue: None,
            tracker_issue: None,
            pull: None,
        };
        let yours = if project.group {
            "this folder's worktrees and their branches"
        } else {
            "this worktree and its branch"
        };
        let note = format!(
            "(Session {from} started this task for that work, which is yours: {yours}. When you \
             are done, report what you did and found to it with the `send_message` tool, to \
             session {from}.)"
        );
        let called = calling(skill.as_deref(), asked.prompt);
        let told = format!("{called}\n\n{note}");
        let first = FirstSession {
            options: SessionOptions {
                agent: Some(asking.agent.clone()),
                // The prompt's own words, not the mark of who wrote it, which every task
                // started this way would be called after.
                title: Some(
                    asked
                        .title
                        .map_or_else(|| title_from(&called), String::from),
                ),
                model,
                supervision: self.supervision_without_role(&asking)?,
                effort,
                fast: asking.fast,
                role: role.map(|role| role.name.to_string()),
                interactive: false,
                account: AccountChoice::Default,
            },
            prompt: left_by(&asking, &told),
            files: Vec::new(),
            sessions: Vec::new(),
            github: Vec::new(),
            images: Vec::new(),
        };
        // Whom it works for is written with the session, before its setup begins: its agent
        // starts once that is done, and is told from the start.
        let handed = Handed {
            first,
            parent: Some(from),
            // A skill is called only by what a message begins with, so its agent is told the
            // call without the line that says who wrote it. That line is recorded, for the
            // user, and after a restart it is what the agent is told: it names the skill as
            // `/name` all the same, so that the agent may start it itself.
            origin: Origin {
                filled: skill.is_some().then_some(told),
                ..Origin::default()
            },
        };
        let starting = self.task_start_handed(
            &project.name,
            asked.name,
            options,
            handed,
            Auth::default(),
            &hooks::discard,
        );
        // The setup goes on by itself, as the window's New task leaves it.
        let (started, _going) = starting.await?;
        if asked.title.is_none() {
            self.name_later(started.session.id, &called);
        }
        // Front ends learn of a task this process made only when told.
        self.live.publish_apart(AgentEvent::TreeChanged);
        self.put_beside(from, started.session.id, asked.beside);
        Ok(started)
    }

    /// Answers a `start_task` call of session `from`: what was started, for its agent.
    pub(super) async fn peer_start_task_said(
        self: &Arc<Self>,
        from: i64,
        arguments: &Value,
    ) -> Result<String> {
        // The setup and the new session's agent run here, and would end with this process.
        if !self.stays {
            return Err(refused(
                "a session run from the command line cannot start tasks: the command ends with \
                 its turn, before the task is set up; ask the user to start one",
            ));
        }
        let asked = PeerTask::from_call(arguments);
        let started = self.peer_start_task(from, asked).await?;
        let runs_on = self.started_said(&started.session, asked.model)?;
        let what = started
            .session
            .role
            .as_deref()
            .map_or_else(String::new, |role| format!(" (role: {role})"));
        Ok(format!(
            "Started task `{}` {}, with session {}{what}, {runs_on}. Its setup runs first, and \
             the prompt goes once it finished well; if the setup fails, the prompt waits for \
             the user. That session reports back to you with a message when it is done.",
            started.task.name,
            self.where_started(&started.task)?,
            started.session.id
        ))
    }

    /// Where task `task`, just started, works, for its starter: its branch and worktree, or
    /// for a group's task its folder and each member's worktree and branch.
    fn where_started(&self, task: &Task) -> Result<String> {
        let members = self.group_task_members(task)?;
        if members.is_empty() {
            return Ok(format!(
                "on the branch `{}`, in {}",
                task.branch,
                task.worktree_path.display()
            ));
        }
        let each: Vec<String> = members
            .iter()
            .map(|member| {
                format!(
                    "`{}` in {}, on the branch `{}`",
                    member.repository,
                    member.task.worktree_path.display(),
                    member.task.branch
                )
            })
            .collect();
        Ok(format!(
            "in the folder {}, with a worktree of each repository: {}",
            task.worktree_path.display(),
            each.join("; ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_is_read_with_blank_words_as_none() {
        let arguments = serde_json::json!({
            "name": "fix-pr", "prompt": "fix it", "title": " ", "branch": "pr/5028",
            "model": "fable", "effort": "", "skill": "code-review",
        });
        let asked = PeerTask::from_call(&arguments);
        assert_eq!(asked.skill, Some("code-review"));
        assert_eq!((asked.name, asked.prompt), ("fix-pr", "fix it"));
        assert_eq!(
            (asked.title, asked.branch, asked.from),
            (None, Some("pr/5028"), None)
        );
        assert_eq!((asked.model, asked.effort), (Some("fable"), None));
        assert!(!asked.beside, "left out, it is not beside");
        let empty = PeerTask::from_call(&Value::Null);
        assert_eq!((empty.name, empty.prompt, empty.skill), ("", "", None));
        assert!(!empty.beside);
    }

    #[test]
    fn beside_is_asked_only_by_a_true() {
        let beside = |value: Value| {
            let arguments = serde_json::json!({ "name": "n", "prompt": "p", "beside": value });
            PeerTask::from_call(&arguments).beside
        };
        assert!(beside(Value::Bool(true)));
        assert!(!beside(Value::Bool(false)));
        assert!(!beside(Value::String("true".into())));
        assert!(!beside(Value::Null));
    }
}
