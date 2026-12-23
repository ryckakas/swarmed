//! What a failed check reported, read when the user looks at the failure, or when the failure
//! is sent to the task's agent by itself.
//!
//! The pull request card says what a failed check found under how many failed. GitHub keeps
//! that in the check run, not in what `gh pr view` prints:
//!
//! - **Read on demand, or to be sent.** The window asks when its card shows a failure, once
//!   per head commit and failure, and the command line when asked
//!   ([`Core::task_pull_check_summaries`]). With sending by itself on
//!   (`Settings::fix_pull_requests`), the house's follower reads those of the failed checks it
//!   is about to send, once per head commit and failure, only then (`pull_fixes.rs`). Nothing
//!   else reads it on a timer, and it is never kept: [`Check::summary`] is filled only here,
//!   never taken in with a reading (`following.rs`), so it is no news and not in `tasks.pull`.
//! - **From the check run itself.** A check's address names its check run: a GitHub Actions
//!   job's, `…/actions/runs/<run>/job/<id>`, whose job id is its check run's, or another app's,
//!   `…/<owner>/<name>/runs/<id>`. `gh api …/check-runs/<id>` gives the run's `output`: its
//!   title, else its summary. Where both are empty, as for every Actions job, its annotations
//!   are read, and of those at the failure level the first that names a file is taken, else
//!   the first: GitHub's own note that a step's process exited names none. A check whose
//!   address names no check run (a commit status, another CI) has none; GraphQL's
//!   `databaseId` would be a way to its run some day.
//! - **Each check on its own.** At most [`MAX_SUMMARIES`] failed checks that name a run are
//!   read, at the same time; a call that fails costs only its check.
//! - **The repository named exactly.** The calls name the repository and host of the pull
//!   request's own address (`reviews/repository.rs`), so a fork's remote or a GitHub
//!   Enterprise server reads the right one.
//! - **Anyone's text.** A check's output is written by whoever runs CI on the repository, a
//!   fork's pull request included. It is cut to one line of plain text ([`one_line`]): colour,
//!   control characters and direction marks taken out, Markdown left as written, at most
//!   [`SUMMARY_CHARS`] characters, cut at a word. Front ends draw it as text only, never as
//!   Markdown or HTML, and nothing in it becomes a link. It is handed to an agent only with
//!   sending by itself on, and only inside a data tag it cannot close, as all of GitHub's text
//!   sent so is (`pull_fixes/told.rs`); the failure the user sends to a session
//!   (`Core::task_pull_failure`) stays without it.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use tokio::task::JoinSet;

use crate::following::{MAX_LOGS, actions_job};
use crate::merging::{gh_in, refused};
use crate::plain_text::plain;
use crate::pulls::{Check, CheckOutcome, ask_gh};
use crate::reviews::GitHubRepo;
use crate::{Core, Result};

/// Reads into each of `failed`, checks of pull request `number` at `url`, what it reported
/// ([`Check::summary`]), for the first [`MAX_SUMMARIES`] that name a check run, all at once, in
/// the repository the pull request's address names. Refused when that address names none and
/// one was to be read. For [`Core::task_pull_check_summaries`], and for a failure sent to the
/// task's agent by itself (`pull_fixes.rs`).
pub(crate) async fn summaries_read(
    gh: &Path,
    dir: &Path,
    (number, url): (u64, &str),
    failed: &mut [Check],
) -> Result<()> {
    let reads = to_read(failed);
    if reads.is_empty() {
        return Ok(());
    }
    let repo = GitHubRepo::of_pull_url(url).ok_or_else(|| {
        refused(format!(
            "`gh` named no repository for #{number}, only the address `{url}`"
        ))
    })?;
    read_all(gh, dir, &repo, failed, reads).await;
    Ok(())
}

/// How many failed checks' summaries are read at once, at most: as many as a message about
/// them holds logs.
const MAX_SUMMARIES: usize = MAX_LOGS;

/// How many characters a summary holds, at most.
const SUMMARY_CHARS: usize = 200;

/// The path GitHub gives an annotation about the workflow run itself, which names no file.
const NO_FILE: &str = ".github";

/// A check run as `gh api …/check-runs/<id>` prints it: only its output is read.
#[derive(Debug, Default, Deserialize)]
struct RawRun {
    #[serde(default)]
    output: Option<RawOutput>,
}

/// What a check run says of itself. Its long text is in that too, and never read.
#[derive(Debug, Default, Deserialize)]
struct RawOutput {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    annotations_count: Option<u64>,
}

