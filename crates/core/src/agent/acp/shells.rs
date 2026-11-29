//! Commands an ACP agent leaves running in the background, as OpenCode and Grok Build report
//! them.
//!
//! OpenCode runs a command in the background when asked to, or when it outlasts its timeout,
//! and ends the call at once with its shell's id and `status: "running"` in the call's
//! metadata. Nothing over ACP says when such a shell ends: OpenCode only wakes the agent, which
//! takes it up in a turn of its own, without saying which shell it was. So a shell is reported
//! running until the agent starts a turn by itself or goes, and there is no stopping one: the
//! protocol has no way to stop a single shell.
//!
//! Grok Build ends the call of a command it runs in the background (`block_until_ms: 0`) at
//! once too, titled `[bg] <command> (<id>)`, with `rawOutput` of type `BackgroundTaskStarted`
//! and the task's id. It says how each of its tasks stands in `_x.ai/session_notification`s
//! of `background_tasks` (read in [`Shells::heard`]), each of which lists every task it knows:
//! `running`, then `completed` or `failed`, with the exit code, or the signal that ended it. So
//! its commands are reported ended when it says so, and how, and are not taken to have ended
//! when it wakes. Its own `kill_task` tool stops one; Swarmed sends it nothing that does, so
//! they cannot be stopped from Swarmed either.
//!
//! Grok says a task runs before it ends the call that started it, so a command that ends at
//! once can be said to have ended before any call reported it started. What the latest list
//! says of the tasks that ended and that no call has reported is kept until the next list
//! replaces it, and such a task is reported ended as soon as its call reports it started.
//!
//! Seen with Grok Build 1.0.92: `running`; `completed` with exit code 0 (`true`, and a `sleep`
//! that ended); `failed` with exit code 1 (`false`); every list naming every task, the ended
//! ones too; and the call ending just after the list that says its task runs, with the end of
//! `true` heard 0.2 s after its call's. An end heard before its call's was not seen, only
//! taken to be possible. Not tried, and read as Grok names them: a task a signal ended
//! (`signal`), and what its `kill_task` tool leaves.

use serde_json::Value;

use super::str_of;
use crate::agent::{AgentEvent, BackgroundState};

/// What an end inferred, not heard of, is said to be.
const INFERRED: &str = "OpenCode does not say when a shell ends, or how: it was taken to have \
ended when the agent next took something up by itself.";

/// The commands reported running, by their ids.
#[derive(Debug, Default)]
pub(super) struct Shells {
    running: Vec<Running>,
    /// How the tasks Grok Build's latest list says ended stand, of those no call has reported
    /// started: no more than that list names, and replaced by the next.
    unstarted: Vec<Ended>,
}

/// How a task Grok Build tells of ended.
#[derive(Debug)]
struct Ended {
    id: String,
    state: BackgroundState,
    summary: Option<String>,
}

#[derive(Debug)]
struct Running {
    id: String,
    call: String,
    description: String,
    /// Whether the agent says when it ends, as Grok Build does. OpenCode's end is inferred.
    told: bool,
}

impl Shells {
    /// The reports of a command left running by call `call`, which ended as `update` says
    /// with the arguments `input`, if it left one running; it is followed from then on. One
    /// Grok Build said had ended already is reported started and ended at once.
    pub(super) fn left_running(
        &mut self,
        call: &str,
        update: &Value,
        input: Option<&Value>,
    ) -> Vec<AgentEvent> {
        let Some(output) = update.get("rawOutput") else {
            return vec![];
        };
        let (id, told) = match (shell_id(output), task_id(output)) {
            (Some(id), _) => (id, false),
            (None, Some(id)) => (id, true),
            (None, None) => return vec![],
        };
        let said = |key: &str| input.and_then(|input| str_of(input, key));
        let description = said("description")
            .or_else(|| said("command"))
            .or_else(|| str_of(output, "command"));
        let shell = Running {
            id: id.to_string(),
            call: call.to_string(),
            description: description.unwrap_or(id).to_string(),
            told,
        };
        let started = shell.report(BackgroundState::Running, None);
        self.running.retain(|one| one.id != id);
        let early = self.unstarted.iter().position(|one| told && one.id == id);
        if let Some(at) = early {
            let ended = self.unstarted.remove(at);
            return vec![started, shell.report(ended.state, ended.summary)];
        }
        self.running.push(shell);
        vec![started]
    }

