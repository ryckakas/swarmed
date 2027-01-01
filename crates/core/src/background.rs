//! What a task's agents left running behind their turns, and the actions run in the background.
//!
//! An agent can put a command in the background and carry on, or end its turn with it still
//! running, and Claude Code can be asked to move a command or sub-agent a call waits on there.
//! It says when such a thing starts or moves there and when it ends; this reads those reports
//! back out of the sessions' histories, so a front end can list them and stop the ones that
//! run. What a command prints can be read too, from the file Claude Code writes it to: only a
//! file the session's own agent named, and only from Claude Code's temporary folder. It can
//! hold anything, so it goes to the user alone: never logged, stored or handed on.
//!
//! An action the user set to run in the background is listed here too, after what the agents
//! left, by its own row rather than a report (`action_runs.rs`): kind `action`, with the run's
//! number, and counted with the session's commands while it runs.

use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::params;
use serde::Serialize;

use crate::account_usage::seconds_now;
use crate::agent::{AgentCommand, AgentEvent, BackgroundState};
use crate::error::Result;
use crate::sessions::{SessionEvent, event_from_json};
use crate::store::Store;
use crate::{Core, Error, lock};

/// One thing an agent left running, as last heard of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackgroundTask {
    /// The session whose agent started it.
    pub session_id: i64,
    /// That session's title.
    pub session_title: String,
    /// The agent's own id for it.
    pub task_id: String,
    /// What it is, in the agent's words.
    pub description: String,
    /// What kind of thing it is, as the agent names it.
    pub kind: String,
    /// Whether it runs, and how it ended if it did.
    pub state: BackgroundState,
    /// The agent's own line about how it ended.
    pub summary: Option<String>,
    /// The tool call that started it, for a sub-agent: what opens its conversation.
    pub tool_use_id: Option<String>,
    /// Whether what it printed can be read, with [`Core::session_background_output`]. Only
    /// Claude Code names a file for it: ACP agents name none.
    pub output: bool,
    /// Whether it can be stopped, with [`Core::session_stop_background`]. Not what an agent
    /// offers no way to stop, such as a shell OpenCode left running.
    pub stoppable: bool,
    /// The number of an action run in the background (`action_runs.rs`), which is stopped and
    /// read by it instead ([`Core::action_run_stop`], [`Core::action_run_output`]). Swarmed
    /// sets it, never an agent: `None` for whatever an agent left running.
    pub run: Option<i64>,
}

impl BackgroundTask {
    /// Takes in a later report on the same thing. An end is reported without saying again
    /// what the thing was, and a report of where a command's output goes says little else.
    fn heard(&mut self, later: Self) {
        self.state = later.state;
        self.summary = later.summary.or_else(|| self.summary.take());
        if self.description.is_empty() {
            self.description = later.description;
        }
        if self.kind.is_empty() {
            self.kind = later.kind;
        }
        self.tool_use_id = self.tool_use_id.take().or(later.tool_use_id);
        self.output |= later.output;
        self.stoppable &= later.stoppable;
    }
}

/// How many things a session's agent has running in the background now, by kind.
///
/// Sub-agents and commands are counted apart. Kept on the session's row beside its status,
/// which it is not: a session with work in the background is idle, and takes a message.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct BackgroundCount {
    /// Sub-agents at work: Claude Code's `local_agent` and `remote_agent`, and the sub-agent
    /// runs of ACP agents, which are reported the same way.
    pub agents: u32,
    /// Everything else left running: commands, and shells an agent left open, and the actions
    /// the user started in the background (`action_runs.rs`).
    pub commands: u32,
}

impl BackgroundCount {
    /// Whether anything runs in the background.
    #[must_use]
    pub fn any(self) -> bool {
        self.agents > 0 || self.commands > 0
    }

    /// What runs in the background, in words, sub-agents before commands: "2 sub-agents, 1
    /// command in the background". `None` while nothing does. What the command line and the
    /// menu bar's list say (`inbox.rs`).
    #[must_use]
    pub fn said(self) -> Option<String> {
        let counted = |n: u32, one: &str, many: &str| match n {
            0 => None,
            1 => Some(format!("1 {one}")),
            n => Some(format!("{n} {many}")),
        };
        let parts: Vec<String> = [
            counted(self.agents, "sub-agent", "sub-agents"),
            counted(self.commands, "command", "commands"),
        ]
        .into_iter()
        .flatten()
        .collect();
        (!parts.is_empty()).then(|| format!("{} in the background", parts.join(", ")))
    }

