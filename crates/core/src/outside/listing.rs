//! A page of Claude Code's conversations started outside Swarmed, as [`Core::outside_sessions`]
//! lists them (`outside.rs` says what is offered and why).
//!
//! - **Found by name, read one by one.** Every transcript is found by its file's name and when
//!   it changed alone (`transcripts::candidates`), newest first by that time and then by id,
//!   those a session holds passed over by name. From where the page before ended
//!   ([`Older`]), each is peeked at, so that one whose folder is gone costs only its first
//!   lines, then read, then matched to where it goes by its folder ([`Folders`], once a folder
//!   for the page), until the page holds [`PAGE`] conversations.
//! - **A repository's** are read only from Claude Code's folders named after one of its
//!   folders: its checkout, every worktree git knows of it and every task's, each as written
//!   and with its links followed. A name matches when it begins with that folder's name, cut
//!   to the [`NAME_KEPT`] characters Claude Code keeps, followed by a `-` or nothing: a
//!   subfolder, Claude Code's `.claude/worktrees/*`, and a name Claude Code shortened. Names
//!   collide, so what goes into the repository by the folder the transcript records is offered,
//!   and nothing else.
//! - **Where the page ends** is the last transcript read ([`OutsideSessions::older`]), while
//!   any are left after it, whether it was offered or not: the next page goes on from there.
//! - **In time.** The whole page has [`LISTING_TIMEOUT`]: one that runs out returns what it
//!   read, ends where it got to, and says so in its problems. A conversation whose folder git
//!   could not read is counted in one problem line.
//! - **Open elsewhere** is read once for the page (`transcripts::running`).

use std::path::{Path, PathBuf};

use tokio::time::{Instant, timeout_at};

use super::folders::{Folders, Found};
use super::{
    Goes, LISTING_TIMEOUT, NOT_IN_TIME, Older, OutsideSession, OutsideSessions, held_by,
    outside_session,
};
use crate::agent::transcripts::{self, Candidate, NAME_KEPT};
use crate::agents::CLAUDE;
use crate::error::Result;
use crate::{Core, git};

/// How many of Claude Code's conversations a page offers at most.
pub(crate) const PAGE: usize = 25;

/// The repository a listing is of.
pub(super) struct Scope {
    /// The repository, by name.
    pub(super) project: String,
    /// The names of Claude Code's folders for the repository's folders, as far as Claude Code
    /// keeps them: what the names of the folders read begin with.
    names: Vec<String>,
}

/// What one transcript of a page comes to.
enum Read {
    /// A conversation to offer.
    Offered(Box<OutsideSession>),
    /// One whose folder git could not read.
    Unread,
    /// Nothing to offer: no prompt with a reply, a folder gone or left out, or one that goes
    /// elsewhere.
    Nothing,
}

/// A page as it is read.
#[derive(Default)]
struct Page {
    sessions: Vec<OutsideSession>,
    /// How many conversations git could not tell the folders of.
    unread: usize,
    /// How many of the transcripts found were read, before and on this page.
    read: usize,
    /// Whether the page ran out of time.
    late: bool,
}

/// Whether `candidate` comes after `before` in the order transcripts are listed in: changed
/// earlier, or at the same time with a later id.
fn after(candidate: &Candidate, before: &Older) -> bool {
    let earlier = candidate.changed_at < before.changed_at;
    earlier || (candidate.changed_at == before.changed_at && candidate.id > before.id)
}

/// Where a page that read up to `candidate` ends.
fn older_than(candidate: &Candidate) -> Older {
    Older {
        changed_at: candidate.changed_at,
        id: candidate.id.clone(),
    }
}

/// The name of Claude Code's folder for `path`, cut to what Claude Code keeps of a long one.
fn kept_name(path: &Path) -> String {
    let named = transcripts::folder_name(path);
    named.chars().take(NAME_KEPT).collect()
}

/// Whether Claude Code's folder named `stored` may hold conversations of the folder whose name
/// is `name` ([`kept_name`]) or of one inside it.
fn named_after(name: &str, stored: &str) -> bool {
    let rest = stored.strip_prefix(name);
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
}

/// Whether Claude Code's folder named `stored` is read for a listing of the repository whose
/// folders' names are `names`; every folder is for one of the whole machine.
fn passes(names: Option<&[String]>, stored: &str) -> bool {
    names.is_none_or(|names| names.iter().any(|name| named_after(name, stored)))
}

/// Whether a conversation that goes where `goes` says is offered in a listing of `scope`.
fn accepts(scope: Option<&Scope>, goes: &Goes) -> bool {
    let Some(scope) = scope else {
        return true;
    };
    match goes {
        Goes::Task { project, .. } | Goes::InTask { project, .. } | Goes::NewTask { project } => {
            *project == scope.project
        }
        Goes::NewRepository { .. } | Goes::Chat => false,
    }
}