    /// Reports every shell that was running as ended: the agent took something up by itself,
    /// which is what the end of one wakes it for. A command whose end the agent tells of is
    /// left running until it does.
    pub(super) fn ended(&mut self) -> Vec<AgentEvent> {
        let (told, inferred) = std::mem::take(&mut self.running)
            .into_iter()
            .partition(|shell| shell.told);
        self.running = told;
        let report =
            |shell: Running| shell.report(BackgroundState::Completed, Some(INFERRED.to_string()));
        inferred.into_iter().map(report).collect()
    }

    /// Reports the end of every command reported running that `update` says has ended: a
    /// `background_tasks` update of Grok Build's, which says how each of its tasks stands. The
    /// ends of tasks no call has reported yet are kept for when one does.
    pub(super) fn heard(&mut self, update: &Value) -> Vec<AgentEvent> {
        let tasks = update.get("tasks").and_then(Value::as_array);
        let ended = tasks.into_iter().flatten().filter_map(how_it_ended);
        let (known, unstarted): (Vec<Ended>, Vec<Ended>) =
            ended.partition(|one| self.follows(&one.id));
        self.unstarted = unstarted;
        known.into_iter().filter_map(|one| self.end(one)).collect()
    }

    /// Whether `id` is a task of Grok Build's reported running.
    fn follows(&self, id: &str) -> bool {
        self.running.iter().any(|one| one.told && one.id == id)
    }

    /// The report of the end of a task reported running, which is no longer followed then.
    fn end(&mut self, ended: Ended) -> Option<AgentEvent> {
        let at = self
            .running
            .iter()
            .position(|one| one.told && one.id == ended.id)?;
        Some(self.running.remove(at).report(ended.state, ended.summary))
    }
}

/// The id of the shell OpenCode says a call left running, from the call's `rawOutput`.
fn shell_id(output: &Value) -> Option<&str> {
    let metadata = output.get("metadata")?;
    let running = str_of(metadata, "status") == Some("running");
    running.then(|| str_of(metadata, "shellID")).flatten()
}

/// The id of the task Grok Build says a call started in the background, from its `rawOutput`.
/// Its `task_type` is not looked at, on purpose: a task of another type than `bash` is still
/// listed, as running work is never hidden.
fn task_id(output: &Value) -> Option<&str> {
    let started = str_of(output, "type") == Some("BackgroundTaskStarted");
    started.then(|| str_of(output, "task_id")).flatten()
}