    /// What is still running among `tasks`, counted by kind.
    fn of(tasks: &[BackgroundTask]) -> Self {
        let running = tasks
            .iter()
            .filter(|task| task.state == BackgroundState::Running);
        let (agents, commands): (Vec<_>, Vec<_>) =
            running.partition(|task| is_sub_agent(&task.kind));
        let count = |things: Vec<_>| u32::try_from(things.len()).unwrap_or(u32::MAX);
        Self {
            agents: count(agents),
            commands: count(commands),
        }
    }
}

/// The kinds of things an agent leaves running that are sub-agents, as Claude Code names them.
/// ACP agents' sub-agent runs are reported as `local_agent` too.
const SUB_AGENT_KINDS: [&str; 2] = ["local_agent", "remote_agent"];

/// Whether something left running of `kind` is a sub-agent, rather than a command.
pub(crate) fn is_sub_agent(kind: &str) -> bool {
    SUB_AGENT_KINDS.contains(&kind)
}

/// A report from a session's history: whose it is, and the event itself.
type Reported = (i64, String, AgentEvent);

/// How much of what a command printed is read at once: its latest part, when there is more.
pub(crate) const OUTPUT_LIMIT: u64 = 256 * 1024;

/// How long an agent has to say whether work went to the background. Claude Code answers at
/// once, in the middle of a turn too.
const SENDING_WAIT: Duration = Duration::from_secs(10);

/// What a command an agent left running printed, or the part of it read this time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackgroundOutput {
    /// What it printed, from `start` on.
    pub text: String,
    /// Where `text` starts in what it printed, in bytes: past the beginning when only the
    /// latest part was read.
    pub start: u64,
    /// Where `text` ends: where to read on from.
    pub end: u64,
}

impl Core {
    /// Everything the task's sessions left running, and the actions run in the background in
    /// them, the running ones first, then the ended ones with the newest first. Closed sessions
    /// are left out.
    pub fn task_background(&self, project: &str, task: &str) -> Result<Vec<BackgroundTask>> {
        let (_, task) = self.task(project, task)?;
        let reported = self.store().background_reports(task.id)?;
        let mut tasks = listed(reported, &self.agents_alive());
        tasks.extend(self.action_runs_listed(task.id)?);
        // Running first, each part as it was.
        tasks.sort_by_key(|task| task.state != BackgroundState::Running);
        Ok(tasks)
    }

    /// The sessions whose agent runs, here or in another Swarmed on the same data: what one
    /// of them left running is at work there, not stopped.
    fn agents_alive(&self) -> Vec<i64> {
        let mut alive = self.running_sessions();
        alive.extend(self.sessions_run_elsewhere());
        alive
    }

    /// Records the end of every agent that went without saying so while its session's row
    /// still counts something in the background, and publishes it. A Swarmed that ends takes
    /// its agents along and stores no end for them, as the command line does after each
    /// turn: the row would count what the task's list shows as stopped until the agent next
    /// ran. The house's look calls it, so that the end is recorded once.
    pub(crate) fn background_settle_gone(&self) -> Result<()> {
        let mut alive = self.agents_alive();
        alive.extend(lock(&self.live.runs_held).keys());
        let store = self.store();
        let counted = store.background_counted()?;
        let gone = counted.into_iter().filter(|id| !alive.contains(id));
        let ended = gone.map(|id| Ok((id, store.background_ended(id)?)));
        let ended = ended.collect::<Result<Vec<_>>>();
        // Publishing takes the store itself.
        drop(store);
        for (session_id, (event_id, event, left)) in ended? {
            let published = SessionEvent {
                session_id,
                event_id: Some(event_id),
                status: None,
                unread: None,
                background: Some(left),
                active_at: Some(seconds_now()),
                status_since: None,
                event,
                elsewhere: false,
            };
            self.live.pass_on(&self.store, published);
        }
        Ok(())
    }

    /// Whether something a session of task `id` left running still runs.
    pub(crate) fn background_running(&self, id: i64) -> Result<bool> {
        self.background_running_in(id, None)
    }

