//! Writing a file of the user's whole or not at all.
//!
//! `std::fs::write` empties a file and then fills it. Whoever reads in between finds it empty,
//! which for most of Swarmed's configuration is a valid file with everything at its default: the
//! way in for phones took that for the user's no, and closed. And a write that breaks off, as on
//! a full disk, leaves the user with half a file or none.
//!
//! So the text goes into a new file beside the one there is, onto the disk, and that then takes
//! the other's place in one step. Until then the old file is as it was, and whoever has it open
//! reads it to its end.
//!
//! What a plain write leaves alone stays as it is here too:
//!
//! - **A link stays a link**: what it leads to is replaced, or made if it is not there yet.
//! - **The permissions, the owner and the group stay.** A file that was not there gets those any
//!   new file gets, and not the ones of a temporary file, which only its owner may read.
//! - **A file that may not be written is refused** by [`write()`], as a plain write refuses it:
//!   whoever made it read-only meant that. The folder alone decides whether it can be swapped, so
//!   [`replace()`] does not ask, and goes through where a plain write would not.
//!
//! The rest does not stay, since it is a new file that has the name from then on:
//!
//! - A file with several names (hard links) is swapped under this one alone, and the others keep
//!   the old text.
//! - An access list of the file's own, extended attributes such as Finder's tags, and flags
//!   (`chflags`) are gone.
//! - The time it was made is that of the save.
//!
//! **Where a file cannot be swapped it is written in place**, as `std::fs::write` does, since a
//! save must not fail for the way it is done: in a folder where nothing can be made, for a file
//! that is mounted by itself, or one whose owner cannot be kept. Only for that. If the new file
//! cannot be filled, nothing is written in place: on a full disk that would cost the old file too.
//!
//! A process that is killed in between can leave the new file behind, as `.tmp` and six letters. It
//! has no ending, so nothing takes it for configuration (`elsewhere.rs`).

use std::fs::{File, Metadata, OpenOptions, Permissions};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt, fchown};
use std::path::{Path, PathBuf};

use rustix::io::Errno;
use tempfile::NamedTempFile;

/// How many links are followed, one after the other: as many as Linux does, and more than macOS.
const MOST_LINKS: usize = 40;

/// What any new file may be, before the umask takes from it.
const NEW_FILE: u32 = 0o666;

/// How a disk may say that it does not know a request. The standard library has no kind of error
/// for it.
const REQUEST_NOT_KNOWN: i32 = Errno::NOTTY.raw_os_error();

/// Puts `text` into the file at `path`, whole or not at all, unless the file is there and may not
/// be written. Its folder has to be there.
pub(crate) fn write(path: &Path, text: &str) -> io::Result<()> {
    // Opened as a plain write would, but for emptying it.
    match OpenOptions::new().write(true).open(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => replace(path, text),
    }
}

/// Puts `text` in place of the file at `path`, whole or not at all, also where that is read-only.
/// Its folder has to be there.
pub(crate) fn replace(path: &Path, text: &str) -> io::Result<()> {
    replace_with(path, text, |new| new.write_all(text.as_bytes()))
}

