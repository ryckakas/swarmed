//! Going to a repository, task or session by what it is called: its name or title, a branch
//! its worktree was on, its pull request's number or title, or its issue's number.
//!
//! The window's tree holds neither closed sessions nor the branches a worktree was on, and
//! search (`search.rs`) finds only what was said: this finds what a place is known by, across
//! every repository, put-away tasks and closed sessions included, for the command palette and
//! `swarmed find`.
//!
//! Every word has to stand in the hit's own fields or in those of the places it is in, and at
//! least one in its own: a repository's name alone lists the repository, not each of its tasks.
//! A task is found by its name, its own branch, every branch its worktree was seen on, its kept
//! pull request's `#N` and title, and its issue's `#N`; a session by its title, with its task's
//! fields and its repository's name around it. The home of the chats is no repository and is
//! never found as one; its chats and their sessions are. Removed tasks cannot be gone to, so
//! neither they nor their sessions are found; nor is a closed interactive helper, which is
//! never reopened (`helpers.rs`).
//!
//! Open places come first, then put-away tasks and closed sessions (and the sessions of
//! put-away tasks); within each, repositories, then tasks, then sessions, as the sidebar
//! orders them.

use std::collections::HashMap;

use serde::Serialize;

use crate::pulls::Pull;
use crate::sessions::SESSION_ORDER;
use crate::store::{Project, Store, Task};
use crate::{Core, Result};

/// How many places a find returns at most: more than that is not read anyway.
const MAX_FOUND: usize = 50;

/// What kind of place was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FoundKind {
    /// A repository.
    Project,
    /// A task, or a chat.
    Task,
    /// A session, open or closed.
    Session,
}

/// A repository, task or session found by what it is called.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Found {
    /// What kind of place it is.
    pub kind: FoundKind,
    /// The repository it is, or is in.
    pub project: String,
    /// Whether that is the home of the chats, not a repository.
    pub chats: bool,
    /// The task it is, or is in; none for a repository.
    pub task: Option<String>,
    /// The session it is; none for a repository or a task.
    pub session_id: Option<i64>,
    /// The session's title, else the task's name, else the repository's name.
    pub title: String,
    /// The first of the task's branches, its own then those its worktree was seen on, that a
    /// word stands in, else its own; none for a repository or a chat, which has no branch.
    pub branch: Option<String>,
    /// The number of the task's pull request, as last read.
    pub pull: Option<u64>,
    /// Its title.
    pub pull_title: Option<String>,
    /// The number of the GitHub issue the task was started for.
    pub issue: Option<u64>,
    /// Whether the task, or the session's task, is put away.
    pub put_away: bool,
    /// Whether the session is closed.
    pub closed: bool,
}

impl Core {
    /// The repositories, tasks and sessions that `words` name, open ones first: every word, in
    /// any case, has to stand in what the place is called or in the places it is in, and at
    /// least one in what it is called. No words find nothing.
    pub fn find(&self, words: &str) -> Result<Vec<Found>> {
        let words = words_of(words);
        if words.is_empty() {
            return Ok(Vec::new());
        }
        // Everything under one lock, so what is found is of one moment.
        let places = Places::read(&self.store())?;
        Ok(places.found(&words))
    }
}

/// The words of `text`, in lower case.
fn words_of(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_lowercase).collect()
}

/// Whether every word stands in one of `own` or `around`, and at least one in `own`. The
/// words are in lower case already, and so are the fields.
fn hit(words: &[String], own: &[String], around: &[String]) -> bool {
    let in_own = |word: &String| own.iter().any(|field| field.contains(word.as_str()));
    let in_around = |word: &String| around.iter().any(|field| field.contains(word.as_str()));
    words.iter().any(in_own) && words.iter().all(|word| in_own(word) || in_around(word))
}

/// The first of `branches` a word stands in, else the first of them.
fn branch_named<'a>(branches: &[&'a str], words: &[String]) -> Option<&'a str> {
    let named = |branch: &&&'a str| {
        let branch = branch.to_lowercase();
        words.iter().any(|word| branch.contains(word.as_str()))
    };
    branches
        .iter()
        .find(named)
        .or_else(|| branches.first())
        .copied()
}

