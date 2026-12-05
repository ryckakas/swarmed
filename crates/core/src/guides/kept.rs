//! Where guides are kept: one file per pull request, `guides/<project>/<number>.json` in the
//! data directory, for the user alone, and gone with the repository.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;

use super::Guide;
use crate::pasted::private_folder;
use crate::{Core, Result};

impl Core {
    /// The file the guide to pull request `number` of `project` is kept in.
    fn guide_file(&self, project: &str, number: u64) -> PathBuf {
        self.paths.guides(project).join(format!("{number}.json"))
    }

    /// The guide kept for pull request `number` of `project`; none when there is none, or
    /// what is there cannot be read as one, as one an older or newer Swarmed broke.
    pub(super) fn kept_guide(&self, project: &str, number: u64) -> Option<Guide> {
        let text = std::fs::read_to_string(self.guide_file(project, number)).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// Keeps `guide` for pull request `guide.number` of `project`, in place of the one kept
    /// before. Written beside it first, then renamed over it, so that the one kept stays whole
    /// until the new one is. Its folders are the user's alone, and so is the file.
    pub(super) fn keep_guide(&self, project: &str, guide: &Guide) -> Result<()> {
        let folder = self.paths.guides(project);
        private_folder(&folder)?;
        let file = self.guide_file(project, guide.number);
        let new = folder.join(format!("{}.json.new", guide.number));
        let text = serde_json::to_string_pretty(guide)?;
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true).mode(0o600);
        let mut written = options.open(&new)?;
        written.write_all(text.as_bytes())?;
        written.sync_all()?;
        std::fs::rename(&new, &file)?;
        Ok(())
    }

    /// Removes every guide kept for `project`, as it is removed.
    pub(crate) fn forget_guides(&self, project: &str) -> Result<()> {
        match std::fs::remove_dir_all(self.paths.guides(project)) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }
}