    /// Whether something left running by session `session` of task `task`, or with `None` by
    /// any of its sessions, still runs.
    pub(crate) fn background_running_in(&self, task: i64, session: Option<i64>) -> Result<bool> {
        let reported = self.store().background_reports(task)?;
        let listed = listed(reported, &self.agents_alive());
        Ok(listed.iter().any(|task| {
            task.state == BackgroundState::Running
                && session.is_none_or(|session| task.session_id == session)
        }))
    }

    /// What a command session `id`'s agent left running printed: from `from` on if that is
    /// no more than is read at once, else its latest part. `None` once the file is gone, which
    /// it is after Claude Code cleared its temporary folder on starting again. Only a file the
    /// session's own agent named is read, and only from Claude Code's temporary folder, links
    /// followed.
    pub fn session_background_output(
        &self,
        id: i64,
        task_id: &str,
        from: Option<u64>,
    ) -> Result<Option<BackgroundOutput>> {
        let named = self.store().output_file(id, task_id)?.ok_or_else(|| {
            Error::BackgroundOutput(format!(
                "this session's agent named no output for `{task_id}`"
            ))
        })?;
        // Claude Code writes it in a folder of the user's own: the user is who owns Swarmed's.
        let owner = std::fs::metadata(&self.paths.data_dir)?.uid();
        let root = PathBuf::from(format!("/tmp/claude-{owner}"));
        let Some(file) = readable_output(&named, &root)? else {
            return Ok(None);
        };
        read_output(&file, from).map(Some)
    }

    /// Asks session `id`'s agent to send the command or sub-agent that call `tool_use_id`
    /// waits on to the background, as Ctrl+B does in Claude Code's terminal: the call returns
    /// at once, the turn goes on, and the work is listed with what the agent left running
    /// until it ends. `None` sends every one a call waits on. Says whether it went: work that
    /// had ended, or was in the background already, did not. Refused for an agent that cannot
    /// (only Claude Code can), for one that is not running, and with the agent's own words
    /// when it would not.
    pub async fn session_send_to_background(
        &self,
        id: i64,
        tool_use_id: Option<&str>,
    ) -> Result<bool> {
        let agent = self.session(id)?.agent;
        if !self.agents_now().sends_to_background(&agent) {
            return Err(Error::NoSendingToBackground(agent));
        }
        if tool_use_id.is_some_and(|call| call.trim().is_empty()) {
            let blank = "a call is named by its id, and none was given";
            return Err(Error::NotSentToBackground(blank.to_string()));
        }
        let call = tool_use_id.map(String::from);
        // Waited for before it is asked: the answer can come before this would be done.
        let answered = self.live.await_sent(id, call.clone());
        let asked = self
            .live
            .command(id, AgentCommand::SendToBackground { tool_use_id: call });
        if let Err(error) = asked {
            self.live.sending_ends_unless_running(id);
            return Err(error);
        }
        match tokio::time::timeout(SENDING_WAIT, answered).await {
            Ok(Ok((moved, None))) => Ok(moved),
            Ok(Ok((_, Some(refused)))) => Err(Error::NotSentToBackground(refused)),
            // The agent went without answering.
            Ok(Err(_)) => Err(Error::SessionNotRunning(id)),
            Err(_) => Err(Error::NotSentToBackground(
                "the agent did not answer".to_string(),
            )),
        }
    }

    /// Asks the session's agent to stop something it left running. Refused if the agent is
    /// not running, since what it started went with it, and for what the agent offers no way
    /// to stop.
    pub fn session_stop_background(&self, id: i64, task_id: &str) -> Result<()> {
        if task_id.trim().is_empty() {
            return Err(Error::InvalidName(task_id.to_string()));
        }
        if self.store().unstoppable(id, task_id)? {
            return Err(Error::Unstoppable(task_id.to_string()));
        }
        let task_id = task_id.to_string();
        self.live
            .command(id, AgentCommand::StopBackground { task_id })
    }
}

