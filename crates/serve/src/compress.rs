//! What is worth compressing on its way to a browser elsewhere, and the compressing (#845): the
//! UI's files and the answers to calls, in gzip. The UI is megabytes and a long conversation is
//! one or two of JSON, and both are read over a phone's network.
//!
//! - **It knows nothing of HTTP.** Whether a request takes gzip, and the headers that say an
//!   answer is in it, are the server's (`server.rs`). The phone app's link (#859) sends the same
//!   files and answers another way, and asks the same three things here: [`worth`], [`gzipped`]
//!   for an answer to a call, and [`Copies::gzipped`] for a file of the UI.
//! - **An answer is compressed each time and never kept:** the next one is another, and what it
//!   holds is the user's.
//! - **A file of the UI is compressed once and kept, but its copy belongs to exact bytes, never
//!   to a path alone.** The file is still read at each request, and its copy is handed out only
//!   when it was made from bytes of the same SHA-256; else it is made anew and replaces the old
//!   one. The same path can give other bytes: in a development build a file changes on the disk,
//!   and in the app, at every read, Tauri puts a new nonce into a root page that holds an inline
//!   style. A copy found by its path alone would go on being sent in place of what is read now.
//! - **At most [`COPIES_KEPT`] paths have a copy, and one more starts them over.** The app
//!   answers any path it does not have with its root page, typed by the path asked for: `/x1.js`,
//!   `/x2.js` and so on each come as `text/javascript`. The UI's files need no token, so anyone
//!   who reaches the server could have it keep a copy for every path they think of, until its
//!   memory is full. Starting over costs the UI's few files one more compressing, and nothing
//!   has to be kept of which copy was used last.
//! - **For the root page, both are guards for later:** as built it is about 500 bytes, under
//!   [`WORTH_FROM`], and holds no inline style, so it goes plain and has no copy until it grows.
//! - **Off the threads that serve.** Hashing and compressing run on a blocking thread, and the
//!   lock on the copies is held for neither, so that a large file holds up no other. Two
//!   requests that come before the first copy is there may both make it: one of the two is kept.

use std::collections::HashMap;
use std::io::Write as _;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bytes::Bytes;
use flate2::Compression;
use flate2::write::GzEncoder;
use sha2::{Digest, Sha256};

/// The fewest bytes worth compressing: fewer fit in about one packet anyway, so that they come
/// no sooner for being less.
const WORTH_FROM: usize = 1024;

/// The most paths of the UI with a compressed copy kept: many times the files it has of a type
/// that shrinks.
const COPIES_KEPT: usize = 64;

/// The types that shrink, beside every `text/`.
const SHRINKING: [&str; 3] = ["application/json", "image/svg+xml", "application/wasm"];

/// Whether `length` bytes of the type `mime` are worth compressing: enough of them, and of a
/// type that shrinks. Fonts, pictures and sound are compressed already, and what an unknown type
/// holds nobody can say.
pub(crate) fn worth(mime: &str, length: usize) -> bool {
    let kind = mime.split(';').next().unwrap_or_default().trim();
    let kind = kind.to_ascii_lowercase();
    length >= WORTH_FROM && (kind.starts_with("text/") || SHRINKING.contains(&kind.as_str()))
}

/// `bytes`, an answer to a call, in gzip, or none if that failed: they are then sent as they
/// are.
pub(crate) async fn gzipped(bytes: Bytes) -> Option<Bytes> {
    let packing = tokio::task::spawn_blocking(move || packed(&bytes));
    packing.await.ok().flatten()
}

/// The UI's files in gzip, each compressed once for the bytes it has.
#[derive(Default)]
pub(crate) struct Copies {
    kept: Arc<Kept>,
}

impl Copies {
    /// `bytes`, the UI's file at `path` as it was just read, in gzip: the copy kept for exactly
    /// these bytes, else one made now. None if that failed: they are then sent as they are.
    pub(crate) async fn gzipped(&self, path: &str, bytes: Bytes) -> Option<Bytes> {
        let (kept, path) = (Arc::clone(&self.kept), path.to_owned());
        let packing = tokio::task::spawn_blocking(move || kept.copy(path, &bytes));
        packing.await.ok().flatten()
    }
}

/// The copies kept, by the path of the file each was made from.
#[derive(Default)]
struct Kept(Mutex<HashMap<String, Copied>>);

/// A file's compressed copy.
struct Copied {
    /// The SHA-256 of the bytes it was made from.
    made_from: [u8; 32],
    gzip: Bytes,
}

impl Kept {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Copied>> {
        // Each copy says what it was made from, so none a panic left behind can be a wrong one.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The copy of the file at `path` for exactly `bytes`, made and kept if there is none.
    fn copy(&self, path: String, bytes: &[u8]) -> Option<Bytes> {
        let made_from: [u8; 32] = Sha256::digest(bytes).into();
        if let Some(gzip) = self.found(&path, made_from) {
            return Some(gzip);
        }
        let gzip = packed(bytes)?;
        let copied = Copied {
            made_from,
            gzip: Bytes::clone(&gzip),
        };
        self.keep(path, copied);
        Some(gzip)
    }