/// How a task Grok Build tells of ended, with the line that says so: nothing while it runs.
/// One a signal ended was stopped, by the agent or as it went (not tried); one that exited
/// other than well failed.
fn how_it_ended(task: &Value) -> Option<Ended> {
    let status = str_of(task, "status")?;
    let id = str_of(task, "task_id")?;
    if status == "running" {
        return None;
    }
    let code = task.get("exit_code").and_then(Value::as_i64);
    let signal = task.get("signal").and_then(|signal| match signal {
        Value::String(name) => Some(name.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    });
    let state = match (status, code, &signal) {
        (_, _, Some(_)) => BackgroundState::Stopped,
        ("completed", None | Some(0), None) => BackgroundState::Completed,
        _ => BackgroundState::Failed,
    };
    let summary = match (code, signal) {
        (_, Some(signal)) => Some(format!("Ended by signal {signal}.")),
        (Some(code), None) => Some(format!("Exited with code {code}.")),
        (None, None) => None,
    };
    Some(Ended {
        id: id.to_string(),
        state,
        summary,
    })
}

impl Running {
    fn report(&self, state: BackgroundState, summary: Option<String>) -> AgentEvent {
        AgentEvent::Background {
            task_id: self.id.clone(),
            description: self.description.clone(),
            kind: "local_bash".to_string(),
            state,
            summary,
            tool_use_id: Some(self.call.clone()),
            output_file: None,
            moved: false,
            unstoppable: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_shell_left_running_is_reported_until_the_agent_takes_something_up_by_itself() {
        let mut shells = Shells::default();
        let ended = json!({ "status": "completed",
            "rawOutput": { "metadata": { "status": "running", "truncated": false, "shellID": "sh_X", "pid": 1 } } });
        let input = json!({ "command": "pnpm dev", "background": true });
        let report = shells.left_running("call_2", &ended, Some(&input));
        assert_eq!(
            report,
            vec![AgentEvent::Background {
                task_id: "sh_X".into(),
                description: "pnpm dev".into(),
                kind: "local_bash".into(),
                state: BackgroundState::Running,
                summary: None,
                tool_use_id: Some("call_2".into()),
                output_file: None,
                moved: false,
                unstoppable: true,
            }]
        );
        let over = shells.ended();
        assert!(
            matches!(&over[..], [AgentEvent::Background { task_id, state: BackgroundState::Completed, .. }] if task_id == "sh_X")
        );
        assert!(shells.ended().is_empty(), "each end is told once");
    }

    #[test]
    fn a_command_that_ended_leaves_no_shell() {
        let mut shells = Shells::default();
        let done = json!({ "rawOutput": { "metadata": { "status": "completed", "exit": 0 } } });
        assert_eq!(shells.left_running("c", &done, None), vec![]);
        assert_eq!(
            shells.left_running("c", &json!({ "rawOutput": "x" }), None),
            vec![]
        );
        // Grok Build's sub-agent started in the background is no command.
        let spawned = json!({ "status": "completed",
            "rawOutput": { "type": "Text", "text": "Subagent started in background." } });
        assert_eq!(shells.left_running("c", &spawned, None), vec![]);
    }

    /// How Grok Build 1.0.92 ends the call of a command it runs in the background.
    fn grok_started(task: &str) -> Value {
        json!({ "sessionUpdate": "tool_call_update", "toolCallId": "call-0", "status": "completed",
            "title": format!("[bg] sleep 4; echo probe-done ({task})"),
            "content": [{ "type": "content", "content": { "type": "text",
                "text": format!("Background task {task} started") } }],
            "rawOutput": { "type": "BackgroundTaskStarted", "task_id": task, "task_type": "bash",
                "output_file": "/Users/u/.grok/sessions/x/terminal/call-0.log", "status": "running",
                "command": "sleep 4; echo probe-done" } })
    }

    /// How Grok Build says one of its tasks stands, in `background_tasks`. Seen with 1.0.92:
    /// `running`, `completed` with exit code 0 and `failed` with exit code 1, the signal null.
    /// A signal is only taken to be possible.
    fn grok_stands(task: &str, status: &str, exit_code: &Value, signal: &Value) -> Value {
        json!({ "sessionUpdate": "background_tasks", "tasks": [{ "task_id": task,
            "command": "sleep 4; echo probe-done", "description": "Run sleep then echo probe-done",
            "kind": "bash", "status": status, "exit_code": exit_code, "signal": signal }] })
    }

    #[test]
    fn a_grok_command_runs_until_grok_says_it_ended_and_how() {
        let mut shells = Shells::default();
        let input = json!({ "variant": "Bash", "command": "sleep 4; echo probe-done",
            "description": "Run sleep then echo probe-done", "is_background": false, "block_until_ms": 0 });
        let report = shells.left_running("call-0", &grok_started("dd3c"), Some(&input));
        assert_eq!(
            report,
            vec![AgentEvent::Background {
                task_id: "dd3c".into(),
                description: "Run sleep then echo probe-done".into(),
                kind: "local_bash".into(),
                state: BackgroundState::Running,
                summary: None,
                tool_use_id: Some("call-0".into()),
                output_file: None,
                moved: false,
                unstoppable: true,
            }]
        );
        // Grok says when it ends: waking is no sign of that, nor is a word of it running.
        assert_eq!(shells.ended(), vec![]);
        let running = grok_stands("dd3c", "running", &Value::Null, &Value::Null);
        assert_eq!(shells.heard(&running), vec![]);

        let completed = grok_stands("dd3c", "completed", &json!(0), &Value::Null);
        let over = shells.heard(&completed);
        let said = Some("Exited with code 0.".to_string());
        assert!(
            matches!(&over[..], [AgentEvent::Background { task_id, state: BackgroundState::Completed, summary, .. }]
                if task_id == "dd3c" && *summary == said),
            "{over:?}"
        );
        assert_eq!(shells.heard(&completed), vec![], "each end is told once");
    }

    /// How a command Grok Build reported started is reported ended, when Grok says it stands
    /// at `status`: its state, its line and what it is described as.
    fn grok_end(
        status: &str,
        exit_code: &Value,
        signal: &Value,
    ) -> Option<(BackgroundState, Option<String>, String)> {
        let mut shells = Shells::default();
        shells.left_running("call-0", &grok_started("t"), None);
        match shells
            .heard(&grok_stands("t", status, exit_code, signal))
            .as_slice()
        {
            [
                AgentEvent::Background {
                    state,
                    summary,
                    description,
                    ..
                },
            ] => Some((*state, summary.clone(), description.clone())),
            _ => None,
        }
    }

    #[test]
    fn a_grok_command_that_exited_badly_failed_and_one_a_signal_ended_was_stopped() {
        let null = &Value::Null;
        let failed = grok_end("failed", &json!(2), null).expect("ends");
        // Without its arguments, the command it ran says what it is.
        let command = "sleep 4; echo probe-done".to_string();
        let said = |line: &str| Some(line.to_string());
        assert_eq!(
            failed,
            (
                BackgroundState::Failed,
                said("Exited with code 2."),
                command.clone()
            )
        );
        let nonzero = grok_end("completed", &json!(1), null).expect("ends");
        assert_eq!(nonzero.0, BackgroundState::Failed);
        let killed = grok_end("failed", null, &json!(9)).expect("ends");
        assert_eq!(
            killed,
            (
                BackgroundState::Stopped,
                said("Ended by signal 9."),
                command.clone()
            )
        );
        let named = grok_end("completed", null, &json!("SIGTERM")).expect("ends");
        assert_eq!(
            named,
            (
                BackgroundState::Stopped,
                said("Ended by signal SIGTERM."),
                command
            )
        );
    }

    #[test]
    fn a_grok_command_heard_ended_before_its_call_reported_it_is_reported_ended_with_its_start() {
        let mut shells = Shells::default();
        // Grok's list comes before the call's end, and an instant command may be over by then.
        let completed = grok_stands("t", "completed", &json!(0), &Value::Null);
        assert_eq!(shells.heard(&completed), vec![]);
        let reports = shells.left_running("call-0", &grok_started("t"), None);
        let said = Some("Exited with code 0.".to_string());
        assert!(
            matches!(&reports[..], [
                AgentEvent::Background { task_id: started, state: BackgroundState::Running, .. },
                AgentEvent::Background { task_id: ended, state: BackgroundState::Completed, summary, .. },
            ] if started == "t" && ended == "t" && *summary == said),
            "{reports:?}"
        );
        // It is not followed then, and its end is not told twice.
        assert_eq!(shells.heard(&completed), vec![]);
        assert_eq!(shells.ended(), vec![]);

        // What is kept is what the latest list says, and no more.
        assert_eq!(shells.heard(&completed), vec![]);
        let other = grok_stands("u", "running", &Value::Null, &Value::Null);
        assert_eq!(shells.heard(&other), vec![]);
        let started = shells.left_running("call-1", &grok_started("t"), None);
        assert!(
            matches!(
                &started[..],
                [AgentEvent::Background {
                    state: BackgroundState::Running,
                    ..
                }]
            ),
            "{started:?}"
        );
    }

    #[test]
    fn grok_tasks_never_reported_running_are_not_reported_ended() {
        let mut shells = Shells::default();
        let opencode =
            json!({ "rawOutput": { "metadata": { "status": "running", "shellID": "t" } } });
        shells.left_running("call_1", &opencode, None);
        // An OpenCode shell of the same id is no task of Grok's, and its end is not told.
        let completed = grok_stands("t", "completed", &json!(0), &Value::Null);
        assert_eq!(shells.heard(&completed), vec![]);
        let bare = json!({ "sessionUpdate": "background_tasks" });
        assert_eq!(shells.heard(&bare), vec![]);
        assert_eq!(shells.ended().len(), 1);
    }
}