impl Store {
    /// What session `session`'s agent reported of `task_id`, oldest first.
    fn reports_of(&self, session: i64, task_id: &str) -> Result<Vec<AgentEvent>> {
        let mut statement = self.conn.prepare(
            "SELECT event FROM session_events
             WHERE session_id = ?1 AND event LIKE '{\"type\":\"background\"%'
             ORDER BY id",
        )?;
        let rows = statement.query_map(params![session], |row| row.get::<_, String>(0))?;
        let about = |event: &AgentEvent| matches!(event, AgentEvent::Background { task_id: id, .. } if id == task_id);
        let events = rows.filter_map(std::result::Result::ok);
        Ok(events
            .map(|text| event_from_json(&text))
            .filter(about)
            .collect())
    }

    /// Where session `session`'s agent last said what `task_id` prints is written.
    fn output_file(&self, session: i64, task_id: &str) -> Result<Option<String>> {
        let named = |event: AgentEvent| match event {
            AgentEvent::Background { output_file, .. } => output_file,
            _ => None,
        };
        Ok(self
            .reports_of(session, task_id)?
            .into_iter()
            .filter_map(named)
            .next_back())
    }

    /// Whether session `session`'s agent said it offers no way to stop `task_id`.
    fn unstoppable(&self, session: i64, task_id: &str) -> Result<bool> {
        let unstoppable = |event: &AgentEvent| {
            matches!(
                event,
                AgentEvent::Background {
                    unstoppable: true,
                    ..
                }
            )
        };
        Ok(self.reports_of(session, task_id)?.iter().any(unstoppable))
    }

    /// Works out again what session `id`'s agent has running in the background, from what its
    /// history holds, and keeps it on the session's row if that changed. Called whenever a
    /// report of something left running or the end of the agent is stored, by whichever
    /// Swarmed stored it, and by one that only passes on what another stored, in case that
    /// one did not know the count.
    pub(crate) fn background_refresh(&self, id: i64) -> Result<BackgroundCount> {
        // The event's type is the first thing in its JSON, which keeps these prefix matches.
        let mut statement = self.conn.prepare(
            "SELECT event FROM session_events
             WHERE session_id = ?1
               AND (event LIKE '{\"type\":\"background\"%' OR event LIKE '{\"type\":\"exited\"%')
             ORDER BY id",
        )?;
        let rows = statement.query_map(params![id], |row| row.get::<_, String>(0))?;
        let mut reported = Vec::new();
        for text in rows {
            reported.push((id, String::new(), event_from_json(&text?)));
        }
        // Whoever stores its reports runs its agent, here or elsewhere, and its end is among
        // them. One that went without a word has its end recorded by the house
        // (`background_settle_gone`).
        let count = BackgroundCount::of(&listed(reported, &[id]));
        // The actions run in the background are kept apart, so that the house's look at what
        // agents left (`background_counted`) does not take them for that.
        let actions = self.action_runs_going(id)?;
        self.conn.execute(
            "UPDATE sessions
             SET background_agents = ?2, background_commands = ?3, background_actions = ?4
             WHERE id = ?1 AND (background_agents != ?2 OR background_commands != ?3
                                OR background_actions != ?4)",
            params![id, count.agents, count.commands, actions],
        )?;
        Ok(BackgroundCount {
            agents: count.agents,
            commands: count.commands.saturating_add(actions),
        })
    }