/// [`replace()`], where `fill` writes the new file, so that a test can have that fail.
fn replace_with(
    path: &Path,
    text: &str,
    fill: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let in_place = || std::fs::write(path, text);
    let old = match std::fs::metadata(path) {
        Ok(old) => Some(old),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    // Such as a device a link leads to, which nothing may take the place of.
    if old.as_ref().is_some_and(|old| !old.is_file()) {
        return in_place();
    }
    let target = followed(path)?;
    let Some(mut new) = unless_unswappable(new_beside(&target, old.as_ref()))? else {
        return in_place();
    };
    fill(new.as_file_mut())?;
    on_the_disk(new.as_file())?;
    let swapped = new.persist(&target).map_err(|refused| refused.error);
    match unless_unswappable(swapped)? {
        Some(_) => Ok(()),
        None => in_place(),
    }
}

/// Where `path` leads by its links, which need not be there yet.
fn followed(path: &Path) -> io::Result<PathBuf> {
    let mut target = path.to_path_buf();
    for _ in 0..=MOST_LINKS {
        match std::fs::read_link(&target) {
            Ok(to) => {
                target.pop();
                target.push(to);
            }
            // No link, or nothing there.
            Err(error) if matches!(error.kind(), ErrorKind::InvalidInput | ErrorKind::NotFound) => {
                return Ok(target);
            }
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::other("too many links, one after the other"))
}

/// A new file in the folder of `target`, which allows what `old`, the file there is, allows and has
/// the same owner. It goes again when it is dropped.
fn new_beside(target: &Path, old: Option<&Metadata>) -> io::Result<NamedTempFile> {
    let folder = target.parent().unwrap_or(target);
    let Some(old) = old else {
        return tempfile::Builder::new()
            .permissions(Permissions::from_mode(NEW_FILE))
            .tempfile_in(folder);
    };
    let new = NamedTempFile::new_in(folder)?;
    let made = new.as_file().metadata()?;
    // Only what differs is set, since not every disk can set it. The owner first: a change of that
    // can take from what the file allows.
    if (made.uid(), made.gid()) != (old.uid(), old.gid()) {
        fchown(new.as_file(), Some(old.uid()), Some(old.gid()))?;
    }
    if made.mode() != old.mode() {
        new.as_file().set_permissions(old.permissions())?;
    }
    Ok(new)
}

/// Has the disk take what is in `file`, before that gets its name: after a crash the name could
/// otherwise lead to an empty file. A disk that cannot be asked for it is no reason to save
/// nothing.
fn on_the_disk(file: &File) -> io::Result<()> {
    match file.sync_all() {
        Err(error) if cannot_be_asked(&error) => Ok(()),
        done => done,
    }
}

/// Whether `error` says that a disk does not know what it was asked for. Any other stays an error:
/// a disk on the network may say only then that it could not take the text.
fn cannot_be_asked(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::Unsupported | ErrorKind::InvalidInput
    ) || error.raw_os_error() == Some(REQUEST_NOT_KNOWN)
}

/// What a step of the swap gave, or nothing if the file cannot be swapped where it is but may well
/// be written. Any other error stays one, a full disk above all.
fn unless_unswappable<T>(step: io::Result<T>) -> io::Result<Option<T>> {
    match step {
        Ok(done) => Ok(Some(done)),
        Err(error) => match error.kind() {
            ErrorKind::PermissionDenied
            | ErrorKind::ReadOnlyFilesystem
            | ErrorKind::ResourceBusy
            | ErrorKind::CrossesDevices
            | ErrorKind::Unsupported => Ok(None),
            _ => Err(error),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::os::unix::fs::{FileTypeExt, symlink};

    use tempfile::TempDir;

    use super::*;

    const OLD: &str = "remote_access = true\nremote_phone = true\n";
    const NEW: &str = "remote_access = true\n";

    /// A folder with a file in it that holds [`OLD`].
    fn kept() -> (TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("temp dir");
        let file = dir.path().join("settings.toml");
        std::fs::write(&file, OLD).expect("writes");
        (dir, file)
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).expect("reads")
    }

    fn mode(path: &Path) -> u32 {
        path.metadata().expect("is there").mode() & 0o7777
    }

    fn allow(path: &Path, mode: u32) {
        std::fs::set_permissions(path, Permissions::from_mode(mode)).expect("sets");
    }

    /// How many files and folders are in `folder`.
    fn count(folder: &Path) -> usize {
        folder.read_dir().expect("lists").count()
    }

    /// Whether what a folder allows holds for whoever runs the tests, as it does not for root.
    fn held_to_permissions(folder: &Path) -> bool {
        let probe = folder.join("probe");
        let refused = std::fs::write(&probe, "").is_err();
        std::fs::remove_file(probe).ok();
        refused
    }

    #[test]
    fn whoever_has_the_old_file_open_reads_it_to_its_end() {
        let (dir, file) = kept();
        let before = File::open(&file).expect("opens");
        write(&file, NEW).expect("saves");
        assert_eq!(io::read_to_string(before).expect("reads on"), OLD);
        assert_eq!(read(&file), NEW);
        assert_eq!(count(dir.path()), 1);
    }

    #[test]
    fn a_file_that_is_not_there_yet_allows_what_any_new_file_does() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (plain, file) = (dir.path().join("plain"), dir.path().join("settings.toml"));
        std::fs::write(&plain, "").expect("writes");
        write(&file, NEW).expect("saves");
        assert_eq!(read(&file), NEW);
        assert_eq!(mode(&file), mode(&plain));
        assert_eq!(count(dir.path()), 2);
    }

    #[test]
    fn what_the_file_allows_stays() {
        let (_dir, file) = kept();
        // One more than a new file has, and one less.
        for allowed in [0o666, 0o600] {
            allow(&file, allowed);
            write(&file, NEW).expect("saves");
            assert_eq!(mode(&file), allowed);
        }
    }

    /// The owner is kept in the same way, which only root could try.
    #[test]
    fn the_files_group_stays() {
        let (_dir, file) = kept();
        let own = file.metadata().expect("is there").gid();
        let groups = std::process::Command::new("id").arg("-G").output();
        let groups = String::from_utf8(groups.expect("runs").stdout).expect("numbers");
        let other = groups
            .split_whitespace()
            .filter_map(|group| group.parse().ok())
            .find(|group| *group != own && fchown_to(&file, *group));
        let Some(other) = other else { return };
        write(&file, NEW).expect("saves");
        assert_eq!(file.metadata().expect("is there").gid(), other);
        assert_eq!(read(&file), NEW);
    }

    fn fchown_to(file: &Path, group: u32) -> bool {
        std::os::unix::fs::chown(file, None, Some(group)).is_ok()
    }

    #[test]
    fn a_link_stays_a_link_whether_or_not_it_leads_anywhere_yet() {
        let dir = tempfile::tempdir().expect("temp dir");
        let own = dir.path().join("own");
        std::fs::create_dir(&own).expect("makes");
        let (there, not_yet) = (own.join("there.toml"), own.join("not-yet.toml"));
        std::fs::write(&there, OLD).expect("writes");
        let link = |name: &str, to: &Path| {
            let link = dir.path().join(name);
            symlink(to, &link).expect("links");
            link
        };
        let whole = link("whole.toml", &there);
        let relative = link("relative.toml", Path::new("own/not-yet.toml"));
        let twice = link("twice.toml", Path::new("relative.toml"));
        for (link, file) in [(&whole, &there), (&twice, &not_yet), (&relative, &not_yet)] {
            write(link, NEW).expect("saves");
            assert!(link.is_symlink());
            assert_eq!(read(file), NEW);
            std::fs::write(file, OLD).expect("writes");
        }
        assert!(relative.is_symlink());
        assert_eq!((count(dir.path()), count(&own)), (4, 2));
    }

    #[test]
    fn links_that_lead_in_a_circle_are_refused() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (one, other) = (dir.path().join("one"), dir.path().join("other"));
        symlink(&one, &other).expect("links");
        symlink(&other, &one).expect("links");
        write(&one, NEW).expect_err("leads nowhere");
        followed(&one).expect_err("leads nowhere");
        assert!(one.is_symlink() && other.is_symlink());
    }

    #[test]
    fn a_file_in_a_folder_that_takes_no_new_one_is_written_in_place() {
        let (dir, file) = kept();
        allow(dir.path(), 0o500);
        let holds = held_to_permissions(dir.path());
        let before = file.metadata().expect("is there").ino();
        let saved = write(&file, NEW);
        allow(dir.path(), 0o700);
        saved.expect("saves");
        assert_eq!(read(&file), NEW);
        let same = file.metadata().expect("is there").ino() == before;
        assert_eq!(same, holds, "written in place only where it has to be");
    }

    /// A pipe in a folder where it could be swapped, so that only a look at what it is keeps it.
    #[test]
    fn what_is_no_file_is_written_to_and_not_replaced() {
        let dir = tempfile::tempdir().expect("temp dir");
        let pipe = dir.path().join("settings.toml");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.expect("runs").success());
        // Open at both ends, or writing would wait for a reader.
        let mut held = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&pipe)
            .expect("opens");
        write(&pipe, NEW).expect("saves");
        let kind = pipe.symlink_metadata().expect("is there").file_type();
        assert!(kind.is_fifo(), "{kind:?}");
        let mut arrived = vec![0; NEW.len()];
        held.read_exact(&mut arrived).expect("reads");
        assert_eq!(arrived, NEW.as_bytes());
    }

    #[test]
    fn only_a_disk_that_does_not_know_the_request_is_passed_over() {
        let asked = |errno: Errno| cannot_be_asked(&errno.into());
        for errno in [Errno::NOTSUP, Errno::NOSYS, Errno::INVAL, Errno::NOTTY] {
            assert!(asked(errno), "{errno:?}");
        }
        for errno in [Errno::IO, Errno::NOSPC, Errno::DQUOT, Errno::STALE] {
            assert!(!asked(errno), "{errno:?}");
        }
    }

    /// As many links as are allowed, and one more.
    #[test]
    fn as_many_links_are_followed_as_promised() {
        let dir = tempfile::tempdir().expect("temp dir");
        let at = |number: usize| dir.path().join(number.to_string());
        for number in 0..=MOST_LINKS {
            symlink(at(number), at(number + 1)).expect("links");
        }
        assert_eq!(followed(&at(MOST_LINKS)).expect("ends"), at(0));
        followed(&at(MOST_LINKS + 1)).expect_err("too many");
    }

    #[test]
    fn a_file_the_user_made_read_only_is_refused() {
        let (dir, file) = kept();
        allow(&file, 0o400);
        if OpenOptions::new().write(true).open(&file).is_ok() {
            // Root may write it all the same.
            return;
        }
        let refused = write(&file, NEW).expect_err("may not be written");
        assert_eq!(refused.kind(), ErrorKind::PermissionDenied);
        assert_eq!((read(&file).as_str(), mode(&file)), (OLD, 0o400));
        assert_eq!(count(dir.path()), 1);
        // Also where it could not be swapped.
        allow(dir.path(), 0o500);
        let refused = write(&file, NEW);
        allow(dir.path(), 0o700);
        refused.expect_err("may not be written");
        assert_eq!((read(&file).as_str(), mode(&file)), (OLD, 0o400));
    }

    /// Writes the start of the new file, and then fails so.
    fn breaks_off(kind: ErrorKind) -> impl FnOnce(&mut File) -> io::Result<()> {
        move |new| {
            new.write_all(&NEW.as_bytes()[..4])?;
            Err(kind.into())
        }
    }

    /// Whatever stops it halfway, one that would allow writing in place included: that would cost
    /// the old file too.
    #[test]
    fn a_new_file_that_cannot_be_filled_leaves_the_old_one_and_nothing_else() {
        let (dir, file) = kept();
        for kind in [
            ErrorKind::StorageFull,
            ErrorKind::QuotaExceeded,
            ErrorKind::PermissionDenied,
        ] {
            let failed = replace_with(&file, NEW, breaks_off(kind));
            assert_eq!(failed.expect_err("breaks off").kind(), kind);
            assert_eq!(read(&file), OLD);
            assert_eq!(count(dir.path()), 1);
        }
        let not_there = dir.path().join("agents.toml");
        let failed = replace_with(&not_there, NEW, breaks_off(ErrorKind::StorageFull));
        failed.expect_err("breaks off");
        assert_eq!(count(dir.path()), 1);
    }

    #[test]
    fn only_what_speaks_against_a_swap_has_it_written_in_place() {
        let step = |kind: ErrorKind| unless_unswappable::<()>(Err(kind.into()));
        for kind in [
            ErrorKind::PermissionDenied,
            ErrorKind::ReadOnlyFilesystem,
            ErrorKind::ResourceBusy,
            ErrorKind::CrossesDevices,
            ErrorKind::Unsupported,
        ] {
            assert_eq!(step(kind).expect("is no error"), None);
        }
        for kind in [
            ErrorKind::StorageFull,
            ErrorKind::QuotaExceeded,
            ErrorKind::NotFound,
            ErrorKind::Other,
        ] {
            assert_eq!(step(kind).expect_err("stays one").kind(), kind);
        }
    }
}
