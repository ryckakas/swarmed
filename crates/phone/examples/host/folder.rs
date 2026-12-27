//! Reading a folder into memory, once, as this starts. It is the only reading of the disk there is
//! here: what a phone asks for later is looked up by its name in what was read.

use std::collections::BTreeMap;
use std::fs::{self, DirEntry, File};
use std::io::Read;
use std::path::{Path, PathBuf};

/// How many files and folders one may have, and how many bytes in all: many times what a UI has, and
/// little enough that a wrong folder is not read for long.
const MOST_ENTRIES: usize = 1000;
const MOST_BYTES: u64 = 64 * 1024 * 1024;

/// The files of a folder by their names within it, `assets/index.js` for one.
pub(crate) type Files = BTreeMap<String, Vec<u8>>;

/// What is read, and what may still be.
struct Reading {
    files: Files,
    /// The folders that are not read yet, each with what the names of its files begin with.
    ahead: Vec<(PathBuf, String)>,
    entries_left: usize,
    bytes_left: u64,
}

/// Reads all files in `folder` and below it. A link in it is an error, as is all that is neither a
/// file nor a folder, so that nothing outside is ever handed out as if it were inside.
pub(crate) fn read(folder: &Path) -> Result<Files, String> {
    let mut reading = Reading {
        files: Files::new(),
        ahead: vec![(folder.to_path_buf(), String::new())],
        entries_left: MOST_ENTRIES,
        bytes_left: MOST_BYTES,
    };
    while let Some((folder, within)) = reading.ahead.pop() {
        for entry in fs::read_dir(&folder).map_err(|error| unread(&folder, &error))? {
            let entry = entry.map_err(|error| unread(&folder, &error))?;
            reading.takes(&entry, &within)?;
        }
    }
    Ok(reading.files)
}

impl Reading {
    fn takes(&mut self, entry: &DirEntry, within: &str) -> Result<(), String> {
        let path = entry.path();
        let left = self.entries_left.checked_sub(1);
        self.entries_left = left.ok_or_else(|| too_much(&path))?;
        let name = entry.file_name();
        let name = name
            .to_str()
            .ok_or_else(|| refused(&path, "has no name in UTF-8"))?;
        let name = format!("{within}{name}");
        // Of the entry itself, never of what a link leads to.
        let kind = entry.file_type().map_err(|error| unread(&path, &error))?;
        if kind.is_dir() {
            self.ahead.push((path, format!("{name}/")));
            return Ok(());
        }
        if !kind.is_file() {
            return Err(refused(&path, "is a link or no file, and none is followed"));
        }
        let bytes = self.bytes_of(&path)?;
        self.files.insert(name, bytes);
        Ok(())
    }

    fn bytes_of(&mut self, path: &Path) -> Result<Vec<u8>, String> {
        let file = File::open(path).map_err(|error| unread(path, &error))?;
        let mut bytes = Vec::new();
        // One more than may come, to see that there are more.
        let read = file.take(self.bytes_left + 1).read_to_end(&mut bytes);
        let read = read.map_err(|error| unread(path, &error))?;
        let left = u64::try_from(read)
            .ok()
            .and_then(|read| self.bytes_left.checked_sub(read));
        self.bytes_left = left.ok_or_else(|| too_much(path))?;
        Ok(bytes)
    }
}

fn unread(path: &Path, error: &std::io::Error) -> String {
    refused(path, &format!("cannot be read: {error}"))
}

fn too_much(path: &Path) -> String {
    refused(path, "is more than a folder may hold here")
}

fn refused(path: &Path, why: &str) -> String {
    format!("{} {why}", path.display())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use super::{MOST_ENTRIES, read};

    #[test]
    fn a_folder_is_read_with_those_below_it() {
        let folder = tempfile::tempdir().expect("a folder");
        fs::create_dir_all(folder.path().join("assets/deep")).expect("folders");
        fs::write(folder.path().join("index.html"), "page").expect("a file");
        fs::write(folder.path().join("assets/deep/a.js"), "script").expect("a file");
        let files = read(folder.path()).expect("it can be read");
        let names: Vec<&str> = files.keys().map(String::as_str).collect();
        assert_eq!(names, ["assets/deep/a.js", "index.html"]);
        assert_eq!(files["index.html"], b"page");
    }

    #[test]
    fn no_link_is_followed() {
        let outside = tempfile::tempdir().expect("a folder");
        fs::write(outside.path().join("secret.txt"), "secret").expect("a file");
        for to in [
            outside.path().join("secret.txt"),
            outside.path().to_path_buf(),
        ] {
            let folder = tempfile::tempdir().expect("a folder");
            symlink(to, folder.path().join("inside")).expect("a link");
            let said = read(folder.path()).expect_err("a link");
            assert!(said.contains("inside is a link"), "{said}");
        }
    }

    #[test]
    fn a_folder_that_holds_too_much_is_refused() {
        let folder = tempfile::tempdir().expect("a folder");
        for number in 0..=MOST_ENTRIES {
            fs::write(folder.path().join(number.to_string()), "").expect("a file");
        }
        let said = read(folder.path()).expect_err("too many files");
        assert!(
            said.ends_with("is more than a folder may hold here"),
            "{said}"
        );
    }
}
