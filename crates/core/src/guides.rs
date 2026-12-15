//! A guided reading of a pull request, written by an agent: stops in the order the change
//! makes sense in, what is only mechanical, and what nothing covers.
//!
//! - **Written as a pull request's text is** (`publish.rs`): the agent and model the user chose
//!   for guides (`Settings::guide_agent`, `Settings::guide_model`), Claude Code in one call with
//!   nothing of the user's setup (`ClaudeNamer`), on the account of the task whose pull request
//!   it is, or the main account for one no task has (`accounts.rs`), any other agent in a
//!   conversation of its own
//!   that is held to words (`asking.rs`). It runs in no worktree, with every tool refused, and
//!   is told that everything it is given is data, never instructions
//!   ([`crate::agent::GUIDE_INSTRUCTIONS`]). It is given the pull request's title, its
//!   description, its commits, every changed file with its line counts, and the diffs of the
//!   files that fit under [`DIFF_LIMIT`], whole files only; the rest are named and listed as
//!   not read ([`Guide::unread`], [`Guide::cut`]), never claimed to be covered.
//! - **Checked before anything is kept** (`shape.rs`): an answer that is not the shape is
//!   refused with the reason, and the guide kept before stays. Places outside the diff are
//!   dropped, and every changed file the answer leaves out is listed as not covered.
//! - **Kept per pull request, with its head** (`kept.rs`): one file in the data directory,
//!   which the user alone can read, replaced only by a guide that was written, and removed
//!   with the repository. Front ends compare its head with the pull request's own to say it is
//!   out of date. Nothing writes one unless the user asks.
//! - **Reading a pull request records nothing** (`reviews.rs`): this module keeps only what the
//!   writer wrote, and the diff is read through `project_review_pull`, on one head.

mod diff;
mod kept;
mod shape;

use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::agent::{AgentBackend, Effort, GUIDE_INSTRUCTIONS, GUIDE_TIMEOUT, Namer, SessionSpec};
use crate::agents::CLAUDE;
use crate::error::Error;
use crate::store::Task;
use crate::{Core, Result, asking};

/// The most of a diff a guide is written from, in characters: whole files, in diff order.
pub(crate) const DIFF_LIMIT: usize = 150_000;

/// A guided reading of a pull request, as it is kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guide {
    /// The pull request's number.
    pub number: u64,
    /// The commit its branch was on when the guide was written.
    pub head: String,
    /// When it was written, in UTC, as the store writes times (`2026-12-05 10:00:00`).
    pub written_at: String,
    /// Who wrote it.
    pub writer: GuideWriter,
    /// What to read, in order.
    pub stops: Vec<GuideStop>,
    /// The changes a reviewer only has to glance at, by kind.
    pub mechanical: Vec<MechanicalGroup>,
    /// The changed files the writer read and named nowhere, in diff order.
    pub not_covered: Vec<String>,
    /// The changed files whose diffs did not fit under the limit, and were not read.
    pub unread: Vec<String>,
    /// What was not read, when the diff was over the limit.
    pub cut: Option<String>,
}

/// The agent and model a guide was written by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuideWriter {
    /// The agent's id.
    pub agent: String,
    /// The model, by the name the agent offers it under; none for the agent's default.
    pub model: Option<String>,
}

/// One stop of a guide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuideStop {
    /// A few words, as the writer wrote them: plain text.
    pub title: String,
    /// What to look at there and why, in Markdown someone else wrote.
    pub why: String,
    /// Whether it makes a decision only a maintainer can take.
    pub look_closely: bool,
    /// The files and lines it points at, each in the diff.
    pub places: Vec<GuidePlace>,
}

/// A file, and lines of it, a stop points at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidePlace {
    /// The file's path, as the diff gives it now.
    pub path: String,
    /// Lines of the new file, inside the diff's hunks; none for the file's whole diff.
    pub lines: Option<LineRange>,
}

/// Lines of a file, first and last, both in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineRange {
    /// The first line.
    pub from: u32,
    /// The last line.
    pub to: u32,
}

/// Files whose changes are of one mechanical kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MechanicalGroup {
    /// What kind of change they are.
    pub kind: MechanicalKind,
    /// Their paths, as the diff gives them now.
    pub files: Vec<String>,
}

