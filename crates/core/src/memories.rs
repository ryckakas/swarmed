//! Memories: what Claude Code saved to its auto-memory for a repository, read for the user.
//!
//! Claude Code keeps what it learns across sessions in a folder of its own, one per repository
//! and shared by every worktree of it: a Markdown file per memory, with a name and a line about
//! it in its front matter, and a `MEMORY.md` index it loads into every session. Claude Code is
//! its own case here, as in `skills.rs`. Another agent that keeps memories can get a reader
//! beside its `OwnConfig` (`own_config.rs`) later; nothing assumes an ACP agent has one.
//!
//! Where the folder is, Claude Code says on its `/memory` screen (`get_memory_dialog`). The
//! auto-memory folder it names there is kept as the repository's
//! ([`AgentEvent::MemoryFolder`](crate::agent::AgentEvent::MemoryFolder)): the one part of a
//! screen kept beyond it. Only a session on the repository's default account (`accounts.rs`)
//! names the folder kept, the one its new tasks' Claude Code keeps: each account keeps its own,
//! in its own directory, and another's would show memories its sessions do not load. Swarmed never asks for that screen by itself, only the user does, by
//! typing `/memory`: the request clears Claude Code's cache of its memory files. Until then
//! the folder is guessed as Claude Code usually names it: `projects/` in Claude Code's folder of
//! the repository's default account (`accounts.rs`), `~/.claude` for the main one, then the
//! repository's path with every character but an ASCII letter or digit made a
//! `-` (`transcripts::folder_name`, which its transcripts' folders are named by too), then
//! `memory`. The guess misses a folder set in Claude Code's settings
//! (`autoMemoryDirectory`) or by its environment, and one for a path so long that Claude Code
//! shortens its name, so it is said to be a guess. A folder kept is used from then on, even
//! once it is gone: `/memory` run again in a session of the repository makes Swarmed follow
//! a folder that moved.
//!
//! Read only: nothing is written into the folder, which is the agent's and the user's. A
//! memory is changed by opening it in the user's editor. A file is asked for by its name
//! alone, and anything that is not one of the folder's own Markdown files is refused, as paths
//! from a front end are. The folder is only shown to the user: never logged, and never handed
//! to an agent.
//!
//! Repositories only. Claude Code keeps a memory folder for each chat too, but none is read
//! or kept here: a chat is refused with [`Error::NoRepository`].

use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use crate::agent::transcripts;
use crate::error::{Error, Result};
use crate::front_matter::front_matter;
use crate::paths::ClaudeDirs;
use crate::store::{Project, Store};
use crate::{Core, open};

/// The index Claude Code loads into every session, listed first.
const INDEX: &str = "MEMORY.md";
/// What the index is, said where a memory says what it is about.
const INDEX_ABOUT: &str = "The index Claude Code loads into every session";

/// What Claude Code remembers of a repository, as a front end lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Memories {
    /// The folder the memories are in.
    pub folder: PathBuf,
    /// Whether the folder is only worked out as Claude Code usually names it, since no
    /// `/memory` screen of the repository's sessions said where it is yet.
    pub guessed: bool,
    /// The memories: `MEMORY.md` first, then the most recently changed first.
    pub memories: Vec<Memory>,
}

/// One memory: a Markdown file in the folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Memory {
    /// Its file's name, which it is asked for by.
    pub file: String,
    /// What it is called, from its front matter, or else its file's name without `.md`.
    pub name: String,
    /// What it is about, in a line, from its front matter; empty without one.
    pub description: String,
}

/// Where Claude Code, with its files in `claude`, usually keeps what it remembers of the
/// repository at `repo`.
fn guessed_memory_folder(claude: &ClaudeDirs, repo: &Path) -> PathBuf {
    let projects = claude.home.join("projects");
    projects.join(transcripts::folder_name(repo)).join("memory")
}

impl Store {
    /// Where Claude Code last said it keeps what it remembers of project `id`, if it said.
    fn memory_folder(&self, id: i64) -> Result<Option<PathBuf>> {
        let sql = "SELECT memory_folder FROM projects WHERE id = ?1";
        let found: Option<Option<String>> = self
            .conn
            .query_row(sql, params![id], |row| row.get(0))
            .optional()?;
        Ok(found.flatten().map(PathBuf::from))
    }

    fn set_memory_folder(&self, id: i64, folder: &str) -> Result<()> {
        let sql = "UPDATE projects SET memory_folder = ?2 WHERE id = ?1";
        self.conn.execute(sql, params![id, folder])?;
        Ok(())
    }
}

/// Keeps `folder` as where Claude Code keeps what it remembers of the repository session `id`
/// works in, as its `/memory` screen said. Nothing is kept for a chat's session or a group
/// task's, which work in no repository of their own, for one whose task or repository is gone,
/// or for one on another account than the repository's default (`accounts.rs`), and nothing is
/// said either way: the screen is the user's alone.
pub(crate) fn learned(store: &Store, id: i64, folder: &str) {
    let Ok(session) = store.session_by_id(id) else {
        return;
    };
    let task = store.task_by_id(session.task_id).ok().flatten();
    let project = task.and_then(|task| store.project_by_id(task.project_id).ok().flatten());
    let Some(project) = project.filter(Project::has_repository) else {
        return;
    };
    let default = store.project_default_account(project.id);
    if default.is_ok_and(|default| default == session.account) {
        store.set_memory_folder(project.id, folder).ok();
    }
}

