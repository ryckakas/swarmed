//! Files the user points an agent at with a message, and the message that carries them, the
//! sessions it mentions (`mentions.rs`), the pull requests and issues (`github_mentions.rs`) and
//! the elements of pages picked in the task's browser (`browser/pick.rs`).
//!
//! Nothing is uploaded or copied: the agent runs on this machine and can read the files where
//! they are. Attaching one is telling the agent its path, in a form every front end writes the
//! same way and can read back to show the files as such.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use crate::agent::Auth;
use crate::error::{Error, Result};
use crate::sessions::Origin;
use crate::{Core, QueuedMessage, pasted};

/// The line that opens the list of attached files in a message.
pub const ATTACHED_FILES: &str = "Attached files:";

/// `text` with `files` listed under it, as the message the agent is sent.
///
/// Each file has to be named by its whole path and be there, so that a slip is caught here and
/// not left for the agent to puzzle over. A message needs words or files: one with neither is
/// refused.
pub fn with_files(text: &str, files: &[PathBuf]) -> Result<String> {
    let text = text.trim();
    if files.is_empty() {
        return if text.is_empty() {
            Err(Error::EmptyMessage)
        } else {
            Ok(text.to_string())
        };
    }
    if let Some(missing) = files
        .iter()
        .find(|file| !(file.is_absolute() && file.exists()))
    {
        return Err(Error::NoSuchAttachment(missing.clone()));
    }
    let mut message = String::from(text);
    if !message.is_empty() {
        message.push_str("\n\n");
    }
    message.push_str(ATTACHED_FILES);
    for file in files {
        // Writing to a `String` cannot fail.
        write!(message, "\n- {}", file.display()).ok();
    }
    Ok(message)
}

/// Where the list of attached files [`with_files`] wrote under a message starts: at the last
/// line that is its heading alone.
fn list_start(message: &str) -> Option<usize> {
    let heading = |&(at, _): &(usize, &str)| {
        let starts_line = at == 0 || message[..at].ends_with('\n');
        let rest = &message[at + ATTACHED_FILES.len()..];
        starts_line && (rest.is_empty() || rest.starts_with('\n'))
    };
    let (at, _) = message.rmatch_indices(ATTACHED_FILES).find(heading)?;
    Some(at)
}

/// `message` without the pasted images of its list of attached files, and those images in the
/// order they were listed. A pasted image is a file right in `folder`, a session's own, named
/// as pasted images are (`pasted.rs`): an image a tool returned is kept there too, and stays
/// in the list as any other file. A list left with no file goes too. A message that lists none
/// comes back as it is.
pub(crate) fn without_pasted(message: &str, folder: &Path) -> (String, Vec<PathBuf>) {
    let pasted_in = |line: &str| {
        let path = Path::new(line.strip_prefix("- ")?);
        let name = path.file_name()?.to_str()?;
        (path.parent() == Some(folder) && pasted::is_pasted_name(name)).then(|| path.to_path_buf())
    };
    let Some(start) = list_start(message) else {
        return (message.to_string(), Vec::new());
    };
    let (words, list) = message.split_at(start);
    let (pasted, kept): (Vec<&str>, Vec<&str>) = list
        .lines()
        .skip(1)
        .partition(|line| pasted_in(line).is_some());
    if pasted.is_empty() {
        return (message.to_string(), Vec::new());
    }
    let mut text = words.trim_end().to_string();
    let kept: Vec<&str> = kept.into_iter().filter(|line| !line.is_empty()).collect();
    if !kept.is_empty() {
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(ATTACHED_FILES);
        for line in kept {
            text.push('\n');
            text.push_str(line);
        }
    }
    (text, pasted.into_iter().filter_map(pasted_in).collect())
}

/// What a message points the agent at besides its words.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Attached {
    /// Files and folders, each by its whole path, listed under the message.
    pub files: Vec<PathBuf>,
    /// Sessions the agent is to read what it needs of, by id, listed under the words and
    /// before the files (`mentions.rs`).
    pub sessions: Vec<i64>,
    /// Pull requests and issues of the session's repository, by number, listed after the
    /// sessions and before the files (`github_mentions.rs`). Each has to have been read first
    /// ([`Core::project_github_read`]), so that sending waits on nothing.
    pub github: Vec<u64>,
    /// Elements picked for the session in the task's browser, by number, listed after the
    /// pull requests and issues and before the files ([`Core::browser_pick`]).
    pub elements: Vec<u64>,
}

impl Attached {
    /// `files` and nothing else.
    #[must_use]
    pub fn files(files: &[PathBuf]) -> Self {
        Self {
            files: files.to_vec(),
            ..Self::default()
        }
    }

    /// Whether the message points at nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
            && self.sessions.is_empty()
            && self.github.is_empty()
            && self.elements.is_empty()
    }
}

impl Core {
    /// Sends `text`, with what is `attached` listed under it, to a session, starting its agent
    /// first if it is not running.
    ///
    /// A message that cannot be sent as it is, such as one naming a file that is not there, a
    /// session this one cannot read, a pull request that was not read or an element not picked
    /// for it, is refused before the agent is started. Must be called
    /// from within a tokio runtime.
    pub fn session_message(
        &self,
        id: i64,
        text: &str,
        attached: &Attached,
        auth: Auth,
    ) -> Result<()> {
        let message = self.message_for(id, text, attached)?;
        // One of the agent's own commands that Swarmed shows, asks about or refuses is not
        // a message to it, and most need no agent started.
        if self.command_taken(id, &message, Some(auth.clone()))? {
            return Ok(());
        }
        self.send_starting((id, auth), &message, &Origin::default())
            .map(drop)
    }