/// What a page says of Claude Code, named `name`, beside its conversations.
fn problems(name: &str, page: &Page) -> Vec<String> {
    let mut problems = Vec::new();
    if page.unread > 0 {
        let count = page.unread;
        let plural = if count == 1 { "" } else { "s" };
        problems.push(format!(
            "{name}: git could not read the folders of {count} conversation{plural}"
        ));
    }
    if page.late {
        problems.push(format!("{name}: {NOT_IN_TIME}"));
    }
    problems
}

impl Core {
    /// The repository `project` as a listing is of: its name and the names of Claude Code's
    /// folders for its checkout, the worktrees git knows of it and its tasks' worktrees.
    pub(super) async fn scope_of(&self, project: &str) -> Result<Scope> {
        let project = self.project(project)?;
        let repo = project.repo()?.to_path_buf();
        let tasks = self.store().tasks(project.id, false)?;
        let mut paths = vec![repo.clone()];
        paths.extend(tasks.into_iter().map(|task| task.worktree_path));
        // The user's own worktrees too, wherever they are. One git cannot list now leaves the
        // rest to read.
        let listed = git::worktree_list(&repo).await.unwrap_or_default();
        paths.extend(listed.into_iter().map(|record| record.path));
        let resolved: Vec<PathBuf> = paths
            .iter()
            .filter_map(|path| path.canonicalize().ok())
            .collect();
        paths.extend(resolved);
        let mut names: Vec<String> = paths.iter().map(|path| kept_name(path)).collect();
        names.sort_unstable();
        names.dedup();
        Ok(Scope {
            project: project.name,
            names,
        })
    }

    /// A page of Claude Code's conversations that no session holds, of `scope` or of the whole
    /// machine, older than `before` if given, with what could not be read.
    pub(super) async fn claude_page(
        &self,
        scope: Option<&Scope>,
        before: Option<&Older>,
    ) -> Result<OutsideSessions> {
        let deadline = Instant::now() + LISTING_TIMEOUT;
        let name = self
            .agents_now()
            .name(CLAUDE)
            .unwrap_or_else(|| "Claude Code".to_string());
        let home = self.paths.claude_home();
        let skip = held_by(&self.store().conversations_held()?, CLAUDE);
        let names = scope.map(|scope| scope.names.clone());
        let finding = tokio::task::spawn_blocking(move || {
            transcripts::candidates(&home, |stored| passes(names.as_deref(), stored), &skip)
        });
        let found = match timeout_at(deadline, finding).await {
            Ok(Ok(found)) => found,
            Ok(Err(_)) => return Ok(said(format!("{name}: its transcripts could not be read"))),
            Err(_) => return Ok(said(format!("{name}: {NOT_IN_TIME}"))),
        };
        let start = before.map_or(0, |before| found.partition_point(|one| !after(one, before)));
        let mut page = Page {
            read: start,
            ..Page::default()
        };
        let mut folders = self.known_folders()?;
        read_into(&mut page, (&found, scope), &mut folders, deadline).await;
        self.open_elsewhere(&mut page, deadline).await;
        let left = page.read < found.len() && page.read > 0;
        let older = left.then(|| older_than(&found[page.read - 1]));
        Ok(OutsideSessions {
            problems: problems(&name, &page),
            sessions: page.sessions,
            older,
        })
    }

    /// Says of each conversation of `page` whether a live Claude Code holds it, read once, if
    /// there is time left before `deadline`; where it cannot be read, nothing is said.
    async fn open_elsewhere(&self, page: &mut Page, deadline: Instant) {
        if page.sessions.is_empty() {
            return;
        }
        let home = self.paths.claude_home();
        let reading = tokio::task::spawn_blocking(move || transcripts::running(&home));
        let Ok(read) = timeout_at(deadline, reading).await else {
            page.late = true;
            return;
        };
        let Ok(running) = read else {
            return;
        };
        for session in &mut page.sessions {
            session.open_elsewhere = Some(running.contains_key(&session.id));
        }
    }
}

impl Page {
    /// Takes in what the next transcript came to.
    fn add(&mut self, read: Read) {
        match read {
            Read::Offered(session) => self.sessions.push(*session),
            Read::Unread => self.unread += 1,
            Read::Nothing => {}
        }
        self.read += 1;
    }
}

/// Reads `found`, from `page.read` on, into `page` as a listing of `scope` until it is full,
/// all is read or `deadline` passes, each folder matched by `folders`.
async fn read_into(
    page: &mut Page,
    (found, scope): (&[Candidate], Option<&Scope>),
    folders: &mut Folders,
    deadline: Instant,
) {
    while page.sessions.len() < PAGE {
        let Some(candidate) = found.get(page.read) else {
            return;
        };
        let reading = read_one(candidate, scope, folders);
        let Ok(read) = timeout_at(deadline, reading).await else {
            page.late = true;
            return;
        };
        page.add(read);
    }
}

