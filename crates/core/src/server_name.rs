//! What agents are given Swarmed's own tool server as, and how they are told of it.
//!
//! - **Claude Code has it as [`SERVER_NAME`] alone,** which the user's own rules there go by, and
//!   which Claude Code makes a part of each tool's name.
//! - **Any other agent has it under a name of this installation's own:** that and eight characters
//!   after a `_`, made once for the data directory and the same in every session. So a rule in such
//!   an agent's own settings is written once. Which agent has which is
//!   [`Capabilities::plain_server_name`].
//! - **The name is in a file,** kept as Swarmed's keys are (`key_file.rs`): of two Swarmeds that
//!   make it at once the second takes the first one's, and one that cannot be used is an error
//!   rather than a reason to make another. It is no secret, and the user may read it there.
//! - **Agents are told the name they have.** Each text that names the server has [`PLACE`] where
//!   the name goes, and is filled in by itself: never the whole guidance, which has the user's own
//!   words in it.

use std::path::Path;

use crate::agents::Capabilities;
use crate::error::{Error, Result};
use crate::key_file::{self, Held};
use crate::pairing::{CODE_LETTERS, random_bytes};
use crate::paths::Paths;
use crate::toolserver::SERVER_NAME;

/// Where a text for agents names the server.
pub(crate) const PLACE: &str = "{server}";

/// How many characters an installation's own name has after [`SERVER_NAME`] and a `_`.
const LETTERS: usize = 8;

/// The most bytes that the file of the name has: the name, and the end of its line.
const LONGEST_FILE: usize = SERVER_NAME.len() + 1 + LETTERS + 1;

/// What an agent is given Swarmed's tool server as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ServerName {
    /// [`SERVER_NAME`] alone: Claude Code's.
    Plain,
    /// What agents other than Claude Code are given the server as: made once for this data
    /// directory, and the same in every session.
    Own(String),
}

impl ServerName {
    /// What an agent that can do what `can` says is given the server as. This installation's own
    /// name is made if there is none yet.
    pub(crate) fn of(can: &Capabilities, paths: &Paths) -> Result<Self> {
        if can.plain_server_name {
            return Ok(Self::Plain);
        }
        read_or_made(&paths.tool_server_name()).map(Self::Own)
    }

    /// The name as it is handed to the agent.
    pub(crate) fn as_str(&self) -> &str {
        match self {
            Self::Plain => SERVER_NAME,
            Self::Own(name) => name,
        }
    }

    /// The server as the agent is told of it, for [`PLACE`]: its name, and `what` it is. Claude
    /// Code is also told what it calls `tool`, which the text is about.
    pub(crate) fn told(&self, what: &str, tool: &str) -> String {
        match self {
            Self::Plain => {
                format!("`{SERVER_NAME}` {what} (in Claude Code: `mcp__{SERVER_NAME}__{tool}`)")
            }
            Self::Own(name) => format!("`{name}` {what}"),
        }
    }

    /// Whether `name` is this one or [`SERVER_NAME`], in capitals or not.
    pub(crate) fn is_own(&self, name: &str) -> bool {
        let same = |own: &str| name.eq_ignore_ascii_case(own);
        same(SERVER_NAME) || same(self.as_str())
    }
}

/// This installation's own name for the server, in the file at `path`, which is made with a new
/// one if it is not there.
fn read_or_made(path: &Path) -> Result<String> {
    let unusable = |reason| Error::ToolServerNameUnusable {
        path: path.to_path_buf(),
        reason,
    };
    let read = || key_file::read(path, LONGEST_FILE, known).map_err(unusable);
    if let Some(name) = read()? {
        return Ok(name);
    }
    key_file::put_if_none(path, format!("{}\n", new_name()?).as_bytes())?;
    // Another process may have made it meanwhile, so the one that is there counts.
    read()?.ok_or_else(|| unusable("it was gone again as soon as it was made".to_string()))
}