    /// What the task's open sessions said of the things they left running, oldest first, with
    /// the ends of their agents among it: what an agent left running went with it.
    fn background_reports(&self, task: i64) -> Result<Vec<Reported>> {
        // The event's type is the first thing in its JSON, which keeps these prefix matches.
        let mut statement = self.conn.prepare(
            "SELECT s.id, s.title, e.event FROM session_events e
             JOIN sessions s ON s.id = e.session_id
             WHERE s.task_id = ?1 AND s.closed_at IS NULL
               AND (e.event LIKE '{\"type\":\"background\"%'
                    OR e.event LIKE '{\"type\":\"exited\"%')
             ORDER BY e.id",
        )?;
        let rows = statement.query_map(params![task], |row| {
            let event: String = row.get(2)?;
            Ok((row.get(0)?, row.get(1)?, event_from_json(&event)))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

/// One report as an entry of its own, if it is a report of something left running.
fn task_of(session_id: i64, session_title: String, event: AgentEvent) -> Option<BackgroundTask> {
    let AgentEvent::Background {
        task_id,
        description,
        kind,
        state,
        summary,
        tool_use_id,
        output_file,
        unstoppable,
        ..
    } = event
    else {
        return None;
    };
    Some(BackgroundTask {
        session_id,
        session_title,
        task_id,
        description,
        kind,
        state,
        summary,
        tool_use_id,
        output: output_file.is_some(),
        stoppable: !unstoppable,
        run: None,
    })
}

/// Folds the reports into one entry per thing, by the last word on each. What a session's
/// agent left running does not outlive that agent, so it is stopped if the agent is gone, and
/// where the agent's end is among the reports: an agent started again for the session knows
/// nothing of what the one before it left, and would otherwise make it count as running again.
fn listed(reported: Vec<Reported>, alive: &[i64]) -> Vec<BackgroundTask> {
    let mut tasks: Vec<BackgroundTask> = Vec::new();
    for (session_id, session_title, event) in reported {
        if matches!(event, AgentEvent::Exited { .. }) {
            stop_running(&mut tasks, |task| task.session_id == session_id);
            continue;
        }
        let Some(new) = task_of(session_id, session_title, event) else {
            continue;
        };
        let same = |task: &BackgroundTask| {
            task.session_id == new.session_id && task.task_id == new.task_id
        };
        let Some(at) = tasks.iter().position(same) else {
            tasks.push(new);
            continue;
        };
        let mut task = tasks.remove(at);
        task.heard(new);
        tasks.push(task);
    }
    stop_running(&mut tasks, |task| !alive.contains(&task.session_id));
    // Running first; within each, the newest word first.
    tasks.reverse();
    tasks.sort_by_key(|task| task.state != BackgroundState::Running);
    tasks
}

/// Counts as stopped every running entry that `gone` says went with its agent.
fn stop_running(tasks: &mut [BackgroundTask], gone: impl Fn(&BackgroundTask) -> bool) {
    let running = tasks
        .iter_mut()
        .filter(|task| task.state == BackgroundState::Running);
    for task in running.filter(|task| gone(task)) {
        task.state = BackgroundState::Stopped;
    }
}

/// The file `named`, links followed, if it is one output is read from: a regular `.output`
/// file inside `root`, Claude Code's temporary folder. `None` if there is no such file.
fn readable_output(named: &str, root: &Path) -> Result<Option<PathBuf>> {
    let refused = || {
        Error::BackgroundOutput(
            "only what Claude Code writes to its own temporary folder is read".to_string(),
        )
    };
    let real = match Path::new(named).canonicalize() {
        Ok(real) => real,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(refused()),
    };
    let root = root.canonicalize().map_err(|_| refused())?;
    let output = real
        .extension()
        .is_some_and(|extension| extension == "output");
    let file = std::fs::metadata(&real).is_ok_and(|metadata| metadata.is_file());
    if real.starts_with(&root) && output && file {
        Ok(Some(real))
    } else {
        Err(refused())
    }
}

/// What `file` holds from `from` on, if that is no more than [`OUTPUT_LIMIT`], else its last
/// part, starting after the first line break in it so that no line is shown cut. A character
/// cut in two at the end is left for the next read.
fn read_output(file: &Path, from: Option<u64>) -> Result<BackgroundOutput> {
    let mut opened = File::open(file)?;
    let length = opened.metadata()?.len();
    let start = output_start(length, from);
    opened.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    opened.take(length - start).read_to_end(&mut bytes)?;
    Ok(cut(&bytes, start, from))
}

/// Where to read what printed `length` bytes from, asked for from `from` on: there if that is
/// no more than [`OUTPUT_LIMIT`] back, else that far back.
pub(crate) fn output_start(length: u64, from: Option<u64>) -> u64 {
    let near = |from: &u64| *from <= length && length - from <= OUTPUT_LIMIT;
    from.filter(near)
        .unwrap_or_else(|| length.saturating_sub(OUTPUT_LIMIT))
}

/// `bytes`, which start at `start` in what was printed, as read from `from` on: past the first
/// line break when the read did not start where it was asked to, so that no line is shown cut,
/// and without a character cut in two at the end, which waits for the next read.
pub(crate) fn cut(bytes: &[u8], start: u64, from: Option<u64>) -> BackgroundOutput {
    let skip = if start > 0 && from != Some(start) {
        bytes
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(0, |at| at + 1)
    } else {
        0
    };
    let whole = match std::str::from_utf8(bytes) {
        Err(error) if error.error_len().is_none() => error.valid_up_to(),
        _ => bytes.len(),
    };
    let kept = &bytes[skip.min(whole)..whole];
    BackgroundOutput {
        text: String::from_utf8_lossy(kept).into_owned(),
        start: start + skip.min(whole) as u64,
        end: start + whole as u64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_runs_in_the_background_is_said_by_kind_and_nothing_is_not() {
        let said = |agents, commands| BackgroundCount { agents, commands }.said();
        assert_eq!(
            said(2, 1).as_deref(),
            Some("2 sub-agents, 1 command in the background")
        );
        assert_eq!(said(1, 0).as_deref(), Some("1 sub-agent in the background"));
        assert_eq!(said(0, 3).as_deref(), Some("3 commands in the background"));
        assert_eq!(said(0, 0), None);
        assert!(!BackgroundCount::default().any());
        assert!(
            BackgroundCount {
                agents: 0,
                commands: 1
            }
            .any()
        );
    }

    fn report(session: i64, id: &str, state: BackgroundState) -> Reported {
        let started = state == BackgroundState::Running;
        let event = AgentEvent::Background {
            task_id: id.to_string(),
            description: if started {
                format!("run {id}")
            } else {
                String::new()
            },
            kind: "local_bash".to_string(),
            state,
            summary: (!started).then(|| format!("{id} ended")),
            // Only the start names the call here: the end leaves it out.
            tool_use_id: started.then(|| format!("call-{id}")),
            output_file: (!started).then(|| format!("/tmp/{id}.output")),
            moved: false,
            unstoppable: false,
        };
        (session, format!("session {session}"), event)
    }

    #[test]
    fn a_task_keeps_the_call_that_started_it_past_its_end() {
        let reported = vec![
            report(1, "a", BackgroundState::Running),
            report(1, "a", BackgroundState::Completed),
        ];
        let tasks = listed(reported, &[1]);
        assert_eq!(tasks[0].tool_use_id.as_deref(), Some("call-a"));
        assert_eq!(tasks[0].state, BackgroundState::Completed);
        // The end named where its output went; the start said what it was.
        assert!(tasks[0].output);
        assert_eq!(tasks[0].description, "run a");
    }

    #[test]
    fn output_is_read_only_from_a_regular_output_file_in_claude_codes_folder() {
        let dir = tempfile::TempDir::new().expect("test setup");
        let root = dir.path().join("claude-501");
        let elsewhere = dir.path().join("elsewhere");
        std::fs::create_dir_all(root.join("p/s/tasks")).expect("test setup");
        std::fs::create_dir_all(&elsewhere).expect("test setup");
        let inside = root.join("p/s/tasks/b1.output");
        std::fs::write(&inside, "hello\n").expect("test setup");
        let named = |path: &Path| path.to_string_lossy().into_owned();
        let read = readable_output(&named(&inside), &root).expect("reads");
        assert!(read.is_some_and(|file| file.ends_with("b1.output")));
        // Gone is not an error: Claude Code clears its folder when it starts again.
        let gone = readable_output(&named(&root.join("p/s/tasks/gone.output")), &root);
        assert!(matches!(gone, Ok(None)));
        // Outside the folder, not an output file, or a link out of it: refused.
        let outside = elsewhere.join("x.output");
        std::fs::write(&outside, "secret").expect("test setup");
        let other = root.join("p/s/tasks/notes.txt");
        std::fs::write(&other, "x").expect("test setup");
        let link = root.join("p/s/tasks/link.output");
        std::os::unix::fs::symlink(&outside, &link).expect("test setup");
        for path in [&outside, &other, &link] {
            let refused = readable_output(&named(path), &root);
            assert!(
                matches!(refused, Err(Error::BackgroundOutput(_))),
                "{path:?}"
            );
        }
    }

    #[test]
    fn a_long_output_is_cut_to_its_latest_lines_and_read_on_from_where_it_ended() {
        let dir = tempfile::TempDir::new().expect("test setup");
        let file = dir.path().join("b1.output");
        let line = "a line of output that goes on for a while\n";
        let long = line.repeat(usize::try_from(OUTPUT_LIMIT).expect("small") / line.len() + 10);
        std::fs::write(&file, &long).expect("test setup");
        let first = read_output(&file, None).expect("reads");
        assert!(first.start > 0);
        assert!(first.text.starts_with("a line"), "no line is shown cut");
        assert_eq!(first.end, u64::try_from(long.len()).expect("small"));
        // Read on from where it ended: only what came since.
        let mut opened = std::fs::OpenOptions::new()
            .append(true)
            .open(&file)
            .expect("test setup");
        std::io::Write::write_all(&mut opened, "the last line\n".as_bytes()).expect("test setup");
        let next = read_output(&file, Some(first.end)).expect("reads");
        assert_eq!(
            (next.text.as_str(), next.start),
            ("the last line\n", first.end)
        );
        // A character cut in two at the end waits for the rest of it.
        std::io::Write::write_all(&mut opened, &"é".as_bytes()[..1]).expect("test setup");
        let half = read_output(&file, Some(next.end)).expect("reads");
        assert_eq!((half.text.as_str(), half.end), ("", next.end));
    }

    fn states(tasks: &[BackgroundTask]) -> Vec<(&str, BackgroundState)> {
        tasks
            .iter()
            .map(|t| (t.task_id.as_str(), t.state))
            .collect()
    }

    #[test]
    fn the_last_word_on_each_thing_counts_and_running_ones_come_first() {
        let reported = vec![
            report(1, "a", BackgroundState::Running),
            report(1, "b", BackgroundState::Running),
            report(1, "a", BackgroundState::Completed),
            report(1, "c", BackgroundState::Running),
            report(1, "c", BackgroundState::Failed),
        ];
        let tasks = listed(reported, &[1]);
        assert_eq!(
            states(&tasks),
            [
                ("b", BackgroundState::Running),
                ("c", BackgroundState::Failed),
                ("a", BackgroundState::Completed),
            ]
        );
        // The end keeps what the start said it was, and adds how it ended.
        assert_eq!(tasks[2].description, "run a");
        assert_eq!(tasks[2].summary.as_deref(), Some("a ended"));
    }

    #[test]
    fn what_ran_under_an_agent_that_is_gone_is_stopped() {
        let reported = vec![
            report(1, "a", BackgroundState::Running),
            report(2, "a", BackgroundState::Running),
        ];
        assert_eq!(
            states(&listed(reported, &[2])),
            [
                ("a", BackgroundState::Running),
                ("a", BackgroundState::Stopped)
            ]
        );
    }

    #[test]
    fn what_an_earlier_run_of_the_agent_left_is_stopped_though_the_agent_runs_again() {
        let exited = AgentEvent::Exited {
            code: None,
            stderr: String::new(),
            signal: None,
        };
        let reported = vec![
            report(1, "a", BackgroundState::Running),
            report(2, "other", BackgroundState::Running),
            (1, "session 1".to_string(), exited),
            // What the agent started again for the session leaves running is its own.
            report(1, "b", BackgroundState::Running),
        ];
        let listed = listed(reported, &[1, 2]);
        let mut tasks = states(&listed);
        tasks.sort_unstable_by_key(|(id, _)| *id);
        assert_eq!(
            tasks,
            [
                ("a", BackgroundState::Stopped),
                ("b", BackgroundState::Running),
                ("other", BackgroundState::Running),
            ]
        );
    }

    #[test]
    fn sub_agents_and_everything_else_still_running_are_counted_apart() {
        let of_kind = |id: &str, kind: &str, state| {
            let event = AgentEvent::Background {
                task_id: id.to_string(),
                description: String::new(),
                kind: kind.to_string(),
                state,
                summary: None,
                tool_use_id: None,
                output_file: None,
                moved: false,
                unstoppable: false,
            };
            (1, "session 1".to_string(), event)
        };
        let reported = vec![
            of_kind("agent", "local_agent", BackgroundState::Running),
            of_kind("remote", "remote_agent", BackgroundState::Running),
            of_kind("server", "local_bash", BackgroundState::Running),
            of_kind("workflow", "local_workflow", BackgroundState::Running),
            of_kind("done", "local_agent", BackgroundState::Running),
            // An end does not say again what it was.
            of_kind("done", "", BackgroundState::Completed),
        ];
        let count = BackgroundCount::of(&listed(reported, &[1]));
        let expected = BackgroundCount {
            agents: 2,
            commands: 2,
        };
        assert_eq!(count, expected);
        assert_eq!(BackgroundCount::of(&[]), BackgroundCount::default());
    }
}