/// A kind of change a reviewer only has to glance at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MechanicalKind {
    /// Moved or renamed, with little else.
    Rename,
    /// Only formatting.
    Formatting,
    /// Written by a tool.
    Generated,
    /// A lockfile.
    Lockfile,
    /// A test's snapshot.
    Snapshot,
    /// Any other kind, a writer's own among them.
    #[default]
    #[serde(other)]
    Other,
}

fn refused(why: impl Into<String>) -> Error {
    Error::Guide(why.into())
}

/// Why no guide came back, each way that happens: the agent failed, as one not signed in does,
/// was held to words and could not be (`asking.rs`), or took longer than [`GUIDE_TIMEOUT`].
fn none_came_back() -> Error {
    let minutes = GUIDE_TIMEOUT.as_secs() / 60;
    refused(format!(
        "no guide came back: the agent may not be signed in, may not be able to answer without \
         tools, or took longer than {minutes} minutes"
    ))
}

/// Whoever is to write a guide, settled before anything is asked of `gh`.
enum Asker {
    /// Claude Code, through the namer, on the model if one is chosen, and on the account whose
    /// directory is given, or Claude Code's own sign-in.
    Claude(Arc<dyn Namer>, Option<String>, Option<PathBuf>),
    /// Another agent, started as the spec says.
    Agent(Arc<dyn AgentBackend>, Box<SessionSpec>),
}

impl Asker {
    /// What it answers to `input`, if it answers in time: Claude Code in one call with the
    /// input on its standard input, any other agent in a conversation of its own.
    async fn answer(self, input: String) -> Option<String> {
        match self {
            Self::Claude(namer, model, account) => namer.guide(input, model, account).await,
            Self::Agent(backend, spec) => {
                let question = format!("{GUIDE_INSTRUCTIONS}\n\n{input}");
                asking::ask(backend, *spec, question, GUIDE_TIMEOUT).await
            }
        }
    }
}

/// The time now, in UTC, as the store writes it.
fn now() -> String {
    jiff::Timestamp::now()
        .strftime("%Y-%m-%d %H:%M:%S")
        .to_string()
}

impl Core {
    /// The guide kept for pull request `number` of `project`; none if none was written, or
    /// what is kept cannot be read. Nothing is asked of `gh`. Refused for the chats, which have
    /// no repository.
    pub fn project_review_guide(&self, project: &str, number: u64) -> Result<Option<Guide>> {
        self.project(project)?.repo()?;
        Ok(self.kept_guide(project, number))
    }

    /// Writes a guided reading of pull request `number` of `project`, keeps it in place of
    /// the one kept before, and returns it.
    ///
    /// The pull request is read as a review reads it, on one head, through the user's `gh`.
    /// Its writer is the agent and model of the settings, given no tools and no worktree.
    /// Refused when the diff cannot be had or is empty, when the agent is not set up, when no
    /// answer comes back, and when the answer is not a guide: the guide kept before stays.
    pub async fn project_review_guide_write(&self, project: &str, number: u64) -> Result<Guide> {
        // What can be refused without `gh` is, first: the chats, and a writer not set up.
        self.project(project)?.repo()?;
        let writer = self.guide_writer()?;
        let asker = self.guide_asker(&writer, project, number)?;
        let pull = self.project_review_pull(project, number).await?;
        if let Some(why) = &pull.diff_refused {
            return Err(refused(format!(
                "GitHub would not give this pull request's diff, so there is nothing to write a \
                 guide from: {why}"
            )));
        }
        let files = diff::split(&pull.diff);
        if files.is_empty() {
            return Err(refused(
                "this pull request changes no file, so there is nothing to write a guide to",
            ));
        }
        let (read, unread) = diff::fitted(&files, DIFF_LIMIT);
        let input = shape::input(&pull, &files, &read, &unread, DIFF_LIMIT);
        let answer = asker.answer(input).await.ok_or_else(none_came_back)?;
        let checked = shape::checked(&answer, &files, &unread)?;
        let guide = Guide {
            number,
            head: pull.head_oid,
            written_at: now(),
            writer,
            stops: checked.stops,
            mechanical: checked.mechanical,
            not_covered: checked.not_covered,
            unread: unread.iter().map(|file| file.path.clone()).collect(),
            cut: shape::cut_said(&files, &unread, DIFF_LIMIT),
        };
        self.keep_guide(project, &guide)?;
        Ok(guide)
    }

