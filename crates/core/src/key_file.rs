//! A key of Swarmed's own in a file of the data directory: the one that phones know this host by
//! (`phone_app.rs`), and the one that pushes to them are signed with (`phone_push/signing.rs`). The
//! name that agents are given Swarmed's tool server under is kept the same way, though it is no
//! secret (`server_name.rs`).
//!
//! - **Only the user can read it.** One that others can read, such as one put back from a backup, is
//!   set back to the user alone as it is read, and not used if that fails. Not the keychain, which
//!   asks for a password when a second program reads an entry and is locked under launchd and ssh.
//! - **Made once, whole or not at all.** A key is written beside its place, flushed to the disk, and
//!   moved there without ever replacing one that is there, so that of two Swarmeds making it at once
//!   the second takes the first one's.
//! - **One that is there and cannot be used is never taken for none,** which is what a new one is
//!   made for. What is wrong with it is said in words for the user, with nothing of what it holds.

use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use crate::error::Result;

/// What a file holds, or why that cannot be used, in words for the user.
pub(crate) type Held<Key> = std::result::Result<Key, String>;

/// The key in the file at `path`, which has `longest` bytes at most and is what `known` makes of
/// them, or none if there is no file. Why it cannot be used, for anything else that is there. Only
/// the user can read the file afterwards.
pub(crate) fn read<Key>(
    path: &Path,
    longest: usize,
    known: impl FnOnce(&[u8]) -> Held<Key>,
) -> Held<Option<Key>> {
    let unread = |error| format!("it cannot be read ({error})");
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(unread(error)),
    };
    // One byte more than a key has, so that a longer file is seen to be one.
    let mut held = Vec::with_capacity(longest + 1);
    (&file)
        .take(longest as u64 + 1)
        .read_to_end(&mut held)
        .map_err(unread)?;
    let key = known(&held)?;
    users_alone(&file)
        .map_err(|error| format!("others can read it, and that cannot be changed ({error})"))?;
    Ok(Some(key))
}

/// Takes from everyone but the user what the file's mode lets them do. On the open file, so that
/// it is the one the key was read from.
fn users_alone(file: &File) -> std::io::Result<()> {
    let mut allowed = file.metadata()?.permissions();
    let for_others = allowed.mode() & 0o077;
    if for_others != 0 {
        allowed.set_mode(0o600);
        file.set_permissions(allowed)?;
    }
    Ok(())
}

/// Puts `key` at `path`, whole or not at all, and never in place of one that is there. So the key
/// that is there afterwards has to be read: another process may have made it meanwhile.
pub(crate) fn put_if_none(path: &Path, key: &[u8]) -> Result<()> {
    let folder = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(folder)?;
    // Only the user can read a file made this way, from its first moment.
    let mut beside = tempfile::Builder::new()
        .prefix(".key")
        .tempfile_in(folder)?;
    beside.write_all(key)?;
    // On the disk before it has its name, so that no crash leaves half a key under it.
    beside.as_file().sync_all()?;
    match beside.persist_noclobber(path) {
        // The name too, as well as the disk allows.
        Ok(_) => drop(File::open(folder).and_then(|folder| folder.sync_all())),
        Err(refused) if refused.error.kind() == ErrorKind::AlreadyExists => {}
        Err(refused) => return Err(refused.error.into()),
    }
    Ok(())
}