/// A session as a find reads it: open or closed.
struct SessionRow {
    id: i64,
    task_id: i64,
    title: String,
    closed: bool,
}

/// Everything a find looks through, read under one lock.
struct Places {
    projects: Vec<Project>,
    /// The tasks not removed, in their repository's order, each repository's in its own.
    tasks: Vec<Task>,
    /// Every session of those tasks, open or closed, in each task's order.
    sessions: HashMap<i64, Vec<SessionRow>>,
    branches: HashMap<i64, Vec<String>>,
    pulls: HashMap<i64, Pull>,
}

impl Places {
    fn read(store: &Store) -> Result<Self> {
        let projects = store.projects()?;
        let place = |task: &Task| projects.iter().position(|p| p.id == task.project_id);
        let mut tasks: Vec<Task> = store
            .tasks_all()?
            .into_iter()
            .filter(|task| !task.archived)
            .collect();
        // Stable: within a repository, the store's order stays.
        tasks.sort_by_key(place);
        Ok(Self {
            sessions: sessions_of(store)?,
            branches: store.task_branches_all()?,
            pulls: store.pulls_kept()?,
            projects,
            tasks,
        })
    }

    /// What `words` find, open places first, at most [`MAX_FOUND`].
    fn found(&self, words: &[String]) -> Vec<Found> {
        let tasks: Vec<TaskPlace<'_>> = self.tasks.iter().filter_map(|t| self.place(t)).collect();
        let mut found: Vec<Found> = self
            .projects
            .iter()
            .filter(|project| !project.chats)
            .filter(|project| hit(words, &[project.name.to_lowercase()], &[]))
            .map(project_found)
            .collect();
        found.extend(
            tasks
                .iter()
                .filter(|place| hit(words, &place.own, &place.around))
                .map(|place| place.found(words, None)),
        );
        for place in &tasks {
            let sessions = self
                .sessions
                .get(&place.task.id)
                .map_or(&[][..], Vec::as_slice);
            found.extend(place.sessions_found(sessions, words));
        }
        // Stable: within the open and the rest, the order above stays.
        found.sort_by_key(|found| found.put_away || found.closed);
        found.truncate(MAX_FOUND);
        found
    }

    /// A task with what it is called, if its repository is there.
    fn place<'a>(&'a self, task: &'a Task) -> Option<TaskPlace<'a>> {
        let project = self.projects.iter().find(|p| p.id == task.project_id)?;
        let own = std::iter::once(task.branch.as_str()).filter(|branch| !branch.is_empty());
        let seen = self.branches.get(&task.id).map_or(&[][..], Vec::as_slice);
        let seen = seen
            .iter()
            .map(String::as_str)
            .filter(|b| *b != task.branch);
        let branches: Vec<&str> = own.chain(seen).collect();
        let pull = self.pulls.get(&task.id);
        let mut called = vec![task.name.to_lowercase()];
        called.extend(branches.iter().map(|branch| branch.to_lowercase()));
        if let Some(pull) = pull {
            called.push(format!("#{}", pull.number));
            called.push(pull.title.to_lowercase());
        }
        called.extend(task.issue.map(|issue| format!("#{issue}")));
        let key = task.tracker_issue.as_ref();
        called.extend(key.map(|issue| issue.key.to_lowercase()));
        Some(TaskPlace {
            project,
            task,
            branches,
            pull,
            own: called,
            around: vec![project.name.to_lowercase()],
        })
    }
}

/// Every session that can be gone to, open or closed, by task, in each task's order: the
/// store's listers give open ones only. A closed interactive helper is left out, as
/// `Core::session_reopen` refuses it.
fn sessions_of(store: &Store) -> Result<HashMap<i64, Vec<SessionRow>>> {
    let sql = format!(
        "SELECT id, task_id, title, closed_at IS NOT NULL FROM sessions \
         WHERE NOT (interactive AND closed_at IS NOT NULL) \
         ORDER BY task_id, {SESSION_ORDER}"
    );
    let mut statement = store.conn.prepare(&sql)?;
    let rows = statement.query_map([], |row| {
        Ok(SessionRow {
            id: row.get(0)?,
            task_id: row.get(1)?,
            title: row.get(2)?,
            closed: row.get(3)?,
        })
    })?;
    let mut sessions: HashMap<i64, Vec<SessionRow>> = HashMap::new();
    for row in rows {
        let row = row?;
        sessions.entry(row.task_id).or_default().push(row);
    }
    Ok(sessions)
}