/// One annotation of a check run, as `gh api …/check-runs/<id>/annotations` prints it.
#[derive(Debug, Default, Deserialize)]
struct RawAnnotation {
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    start_line: Option<u64>,
    #[serde(default)]
    annotation_level: Option<String>,
    #[serde(default)]
    message: Option<String>,
}

/// The id of the check run a check's address names: a GitHub Actions job's
/// (`…/actions/runs/<run>/job/<id>`) or another app's (`…/<owner>/<name>/runs/<id>`). Digits
/// only, so that it names nothing else in a REST path.
fn check_run_id(url: &str) -> Option<&str> {
    if let Some((_, job)) = actions_job(url) {
        return Some(job);
    }
    let (_, rest) = url.split_once("://")?;
    let (_, path) = rest.split_once('/')?;
    let path = path.split(['?', '#']).next()?.trim_end_matches('/');
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    match path.split('/').collect::<Vec<_>>().as_slice() {
        [owner, name, "runs", id] if !owner.is_empty() && !name.is_empty() && digits(id) => {
            Some(id)
        }
        _ => None,
    }
}

/// Whether `c` turns the direction text is drawn in, which can make a line read otherwise than
/// it is written.
pub(crate) fn turns_direction(c: char) -> bool {
    matches!(
        c,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

/// `text` as one line of plain text: without colour, control characters or direction marks,
/// each run of spaces and line ends made one space, and at most [`SUMMARY_CHARS`] characters,
/// cut at a word with `…` after. Markdown is left as written, as it is drawn as text.
fn one_line(text: &str) -> String {
    // A summary is no terminal's output: a control character in it parts words, so it is made a
    // space before `plain`, which would drop it, or at a carriage return go back over the line.
    let spaced: String = text
        .chars()
        .map(|c| {
            if c.is_control() && !matches!(c, '\u{1b}' | '\n' | '\t') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let cleaned: String = plain(&spaced)
        .chars()
        .map(|c| {
            if c.is_control() || turns_direction(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let line = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    cut_at_word(&line, SUMMARY_CHARS)
}

/// `line`, or as much of it as fits in `most` characters with `…` after, cut after a whole
/// word where one ends past the middle.
fn cut_at_word(line: &str, most: usize) -> String {
    let chars: Vec<char> = line.chars().collect();
    if chars.len() <= most {
        return line.to_string();
    }
    // One character is left for the `…`.
    let room = most - 1;
    let whole = chars.get(room) == Some(&' ');
    let mut kept: String = chars[..room].iter().collect();
    let space =
        (kept.rfind(' ')).filter(|&space| !whole && kept[..space].chars().count() > most / 2);
    if let Some(space) = space {
        kept.truncate(space);
    }
    format!("{}…", kept.trim_end())
}

/// What a check run's output says of it in a line: its title, else its summary.
fn from_output(output: &RawOutput) -> Option<String> {
    [&output.title, &output.summary]
        .into_iter()
        .flatten()
        .map(|text| one_line(text))
        .find(|line| !line.is_empty())
}

/// The file an annotation is about, if it names one: GitHub puts one about the run itself at
/// `.github`.
fn file_of(annotation: &RawAnnotation) -> Option<&str> {
    let path = annotation.path.as_deref()?.trim();
    (!path.is_empty() && path != NO_FILE).then_some(path)
}

/// What a check run's annotations say of its failure in a line: of those at the failure level,
/// the first that names a file, with its path and line, else the first.
fn from_annotations(annotations: &[RawAnnotation]) -> Option<String> {
    let said = |annotation: &&RawAnnotation| {
        annotation.annotation_level.as_deref() == Some("failure")
            && annotation
                .message
                .as_deref()
                .is_some_and(|m| !m.trim().is_empty())
    };
    let failures: Vec<&RawAnnotation> = annotations.iter().filter(said).collect();
    let named = failures
        .iter()
        .find(|annotation| file_of(annotation).is_some());
    let picked = named.or_else(|| failures.first())?;
    let message = picked.message.as_deref().unwrap_or_default();
    let line = match (file_of(picked), picked.start_line) {
        (Some(path), Some(at)) => format!("{path}:{at}: {message}"),
        (Some(path), None) => format!("{path}: {message}"),
        (None, _) => message.to_string(),
    };
    Some(one_line(&line)).filter(|line| !line.is_empty())
}

/// Of `failed`, the first [`MAX_SUMMARIES`] that name a check run: each by its place among
/// them, with its run's id.
fn to_read(failed: &[Check]) -> Vec<(usize, String)> {
    let named = |(at, check): (usize, &Check)| {
        let id = check_run_id(check.url.as_deref()?)?;
        Some((at, id.to_string()))
    };
    (failed.iter().enumerate())
        .filter_map(named)
        .take(MAX_SUMMARIES)
        .collect()
}

/// What `gh api <path>` printed on `repo`'s host, if it answered.
async fn ask_api(gh: &Path, dir: &Path, repo: &GitHubRepo, path: &str) -> Option<String> {
    let args = repo.api_args(&[path]);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    ask_gh(gh, dir, &args).await.ok()
}

/// What check run `id` of `repo` reported, if `gh` says: its output, else its annotations.
async fn summary_of(gh: PathBuf, dir: PathBuf, repo: GitHubRepo, id: String) -> Option<String> {
    let run = format!("repos/{}/{}/check-runs/{id}", repo.owner, repo.name);
    let printed = ask_api(&gh, &dir, &repo, &run).await?;
    let read: RawRun = serde_json::from_str(&printed).ok()?;
    let output = read.output.unwrap_or_default();
    if let Some(said) = from_output(&output) {
        return Some(said);
    }
    if output.annotations_count == Some(0) {
        return None;
    }
    let printed = ask_api(&gh, &dir, &repo, &format!("{run}/annotations")).await?;
    let annotations: Vec<RawAnnotation> = serde_json::from_str(&printed).ok()?;
    from_annotations(&annotations)
}

/// Reads what each of `failed` that `reads` names reported, all at the same time, each in its
/// place.
async fn read_all(
    gh: &Path,
    dir: &Path,
    repo: &GitHubRepo,
    failed: &mut [Check],
    reads: Vec<(usize, String)>,
) {
    let mut reading = JoinSet::new();
    for (at, id) in reads {
        let read = summary_of(gh.to_path_buf(), dir.to_path_buf(), repo.clone(), id);
        reading.spawn(async move { (at, read.await) });
    }
    while let Some(read) = reading.join_next().await {
        // One that could not finish costs only its check.
        let Ok((at, summary)) = read else {
            continue;
        };
        if let Some(check) = failed.get_mut(at) {
            check.summary = summary;
        }
    }
}

impl Core {
    /// The failed checks of the pull request of the branch a task's worktree is on, as last
    /// read, each with what it reported where that could be read ([`Check::summary`]): for a
    /// front end to show under what failed, when it shows it. Read now through the user's own
    /// `gh`, never kept, and told to no agent. Refused when `gh` is not installed or the task
    /// has no pull request; none when no check failed.
    pub async fn task_pull_check_summaries(&self, project: &str, name: &str) -> Result<Vec<Check>> {
        let (_, task) = self.repo_task(project, name)?;
        let gh = gh_in(&self.tool_dirs)?;
        let pull = self.pull_known(&gh, &task).await?;
        let mut failed: Vec<Check> = (pull.checks.into_iter())
            .filter(|check| check.outcome == CheckOutcome::Failed)
            .collect();
        let pull_request = (pull.number, pull.url.as_str());
        summaries_read(&gh, &task.worktree_path, pull_request, &mut failed).await?;
        Ok(failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_run_is_found_by_its_address() {
        let job = "https://github.com/o/r/actions/runs/123/job/456";
        assert_eq!(check_run_id(job), Some("456"));
        assert_eq!(check_run_id(&format!("{job}?pr=7")), Some("456"));
        // Another app's check run, as CodeQL's, on an Enterprise server too.
        assert_eq!(check_run_id("https://github.com/o/r/runs/789"), Some("789"));
        assert_eq!(check_run_id("https://ghe.corp/t/api/runs/9/#x"), Some("9"));
        for none in [
            // A workflow run is no check run.
            "https://github.com/o/r/actions/runs/123",
            "https://github.com/o/r/runs/12x",
            "https://github.com/o/r/runs/",
            "https://github.com/o/runs/1",
            "https://github.com/o/r/pull/1/runs/2",
            // A commit status, or another CI.
            "https://cov.example/1",
            "https://ci.example/o/r/build/5",
            "",
        ] {
            assert_eq!(check_run_id(none), None, "{none}");
        }
    }

    #[test]
    fn a_summary_is_one_line_of_plain_text_cut_at_a_word() {
        let said = "\u{1b}[31m2 of 148\u{1b}[0m tests\r\n\tfailed in **auth/session.test.ts**";
        assert_eq!(
            one_line(said),
            "2 of 148 tests failed in **auth/session.test.ts**"
        );
        // A direction mark could make it read otherwise than it is written.
        assert_eq!(one_line("abc\u{202E}fed\u{2066}x\u{7}"), "abc fed x");
        assert_eq!(one_line(" \n "), "");
        assert_eq!(one_line("a\u{c}b one\rtwo"), "a b one two");
        // Cut inside a word: back to where the word before it ends.
        let cut = one_line(&"words ".repeat(60));
        assert_eq!(cut.chars().count(), 198, "{cut}");
        assert!(cut.ends_with(" words…"), "{cut}");
        // Cut where a word ends anyway: the word is kept whole.
        let cut = one_line(&"word ".repeat(60));
        assert_eq!(cut.chars().count(), SUMMARY_CHARS, "{cut}");
        assert!(cut.ends_with(" word…"), "{cut}");
        // One long word, as a path, is cut where it has to be.
        let long = "p".repeat(500);
        let cut = one_line(&format!("at {long}"));
        assert_eq!(cut.chars().count(), SUMMARY_CHARS);
        assert!(cut.starts_with("at ppp") && cut.ends_with('…'));
        let fits = "f".repeat(SUMMARY_CHARS);
        assert_eq!(one_line(&fits), fits);
    }

    fn output(title: Option<&str>, summary: Option<&str>) -> RawOutput {
        RawOutput {
            title: title.map(str::to_string),
            summary: summary.map(str::to_string),
            annotations_count: None,
        }
    }

    #[test]
    fn a_check_runs_title_comes_before_its_summary() {
        let both = output(Some("1 new alert"), Some("[View alerts](/o/r/security)"));
        assert_eq!(from_output(&both).as_deref(), Some("1 new alert"));
        let summary = output(Some("  "), Some("Build failed:\n\nmissing `;`"));
        assert_eq!(
            from_output(&summary).as_deref(),
            Some("Build failed: missing `;`")
        );
        assert_eq!(from_output(&output(None, None)), None);
        let read: RawRun = serde_json::from_str(
            r#"{"output": {"title": null, "summary": null, "annotations_count": 1}}"#,
        )
        .expect("an Actions job's run is read");
        assert_eq!(from_output(&read.output.unwrap_or_default()), None);
    }

    fn annotations(printed: &str) -> Vec<RawAnnotation> {
        serde_json::from_str(printed).expect("annotations are read")
    }

    #[test]
    fn an_annotation_that_names_a_file_comes_before_githubs_own() {
        // As GitHub gives them for a job whose step failed: its note names no file.
        let exited = r#"{"path": ".github", "start_line": 76, "annotation_level": "failure",
            "message": "Process completed with exit code 101.", "title": ""}"#;
        let notice = r#"{"path": ".github", "start_line": 1, "annotation_level": "notice",
            "message": "Due to capacity constraints, jobs may queue longer."}"#;
        let only = annotations(&format!("[{notice}, {exited}]"));
        assert_eq!(
            from_annotations(&only).as_deref(),
            Some("Process completed with exit code 101.")
        );
        let test = r#"{"path": "src/auth.rs", "start_line": 42, "annotation_level": "failure",
            "message": "assertion failed:\n  left: 1\n right: 2"}"#;
        let both = annotations(&format!("[{exited}, {test}]"));
        assert_eq!(
            from_annotations(&both).as_deref(),
            Some("src/auth.rs:42: assertion failed: left: 1 right: 2")
        );
        let lineless = r#"[{"path": "Cargo.lock", "annotation_level": "failure",
            "message": "yanked"}]"#;
        assert_eq!(
            from_annotations(&annotations(lineless)).as_deref(),
            Some("Cargo.lock: yanked")
        );
        let warned = r#"[{"path": "a.rs", "annotation_level": "warning", "message": "unused"},
            {"path": "b.rs", "annotation_level": "failure", "message": " "}]"#;
        assert_eq!(from_annotations(&annotations(warned)), None);
        assert_eq!(from_annotations(&[]), None);
    }

    fn failed(name: &str, url: Option<&str>) -> Check {
        Check {
            name: name.to_string(),
            workflow: None,
            outcome: CheckOutcome::Failed,
            url: url.map(str::to_string),
            required: None,
            summary: None,
        }
    }

    #[test]
    fn only_the_first_failed_checks_that_name_a_run_are_read() {
        let job = |id: u32| format!("https://github.com/o/r/actions/runs/1/job/{id}");
        let mut checks = vec![
            failed("coverage", Some("https://cov.example/1")),
            failed("bare", None),
        ];
        checks.extend((1..=7).map(|id| failed(&format!("job {id}"), Some(&job(id)))));
        let read: Vec<(usize, String)> = to_read(&checks);
        let ids: Vec<&str> = read.iter().map(|(_, id)| id.as_str()).collect();
        assert_eq!(ids, ["1", "2", "3", "4", "5"]);
        assert_eq!(read[0].0, 2, "by its place among the failed");
    }
}
