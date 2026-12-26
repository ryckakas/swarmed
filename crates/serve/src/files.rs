//! The files of the UI, as both ways in give them out (`desk.rs`): each as it is read now, its
//! compressed copy (`compress.rs`), and the fingerprint of them all.
//!
//! **There is nothing to call here but files.** The phone app's door to them is given this and
//! nothing else (`phone/requests/file.rs`), so no path at it can lead to a command.

use std::sync::Arc;

use bytes::Bytes;

use crate::Assets;
use crate::compress::Copies;

/// The files of the UI.
pub(crate) struct Files {
    assets: Arc<dyn Assets>,
    /// The fingerprint of `assets`, read once: they are part of the program, so they stay the same
    /// for as long as it runs.
    fingerprint: Option<String>,
    /// The files of `assets` compressed, each once.
    copies: Copies,
}

/// One of them, as it was just read.
pub(crate) struct UiFile {
    /// Its path among the files, without a leading slash.
    pub(crate) path: String,
    pub(crate) bytes: Vec<u8>,
    pub(crate) mime: String,
}

impl Files {
    pub(crate) fn new(assets: Arc<dyn Assets>) -> Self {
        Self {
            fingerprint: assets.fingerprint(),
            assets,
            copies: Copies::default(),
        }
    }

    /// The fingerprint of the files, or none when they came without one.
    pub(crate) fn fingerprint(&self) -> Option<&str> {
        self.fingerprint.as_deref()
    }

    /// The file at `path`, as a page asks for it: with a leading slash, which alone is the root
    /// page. None for a path that has no file, or that no file could have.
    pub(crate) fn file(&self, path: &str) -> Option<UiFile> {
        let path = path.trim_start_matches('/');
        let path = if path.is_empty() { "index.html" } else { path };
        let (bytes, mime) = asset_path(path).then(|| self.assets.get(path)).flatten()?;
        Some(UiFile {
            path: path.to_owned(),
            bytes,
            mime,
        })
    }

    /// `bytes`, the file at `path` as it was just read, in gzip; none if that failed.
    pub(crate) async fn packed(&self, path: &str, bytes: Bytes) -> Option<Bytes> {
        self.copies.gzipped(path, bytes).await
    }
}

/// Whether `path` can name one of the UI's files: only letters, digits, `.`, `_` and `-`
/// between single slashes, and no `.` or `..` alone. The app's assets are read from the disk in a
/// development build.
fn asset_path(path: &str) -> bool {
    path.split('/').all(|part| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_of_the_ui_never_leaves_its_folder() {
        for allowed in ["index.html", "assets/index-Bc1_x.js", "fonts/a.woff2"] {
            assert!(asset_path(allowed), "{allowed}");
        }
        for refused in [
            "../secret",
            "assets/../../x",
            "./index.html",
            "a//b",
            "a/",
            "%2e%2e/x",
            "a\\b",
            "a b",
        ] {
            assert!(!asset_path(refused), "{refused}");
        }
    }
}
