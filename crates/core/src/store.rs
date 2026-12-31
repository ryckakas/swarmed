//! Persistence in a local SQLite file.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, Row, ToSql, Transaction, params};
use serde::Serialize;

use crate::chats::CHATS;
use crate::elsewhere::Written;
use crate::error::{Error, Result};
use crate::issues::{Tracker, TrackerIssue};
use crate::marks::MarkColour;
use crate::put_away::DoneWhy;

/// A registered git repository, or one of what has none: the home of the chats ([`CHATS`]),
/// or a group of repositories (`groups.rs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a column of its own, apart from the others, which front ends read as it is"
)]
pub struct Project {
    /// The database id.
    pub id: i64,
    /// The unique name the project is addressed by.
    pub name: String,
    /// The repository's top-level directory. For the chats and for a group, the folder their
    /// tasks' own folders are in, which is no repository: [`Project::repo`] says so.
    pub repo_path: PathBuf,
    /// Whether this is the home of the chats: sessions with no repository, each chat a task in
    /// a folder of its own.
    pub chats: bool,
    /// Whether this is a group of repositories already added (`groups.rs`), which has none of
    /// its own: its tasks are folders that hold a worktree of each member.
    pub group: bool,
    /// Whether the user pinned it above the repositories that are not pinned.
    pub pinned: bool,
    /// Whether the user muted it: none of its notices interrupts them (`muting.rs`). Its
    /// sessions still count on the Dock and in the inbox.
    pub muted: bool,
}

impl Project {
    /// The repository's top-level directory, or [`Error::NoRepository`] for the chats and for
    /// a group.
    pub fn repo(&self) -> Result<&Path> {
        if !self.has_repository() {
            return Err(Error::NoRepository);
        }
        Ok(&self.repo_path)
    }

    /// Whether it is a repository: neither the chats' home nor a group.
    #[must_use]
    pub fn has_repository(&self) -> bool {
        !self.chats && !self.group
    }
}

/// Whether a task's `setup` hook has run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupStatus {
    /// The hook has not finished yet.
    Pending,
    /// The hook succeeded, or the project has none.
    Ok,
    /// The hook failed; the worktree exists and setup can be retried.
    Failed,
}

impl SetupStatus {
    /// The value stored in the database.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Ok => "ok",
            Self::Failed => "failed",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "ok" => Self::Ok,
            "failed" => Self::Failed,
            _ => Self::Pending,
        }
    }
}

/// One unit of work: a branch, a worktree and a slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Task {
    /// The database id.
    pub id: i64,
    /// The project the task belongs to.
    pub project_id: i64,
    /// The name, unique among the project's active tasks.
    pub name: String,
    /// The branch the task began on, checked out in the worktree when it was made. It never
    /// changes. The task panel's heading, the status line and removal's branch deletion mean
    /// it; what is shown and published follows the branch the worktree is on now (`publish.rs`).
    pub branch: String,
    /// The ref the branch was created from; used to detect commits that were never pushed.
    pub base_ref: String,
    /// The worktree directory, outside the repository.
    pub worktree_path: PathBuf,
    /// Unique among the project's active tasks; drives the task's ports.
    pub slot: u32,
    /// Whether the `setup` hook has run.
    pub setup: SetupStatus,
    /// Why the task's last setup did not finish well, in words: what it failed of, or what
    /// stopped it. `None` once one finished well, and before any ended.
    pub setup_reason: Option<String>,
    /// Whether the task was removed. Archived tasks keep their record but have no worktree.
    pub archived: bool,
    /// The project's environment the task was created in, if it was created in one.
    pub environment: Option<String>,
    /// Whether the user pinned it above its repository's tasks that are not pinned.
    pub pinned: bool,
    /// When it was put away, in seconds since 1970; `None` while it is not (`put_away.rs`).
    pub done_at: Option<i64>,
    /// Why it was put away, while it is.
    pub done_why: Option<DoneWhy>,
    /// The number of the repository's GitHub issue the task was started for, if it was
    /// (`issues.rs`).
    pub issue: Option<u64>,
    /// The Linear or Jira issue the task was started for, if it was, by its key
    /// (`issues/source.rs`). `None` for a task made before there were trackers, and for one
    /// whose tracker this Swarmed does not know.
    pub tracker_issue: Option<TrackerIssue>,
    /// The colour the user highlighted it in, if any (`highlights.rs`).
    pub highlight: Option<MarkColour>,
    /// For a task on a pull request from a fork, the commit fetched into its branch, which has
    /// no upstream: only the commits after it are the task's own (`reviews/checkout.rs`).
    #[serde(skip)]
    pub(crate) fetched_head: Option<String>,
    /// The account its sessions on that account's agent run on unless another is chosen for
    /// them, by name (`accounts.rs`); `None` for the main account. Set when it is made, never
    /// changed.
    pub account: Option<String>,
    /// On a member task, the id of the group's task it was made for (`groups.rs`); `None` for
    /// every other task. Set when it is made, never changed.
    pub group_task: Option<i64>,
}

pub(crate) struct NewTask<'a> {
    pub(crate) project_id: i64,
    pub(crate) name: &'a str,
    pub(crate) branch: &'a str,
    pub(crate) base_ref: &'a str,
    pub(crate) worktree_path: &'a Path,
    pub(crate) slot: u32,
    pub(crate) environment: Option<&'a str>,
    /// Whether the branch was made for the task, rather than checked out as it was.
    pub(crate) branch_made: bool,
    /// The repository's issue the task is for, if any.
    pub(crate) issue: Option<u64>,
    /// The tracker's issue the task is for, if any.
    pub(crate) tracker_issue: Option<&'a TrackerIssue>,
    /// The commit fetched into the branch of a task on a fork's pull request.
    pub(crate) fetched_head: Option<&'a str>,
    /// The account the task was made on, by name; `None` for the main account.
    pub(crate) account: Option<&'a str>,
    /// The group's task a member task is made for; `None` for any other task.
    pub(crate) group_task: Option<i64>,
}

/// A removed task's branch, as the task left it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RemovedBranch {
    /// The removed task's name.
    pub(crate) task: String,
    pub(crate) branch: String,
    pub(crate) base_ref: String,
    /// Whether the branch was made for the task; `None` for a task made before that was kept.
    pub(crate) made: Option<bool>,
    /// When the task was removed, in seconds since 1970.
    pub(crate) removed_at: Option<u64>,
    /// The commit fetched into it, for a task on a fork's pull request.
    pub(crate) fetched_head: Option<String>,
}