    /// Sends `text`, with what is `attached` listed under it, now: a turn under way is stopped
    /// and it goes when that turn has ended, ahead of anything waiting. Must be called from
    /// within a tokio runtime.
    pub fn session_message_now(
        &self,
        id: i64,
        text: &str,
        attached: &Attached,
        auth: Auth,
    ) -> Result<()> {
        self.session_send_text_now(id, &self.message_for(id, text, attached)?, auth)
    }

    /// Adds `text`, with what is `attached` listed under it, to the end of the session's queue
    /// and returns the queue.
    pub fn session_enqueue_message(
        &self,
        id: i64,
        text: &str,
        attached: &Attached,
    ) -> Result<Vec<QueuedMessage>> {
        self.session_enqueue(id, &self.message_for(id, text, attached)?)
    }

    /// Gives a waiting message new words and what is `attached`, listed under them as when it
    /// was queued, and returns the queue. No words and nothing attached take the message out.
    /// A message that cannot be sent as it is ends the edit as it was, as
    /// [`Core::session_queue_edit`] does with a refused command.
    pub fn session_queue_edit_message(
        &self,
        id: i64,
        message: u64,
        text: &str,
        attached: &Attached,
    ) -> Result<Vec<QueuedMessage>> {
        if text.trim().is_empty() && attached.is_empty() {
            return self.session_queue_edit(id, message, "");
        }
        match self.message_for(id, text, attached) {
            Ok(composed) => self.session_queue_edit(id, message, &composed),
            Err(error) => {
                // As an edit that is refused: over, and a send owed meanwhile goes now.
                self.session_queue_let_go(id, message).ok();
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_listed_under_the_message_by_their_whole_paths() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (one, two) = (dir.path().join("a b.png"), dir.path().join("notes.md"));
        std::fs::write(&one, "").expect("writes");
        std::fs::write(&two, "").expect("writes");
        let message = with_files(" look at these ", &[one.clone(), two.clone()]).expect("valid");
        assert_eq!(
            message,
            format!(
                "look at these\n\nAttached files:\n- {}\n- {}",
                one.display(),
                two.display()
            )
        );
        // Files alone are a message; a folder is as good as a file.
        let alone = with_files("", &[dir.path().to_path_buf()]).expect("valid");
        assert_eq!(
            alone,
            format!("Attached files:\n- {}", dir.path().display())
        );
        assert_eq!(with_files("just words", &[]).expect("valid"), "just words");
    }

    #[test]
    fn pasted_images_and_only_those_are_taken_out_of_the_list_of_attached_files() {
        let folder = Path::new("/data/attachments/7");
        let message = "look\n\nAttached files:\n- /data/attachments/7/pasted-1.png\n- \
                       /repo/notes.md\n- /data/attachments/7/pasted-2.gif\n- \
                       /data/attachments/8/pasted-1.png\n- /data/attachments/7/deeper/x.png";
        let (text, pasted) = without_pasted(message, folder);
        assert_eq!(
            text,
            "look\n\nAttached files:\n- /repo/notes.md\n- /data/attachments/8/pasted-1.png\n- \
             /data/attachments/7/deeper/x.png"
        );
        assert_eq!(
            pasted,
            [folder.join("pasted-1.png"), folder.join("pasted-2.gif")]
        );
        // A list left empty goes with them, and so do the blank lines before it.
        let only = "see\n\nAttached files:\n- /data/attachments/7/pasted-1.png";
        assert_eq!(
            without_pasted(only, folder),
            ("see".to_string(), vec![folder.join("pasted-1.png")])
        );
        let alone = "Attached files:\n- /data/attachments/7/pasted-1.png";
        assert_eq!(without_pasted(alone, folder).0, "");
        // A message with no pasted image, or no list, comes back as it is; so does a heading
        // that is only words in a line. An image a tool returned, kept in the same folder, is
        // no pasted image, and neither is a file named otherwise.
        for same in [
            "words only",
            "Attached files:\n- /repo/notes.md",
            "Attached files:\n- /data/attachments/7/tool-x-1.png",
            "Attached files:\n- /data/attachments/7/notes.png",
            "Attached files: none\n- /data/attachments/7/pasted-1.png",
        ] {
            assert_eq!(without_pasted(same, folder), (same.to_string(), vec![]));
        }
    }

    #[test]
    fn a_file_that_is_not_there_or_not_fully_named_is_refused() {
        let dir = tempfile::tempdir().expect("temp dir");
        let missing = dir.path().join("nope.txt");
        assert!(matches!(
            with_files("x", std::slice::from_ref(&missing)),
            Err(Error::NoSuchAttachment(path)) if path == missing
        ));
        assert!(matches!(
            with_files("x", &[PathBuf::from("relative.txt")]),
            Err(Error::NoSuchAttachment(_))
        ));
        assert!(matches!(with_files("  ", &[]), Err(Error::EmptyMessage)));
    }
}