    /// The copy kept for `path`, if it was made from bytes of this SHA-256.
    fn found(&self, path: &str, made_from: [u8; 32]) -> Option<Bytes> {
        let kept = self.lock();
        let copied = kept
            .get(path)
            .filter(|copied| copied.made_from == made_from);
        copied.map(|copied| Bytes::clone(&copied.gzip))
    }

    /// Keeps `copied` for `path`, in place of the one it had, and starts over when that would be
    /// one path too many.
    fn keep(&self, path: String, copied: Copied) {
        let mut kept = self.lock();
        if kept.len() >= COPIES_KEPT && !kept.contains_key(&path) {
            kept.clear();
        }
        kept.insert(path, copied);
    }
}

/// `bytes` in gzip.
fn packed(bytes: &[u8]) -> Option<Bytes> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).ok()?;
    encoder.finish().ok().map(Bytes::from)
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;

    use flate2::read::GzDecoder;

    use super::*;

    fn unpacked(gzip: &Bytes) -> Vec<u8> {
        let mut plain = Vec::new();
        GzDecoder::new(gzip.as_ref())
            .read_to_end(&mut plain)
            .expect("gzip");
        plain
    }

    /// The copy `copies` hands out for the file at `path` with this `content`.
    async fn copy(copies: &Copies, path: &str, content: &str) -> Bytes {
        let bytes = Bytes::copy_from_slice(content.as_bytes());
        copies.gzipped(path, bytes).await.expect("a copy")
    }

    #[test]
    fn a_type_that_shrinks_is_worth_it_from_1_kb_on() {
        for shrinks in [
            "text/html",
            "text/javascript; charset=utf-8",
            "text/css;charset=utf-8",
            "Text/Plain ; charset=utf-8",
            "application/json",
            "Application/JSON; charset=utf-8",
            "image/svg+xml",
            "application/wasm",
        ] {
            assert!(worth(shrinks, 1024), "{shrinks}");
            assert!(worth(shrinks, 2_000_000), "{shrinks}");
            assert!(!worth(shrinks, 1023), "{shrinks}");
            assert!(!worth(shrinks, 0), "{shrinks}");
        }
        for stays in [
            "font/woff2",
            "image/jpeg",
            "image/png",
            "audio/mpeg",
            "application/octet-stream",
            "application/x-ndjson",
            "application/json-seq",
            "text",
            "",
            "; text/html",
        ] {
            assert!(!worth(stays, 2_000_000), "{stays:?}");
        }
    }

    #[tokio::test]
    async fn an_answer_unpacks_to_what_it_was() {
        let answer = Bytes::from("{\"said\":\"again\"}".repeat(1000));
        let gzip = gzipped(Bytes::clone(&answer)).await.expect("compressed");
        assert!(gzip.len() < answer.len() / 10, "{}", gzip.len());
        assert_eq!(unpacked(&gzip), answer);
    }

    #[tokio::test]
    async fn a_copy_is_made_once_for_the_same_bytes_and_anew_for_others() {
        let copies = Copies::default();
        let first = copy(&copies, "index.html", "one").await;
        let again = copy(&copies, "index.html", "one").await;
        assert_eq!(first.as_ptr(), again.as_ptr());
        // Read again with other bytes, the path gets a copy of those.
        let other = copy(&copies, "index.html", "two").await;
        assert_eq!(unpacked(&other), b"two");
        assert_eq!(unpacked(&first), b"one");
        let again = copy(&copies, "index.html", "two").await;
        assert_eq!(other.as_ptr(), again.as_ptr());
        // It replaced the old one, and another path's copy is its own.
        assert_eq!(copies.kept.lock().len(), 1);
        let elsewhere = copy(&copies, "app.js", "two").await;
        assert_ne!(other.as_ptr(), elsewhere.as_ptr());
    }

    #[test]
    fn more_paths_than_are_kept_start_the_copies_over() {
        let kept = Kept::default();
        let copy = |path: &str, content: &str| {
            let gzip = kept.copy(path.to_owned(), content.as_bytes());
            unpacked(&gzip.expect("a copy"))
        };
        for n in 0..COPIES_KEPT {
            copy(&format!("x{n}.js"), "one");
        }
        assert_eq!(kept.lock().len(), COPIES_KEPT);
        // Full, a path that has a copy still only has it replaced.
        assert_eq!(copy("x0.js", "two"), b"two");
        assert_eq!(kept.lock().len(), COPIES_KEPT);
        for n in 0..3 * COPIES_KEPT {
            let path = format!("y{n}.js");
            assert_eq!(copy(&path, &path), path.as_bytes());
            assert!(kept.lock().len() <= COPIES_KEPT, "{path}");
        }
    }
}