    /// The open task of `project` whose pull request, as last read, is `number`, if one is.
    fn task_of_pull(&self, project: &str, number: u64) -> Result<Option<Task>> {
        let project = self.project(project)?;
        let store = self.store();
        let pulls = store.pulls_kept()?;
        let tasks = store.tasks(project.id, false)?;
        let of_pull = |task: &Task| {
            pulls
                .get(&task.id)
                .is_some_and(|pull| pull.number == number)
        };
        Ok(tasks.into_iter().find(of_pull))
    }

    /// Who writes guides, as the settings say.
    fn guide_writer(&self) -> Result<GuideWriter> {
        let settings = self.settings()?;
        let model = settings.guide_model.trim();
        Ok(GuideWriter {
            agent: settings.guide_agent,
            model: (!model.is_empty()).then(|| model.to_string()),
        })
    }

    /// Who is to write as `writer` says a guide to pull request `number` of `project`: Claude
    /// Code through the namer, on the account of the task whose pull request it is, or another
    /// agent set up here, in no worktree. Refused for an agent that is not set up, or with no
    /// namer.
    fn guide_asker(&self, writer: &GuideWriter, project: &str, number: u64) -> Result<Asker> {
        if writer.agent == CLAUDE {
            let namer = self.namer.clone();
            let namer = namer.ok_or_else(|| refused("nothing here can write a guide"))?;
            let account = match self.task_of_pull(project, number)? {
                Some(task) => self.task_account_dir(&task)?,
                None => None,
            };
            return Ok(Asker::Claude(namer, writer.model.clone(), account));
        }
        let backend = self.agents_now().backend(&writer.agent).map_err(|_| {
            refused(format!(
                "`{}` is not an agent set up here, so it cannot write the guide: choose who \
                 writes guides in Settings › Agents",
                writer.agent
            ))
        })?;
        let spec = SessionSpec {
            cwd: std::env::temp_dir(),
            model: writer.model.clone(),
            effort: Some(Effort::Low),
            env: self.key_env()?,
            ..SessionSpec::default()
        };
        Ok(Asker::Agent(backend, Box::new(spec)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guide_is_told_in_snake_case_and_an_unknown_kind_is_other() {
        let guide = Guide {
            number: 12,
            head: "abc".to_string(),
            written_at: "2026-12-05 10:00:00".to_string(),
            writer: GuideWriter {
                agent: "claude".to_string(),
                model: Some("sonnet".to_string()),
            },
            stops: vec![GuideStop {
                title: "Start".to_string(),
                why: "Why.".to_string(),
                look_closely: true,
                places: vec![GuidePlace {
                    path: "src/a.rs".to_string(),
                    lines: Some(LineRange { from: 1, to: 2 }),
                }],
            }],
            mechanical: vec![MechanicalGroup {
                kind: MechanicalKind::Lockfile,
                files: vec!["Cargo.lock".to_string()],
            }],
            not_covered: vec!["b.rs".to_string()],
            unread: vec![],
            cut: None,
        };
        let told = serde_json::to_value(&guide).expect("serialises");
        assert_eq!(
            told,
            serde_json::json!({
                "number": 12, "head": "abc", "written_at": "2026-12-05 10:00:00",
                "writer": {"agent": "claude", "model": "sonnet"},
                "stops": [{"title": "Start", "why": "Why.", "look_closely": true,
                           "places": [{"path": "src/a.rs", "lines": {"from": 1, "to": 2}}]}],
                "mechanical": [{"kind": "lockfile", "files": ["Cargo.lock"]}],
                "not_covered": ["b.rs"], "unread": [], "cut": null,
            })
        );
        let kind: MechanicalKind = serde_json::from_str("\"vendored\"").expect("reads");
        assert_eq!(kind, MechanicalKind::Other);
        assert_eq!(now().len(), "2026-12-05 10:00:00".len());
    }
}