/// A new name: each random byte picks one of the 32 letters by its last five bits.
fn new_name() -> Result<String> {
    let letters = CODE_LETTERS.as_bytes();
    let picked = |byte: u8| char::from(letters[usize::from(byte & 31)]).to_ascii_lowercase();
    let own: String = random_bytes(LETTERS)?.into_iter().map(picked).collect();
    Ok(format!("{SERVER_NAME}_{own}"))
}

/// The name that `held`, what a file has, is, or why it is none.
fn known(held: &[u8]) -> Held<String> {
    let name = std::str::from_utf8(held).unwrap_or_default().trim_end();
    let own = name
        .strip_prefix(SERVER_NAME)
        .and_then(|rest| rest.strip_prefix('_'));
    let made_here = |letter: char| {
        CODE_LETTERS.contains(letter.to_ascii_uppercase()) && !letter.is_ascii_uppercase()
    };
    if own.is_some_and(|own| own.len() == LETTERS && own.chars().all(made_here)) {
        Ok(name.to_string())
    } else {
        Err(format!(
            "it does not hold `{SERVER_NAME}_` and {LETTERS} characters as Swarmed makes them"
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::sync::{Arc, Barrier};

    use super::*;

    /// Where the name is, in a directory of its own that is not there yet.
    fn place() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("data/tool-server.name");
        (dir, path)
    }

    #[test]
    fn the_name_is_made_once_and_read_from_then_on() {
        let (_dir, path) = place();
        let made = read_or_made(&path).expect("makes one");
        assert_eq!(known(made.as_bytes()), Ok(made.clone()));
        assert_eq!(read_or_made(&path).expect("reads it"), made);
        let file = std::fs::read_to_string(&path).expect("is there");
        assert_eq!(file, format!("{made}\n"));
        let permissions = path.metadata().expect("is there").permissions();
        assert_eq!(permissions.mode() & 0o777, 0o600);
        // Another data directory has another.
        let (_dir, elsewhere) = place();
        assert_ne!(read_or_made(&elsewhere).expect("makes one"), made);
    }

    fn made_with_others(start: &Barrier, path: &Path) -> String {
        start.wait();
        read_or_made(path).expect("makes or reads it")
    }

    #[test]
    fn those_that_make_it_at_once_all_have_the_same() {
        let (_dir, path) = place();
        let start = Arc::new(Barrier::new(8));
        let makers = [(); 8].map(|()| {
            let (start, path) = (Arc::clone(&start), path.clone());
            std::thread::spawn(move || made_with_others(&start, &path))
        });
        let made = BTreeSet::from(makers.map(|maker| maker.join().expect("ends")));
        assert_eq!(made.len(), 1, "{made:?}");
    }

    #[test]
    fn a_file_that_holds_no_such_name_is_an_error_and_stays_as_it_is() {
        for held in [
            "",
            "swarmed",
            "swarmed_",
            "swarmed_k7m2qd9",
            "swarmed_k7m2qd9xy",
            "swarmed_K7M2QD9X",
            "swarmed_k7m2qd90",
            "swarmed-k7m2qd9x",
            "other_k7m2qd9x",
            "swarmed_k7m2 d9x",
            "swarmed_k7m2qd9x\nswarmed_k7m2qd9x",
        ] {
            let (_dir, path) = place();
            std::fs::create_dir_all(path.parent().expect("has one")).expect("makes it");
            std::fs::write(&path, held).expect("writes");
            let read = read_or_made(&path);
            assert!(
                matches!(&read, Err(Error::ToolServerNameUnusable { path: at, .. }) if *at == path),
                "{held:?}: {read:?}"
            );
            assert_eq!(std::fs::read_to_string(&path).expect("is there"), held);
        }
        let as_it_is_saved = known(b"swarmed_k7m2qd9x\n");
        assert_eq!(as_it_is_saved, Ok("swarmed_k7m2qd9x".to_string()));
    }
}