/// A repository found.
fn project_found(project: &Project) -> Found {
    Found {
        kind: FoundKind::Project,
        project: project.name.clone(),
        chats: project.chats,
        task: None,
        session_id: None,
        title: project.name.clone(),
        branch: None,
        pull: None,
        pull_title: None,
        issue: None,
        put_away: false,
        closed: false,
    }
}

/// A task, with what it is called, in lower case, and where it is.
struct TaskPlace<'a> {
    project: &'a Project,
    task: &'a Task,
    /// Its branches: its own, then those its worktree was seen on. None for a chat.
    branches: Vec<&'a str>,
    pull: Option<&'a Pull>,
    /// What it is called: its name, its branches, its pull request's `#N` and title, and its
    /// issue's `#N`.
    own: Vec<String>,
    /// Where it is: its repository's name.
    around: Vec<String>,
}

impl TaskPlace<'_> {
    /// The task found, or its session `session`.
    fn found(&self, words: &[String], session: Option<&SessionRow>) -> Found {
        let (kind, title) = match session {
            Some(session) => (FoundKind::Session, session.title.clone()),
            None => (FoundKind::Task, self.task.name.clone()),
        };
        Found {
            kind,
            project: self.project.name.clone(),
            chats: self.project.chats,
            task: Some(self.task.name.clone()),
            session_id: session.map(|session| session.id),
            title,
            branch: branch_named(&self.branches, words).map(String::from),
            pull: self.pull.map(|pull| pull.number),
            pull_title: self.pull.map(|pull| pull.title.clone()),
            issue: self.task.issue,
            put_away: self.task.done_at.is_some(),
            closed: session.is_some_and(|session| session.closed),
        }
    }

    /// Those of its sessions that `words` find: by their title, with the task around them.
    fn sessions_found(&self, sessions: &[SessionRow], words: &[String]) -> Vec<Found> {
        let around: Vec<String> = self.own.iter().chain(&self.around).cloned().collect();
        sessions
            .iter()
            .filter(|session| hit(words, &[session.title.to_lowercase()], &around))
            .map(|session| self.found(words, Some(session)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        words_of(text)
    }

    fn fields(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|text| text.to_lowercase()).collect()
    }

    #[test]
    fn words_are_split_on_blank_space_and_lowered() {
        assert_eq!(words("  Fix\tLOGIN \n#412 "), ["fix", "login", "#412"]);
        assert_eq!(words(" \t\n"), Vec::<String>::new());
    }

    #[test]
    fn a_hit_needs_every_word_somewhere() {
        let own = fields(&[
            "fix-login",
            "you/fix-login",
            "#412",
            "fix the login redirect",
        ]);
        let around = fields(&["storefront"]);
        assert!(hit(&words("login"), &own, &around));
        assert!(hit(&words("LOGIN redirect"), &own, &around));
        assert!(hit(&words("412"), &own, &around));
        assert!(hit(&words("#412 store"), &own, &around));
        assert!(!hit(&words("login billing"), &own, &around));
    }

    #[test]
    fn a_hit_needs_one_word_in_its_own_fields() {
        let own = fields(&["fix-login"]);
        let around = fields(&["storefront"]);
        assert!(!hit(&words("storefront"), &own, &around));
        assert!(hit(&words("storefront fix"), &own, &around));
    }

    #[test]
    fn no_words_hit_nothing() {
        assert!(!hit(&[], &fields(&["anything"]), &[]));
    }

    #[test]
    fn the_branch_shown_is_the_first_a_word_names() {
        let branches = ["you/one", "other", "Third"];
        assert_eq!(branch_named(&branches, &words("other")), Some("other"));
        assert_eq!(branch_named(&branches, &words("third")), Some("Third"));
        assert_eq!(branch_named(&branches, &words("o")), Some("you/one"));
        assert_eq!(branch_named(&branches, &words("nothing")), Some("you/one"));
        assert_eq!(branch_named(&[], &words("one")), None);
    }
}