/// One entry per schema change, applied in order and never edited afterwards.
const MIGRATIONS: &[&str] = &[
    "
    CREATE TABLE projects (
        id        INTEGER PRIMARY KEY,
        name      TEXT NOT NULL UNIQUE,
        repo_path TEXT NOT NULL,
        created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
    );
    CREATE TABLE tasks (
        id            INTEGER PRIMARY KEY,
        project_id    INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        name          TEXT NOT NULL,
        branch        TEXT NOT NULL,
        base_ref      TEXT NOT NULL,
        worktree_path TEXT NOT NULL,
        slot          INTEGER NOT NULL,
        setup_status  TEXT NOT NULL DEFAULT 'pending',
        archived_at   TEXT,
        created_at    TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
    );
    CREATE UNIQUE INDEX tasks_active_name ON tasks(project_id, name) WHERE archived_at IS NULL;
    CREATE UNIQUE INDEX tasks_active_slot ON tasks(project_id, slot) WHERE archived_at IS NULL;
",
    "
    CREATE TABLE sessions (
        id               INTEGER PRIMARY KEY,
        task_id          INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
        title            TEXT NOT NULL DEFAULT '',
        agent_session_id TEXT,
        model            TEXT,
        supervision      TEXT NOT NULL,
        status           TEXT NOT NULL DEFAULT 'idle',
        created_at       TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
    );
    CREATE TABLE session_events (
        id         INTEGER PRIMARY KEY,
        session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
        event      TEXT NOT NULL,
        created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
    );
    CREATE INDEX session_events_by_session ON session_events(session_id, id);
",
    "
    ALTER TABLE sessions ADD COLUMN agent TEXT NOT NULL DEFAULT 'claude';
",
    "
    ALTER TABLE sessions ADD COLUMN closed_at TEXT;
",
    "
    ALTER TABLE sessions ADD COLUMN effort TEXT;
",
    "
    ALTER TABLE sessions ADD COLUMN unread INTEGER NOT NULL DEFAULT 0;
",
    "
    ALTER TABLE sessions ADD COLUMN spawned_by INTEGER;
",
    "
    ALTER TABLE tasks ADD COLUMN environment TEXT;
",
    "
    CREATE TABLE cloud_tasks (
        id         INTEGER PRIMARY KEY,
        project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        provider   TEXT NOT NULL,
        remote_id  TEXT NOT NULL,
        url        TEXT NOT NULL,
        prompt     TEXT NOT NULL,
        branch     TEXT NOT NULL,
        status     TEXT NOT NULL,
        session_id INTEGER,
        created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
    );
",
    "
    ALTER TABLE sessions ADD COLUMN fast INTEGER NOT NULL DEFAULT 0;
",
    "
    ALTER TABLE sessions ADD COLUMN mark_colour TEXT;
    ALTER TABLE sessions ADD COLUMN mark_label TEXT NOT NULL DEFAULT '';
",
    // No id is given twice. Without AUTOINCREMENT, SQLite gives a deleted last row's id to the
    // next row, and what is kept by that id, such as a window's copy of a deleted session's
    // conversation, turns up in the new one. A table made from now on is declared with it.
    AUTOINCREMENT_IDS,
    // The branches a task's worktree has been seen on, besides the task's own.
    "
    CREATE TABLE task_branches (
        id      INTEGER PRIMARY KEY AUTOINCREMENT,
        task_id INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
        name    TEXT NOT NULL,
        UNIQUE (task_id, name)
    );
",
    // The order the user puts things in, among their siblings, starting from the order they
    // were listed in before: repositories by name, tasks and sessions oldest first, cloud
    // tasks newest first.
    "
    ALTER TABLE projects ADD COLUMN position INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE tasks ADD COLUMN position INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE sessions ADD COLUMN position INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE cloud_tasks ADD COLUMN position INTEGER NOT NULL DEFAULT 0;
    UPDATE projects SET position = (
        SELECT n FROM (SELECT id, ROW_NUMBER() OVER (ORDER BY name) AS n FROM projects) AS o
        WHERE o.id = projects.id);
    UPDATE tasks SET position = (
        SELECT n FROM (SELECT id, ROW_NUMBER() OVER (
            PARTITION BY project_id ORDER BY created_at, id) AS n FROM tasks) AS o
        WHERE o.id = tasks.id);
    UPDATE sessions SET position = (
        SELECT n FROM (SELECT id, ROW_NUMBER() OVER (
            PARTITION BY task_id ORDER BY id) AS n FROM sessions) AS o
        WHERE o.id = sessions.id);
    UPDATE cloud_tasks SET position = (
        SELECT n FROM (SELECT id, ROW_NUMBER() OVER (
            PARTITION BY project_id ORDER BY id DESC) AS n FROM cloud_tasks) AS o
        WHERE o.id = cloud_tasks.id);
",
    // The environment a new task of the project is set up in when none is chosen. Here, not
    // in the project's files, where a Swarmed that does not know the key would refuse it or
    // name it as a problem.
    "
    ALTER TABLE projects ADD COLUMN default_environment TEXT;
",
    // Whether a task's branch was made for it, rather than one that was there and was
    // checked out: a clean-up deletes only branches Swarmed made. Not known for tasks made
    // before this.
    "
    ALTER TABLE tasks ADD COLUMN branch_made INTEGER;
",
    // Why a task's last setup did not finish well, in words; and the message a session was
    // made with that waits for its task's setup. Kept, so that quitting loses neither.
    "
    ALTER TABLE tasks ADD COLUMN setup_reason TEXT;
    ALTER TABLE sessions ADD COLUMN setup_prompt TEXT;
",
    // Rows the user pinned, which stay above their siblings that are not.
    "
    ALTER TABLE projects ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE tasks ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE sessions ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;
",
    // When a session goes on by itself, once the usage limit that stopped it resets, in
    // seconds since 1970. Kept, since a reset can be days away.
    "
    ALTER TABLE sessions ADD COLUMN continue_at INTEGER;
",
    // The pull request of a task's branch as Swarmed last read it, as JSON: what the window
    // shows, and what the next reading is compared with to tell what changed. Kept, so that
    // a change while no Swarmed ran is told once, at the next start (`following.rs`).
    "
    ALTER TABLE tasks ADD COLUMN pull TEXT;
",
    // The method a pull request of the project was last merged with from Swarmed, which the
    // next merge starts on. Here, not in the project's files, for the reason the default
    // environment is (`merging.rs`).
    "
    ALTER TABLE projects ADD COLUMN merge_method TEXT;
",
    // When a task was put away, in seconds since 1970, and why; and when it was last brought
    // back, which the rules that put tasks away by themselves count from (`put_away.rs`).
    "
    ALTER TABLE tasks ADD COLUMN done_at INTEGER;
    ALTER TABLE tasks ADD COLUMN done_why TEXT;
    ALTER TABLE tasks ADD COLUMN back_at INTEGER;
",
    // The number of the repository's GitHub issue a task was started for (`issues.rs`).
    "
    ALTER TABLE tasks ADD COLUMN issue INTEGER;
",
    // The worktree as a git tree before each message went to the agent and when its turn
    // ended, kept in a store of the task's own (`checkpoints.rs`). The message is its number
    // in the session, counted as a fork counts them; `skipped` is JSON of the files left out.
    "
    CREATE TABLE checkpoints (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
        message    INTEGER NOT NULL,
        side       TEXT NOT NULL,
        tree       TEXT NOT NULL,
        skipped    TEXT NOT NULL DEFAULT '[]',
        words      TEXT NOT NULL DEFAULT '',
        took_ms    INTEGER NOT NULL DEFAULT 0,
        at_ms      INTEGER NOT NULL,
        UNIQUE (session_id, message, side)
    );
",
    // The commit a checkpoint's worktree was on, so that taking files back can say which
    // commits stay on the branch; and the worktree as it stood before a session's files were
    // taken back to a checkpoint, kept so that they can be put back (`rewind.rs`). `restored`
    // is the tree they were taken back to, which the worktree must still be at for that.
    "
    ALTER TABLE checkpoints ADD COLUMN head TEXT;
    CREATE TABLE rewinds (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
        message    INTEGER NOT NULL,
        was        TEXT NOT NULL,
        restored   TEXT NOT NULL,
        at_ms      INTEGER NOT NULL
    );
",
    // What each session's agent has running in the background now, sub-agents and commands
    // apart, as its stored reports and ends add up (`background.rs`): a flag beside the status,
    // which the sidebar shows. Worked out again whenever such a report or an end is stored.
    "
    ALTER TABLE sessions ADD COLUMN background_agents INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE sessions ADD COLUMN background_commands INTEGER NOT NULL DEFAULT 0;
",
    // The colour the user highlighted a task or a session in, by its name, so that it stands
    // out where it is (`highlights.rs`); none for none.
    "
    ALTER TABLE tasks ADD COLUMN highlight TEXT;
    ALTER TABLE sessions ADD COLUMN highlight TEXT;
",
    // `spawned_by` is whom a session works for now, which the user can set too (`parents.rs`);
    // whether another session's agent started it, which is all it said before, is kept apart.
    "
    ALTER TABLE sessions ADD COLUMN spawned INTEGER NOT NULL DEFAULT 0;
    UPDATE sessions SET spawned = 1 WHERE spawned_by IS NOT NULL;
",
    // What a session is for, by the name of its role (`roles.rs`); none for no role.
    "
    ALTER TABLE sessions ADD COLUMN role TEXT;
",
    // The supervision a session's role took the place of, which taking the role off puts
    // back (`roles.rs`); none while no role holds one, or once the user chose another.
    "
    ALTER TABLE sessions ADD COLUMN supervision_before_role TEXT;
",
    // Which session's agent started a session, however it did, apart from whom it works for,
    // which the user can change (`spawned_by`); none for one the user started. A session
    // started before this is known by its first message, as each way marked it, when that
    // names the session it works for: `start_task`'s, and `spawn_session`'s. Never a fork: it
    // holds a copy of that first message, mark and all, and the user made it.
    "
    ALTER TABLE sessions ADD COLUMN started_by INTEGER;
    WITH firsts AS (
        SELECT id, spawned_by AS parent, spawned, COALESCE(setup_prompt, (
            SELECT CASE WHEN json_valid(event) THEN json_extract(event, '$.text') END
            FROM session_events AS said
            WHERE said.session_id = sessions.id
              AND CASE WHEN json_valid(event)
                  THEN json_extract(event, '$.type') = 'user_message' END
            ORDER BY said.id LIMIT 1)) AS text
        FROM sessions WHERE spawned_by IS NOT NULL
          AND NOT EXISTS (
            SELECT 1 FROM session_events AS copied
            WHERE copied.session_id = sessions.id
              AND CASE WHEN json_valid(event)
                  THEN json_extract(event, '$.type') = 'forked' END)
    )
    UPDATE sessions SET started_by = spawned_by WHERE id IN (
        SELECT id FROM firsts
        WHERE text LIKE 'Message from session ' || parent || ' (%(Session ' || parent
                        || ' started this task for that work%'
           OR (spawned = 1 AND text LIKE '%(You were started by session ' || parent
                                         || ', another agent session of the same user%')
    );
",
    // The user's own stylesheet as they last saved it in Settings or accepted it when told its
    // file changed: what the window applies, whatever `style.css` holds (`stylesheet.rs`). Only
    // the latest row is kept; a new id is how another Swarmed hears of an acceptance.
    "
    CREATE TABLE stylesheets (
        id  INTEGER PRIMARY KEY AUTOINCREMENT,
        css TEXT NOT NULL
    );
",
    // Swarmed's built-in MCP servers, by name (`builtin_mcp.rs`): whether the user turned one
    // on, and whether the last reading that got answers found nothing in its way, which the
    // start of a session reads instead of asking the server's own program. Here and not in
    // `settings.toml`, so that a Swarmed that knows no built-in is not puzzled by it.
    "
    CREATE TABLE builtin_mcp (
        id        INTEGER PRIMARY KEY AUTOINCREMENT,
        name      TEXT NOT NULL UNIQUE,
        turned_on INTEGER NOT NULL DEFAULT 0,
        clear     INTEGER NOT NULL DEFAULT 0
    );
",
    // Until when the user snoozed a session, in seconds since 1970 (`snooze.rs`); none for
    // awake. A time that has passed is as good as none: nothing clears it when it comes.
    "
    ALTER TABLE sessions ADD COLUMN snoozed_until INTEGER;
",
    // Prompts sent at a time, or again and again (`schedules.rs`): where each goes, a session,
    // a new session in a task or a new task in a repository, by id, which only the database
    // has, and its next time, which changes as it runs. The rule and a new session's setup are
    // JSON. Deleting a session or a repository deletes the schedules into it; removing a task
    // only archives it, so its removal deletes them itself. Times in seconds since 1970.
    "
    CREATE TABLE schedules (
        id           INTEGER PRIMARY KEY AUTOINCREMENT,
        prompt       TEXT NOT NULL,
        rule         TEXT NOT NULL,
        session_id   INTEGER REFERENCES sessions(id) ON DELETE CASCADE,
        task_id      INTEGER REFERENCES tasks(id) ON DELETE CASCADE,
        project_id   INTEGER REFERENCES projects(id) ON DELETE CASCADE,
        start        TEXT,
        next_at      INTEGER,
        asked_at     INTEGER,
        paused       TEXT,
        last_at      INTEGER,
        last         TEXT,
        last_session INTEGER REFERENCES sessions(id) ON DELETE SET NULL,
        missed       INTEGER NOT NULL DEFAULT 0,
        created_at   INTEGER NOT NULL
    );
",
    // Prompts started by what appears on GitHub (`watches.rs`): the repository a watch looks
    // at, what for (JSON), and where its prompt goes, as a schedule's does: a session, a new
    // session in a task, or a new task of the repository (`new_task`), a new session's setup
    // JSON. `seen` and `seen_id` are the last item it saw, which a look moves on before it
    // starts anything: none until its first look takes stock. Deleting the repository or the
    // session deletes the watch; removing a task only archives it, so its removal deletes them
    // itself. What each watch started is kept apart (`watch_runs`), for its limit per hour,
    // which only those `counted` count toward, and its list. A prompt a watch left waiting for
    // a new task's setup keeps what the watch saw (`sessions.setup_watched`, JSON), so that it
    // still names it after a restart. Times in seconds since 1970.
    "
    CREATE TABLE watches (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        project_id  INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        looks_for   TEXT NOT NULL,
        prompt      TEXT NOT NULL,
        session_id  INTEGER REFERENCES sessions(id) ON DELETE CASCADE,
        task_id     INTEGER REFERENCES tasks(id) ON DELETE CASCADE,
        new_task    INTEGER NOT NULL DEFAULT 0,
        start       TEXT,
        per_hour    INTEGER NOT NULL,
        paused      TEXT,
        seen        INTEGER,
        seen_id     INTEGER,
        looked_at   INTEGER,
        look        TEXT,
        failing     INTEGER NOT NULL DEFAULT 0,
        created_at  INTEGER NOT NULL
    );
    CREATE TABLE watch_runs (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        watch_id    INTEGER NOT NULL REFERENCES watches(id) ON DELETE CASCADE,
        at          INTEGER NOT NULL,
        kind        TEXT NOT NULL,
        number      INTEGER NOT NULL,
        title       TEXT NOT NULL,
        url         TEXT NOT NULL,
        went        TEXT NOT NULL,
        session_id  INTEGER REFERENCES sessions(id) ON DELETE SET NULL,
        task_id     INTEGER REFERENCES tasks(id) ON DELETE SET NULL,
        counted     INTEGER NOT NULL DEFAULT 1
    );
    CREATE INDEX watch_runs_by_watch ON watch_runs(watch_id, at);
    ALTER TABLE sessions ADD COLUMN setup_watched TEXT;
",
    // Who closed a session (`ClosedBy` in `sessions.rs`, JSON), cleared when it is reopened:
    // only told to the agent that may reopen it (`list_sessions`), and nothing is refused
    // because of it. None for one closed before this, which says nobody.
    "
    ALTER TABLE sessions ADD COLUMN closed_by TEXT;
",
    // An interactive helper (`helpers.rs`): Claude Code run with its own screen, in a terminal
    // of the session's own, rather than headless. Set when another session's agent starts it,
    // never changed.
    "
    ALTER TABLE sessions ADD COLUMN interactive INTEGER NOT NULL DEFAULT 0;
",
    // The commit a task for a pull request from a fork fetched into its branch
    // (`reviews/checkout.rs`): its branch has no upstream, so only the commits after this one
    // are the task's own when it is removed. None for every other task.
    "
    ALTER TABLE tasks ADD COLUMN fetched_head TEXT;
",
    // When a session's status or unread flag last changed, in seconds since 1970
    // (`session_times.rs`): how long it has waited, failed or held an answer. A session from
    // before is taken to stand as it does since its latest event, or since it was made. None
    // for a session an older Swarmed makes, which does not know the column.
    "
    ALTER TABLE sessions ADD COLUMN status_since INTEGER;
    UPDATE sessions SET status_since = COALESCE(
        (SELECT CAST(strftime('%s', e.created_at) AS INTEGER) FROM session_events AS e
         WHERE e.session_id = sessions.id ORDER BY e.id DESC LIMIT 1),
        CAST(strftime('%s', sessions.created_at) AS INTEGER));
",
    // Why a schedule or a watch is paused, and how a run went, as kinds beside the words
    // (`schedules/kinds.rs`), written with them. None on a row an older Swarmed wrote, whose
    // kinds are read from its words.
    "
    ALTER TABLE schedules ADD COLUMN paused_kind TEXT;
    ALTER TABLE schedules ADD COLUMN last_kind TEXT;
    ALTER TABLE watches ADD COLUMN paused_kind TEXT;
    ALTER TABLE watch_runs ADD COLUMN went_kind TEXT;
",
    // An action's command run in the background (`action_runs.rs`), only the latest of each
    // action in each session: its name and sign, never the command; the process that leads it,
    // with when that started, so that a reused number is never taken for it; and how it ended.
    // A session's row counts the ones that run apart from what its agent left running, which an
    // older Swarmed does not know of and leaves as it is.
    "
    CREATE TABLE action_runs (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        session_id  INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
        name        TEXT NOT NULL,
        icon        TEXT NOT NULL,
        pid         INTEGER,
        pid_started TEXT,
        started_at  INTEGER NOT NULL,
        ended_at    INTEGER,
        code        INTEGER,
        stopped     INTEGER NOT NULL DEFAULT 0
    );
    CREATE UNIQUE INDEX action_runs_one_each ON action_runs(session_id, name);
    ALTER TABLE sessions ADD COLUMN background_actions INTEGER NOT NULL DEFAULT 0;
",
    // A schedule's new task kept whole (`schedules/rows.rs`): its first session's setup and
    // everything else New task starts one with, as JSON, with `start` left NULL so that an
    // older Swarmed reads the row as one it cannot and passes it over. None for a plain new
    // task, which is kept in `start` as before.
    "
    ALTER TABLE schedules ADD COLUMN new_task TEXT;
",
    // What sending a task's pull request news by itself kept (`pull_fixes/state.rs`, JSON):
    // which failed checks, conflict and reviews went, and when, moved by compare-and-set before
    // anything is sent. None for a task it never looked at, and for every task while the
    // setting is off, which an older Swarmed does not know of and leaves as it is.
    "
    ALTER TABLE tasks ADD COLUMN pull_fixes TEXT;
",
    // Where Claude Code keeps what it remembers of a repository (`memories.rs`), as it last
    // said on its `/memory` screen. None until it said, and always for the chats, whose memory
    // is never read; an older Swarmed does not know of it and leaves it as it is.
    "
    ALTER TABLE projects ADD COLUMN memory_folder TEXT;
",
    // The names of a repository's secrets (`secrets.rs`); their values are only in the
    // keychain, so that listing them never reads it. Gone with their repository; an older
    // Swarmed does not know of them and starts its agents without them.
    "
    CREATE TABLE project_secrets (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        project_id  INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        name        TEXT NOT NULL,
        UNIQUE (project_id, name)
    );
",
    // Accounts (`accounts.rs`): a name, the agent it is for and the directory its process is
    // started with, never a credential. A repository's default account, a task's and a
    // session's, by name; NULL in each is the main account, Claude Code's own sign-in, which
    // everything ran on before, so every row made before is right as it is. An older Swarmed
    // does not know of them, and starts an account's session on the main sign-in, where its
    // `--resume` finds no conversation: that costs only that session, in that version.
    "
    CREATE TABLE accounts (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        name       TEXT NOT NULL UNIQUE,
        agent      TEXT NOT NULL,
        dir        TEXT NOT NULL,
        created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
    );
    ALTER TABLE projects ADD COLUMN account TEXT;
    ALTER TABLE tasks ADD COLUMN account TEXT;
    ALTER TABLE sessions ADD COLUMN account TEXT;
",
    // A session a usage limit stopped going on on another account (`switching.rs`):
    // `switch_until`, until when it is to, the reset of that limit in seconds since 1970, set
    // where the refusal is heard and taken by the Swarmed that keeps house, which may be
    // another; and `switched_to`, the session its work went on in, until that one's first turn
    // has ended, which holds its continuation back meanwhile. An older Swarmed does not know
    // of either, and switches nothing.
    "
    ALTER TABLE sessions ADD COLUMN switch_until INTEGER;
    ALTER TABLE sessions ADD COLUMN switched_to INTEGER;
",
    // Issues from a tracker (`issues/source.rs`): where a repository's issues are read from,
    // as JSON, NULL for GitHub, as every repository's were; the Linear or Jira issue a task was
    // started for, its tracker and its key, beside GitHub's number in `issue`; and who is
    // signed in to each tracker, by name, so that listing the sign-ins never reads the keychain,
    // where their tokens are, as `project_secrets` keeps secrets' names. An older Swarmed does
    // not know of them: it lists GitHub's issues, and its tasks' pull requests do not name a
    // tracker's issue.
    "
    ALTER TABLE projects ADD COLUMN issue_source TEXT;
    ALTER TABLE tasks ADD COLUMN issue_tracker TEXT;
    ALTER TABLE tasks ADD COLUMN issue_key TEXT;
    CREATE TABLE tracker_sign_ins (
        id      INTEGER PRIMARY KEY AUTOINCREMENT,
        tracker TEXT NOT NULL UNIQUE,
        who     TEXT
    );
",
    // A repository the user muted (`muting.rs`): none of its notices interrupts them. A column,
    // not a key in the repository's file, which an older Swarmed would name to the user as one
    // it does not know: it reads past the column, and notifies of the repository as before.
    "
    ALTER TABLE projects ADD COLUMN muted INTEGER NOT NULL DEFAULT 0;
",
    // The models Claude Code offers each account, as it listed them (`claude_models.rs`):
    // `account` is its name, '' for the main account; `models` the list as JSON, nothing of
    // the account in it; `version` the Claude Code that gave it, by which a newer one has it
    // read again; `read_at` when, in seconds since 1970. An older Swarmed reads past the table
    // and offers Claude Code's four aliases, as it did.
    "
    CREATE TABLE claude_models (
        id      INTEGER PRIMARY KEY AUTOINCREMENT,
        account TEXT NOT NULL UNIQUE,
        version TEXT,
        models  TEXT NOT NULL,
        read_at INTEGER NOT NULL
    );
",
    // A session's compact window (`compacting.rs`): how full, in tokens, Claude Code lets its
    // context get before it compacts by itself, passed as `--autocompact` at each start. NULL
    // is Claude Code's own `auto`, which every session made before ran on. An older Swarmed
    // reads past the column and starts Claude Code on `auto`.
    "
    ALTER TABLE sessions ADD COLUMN compact_window INTEGER;
",
    // Groups of repositories (`groups.rs`): a group is a row among the projects, marked
    // `is_group`, with no repository of its own, as the chats' home has none; its members are
    // the repositories it names, in order, and go from it when either row goes. A member task,
    // made in a member repository for a group's task, names that task in `group_task`. An older
    // Swarmed reads past both columns and the table: it lists a group as a repository it cannot
    // use, and member tasks as the ordinary tasks they are, which work in it.
    "
    ALTER TABLE projects ADD COLUMN is_group INTEGER NOT NULL DEFAULT 0;
    CREATE TABLE group_members (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        group_id   INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        position   INTEGER NOT NULL,
        UNIQUE (group_id, project_id)
    );
    ALTER TABLE tasks ADD COLUMN group_task INTEGER REFERENCES tasks(id) ON DELETE SET NULL;
",
    // Checkpoints of a group's task's sessions (`checkpoints.rs`): a turn keeps its row in
    // `checkpoints`, its words, time and side, with an empty tree, and the longest a member
    // took; each member's tree is a row here, kept in a store of the group's task's own for
    // that member. A rewind of a group's session keeps one row per member, naming it in
    // `task_id`; a task's own keep NULL there. `checkpoints` is not rebuilt, since an older
    // Swarmed writes to it: it reads past this table and the column, lists a group's session's
    // turns but cannot open them, and refuses to take back or put back its files, which costs
    // only itself.
    "
    CREATE TABLE checkpoint_members (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
        message    INTEGER NOT NULL,
        side       TEXT NOT NULL,
        task_id    INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
        tree       TEXT NOT NULL,
        skipped    TEXT NOT NULL DEFAULT '[]',
        head       TEXT,
        UNIQUE (session_id, message, side, task_id)
    );
    ALTER TABLE rewinds ADD COLUMN task_id INTEGER REFERENCES tasks(id) ON DELETE CASCADE;
",
    // The sites agents may open in a task's browser, and those they may not (`browser/sites.rs`):
    // a host, `*.` before it for its subdomains too, allowed or refused. Both ids NULL is
    // everywhere, `project_id` alone a repository, `task_id` a task, with its repository's id
    // beside it. One row per scope and host: the index takes NULL as a scope of its own. A
    // repository's rows go with it; a removed task, only archived, has its rows deleted by its
    // removal. `created_at` is in seconds since 1970. An older Swarmed reads past the table and
    // never holds a navigation.
    "
    CREATE TABLE browser_sites (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        host       TEXT NOT NULL,
        allowed    INTEGER NOT NULL,
        project_id INTEGER REFERENCES projects(id) ON DELETE CASCADE,
        task_id    INTEGER REFERENCES tasks(id) ON DELETE CASCADE,
        created_at INTEGER NOT NULL
    );
    CREATE UNIQUE INDEX browser_sites_one_each
        ON browser_sites(host, COALESCE(project_id, 0), COALESCE(task_id, 0));
",
    // Pairing a browser on another device with this Swarmed, for remote access (`pairing.rs`):
    // the codes made and not yet redeemed, and the devices that redeemed one. Here and not in
    // memory, since the command line makes a code and the app's server redeems it. Only a
    // SHA-256 of each code and token is kept, never the code or token itself. `tries` counts
    // the wrong codes tried while a code lived; times are in seconds since 1970. An older
    // Swarmed reads past both tables: it neither pairs nor serves.
    "
    CREATE TABLE pairing_codes (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        code_hash  TEXT NOT NULL UNIQUE,
        expires_at INTEGER NOT NULL,
        tries      INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE paired_devices (
        id           INTEGER PRIMARY KEY AUTOINCREMENT,
        name         TEXT NOT NULL,
        token_hash   TEXT NOT NULL UNIQUE,
        paired_at    INTEGER NOT NULL,
        last_seen_at INTEGER
    );
",
    // The phone apps paired with this Swarmed (`phone_app.rs`). A table of their own, and not a
    // kind of `paired_devices`: an older Swarmed on the same data takes every row there for a
    // browser. It reads past this one. Ids are drawn from `paired_devices`' sequence, never this
    // table's own, so that an id names one device whichever table it is in. `phone_key` is the
    // phone's public key and `host_key_hash` the SHA-256 of the host key it was paired under,
    // both in hex: a row counts only while that host key is the one there. Times are in seconds
    // since 1970. `phone_apps_revoked` holds the keys the user revoked, and nothing else of them,
    // so that such a phone can be told: every key in neither table is refused before it connects.
    "
    CREATE TABLE phone_apps (
        id            INTEGER PRIMARY KEY AUTOINCREMENT,
        name          TEXT NOT NULL,
        phone_key     TEXT NOT NULL,
        host_key_hash TEXT NOT NULL,
        paired_at     INTEGER NOT NULL,
        last_seen_at  INTEGER,
        UNIQUE (host_key_hash, phone_key)
    );
    CREATE TABLE phone_apps_revoked (
        phone_key     TEXT NOT NULL,
        host_key_hash TEXT NOT NULL,
        PRIMARY KEY (phone_key, host_key_hash)
    );
",
    // The pairings of a phone app under way or just over (`phone_pairing.rs`), at most one of them
    // open. Here and not in memory, since the command that shows a code and the Swarmed that
    // answers phones are two processes. A table of its own, which an older Swarmed on the same data
    // reads past. `code_key` is the public half of the code's one-time key, whose secret half is
    // never kept; `host_key_hash` is as in `phone_apps`, and a row counts only under that host key.
    // `way_in` is how the way in for phones stands, in JSON, as the Swarmed that keeps house last
    // said; none before it did. `phone_name` and `phone_key` are of the phone that used the code up,
    // `number` what both sides show. `ended` is how it ended, none while it is open or when only a
    // time ran out. The times are in seconds since 1970: it is open until `lease_until`, which each
    // look moves on, or `time_until`, the end of the code's or the yes's own time, whichever comes
    // first. `time_until` is none until a relay has answered. It is known until `known_until`, and
    // the row goes after that.
    "
    CREATE TABLE phone_pairings (
        id            INTEGER PRIMARY KEY AUTOINCREMENT,
        code_key      TEXT NOT NULL,
        host_key_hash TEXT NOT NULL,
        host_name     TEXT NOT NULL,
        way_in        TEXT,
        phone_name    TEXT,
        phone_key     TEXT,
        number        TEXT,
        ended         TEXT,
        lease_until   INTEGER NOT NULL,
        time_until    INTEGER,
        known_until   INTEGER NOT NULL
    );
",
    // The architect's session that was asked, in the user's place, what a session waits for
    // (`deciding.rs`). NULL where the user alone was.
    "ALTER TABLE sessions ADD COLUMN waits_on INTEGER;",
    // Which way a phone app is connected, `direct` or `relay`, and until when that counts, in
    // seconds since 1970 (`phone_app.rs`). Here and not in memory, since the command line lists the
    // devices in a process of its own. Until when, since a host that crashes cannot take it back.
    // Both NULL while the phone is not connected. A word this Swarmed does not know, or a time that
    // has passed or is too far ahead, reads as not connected. An older Swarmed reads past both.
    "
    ALTER TABLE phone_apps ADD COLUMN connected_way TEXT;
    ALTER TABLE phone_apps ADD COLUMN connected_until INTEGER;
",
    // What a phone app said of itself as it last connected (`phone_app.rs`): its version, empty if it
    // named none, and the protocol numbers it speaks, a list in JSON with the newest first. Both NULL
    // until it was heard, and a list that cannot be read counts as never heard. What follows from the
    // numbers is not here, since that changes with this Swarmed's own. An older Swarmed reads past
    // both.
    "
    ALTER TABLE phone_apps ADD COLUMN app_version TEXT;
    ALTER TABLE phone_apps ADD COLUMN app_speaks TEXT;
",
    // When each agent's program is next looked at for a newer version, and its models are next read,
    // and how the last time went (`agent_upkeep.rs`). `kind` is `update` or `models`. `due_at` is in
    // seconds since 1970, `tries` how often it failed in a row, `result` how it stands, in JSON,
    // which counts as none where it cannot be read. `mark` is, for `models`, which files the agent
    // ran on as they were read. A row is made the first time. An older Swarmed reads past the table
    // and keeps no agent up to date.
    "
    CREATE TABLE agent_upkeep (
        id     INTEGER PRIMARY KEY AUTOINCREMENT,
        agent  TEXT NOT NULL,
        kind   TEXT NOT NULL,
        due_at INTEGER NOT NULL,
        tries  INTEGER NOT NULL DEFAULT 0,
        result TEXT,
        mark   TEXT,
        UNIQUE (agent, kind)
    );
",
    // When each session's status itself last changed, in seconds since 1970, which its unread flag
    // does not move as it moves `status_since` (`session_times.rs`). NULL until the status changes
    // next, and then `status_since` stands for it. An older Swarmed writes a status without it, so
    // it can be behind.
    "ALTER TABLE sessions ADD COLUMN status_changed_at INTEGER;",
    // Where and how a phone app gets its pushes, as it registered for them, and what it was last
    // told (`phone_push.rs`). `push_address`, `push_key` and `push_secret` are all three there or
    // none is: with them and the host's signing key, which is not in here, anybody could show notices
    // on that phone. The latter two are in base64url.
    // `push_off` is the kinds that are off on that phone, a list in JSON, and `push_signer` the
    // SHA-256 of the public half of the signing key that the address belongs to, in hex. `push_lost`
    // says that the push service does not take the address any more. `push_told` is what waited as
    // the phone was last told, in JSON, and counts as nothing where it cannot be read. `push_number`
    // is the last number given to a push. An older Swarmed reads past all of them, and sends none.
    "
    ALTER TABLE phone_apps ADD COLUMN push_address TEXT;
    ALTER TABLE phone_apps ADD COLUMN push_key TEXT;
    ALTER TABLE phone_apps ADD COLUMN push_secret TEXT;
    ALTER TABLE phone_apps ADD COLUMN push_off TEXT;
    ALTER TABLE phone_apps ADD COLUMN push_signer TEXT;
    ALTER TABLE phone_apps ADD COLUMN push_lost INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE phone_apps ADD COLUMN push_told TEXT;
    ALTER TABLE phone_apps ADD COLUMN push_number INTEGER;
",
    // What it takes to tell a phone that the user revoked so, while its app is closed or locked
    // (`phone_push/last.rs`): moved here from its row in `phone_apps` as that is deleted. `push_address`,
    // `push_key`, `push_secret`, `push_signer` and `app_speaks` are as they were there. `device_id` is
    // the id that the phone had, so that a phone which was paired anew and revoked again is another one.
    // `push_until` is until when this counts, in seconds since 1970. All are NULL again as soon as the
    // phone was told or cannot be, and from the start where nothing is to be sent. Then the row is what
    // it always was, a key. An older Swarmed reads past them, and leaves them NULL as it revokes.
    "
    ALTER TABLE phone_apps_revoked ADD COLUMN device_id INTEGER;
    ALTER TABLE phone_apps_revoked ADD COLUMN push_address TEXT;
    ALTER TABLE phone_apps_revoked ADD COLUMN push_key TEXT;
    ALTER TABLE phone_apps_revoked ADD COLUMN push_secret TEXT;
    ALTER TABLE phone_apps_revoked ADD COLUMN push_signer TEXT;
    ALTER TABLE phone_apps_revoked ADD COLUMN app_speaks TEXT;
    ALTER TABLE phone_apps_revoked ADD COLUMN push_until INTEGER;
",
];

/// Stands in [`MIGRATIONS`] for the one change SQL in a transaction cannot make: every
/// table's `INTEGER PRIMARY KEY` becomes `INTEGER PRIMARY KEY AUTOINCREMENT`
/// ([`rebuild_with_autoincrement`]).
const AUTOINCREMENT_IDS: &str = "-- every table's id becomes AUTOINCREMENT";

const PROJECT_SELECT: &str = "SELECT id, name, repo_path, pinned, muted, is_group FROM projects";

/// The order the sidebar lists repositories in: the pinned ones first, then as the user put
/// them.
pub(crate) const PROJECT_ORDER: &str = "pinned DESC, position, name";

/// The order the sidebar lists a repository's tasks in: the pinned ones first, then as the
/// user put them.
pub(crate) const TASK_ORDER: &str = "pinned DESC, position, created_at, id";

const TASK_SELECT: &str = "SELECT id, project_id, name, branch, base_ref, worktree_path, slot, \
                           setup_status, archived_at IS NOT NULL, environment, setup_reason, \
                           pinned, done_at, done_why, issue, highlight, fetched_head, account, \
                           issue_tracker, issue_key, group_task \
                           FROM tasks";

#[derive(Debug)]
pub(crate) struct Store {
    pub(crate) conn: Connection,
    /// The events this process stored, for telling them from those another process stored.
    /// Only ever borrowed for one short step: the store is behind a lock already.
    pub(crate) written: RefCell<Written>,
}

impl Store {
    pub(crate) fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        migrate(&mut conn)?;
        let written = RefCell::new(Written::from_now(&conn)?);
        Ok(Self { conn, written })
    }

    pub(crate) fn project_insert(&self, name: &str, repo_path: &Path) -> Result<Project> {
        project_row_insert(&self.conn, name, repo_path, false)
    }

    /// Writes a group down with its member repositories, by id and in order, all or nothing:
    /// its row at the end of the list, as [`Store::project_insert`] puts a repository's.
    pub(crate) fn group_insert(
        &self,
        name: &str,
        folder: &Path,
        members: &[i64],
    ) -> Result<Project> {
        let held = self.conn.unchecked_transaction()?;
        let group = project_row_insert(&held, name, folder, true)?;
        for (position, member) in (1_i64..).zip(members) {
            held.execute(
                "INSERT INTO group_members (group_id, project_id, position) VALUES (?1, ?2, ?3)",
                params![group.id, member, position],
            )?;
        }
        held.commit()?;
        Ok(group)
    }

    /// The repositories group `group` names, in its order.
    pub(crate) fn group_members(&self, group: i64) -> Result<Vec<Project>> {
        let sql = format!(
            "{PROJECT_SELECT} \
             WHERE id IN (SELECT project_id FROM group_members WHERE group_id = ?1) \
             ORDER BY (SELECT position FROM group_members \
                       WHERE group_id = ?1 AND project_id = projects.id)"
        );
        let mut statement = self.conn.prepare(&sql)?;
        let rows = statement.query_map(params![group], project_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The names of every group's repositories, each in its group's order, by the group's id.
    pub(crate) fn group_members_all(&self) -> Result<HashMap<i64, Vec<String>>> {
        let sql = "SELECT m.group_id, p.name FROM group_members AS m \
                   JOIN projects AS p ON p.id = m.project_id ORDER BY m.group_id, m.position";
        let mut statement = self.conn.prepare(sql)?;
        let rows = statement.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get(1)?)))?;
        let mut members: HashMap<i64, Vec<String>> = HashMap::new();
        for row in rows {
            let (group, name) = row?;
            members.entry(group).or_default().push(name);
        }
        Ok(members)
    }

    /// The groups that name repository `project`, in the sidebar's order.
    pub(crate) fn groups_of(&self, project: i64) -> Result<Vec<Project>> {
        let sql = format!(
            "{PROJECT_SELECT} \
             WHERE id IN (SELECT group_id FROM group_members WHERE project_id = ?1) \
             ORDER BY {PROJECT_ORDER}"
        );
        let mut statement = self.conn.prepare(&sql)?;
        let rows = statement.query_map(params![project], project_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Deletes a project with its tasks, their sessions and those sessions' events.
    pub(crate) fn project_delete(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM projects WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub(crate) fn project_by_name(&self, name: &str) -> Result<Option<Project>> {
        let sql = format!("{PROJECT_SELECT} WHERE name = ?1");
        Ok(self
            .conn
            .query_row(&sql, params![name], project_from_row)
            .optional()?)
    }

    pub(crate) fn project_by_id(&self, id: i64) -> Result<Option<Project>> {
        let sql = format!("{PROJECT_SELECT} WHERE id = ?1");
        Ok(self
            .conn
            .query_row(&sql, params![id], project_from_row)
            .optional()?)
    }

    /// The name the project's default environment was last given, whether or not the project
    /// still has an environment of that name.
    pub(crate) fn project_default_environment(&self, id: i64) -> Result<Option<String>> {
        let sql = "SELECT default_environment FROM projects WHERE id = ?1";
        let found: Option<Option<String>> = self
            .conn
            .query_row(sql, params![id], |row| row.get(0))
            .optional()?;
        Ok(found.flatten())
    }

    pub(crate) fn project_set_default_environment(
        &self,
        id: i64,
        name: Option<&str>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE projects SET default_environment = ?2 WHERE id = ?1",
            params![id, name],
        )?;
        Ok(())
    }

    /// Writes whether project `id` is muted (`muting.rs`).
    pub(crate) fn project_set_muted(&self, id: i64, muted: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE projects SET muted = ?2 WHERE id = ?1",
            params![id, muted],
        )?;
        Ok(())
    }

    pub(crate) fn projects(&self) -> Result<Vec<Project>> {
        let mut stmt = self
            .conn
            .prepare(&format!("{PROJECT_SELECT} ORDER BY {PROJECT_ORDER}"))?;
        let rows = stmt.query_map([], project_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn task_insert(&self, new: &NewTask<'_>) -> Result<Task> {
        self.conn.execute(
            // At the end of its repository's tasks.
            "INSERT INTO tasks (project_id, name, branch, base_ref, worktree_path, slot, environment,
                                branch_made, issue, fetched_head, account, issue_tracker, issue_key,
                                group_task, position)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14,
                     (SELECT COALESCE(MAX(position), 0) + 1 FROM tasks WHERE project_id = ?1))",
            params![
                new.project_id,
                new.name,
                new.branch,
                new.base_ref,
                new.worktree_path.to_string_lossy(),
                new.slot,
                new.environment,
                new.branch_made,
                new.issue.and_then(|number| i64::try_from(number).ok()),
                new.fetched_head,
                new.account,
                new.tracker_issue.map(|issue| issue.tracker.name()),
                new.tracker_issue.map(|issue| issue.key.as_str()),
                new.group_task
            ],
        )?;
        Ok(Task {
            id: self.conn.last_insert_rowid(),
            project_id: new.project_id,
            name: new.name.to_string(),
            branch: new.branch.to_string(),
            base_ref: new.base_ref.to_string(),
            worktree_path: new.worktree_path.to_path_buf(),
            slot: new.slot,
            setup: SetupStatus::Pending,
            setup_reason: None,
            archived: false,
            environment: new.environment.map(String::from),
            pinned: false,
            done_at: None,
            done_why: None,
            issue: new.issue,
            tracker_issue: new.tracker_issue.cloned(),
            highlight: None,
            fetched_head: new.fetched_head.map(String::from),
            account: new.account.map(String::from),
            group_task: new.group_task,
        })
    }

    pub(crate) fn task_by_id(&self, task_id: i64) -> Result<Option<Task>> {
        let sql = format!("{TASK_SELECT} WHERE id = ?1");
        Ok(self
            .conn
            .query_row(&sql, params![task_id], task_from_row)
            .optional()?)
    }

    /// The active task with this name, if any.
    pub(crate) fn task_by_name(&self, project_id: i64, name: &str) -> Result<Option<Task>> {
        let sql =
            format!("{TASK_SELECT} WHERE project_id = ?1 AND name = ?2 AND archived_at IS NULL");
        Ok(self
            .conn
            .query_row(&sql, params![project_id, name], task_from_row)
            .optional()?)
    }

    /// Remembers that a task's worktree was seen on `branch`. Once is enough.
    pub(crate) fn task_branch_seen(&self, task: i64, branch: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO task_branches (task_id, name) VALUES (?1, ?2)",
            params![task, branch],
        )?;
        Ok(())
    }

    /// The branches a task's worktree was seen on, in the order they were first seen.
    pub(crate) fn task_branches(&self, task: i64) -> Result<Vec<String>> {
        let sql = "SELECT name FROM task_branches WHERE task_id = ?1 ORDER BY id";
        let mut statement = self.conn.prepare(sql)?;
        let rows = statement.query_map(params![task], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The branches every task's worktree was seen on, by task id, each in the order they
    /// were first seen: [`Store::task_branches`] for all tasks in one read.
    pub(crate) fn task_branches_all(&self) -> Result<HashMap<i64, Vec<String>>> {
        let sql = "SELECT task_id, name FROM task_branches ORDER BY id";
        let mut statement = self.conn.prepare(sql)?;
        let rows = statement.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get(1)?)))?;
        let mut branches: HashMap<i64, Vec<String>> = HashMap::new();
        for row in rows {
            let (task, name) = row?;
            branches.entry(task).or_default().push(name);
        }
        Ok(branches)
    }

    pub(crate) fn tasks(&self, project_id: i64, include_archived: bool) -> Result<Vec<Task>> {
        let filter = if include_archived {
            ""
        } else {
            "AND archived_at IS NULL"
        };
        let mut stmt = self.conn.prepare(&format!(
            "{TASK_SELECT} WHERE project_id = ?1 {filter} \
             ORDER BY archived_at IS NOT NULL, {TASK_ORDER}"
        ))?;
        let rows = stmt.query_map(params![project_id], task_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The lowest slot, starting at 1, that no active task of the project uses.
    pub(crate) fn free_slot(&self, project_id: i64) -> Result<u32> {
        let mut stmt = self.conn.prepare(
            "SELECT slot FROM tasks WHERE project_id = ?1 AND archived_at IS NULL ORDER BY slot",
        )?;
        let used = stmt
            .query_map(params![project_id], |row| row.get::<_, u32>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let taken = used
            .iter()
            .zip(1..)
            .take_while(|(slot, expected)| *slot == expected);
        Ok(taken.last().map_or(1, |(_, expected)| expected + 1))
    }

    /// Writes a group's task down with its member tasks, all or none: each in the free slot of
    /// its project, as [`Store::free_slot`] finds it, and each member naming the group's task.
    /// Returns the group's task, then its members' in the order given.
    pub(crate) fn group_task_insert(
        &self,
        mut own: NewTask<'_>,
        members: Vec<NewTask<'_>>,
    ) -> Result<(Task, Vec<Task>)> {
        let held = self.conn.unchecked_transaction()?;
        own.slot = self.free_slot(own.project_id)?;
        let group_task = self.task_insert(&own)?;
        let mut made = Vec::with_capacity(members.len());
        for mut member in members {
            member.slot = self.free_slot(member.project_id)?;
            member.group_task = Some(group_task.id);
            made.push(self.task_insert(&member)?);
        }
        held.commit()?;
        Ok((group_task, made))
    }

    /// The member tasks made for group task `group_task`, archived ones included, in the
    /// group's order of its repositories.
    pub(crate) fn tasks_of_group(&self, group_task: i64) -> Result<Vec<Task>> {
        let sql = format!(
            "{TASK_SELECT} WHERE group_task = ?1 \
             ORDER BY (SELECT m.position FROM group_members AS m JOIN tasks AS g \
                       ON g.id = ?1 AND m.group_id = g.project_id \
                       WHERE m.project_id = tasks.project_id), id"
        );
        let mut statement = self.conn.prepare(&sql)?;
        let rows = statement.query_map(params![group_task], task_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn tasks_all(&self) -> Result<Vec<Task>> {
        let sql = format!("{TASK_SELECT} ORDER BY archived_at IS NOT NULL, {TASK_ORDER}");
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], task_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The tasks that are not removed, by id.
    pub(crate) fn task_ids(&self) -> Result<Vec<i64>> {
        let sql = "SELECT id FROM tasks WHERE archived_at IS NULL";
        let mut statement = self.conn.prepare(sql)?;
        let rows = statement.query_map([], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn task_set_setup(&self, task_id: i64, status: SetupStatus) -> Result<()> {
        self.task_set_setup_said(task_id, status, None)
    }

    /// Notes how the task's setup came out, and why, in words, if it did not finish well.
    pub(crate) fn task_set_setup_said(
        &self,
        task_id: i64,
        status: SetupStatus,
        reason: Option<&str>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE tasks SET setup_status = ?2, setup_reason = ?3 WHERE id = ?1",
            params![task_id, status.as_str(), reason],
        )?;
        Ok(())
    }

    /// Whether the task's branch was made for it, rather than checked out as it was; `None`
    /// for a task made before that was kept.
    pub(crate) fn task_branch_made(&self, task_id: i64) -> Result<Option<bool>> {
        let made = self.conn.query_row(
            "SELECT branch_made FROM tasks WHERE id = ?1",
            params![task_id],
            |row| row.get(0),
        )?;
        Ok(made)
    }

    /// The branches of the project's removed tasks, the latest removed first.
    pub(crate) fn removed_branches(&self, project_id: i64) -> Result<Vec<RemovedBranch>> {
        let mut stmt = self.conn.prepare(
            "SELECT name, branch, base_ref, branch_made, CAST(strftime('%s', archived_at) AS INTEGER),
                    fetched_head
             FROM tasks WHERE project_id = ?1 AND archived_at IS NOT NULL
             ORDER BY archived_at DESC, id DESC",
        )?;
        let rows = stmt.query_map(params![project_id], |row| {
            Ok(RemovedBranch {
                task: row.get(0)?,
                branch: row.get(1)?,
                base_ref: row.get(2)?,
                made: row.get(3)?,
                removed_at: row
                    .get::<_, Option<i64>>(4)?
                    .and_then(|seconds| u64::try_from(seconds).ok()),
                fetched_head: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn task_archive(&self, task_id: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE tasks SET archived_at = CURRENT_TIMESTAMP WHERE id = ?1",
            params![task_id],
        )?;
        Ok(())
    }
}

/// Writes a project's row down at the end of the list: a repository's, the chats' home's, or
/// with `group` a group's.
fn project_row_insert(
    conn: &Connection,
    name: &str,
    repo_path: &Path,
    group: bool,
) -> Result<Project> {
    conn.execute(
        "INSERT INTO projects (name, repo_path, is_group, position)
         VALUES (?1, ?2, ?3, (SELECT COALESCE(MAX(position), 0) + 1 FROM projects))",
        params![name, repo_path.to_string_lossy(), group],
    )?;
    Ok(Project {
        id: conn.last_insert_rowid(),
        name: name.to_string(),
        repo_path: repo_path.to_path_buf(),
        chats: name == CHATS,
        group,
        pinned: false,
        muted: false,
    })
}

fn project_from_row(row: &Row<'_>) -> rusqlite::Result<Project> {
    let name: String = row.get(1)?;
    Ok(Project {
        id: row.get(0)?,
        chats: name == CHATS,
        name,
        repo_path: PathBuf::from(row.get::<_, String>(2)?),
        pinned: row.get(3)?,
        muted: row.get(4)?,
        group: row.get(5)?,
    })
}

fn task_from_row(row: &Row<'_>) -> rusqlite::Result<Task> {
    Ok(Task {
        id: row.get(0)?,
        project_id: row.get(1)?,
        name: row.get(2)?,
        branch: row.get(3)?,
        base_ref: row.get(4)?,
        worktree_path: PathBuf::from(row.get::<_, String>(5)?),
        slot: row.get(6)?,
        setup: SetupStatus::parse(&row.get::<_, String>(7)?),
        archived: row.get(8)?,
        environment: row.get(9)?,
        setup_reason: row.get(10)?,
        pinned: row.get(11)?,
        done_at: row.get(12)?,
        done_why: row
            .get::<_, Option<String>>(13)?
            .as_deref()
            .map(DoneWhy::parse),
        issue: row
            .get::<_, Option<i64>>(14)?
            .and_then(|number| u64::try_from(number).ok()),
        highlight: row
            .get::<_, Option<String>>(15)?
            .as_deref()
            .and_then(MarkColour::parse),
        fetched_head: row.get(16)?,
        account: row.get(17)?,
        tracker_issue: tracker_issue_of(row.get(18)?, row.get(19)?),
        group_task: row.get(20)?,
    })
}

/// The tracker's issue a task's row records, from its `issue_tracker` and `issue_key`; none
/// for a row without them, or with a tracker this Swarmed does not know.
fn tracker_issue_of(tracker: Option<String>, key: Option<String>) -> Option<TrackerIssue> {
    let tracker = Tracker::parse(&tracker?)?;
    Some(TrackerIssue { tracker, key: key? })
}

/// Applies the migrations that have not run yet. `user_version` counts applied migrations.
fn migrate(conn: &mut Connection) -> Result<()> {
    let applied: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    for (version, sql) in (1_i64..).zip(MIGRATIONS) {
        if version <= applied {
            continue;
        }
        if *sql == AUTOINCREMENT_IDS {
            rebuild_with_autoincrement(conn, version)?;
            continue;
        }
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
    }
    Ok(())
}

/// Makes every table's `INTEGER PRIMARY KEY` an `INTEGER PRIMARY KEY AUTOINCREMENT`, which
/// SQLite only takes when a table is created: each table is made again with it, under another
/// name, its rows are copied over, the old one is dropped, the new one takes its name, and its
/// indexes are made again. Copied with their ids, the rows set where AUTOINCREMENT goes on from.
///
/// Foreign keys are off meanwhile, as SQLite's own procedure for remaking a table has it:
/// dropping a table deletes its rows first, and with the keys on, every row that refers to
/// them as well. They can only be switched outside a transaction, so this one step runs apart
/// from the others, and checks the keys before it commits. `version` is the step's number.
fn rebuild_with_autoincrement(conn: &mut Connection, version: i64) -> Result<()> {
    conn.pragma_update(None, "foreign_keys", "OFF")?;
    let rebuilt = remake_tables(conn, version);
    conn.pragma_update(None, "foreign_keys", "ON")?;
    rebuilt
}

fn remake_tables(conn: &mut Connection, version: i64) -> Result<()> {
    let tx = conn.transaction()?;
    let tables = schema(
        &tx,
        "SELECT name, sql FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' \
         AND sql LIKE '%INTEGER PRIMARY KEY%' AND sql NOT LIKE '%AUTOINCREMENT%'",
        &[],
    )?;
    for (table, sql) in &tables {
        remake(&tx, table, sql)?;
    }
    let broken: i64 = tx.query_row(
        "SELECT COUNT(*) FROM pragma_foreign_key_check()",
        [],
        |row| row.get(0),
    )?;
    if broken > 0 {
        // Dropped without a commit: nothing of it stays.
        return Err(Error::Migration(format!(
            "{broken} rows refer to rows that are not there"
        )));
    }
    tx.pragma_update(None, "user_version", version)?;
    tx.commit()?;
    Ok(())
}

/// Remakes `table`, created by `sql`, with an AUTOINCREMENT id, as [`remake_tables`] says.
fn remake(tx: &Transaction<'_>, table: &str, sql: &str) -> Result<()> {
    let indexes = schema(
        tx,
        "SELECT name, sql FROM sqlite_schema WHERE type IN ('index', 'trigger') \
         AND tbl_name = ?1 AND sql IS NOT NULL",
        &[&table],
    )?;
    let new = format!("{table}_autoincrement");
    let created = sql
        .replacen(
            &format!("CREATE TABLE {table} "),
            &format!("CREATE TABLE {new} "),
            1,
        )
        .replacen(
            "INTEGER PRIMARY KEY",
            "INTEGER PRIMARY KEY AUTOINCREMENT",
            1,
        );
    if !created.starts_with(&format!("CREATE TABLE {new} ")) {
        return Err(Error::Migration(format!(
            "{table} is not created as expected"
        )));
    }
    tx.execute_batch(&format!(
        "{created};
         INSERT INTO {new} SELECT * FROM {table};
         DROP TABLE {table};
         ALTER TABLE {new} RENAME TO {table};"
    ))?;
    for (_, index) in &indexes {
        tx.execute_batch(index)?;
    }
    Ok(())
}

/// The names and SQL of the schema's entries `query` selects.
fn schema(
    tx: &Transaction<'_>,
    query: &str,
    parameters: &[&dyn ToSql],
) -> Result<Vec<(String, String)>> {
    let mut statement = tx.prepare(query)?;
    let rows = statement.query_map(parameters, |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tables that have an integer id, with whether it is AUTOINCREMENT.
    fn ids(conn: &Connection) -> Vec<(String, bool)> {
        let mut statement = conn
            .prepare(
                "SELECT name, sql LIKE '%AUTOINCREMENT%' FROM sqlite_schema \
                 WHERE type = 'table' AND sql LIKE '%INTEGER PRIMARY KEY%' ORDER BY name",
            )
            .expect("reads the schema");
        let rows = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .expect("reads the schema");
        rows.collect::<rusqlite::Result<_>>()
            .expect("reads the schema")
    }

    fn count(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |row| row.get(0)).expect("counts")
    }

    #[test]
    fn every_integer_id_is_autoincrement_in_a_new_store() {
        let mut conn = Connection::open_in_memory().expect("opens");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("sets");
        migrate(&mut conn).expect("migrates");
        let tables = ids(&conn);
        // A table added later is held to it too.
        assert!(tables.len() >= 5, "{tables:?}");
        assert!(
            tables.iter().all(|(_, autoincrement)| *autoincrement),
            "{tables:?}"
        );
        assert_eq!(count(&conn, "PRAGMA foreign_keys"), 1);
    }

    #[test]
    fn the_tasks_that_are_listed_by_id_are_those_that_are_not_removed() {
        let dir = tempfile::tempdir().expect("temp dir");
        let store = Store::open(&dir.path().join("swarmed.db")).expect("opens");
        store
            .conn
            .execute_batch(
                "INSERT INTO projects (id, name, repo_path) VALUES (1, 'demo', '/r');
                 INSERT INTO tasks (id, project_id, name, branch, base_ref, worktree_path, slot)
                     VALUES (3, 1, 'one', 'b1', 'main', '/w1', 1),
                            (4, 1, 'two', 'b2', 'main', '/w2', 2);",
            )
            .expect("test setup");
        assert_eq!(store.task_ids().expect("reads"), [3, 4]);
        store.task_archive(3).expect("archives");
        assert_eq!(store.task_ids().expect("reads"), [4]);
    }

    /// The ids of a table's rows in the order its positions give, `WHERE` `filter`.
    fn in_order(conn: &Connection, table: &str, filter: &str) -> Vec<i64> {
        let sql = format!("SELECT id FROM {table} WHERE {filter} ORDER BY position");
        let mut statement = conn.prepare(&sql).expect("reads");
        let rows = statement.query_map([], |row| row.get(0)).expect("reads");
        rows.collect::<rusqlite::Result<_>>().expect("reads")
    }

    #[test]
    fn a_store_made_before_positions_keeps_the_order_it_listed_things_in() {
        let mut conn = Connection::open_in_memory().expect("opens");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("sets");
        // Every step before the one that adds the positions.
        let adds = |sql: &&str| sql.contains("ADD COLUMN position");
        let before = MIGRATIONS.iter().position(adds).expect("there");
        let plain = MIGRATIONS[..before]
            .iter()
            .filter(|sql| **sql != AUTOINCREMENT_IDS);
        for sql in plain {
            conn.execute_batch(sql).expect("migrates");
        }
        let version = i64::try_from(before).expect("a few migrations");
        conn.pragma_update(None, "user_version", version)
            .expect("sets");
        conn.execute_batch(
            "INSERT INTO projects (id, name, repo_path) VALUES (1, 'zeta', '/z'), (2, 'alpha', '/a');
             INSERT INTO tasks (id, project_id, name, branch, base_ref, worktree_path, slot,
                                created_at)
                 VALUES (3, 1, 'late', 'b1', 'main', '/w1', 1, '2026-02-01'),
                        (4, 1, 'early', 'b2', 'main', '/w2', 2, '2026-01-01'),
                        (5, 2, 'other', 'b3', 'main', '/w3', 1, '2026-03-01');
             INSERT INTO sessions (id, task_id, supervision) VALUES (9, 4, 'ask'), (7, 4, 'ask'),
                                                                    (8, 3, 'ask');
             INSERT INTO cloud_tasks (id, project_id, provider, remote_id, url, prompt, branch,
                                      status)
                 VALUES (10, 1, 'codex', 'r1', 'u', 'p', 'b', 'done'),
                        (11, 1, 'codex', 'r2', 'u', 'p', 'b', 'done');",
        )
        .expect("test setup");

        migrate(&mut conn).expect("migrates");
        // Repositories by name, tasks and sessions oldest first, cloud tasks newest first.
        assert_eq!(in_order(&conn, "projects", "1"), [2, 1]);
        assert_eq!(in_order(&conn, "tasks", "project_id = 1"), [4, 3]);
        assert_eq!(in_order(&conn, "sessions", "task_id = 4"), [7, 9]);
        assert_eq!(in_order(&conn, "cloud_tasks", "project_id = 1"), [11, 10]);
    }

    #[test]
    fn a_store_made_before_knows_who_started_a_session_by_its_first_message() {
        let mut conn = Connection::open_in_memory().expect("opens");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("sets");
        // Every step before the one that adds the column.
        let adds = |sql: &&str| sql.contains("ADD COLUMN started_by");
        let before = MIGRATIONS.iter().position(adds).expect("there");
        let plain = MIGRATIONS[..before]
            .iter()
            .filter(|sql| **sql != AUTOINCREMENT_IDS);
        for sql in plain {
            conn.execute_batch(sql).expect("migrates");
        }
        let version = i64::try_from(before).expect("a few migrations");
        conn.pragma_update(None, "user_version", version)
            .expect("sets");
        // Session 5 started 6 with `start_task`, 7 the same way with its prompt still waiting
        // for the setup, and 8 with `spawn_session`. The user set 9 to work for 5; 10 was
        // started by 5 and moved to work for 6; 11's first message was the user's; 12 has an
        // event that is no JSON, which must not stop the step; 13 is the user's fork of 6,
        // with a copy of its first message, set to work for 5.
        conn.execute_batch(
            r#"INSERT INTO projects (id, name, repo_path) VALUES (1, 'demo', '/repo');
             INSERT INTO tasks (id, project_id, name, branch, base_ref, worktree_path, slot)
                 VALUES (3, 1, 'one', 'b', 'main', '/w', 1);
             INSERT INTO sessions (id, task_id, supervision, spawned_by, spawned, setup_prompt)
                 VALUES (5, 3, 'ask', NULL, 0, NULL), (6, 3, 'ask', 5, 0, NULL),
                        (7, 3, 'ask', 5, 0, 'Message from session 5 ("Plan"), another agent session of the same user:

Build it.

(Session 5 started this task for that work, which is yours.)'),
                        (8, 3, 'ask', 5, 1, NULL), (9, 3, 'ask', 5, 0, NULL),
                        (10, 3, 'ask', 6, 0, NULL), (11, 3, 'ask', 5, 0, NULL),
                        (12, 3, 'ask', 5, 0, NULL), (13, 3, 'ask', 5, 0, NULL);
             INSERT INTO session_events (session_id, event) VALUES
                 (6, '{"type":"user_message","text":"Message from session 5 (\"Plan\"), another agent session of the same user:\n\nBuild it.\n\n(Session 5 started this task for that work, which is yours.)"}'),
                 (8, '{"type":"user_message","text":"A part.\n\n(You were started by session 5, another agent session of the same user, working in this same worktree.)"}'),
                 (9, '{"type":"user_message","text":"Do it yourself."}'),
                 (10, '{"type":"user_message","text":"Message from session 5 (\"Plan\"), another agent session of the same user:\n\nBuild it.\n\n(Session 5 started this task for that work, which is yours.)"}'),
                 (11, '{"type":"agent_started"}'),
                 (11, '{"type":"user_message","text":"Hello."}'),
                 (11, '{"type":"user_message","text":"Message from session 5 (\"Plan\"), another agent session of the same user:\n\n(Session 5 started this task for that work)"}'),
                 (12, 'not json'),
                 (13, '{"type":"user_message","text":"Message from session 5 (\"Plan\"), another agent session of the same user:\n\nBuild it.\n\n(Session 5 started this task for that work, which is yours.)"}'),
                 (13, '{"type":"forked","from":6}');"#,
        )
        .expect("test setup");

        migrate(&mut conn).expect("migrates");
        let mut statement = conn
            .prepare("SELECT id FROM sessions WHERE started_by = 5 ORDER BY id")
            .expect("reads");
        let rows = statement.query_map([], |row| row.get(0)).expect("reads");
        let started: Vec<i64> = rows.collect::<rusqlite::Result<_>>().expect("reads");
        assert_eq!(started, [6, 7, 8]);
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM sessions WHERE started_by IS NOT NULL"
            ),
            3
        );
    }

    #[test]
    fn a_store_made_before_takes_each_session_to_stand_so_since_its_latest_event() {
        let mut conn = Connection::open_in_memory().expect("opens");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("sets");
        // Every step before the one that adds the column.
        let adds = |sql: &&str| sql.contains("ADD COLUMN status_since");
        let before = MIGRATIONS.iter().position(adds).expect("there");
        let plain = MIGRATIONS[..before]
            .iter()
            .filter(|sql| **sql != AUTOINCREMENT_IDS);
        for sql in plain {
            conn.execute_batch(sql).expect("migrates");
        }
        let version = i64::try_from(before).expect("a few migrations");
        conn.pragma_update(None, "user_version", version)
            .expect("sets");
        conn.execute_batch(
            "INSERT INTO projects (id, name, repo_path) VALUES (1, 'demo', '/repo');
             INSERT INTO tasks (id, project_id, name, branch, base_ref, worktree_path, slot)
                 VALUES (3, 1, 'one', 'b', 'main', '/w', 1);
             INSERT INTO sessions (id, task_id, supervision, created_at)
                 VALUES (7, 3, 'ask', '2026-01-01 10:00:00'), (8, 3, 'ask', '2026-02-01 10:00:00');
             INSERT INTO session_events (session_id, event, created_at)
                 VALUES (7, '{}', '2026-01-02 10:00:00'), (7, '{}', '2026-01-03 10:00:00');",
        )
        .expect("test setup");

        migrate(&mut conn).expect("migrates");
        let since = |id: i64| -> i64 {
            conn.query_row(
                "SELECT status_since FROM sessions WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .expect("reads")
        };
        // 7 since its latest event, 2026-01-03 10:00 UTC; 8 has none, since it was made,
        // 2026-02-01 10:00 UTC.
        assert_eq!(since(7), 1_767_434_400);
        assert_eq!(since(8), 1_769_940_000);
    }

    #[test]
    fn a_store_made_before_mutes_no_repository() {
        let mut conn = Connection::open_in_memory().expect("opens");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("sets");
        // Every step before the one that adds the column.
        let adds = |sql: &&str| sql.contains("ADD COLUMN muted");
        let before = MIGRATIONS.iter().position(adds).expect("there");
        let plain = MIGRATIONS[..before]
            .iter()
            .filter(|sql| **sql != AUTOINCREMENT_IDS);
        for sql in plain {
            conn.execute_batch(sql).expect("migrates");
        }
        let version = i64::try_from(before).expect("a few migrations");
        conn.pragma_update(None, "user_version", version)
            .expect("sets");
        conn.execute_batch(
            "INSERT INTO projects (id, name, repo_path)
                 VALUES (1, 'demo', '/repo'), (2, 'side', '/side');",
        )
        .expect("test setup");

        migrate(&mut conn).expect("migrates");
        let store = Store {
            conn,
            written: RefCell::new(Written::default()),
        };
        let muted = |store: &Store| -> Vec<bool> {
            let projects = store.projects().expect("reads");
            projects.into_iter().map(|project| project.muted).collect()
        };
        // Every repository notifies as it did.
        assert_eq!(muted(&store), [false, false]);
        store.project_set_muted(2, true).expect("mutes");
        assert_eq!(muted(&store), [false, true]);
        store.project_set_muted(2, false).expect("unmutes");
        assert_eq!(muted(&store), [false, false]);
    }

    /// A store with every step before the one that adds this `column`.
    fn made_before(column: &str) -> Connection {
        let conn = Connection::open_in_memory().expect("opens");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("sets");
        let column = format!("ADD COLUMN {column}");
        let adds = |sql: &&str| sql.contains(&column);
        let before = MIGRATIONS.iter().position(adds).expect("there");
        let plain = MIGRATIONS[..before]
            .iter()
            .filter(|sql| **sql != AUTOINCREMENT_IDS);
        for sql in plain {
            conn.execute_batch(sql).expect("migrates");
        }
        let version = i64::try_from(before).expect("a few migrations");
        conn.pragma_update(None, "user_version", version)
            .expect("sets");
        conn
    }

    #[test]
    fn a_store_made_before_keeps_its_phones_and_has_none_of_them_connected() {
        let mut conn = made_before("connected_way");
        // As a Swarmed of the version before pairs one, which it can do after the step too.
        let pairs = "INSERT INTO phone_apps (id, name, phone_key, host_key_hash, paired_at, \
                     last_seen_at) VALUES (?1, 'Pixel', ?1, 'host', 5, 6)";
        conn.execute(pairs, [3]).expect("pairs");

        migrate(&mut conn).expect("migrates");
        conn.execute(pairs, [4]).expect("pairs");
        let kept = "SELECT COUNT(*) FROM phone_apps WHERE name = 'Pixel' AND paired_at = 5 \
                    AND last_seen_at = 6 AND connected_way IS NULL AND connected_until IS NULL";
        assert_eq!(count(&conn, kept), 2);
    }

    #[test]
    fn a_store_made_before_has_heard_no_phone_app_say_what_it_is() {
        let mut conn = made_before("app_version");
        // As a Swarmed of the version before pairs one, notes that it is connected and lists it, all
        // of which it can do after the step too.
        let pairs = "INSERT INTO phone_apps (id, name, phone_key, host_key_hash, paired_at) \
                     VALUES (?1, 'Pixel', ?1, 'host', 5)";
        let notes = "UPDATE phone_apps SET connected_way = 'relay', connected_until = 7, \
                     last_seen_at = 6 WHERE id = ?1";
        let lists = "SELECT COUNT(*) FROM (SELECT id, name, paired_at, last_seen_at, \
                     connected_way, connected_until FROM phone_apps WHERE host_key_hash = 'host')";
        conn.execute(pairs, [3]).expect("pairs");
        conn.execute(notes, [3]).expect("notes");

        migrate(&mut conn).expect("migrates");
        conn.execute(pairs, [4]).expect("pairs");
        conn.execute(notes, [4]).expect("notes");
        assert_eq!(count(&conn, lists), 2);
        let kept = "SELECT COUNT(*) FROM phone_apps WHERE name = 'Pixel' AND paired_at = 5 \
                    AND last_seen_at = 6 AND connected_way = 'relay' AND connected_until = 7 \
                    AND app_version IS NULL AND app_speaks IS NULL";
        assert_eq!(count(&conn, kept), 2);
    }

    #[test]
    fn a_store_made_before_has_no_phone_registered_for_pushes() {
        let mut conn = made_before("push_address");
        // As a Swarmed of the version before pairs one, which it can do after the step too.
        let pairs = "INSERT INTO phone_apps (id, name, phone_key, host_key_hash, paired_at) \
                     VALUES (?1, 'Pixel', ?1, 'host', 5)";
        conn.execute(pairs, [3]).expect("pairs");

        migrate(&mut conn).expect("migrates");
        conn.execute(pairs, [4]).expect("pairs");
        let kept = "SELECT COUNT(*) FROM phone_apps WHERE name = 'Pixel' AND paired_at = 5 \
                    AND push_address IS NULL AND push_key IS NULL AND push_secret IS NULL \
                    AND push_off IS NULL AND push_signer IS NULL AND push_lost = 0 \
                    AND push_told IS NULL AND push_number IS NULL";
        assert_eq!(count(&conn, kept), 2);
    }

    #[test]
    fn a_store_made_before_tells_no_revoked_phone_and_a_swarmed_from_before_goes_on_with_it() {
        let mut conn = made_before("push_until");
        // As a Swarmed of the version before revokes a phone, looks for one, and pairs it anew, all of
        // which it can do after the step too.
        conn.execute_batch(
            "INSERT INTO phone_apps (id, name, phone_key, host_key_hash, paired_at, push_address)
                 VALUES (3, 'Pixel', 'a', 'host', 5, 'there'), (4, 'Fold', 'b', 'host', 5, 'there');",
        )
        .expect("pairs");
        let revokes = |conn: &Connection, id: i64| {
            conn.execute(
                "INSERT OR IGNORE INTO phone_apps_revoked (phone_key, host_key_hash) \
                 SELECT phone_key, host_key_hash FROM phone_apps WHERE id = ?1",
                [id],
            )
            .expect("keeps the key");
            conn.execute("DELETE FROM phone_apps WHERE id = ?1", [id])
                .expect("deletes");
        };
        revokes(&conn, 3);

        migrate(&mut conn).expect("migrates");
        revokes(&conn, 4);
        let nothing = "SELECT COUNT(*) FROM phone_apps_revoked WHERE host_key_hash = 'host' \
                       AND COALESCE(device_id, push_address, push_key, push_secret, push_signer, \
                                    app_speaks, push_until) IS NULL";
        assert_eq!(count(&conn, nothing), 2);

        // One that a newer Swarmed left is there for it all the same, and goes whole.
        conn.execute_batch(
            "UPDATE phone_apps_revoked SET device_id = 4, push_address = 'there', push_until = 9
                 WHERE phone_key = 'b';",
        )
        .expect("writes");
        let knows = "SELECT EXISTS (SELECT 1 FROM phone_apps_revoked \
                     WHERE phone_key = 'b' AND host_key_hash = 'host')";
        assert_eq!(count(&conn, knows), 1);
        let anew = "DELETE FROM phone_apps_revoked WHERE phone_key = ?1 AND host_key_hash = ?2";
        conn.execute(anew, ["b", "host"]).expect("deletes");
        assert_eq!(count(&conn, knows), 0);
        let another_host_key = "DELETE FROM phone_apps_revoked WHERE host_key_hash <> ?1";
        conn.execute(another_host_key, ["another"])
            .expect("deletes");
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM phone_apps_revoked"), 0);
    }

    #[test]
    fn a_store_made_before_does_not_know_when_a_status_changed() {
        let mut conn = made_before("status_changed_at");
        conn.execute_batch(
            "INSERT INTO projects (id, name, repo_path) VALUES (1, 'demo', '/repo');
             INSERT INTO tasks (id, project_id, name, branch, base_ref, worktree_path, slot)
                 VALUES (3, 1, 'one', 'b', 'main', '/w', 1);",
        )
        .expect("test setup");
        // As a Swarmed of the version before makes one, which it can do after the step too.
        let makes = "INSERT INTO sessions (id, task_id, supervision, status, status_since) \
                     VALUES (?1, 3, 'ask', 'waiting', 7)";
        conn.execute(makes, [3]).expect("makes");

        migrate(&mut conn).expect("migrates");
        conn.execute(makes, [4]).expect("makes");
        let kept = "SELECT COUNT(*) FROM sessions WHERE status = 'waiting' AND status_since = 7 \
                    AND status_changed_at IS NULL";
        assert_eq!(count(&conn, kept), 2);
    }

    fn store() -> Store {
        let mut conn = Connection::open_in_memory().expect("opens");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("sets");
        migrate(&mut conn).expect("migrates");
        Store {
            conn,
            written: RefCell::new(Written::default()),
        }
    }

    /// A task of project `project` called `name`, a member of group task `group_task` if any.
    fn task_in(store: &Store, project: i64, name: &str, group_task: Option<i64>) -> Task {
        let new = NewTask {
            project_id: project,
            name,
            branch: name,
            base_ref: "main",
            worktree_path: Path::new("/w"),
            slot: store.free_slot(project).expect("reads"),
            environment: None,
            branch_made: true,
            issue: None,
            tracker_issue: None,
            fetched_head: None,
            account: None,
            group_task,
        };
        store.task_insert(&new).expect("inserts")
    }

    #[test]
    fn a_group_is_kept_with_its_repositories_in_order_and_its_member_tasks() {
        let store = store();
        let api = store
            .project_insert("api", Path::new("/api"))
            .expect("adds");
        let web = store
            .project_insert("web", Path::new("/web"))
            .expect("adds");
        let group = store
            .group_insert("shop", Path::new("/w/shop"), &[web.id, api.id])
            .expect("adds");
        assert!(group.group && !group.has_repository());
        assert!(matches!(group.repo(), Err(Error::NoRepository)));
        let read = store.project_by_name("shop").expect("reads");
        assert_eq!(read.as_ref(), Some(&group));
        let names = |projects: Vec<Project>| -> Vec<String> {
            projects.into_iter().map(|project| project.name).collect()
        };
        // As named, not by name or id.
        assert_eq!(
            names(store.group_members(group.id).expect("reads")),
            ["web", "api"]
        );
        let all = store.group_members_all().expect("reads");
        assert_eq!(
            all.get(&group.id).cloned(),
            Some(vec!["web".into(), "api".into()])
        );
        assert_eq!(names(store.groups_of(api.id).expect("reads")), ["shop"]);

        let shared = task_in(&store, group.id, "login", None);
        let in_api = task_in(&store, api.id, "login", Some(shared.id));
        let in_web = task_in(&store, web.id, "login", Some(shared.id));
        task_in(&store, api.id, "other", None);
        store.task_archive(in_web.id).expect("archives");
        let members = store.tasks_of_group(shared.id).expect("reads");
        let ids: Vec<i64> = members.iter().map(|task| task.id).collect();
        // In the group's order, a removed one too.
        assert_eq!(ids, [in_web.id, in_api.id]);
        assert_eq!(members[1].group_task, Some(shared.id));

        // A repository's row goes from its groups with it; the group's own takes the rest.
        store.project_delete(web.id).expect("deletes");
        assert_eq!(
            names(store.group_members(group.id).expect("reads")),
            ["api"]
        );
        store.project_delete(group.id).expect("deletes");
        assert_eq!(store.groups_of(api.id).expect("reads"), []);
        let left = store.task_by_id(in_api.id).expect("reads").expect("there");
        assert_eq!(left.group_task, None);
    }

    #[test]
    fn a_group_with_a_member_that_is_not_there_is_not_kept_at_all() {
        let store = store();
        let api = store
            .project_insert("api", Path::new("/api"))
            .expect("adds");
        let refused = store.group_insert("shop", Path::new("/w/shop"), &[api.id, 99]);
        assert!(refused.is_err());
        assert_eq!(store.project_by_name("shop").expect("reads"), None);
    }

    #[test]
    fn a_store_made_before_keeps_its_rows_links_and_indexes_and_reuses_no_id() {
        let mut conn = Connection::open_in_memory().expect("opens");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("sets");
        // The store as the step before this one left it.
        let rebuilt = MIGRATIONS.iter().position(|sql| *sql == AUTOINCREMENT_IDS);
        let before = rebuilt.expect("the step is there");
        for sql in &MIGRATIONS[..before] {
            conn.execute_batch(sql).expect("migrates");
        }
        let version = i64::try_from(before).expect("a few migrations");
        conn.pragma_update(None, "user_version", version)
            .expect("sets");
        conn.execute_batch(
            "INSERT INTO projects (id, name, repo_path) VALUES (1, 'demo', '/repo');
             INSERT INTO tasks (id, project_id, name, branch, base_ref, worktree_path, slot)
                 VALUES (3, 1, 'one', 'b', 'main', '/w', 1);
             INSERT INTO sessions (id, task_id, supervision) VALUES (7, 3, 'ask');
             INSERT INTO sessions (id, task_id, supervision) VALUES (8, 3, 'ask');
             INSERT INTO session_events (session_id, event) VALUES (7, '{}'), (8, '{}');
             DELETE FROM sessions WHERE id = 8;",
        )
        .expect("test setup");

        migrate(&mut conn).expect("migrates");
        assert!(ids(&conn).iter().all(|(_, autoincrement)| *autoincrement));
        assert_eq!(count(&conn, "PRAGMA foreign_keys"), 1);
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM session_events WHERE session_id = 7"
            ),
            1
        );
        // The indexes were made again: a second active task of that name is refused.
        let twin = conn.execute(
            "INSERT INTO tasks (project_id, name, branch, base_ref, worktree_path, slot) \
             VALUES (1, 'one', 'c', 'main', '/x', 2)",
            [],
        );
        assert!(twin.is_err());
        // The keys still cascade: a session's events go with it.
        conn.execute("DELETE FROM sessions WHERE id = 7", [])
            .expect("deletes");
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM session_events"), 0);
        // 7 was the last session and is gone: it is not given again. (8 was deleted before the
        // store counted, and can be: SQLite starts counting from the highest id there is.)
        conn.execute(
            "INSERT INTO sessions (task_id, supervision) VALUES (3, 'ask')",
            [],
        )
        .expect("inserts");
        assert!(conn.last_insert_rowid() > 7);
    }
}