impl Core {
    /// What Claude Code remembers of the repository `project`: the folder, and each memory in
    /// it by its name. A folder that is not there has none. The chats are refused with
    /// [`Error::NoRepository`].
    pub fn memories(&self, project: &str) -> Result<Memories> {
        let (folder, guessed) = self.memory_folder(project)?;
        let memories = listed(&folder);
        Ok(Memories {
            folder,
            guessed,
            memories,
        })
    }

    /// The whole text of the memory `file` of the repository `project`, front matter and all.
    /// A name that is not one of its memories is refused with [`Error::NoMemory`].
    pub fn memory(&self, project: &str, file: &str) -> Result<String> {
        let path = self.memory_file(project, file)?;
        text_of(&path).ok_or_else(|| Error::NoMemory(file.to_string()))
    }

    /// Opens the memory `file` of the repository `project` in the user's editor. A name that is
    /// not one of its memories is refused with [`Error::NoMemory`].
    pub fn memory_open(&self, project: &str, file: &str) -> Result<()> {
        let path = self.memory_file(project, file)?;
        open::lone_file_in_editor(&self.settings()?.editor, &path)
    }

    /// The repository's memory folder, and whether it is only a guess: one made from its
    /// default account's files, where its new tasks' Claude Code keeps it.
    fn memory_folder(&self, project: &str) -> Result<(PathBuf, bool)> {
        let project = self.project(project)?;
        let repo = project.repo()?;
        if let Some(folder) = self.store().memory_folder(project.id)? {
            return Ok((folder, false));
        }
        let claude = self.project_claude_dirs(&project)?;
        Ok((guessed_memory_folder(&claude, repo), true))
    }

    fn memory_file(&self, project: &str, file: &str) -> Result<PathBuf> {
        let (folder, _) = self.memory_folder(project)?;
        inside(&folder, file)
    }
}

/// Whether a file of this name is a memory: a Markdown file that is not hidden.
fn is_memory(name: &str) -> bool {
    !name.starts_with('.') && Path::new(name).extension() == Some(OsStr::new("md"))
}

/// The memories in `folder`: its own Markdown files, without those in folders below it, the
/// hidden ones and links. `MEMORY.md` comes first, then the most recently changed, then by
/// name. A folder that is not there has none.
fn listed(folder: &Path) -> Vec<Memory> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return vec![];
    };
    let found = |entry: std::fs::DirEntry| {
        let file = entry.file_name().into_string().ok()?;
        let plain = entry.file_type().is_ok_and(|kind| kind.is_file());
        if !plain || !is_memory(&file) {
            return None;
        }
        let changed = entry.metadata().and_then(|meta| meta.modified()).ok();
        let text = text_of(&entry.path()).unwrap_or_default();
        Some((memory(file, &text), changed))
    };
    let mut memories: Vec<(Memory, Option<SystemTime>)> =
        entries.flatten().filter_map(found).collect();
    memories.sort_by(|(a, a_changed), (b, b_changed)| {
        let index = |memory: &Memory| memory.file == INDEX;
        index(b)
            .cmp(&index(a))
            .then(b_changed.cmp(a_changed))
            .then_with(|| a.file.cmp(&b.file))
    });
    memories.into_iter().map(|(memory, _)| memory).collect()
}

/// The memory kept in `file`, whose text is `text`.
fn memory(file: String, text: &str) -> Memory {
    if file == INDEX {
        return Memory {
            name: INDEX.to_string(),
            description: INDEX_ABOUT.to_string(),
            file,
        };
    }
    let (name, description) = front_matter(text);
    let stem = file.strip_suffix(".md").unwrap_or(&file).to_string();
    Memory {
        name: name.unwrap_or(stem),
        description,
        file,
    }
}

/// A file's text, with anything that is not UTF-8 replaced; `None` if it cannot be read.
fn text_of(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The memory `file` of `folder` as it really is: one of the folder's own Markdown files,
/// named by its file name alone, and no link. Anything else, a file that is not there too, is
/// refused.
fn inside(folder: &Path, file: &str) -> Result<PathBuf> {
    let refused = || Error::NoMemory(file.to_string());
    let mut parts = Path::new(file).components();
    let alone = matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(name)), None) if name == OsStr::new(file)
    );
    if !alone || !is_memory(file) {
        return Err(refused());
    }
    let path = folder.join(file);
    let plain = std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file());
    let root = folder.canonicalize().map_err(|_| refused())?;
    let real = path.canonicalize().map_err(|_| refused())?;
    if plain && real.parent() == Some(root.as_path()) {
        Ok(real)
    } else {
        Err(refused())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guess_is_the_repository_path_with_every_other_character_made_a_dash() {
        let claude = ClaudeDirs {
            config: PathBuf::from("/home/a/.claude.json"),
            home: PathBuf::from("/home/a/.claude"),
        };
        assert_eq!(
            guessed_memory_folder(&claude, Path::new("/Users/a.b/My Code/swarmed_2")),
            Path::new("/home/a/.claude/projects/-Users-a-b-My-Code-swarmed-2/memory")
        );
    }

    #[test]
    fn the_index_says_what_it_is_and_a_memory_without_front_matter_goes_by_its_file() {
        let index = memory(INDEX.to_string(), "---\nname: other\n---\n- [a](a.md)\n");
        assert_eq!(
            (index.name.as_str(), index.description.as_str()),
            (INDEX, INDEX_ABOUT)
        );
        let bare = memory("loose-note.md".to_string(), "Just a line.\n");
        assert_eq!(
            (bare.name.as_str(), bare.description.as_str()),
            ("loose-note", "")
        );
    }
}