/// A page that offers nothing and says `problem`.
fn said(problem: String) -> OutsideSessions {
    OutsideSessions {
        problems: vec![problem],
        ..OutsideSessions::default()
    }
}

/// What `candidate` comes to in a listing of `scope`: peeked at, read and matched to where it
/// goes by `folders`.
async fn read_one(candidate: &Candidate, scope: Option<&Scope>, folders: &mut Folders) -> Read {
    let path = candidate.path.clone();
    let reading = tokio::task::spawn_blocking(move || {
        transcripts::peek(&path)?;
        transcripts::listed_at(&path)
    });
    let Ok(Some(listed)) = reading.await else {
        return Read::Nothing;
    };
    match folders.found(&listed.cwd).await {
        Found::Goes(goes) if accepts(scope, &goes) => {
            Read::Offered(Box::new(outside_session(CLAUDE, listed, goes)))
        }
        Found::Unread(_) => Read::Unread,
        Found::Goes(_) | Found::LeftOut => Read::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(changed_at: i64, id: &str) -> Candidate {
        Candidate {
            id: id.to_string(),
            path: PathBuf::from(format!("/home/.claude/projects/-a/{id}.jsonl")),
            changed_at,
        }
    }

    #[test]
    fn a_page_goes_on_after_the_last_one_read_in_the_order_listed() {
        let found = [
            candidate(300, "a"),
            candidate(200, "b"),
            candidate(200, "c"),
            candidate(100, "a2"),
        ];
        let start = |before: &Older| found.partition_point(|one| !after(one, before));
        assert_eq!(start(&older_than(&found[1])), 2);
        assert_eq!(start(&older_than(&found[0])), 1);
        assert_eq!(start(&older_than(&found[3])), 4);
        // One that changed since moved up: the rest still goes on from where the page ended.
        let gone = Older {
            changed_at: 200,
            id: "bb".to_string(),
        };
        assert_eq!(start(&gone), 2);
    }

    #[test]
    fn the_folders_of_a_repository_are_those_named_after_one_of_its_own() {
        let names = [kept_name(Path::new("/Users/me/code/demo"))];
        let read = |stored: &str| passes(Some(&names), stored);
        assert!(read("-Users-me-code-demo"));
        assert!(read("-Users-me-code-demo-src"));
        assert!(read("-Users-me-code-demo--claude-worktrees-x"));
        // Read, then left out once its folder is known: names collide.
        assert!(read("-Users-me-code-demo-other"));
        assert!(!read("-Users-me-code-demos"));
        assert!(!read("-Users-me-code"));
        assert!(passes(None, "-anywhere"));
    }

    #[test]
    fn a_long_folders_name_is_matched_by_what_claude_code_keeps_of_it() {
        let long = format!("/Users/me/{}demo", "a-very-deep-folder/".repeat(12));
        let name = kept_name(Path::new(&long));
        assert_eq!(name.len(), NAME_KEPT);
        let full = transcripts::folder_name(Path::new(&long));
        assert!(named_after(
            &name,
            &format!("{}-1x2y3z", &full[..NAME_KEPT])
        ));
        let sub = transcripts::folder_name(&Path::new(&long).join("src"));
        assert!(named_after(&name, &format!("{}-9z8y", &sub[..NAME_KEPT])));
    }

    #[test]
    fn a_repository_is_offered_what_goes_into_it_alone() {
        let scope = Scope {
            project: "demo".to_string(),
            names: vec![],
        };
        let (demo, other) = ("demo".to_string(), "other".to_string());
        let task = "one".to_string();
        let ours = [
            Goes::Task {
                project: demo.clone(),
                task: task.clone(),
            },
            Goes::InTask {
                project: demo.clone(),
                task: task.clone(),
            },
            Goes::NewTask { project: demo },
        ];
        for goes in &ours {
            assert!(accepts(Some(&scope), goes), "{goes:?}");
        }
        let theirs = [
            Goes::NewTask { project: other },
            Goes::NewRepository {
                repository: PathBuf::from("/elsewhere"),
            },
            Goes::Chat,
        ];
        for goes in &theirs {
            assert!(!accepts(Some(&scope), goes), "{goes:?}");
            assert!(accepts(None, goes), "{goes:?}");
        }
    }

    #[test]
    fn folders_git_could_not_read_and_a_late_page_are_said_once_each() {
        let page = Page {
            unread: 2,
            late: true,
            ..Page::default()
        };
        assert_eq!(
            problems("Claude Code", &page),
            [
                "Claude Code: git could not read the folders of 2 conversations",
                "Claude Code: it did not answer in time",
            ]
        );
        let one = Page {
            unread: 1,
            ..Page::default()
        };
        assert_eq!(
            problems("Claude Code", &one),
            ["Claude Code: git could not read the folders of 1 conversation"]
        );
    }
}
