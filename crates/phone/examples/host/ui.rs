//! A UI as `pnpm build` leaves it in `ui/dist`, and its files as a real host gives them to a phone
//! (`crates/serve/src/phone/requests/file.rs`).

use std::collections::BTreeMap;
use std::path::Path;

use swarmed_protocol::VIEWS_ADDRESS;

use crate::folder;
use crate::reply::Reply;

/// The files that show that a folder is one of a UI.
const ROOT_PAGE: &str = "index.html";
const FINGERPRINT: &str = "fingerprint.txt";

/// All of it, ready to be given out.
pub(crate) struct Ui {
    fingerprint: String,
    files: BTreeMap<String, Reply>,
}

impl Ui {
    /// Reads the UI in `folder`, which has to have a root page and a fingerprint, so that no other
    /// folder is taken for one.
    pub(crate) fn read(folder: &Path) -> Result<Self, String> {
        let files = folder::read(folder)?;
        let fingerprint = files.get(FINGERPRINT).and_then(|bytes| fingerprint(bytes));
        let fingerprint = fingerprint.filter(|_| files.contains_key(ROOT_PAGE));
        let fingerprint = fingerprint.ok_or_else(|| {
            let folder = folder.display();
            format!("{folder} holds no UI: it needs {ROOT_PAGE} and a sound {FINGERPRINT}")
        })?;
        let files = files.into_iter().map(|(path, bytes)| {
            let reply = as_given(&path, bytes);
            (path, reply)
        });
        Ok(Self {
            fingerprint,
            files: files.collect(),
        })
    }

    pub(crate) fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    /// The file at `path` ([`name_of`]).
    pub(crate) fn file(&self, path: &str) -> Option<Reply> {
        self.files.get(name_of(path)).cloned()
    }

    /// The name of the first of its scripts.
    pub(crate) fn first_script(&self) -> Option<&str> {
        let is_script = |name: &&String| mime_of(name).starts_with("text/javascript");
        self.files.keys().find(is_script).map(String::as_str)
    }
}

/// The name of the file at `path`, as a page asks for it: a slash alone is the root page.
pub(crate) fn name_of(path: &str) -> &str {
    let name = path.trim_start_matches('/');
    if name.is_empty() { ROOT_PAGE } else { name }
}

fn as_given(path: &str, bytes: Vec<u8>) -> Reply {
    let mime = mime_of(path);
    let reply = Reply::new(mime, bytes).with("Content-Security-Policy", &policy(VIEWS_ADDRESS));
    let reply = if mime.starts_with("text/html") {
        reply.with("Cache-Control", "no-cache")
    } else {
        reply
    };
    reply.packed()
}

/// What `fingerprint.txt` says: 64 hexadecimal digits and nothing else.
fn fingerprint(bytes: &[u8]) -> Option<String> {
    let hex = |byte: &u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
    let sound = bytes.len() == 64 && bytes.iter().all(hex);
    let said = sound.then(|| String::from_utf8(bytes.to_vec()));
    said.and_then(Result::ok)
}

/// The policy that the page is shown under.
fn policy(views: &str) -> String {
    format!(
        "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; \
         connect-src 'self'; frame-src {views}; frame-ancestors 'none'; form-action 'none'; \
         base-uri 'none'"
    )
}

fn mime_of(path: &str) -> &'static str {
    let ending = path.rsplit_once('.').map(|(_, ending)| ending);
    match ending.unwrap_or_default().to_ascii_lowercase().as_str() {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "txt" => "text/plain; charset=utf-8",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "ico" => "image/x-icon",
        "wasm" => "application/wasm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{Ui, fingerprint, mime_of, policy};
    use crate::alike::source;

    #[test]
    fn a_folder_without_a_page_or_a_fingerprint_is_no_ui() {
        let folder = tempfile::tempdir().expect("a folder");
        let refused = || Ui::read(folder.path()).err().expect("no UI");
        assert!(refused().contains("holds no UI"), "{}", refused());
        fs::write(folder.path().join("fingerprint.txt"), "a".repeat(64)).expect("a file");
        assert!(refused().contains("holds no UI"), "{}", refused());
        fs::write(folder.path().join("index.html"), "page").expect("a file");
        let ui = Ui::read(folder.path()).expect("a UI");
        assert_eq!(ui.fingerprint(), "a".repeat(64));
    }

    #[test]
    fn a_fingerprint_is_64_small_hexadecimal_digits() {
        assert!(fingerprint("0a".repeat(32).as_bytes()).is_some());
        for wrong in [
            "",
            "0a",
            &"0A".repeat(32),
            &format!("{}\n", "0a".repeat(32)),
        ] {
            assert_eq!(fingerprint(wrong.as_bytes()), None, "{wrong}");
        }
    }

    #[test]
    fn the_policy_is_the_real_hosts() {
        // As the compiler joins a text that goes on after a backslash.
        let lines = source("serve/src/server.rs");
        let joined: Vec<&str> = lines.split("\\\n").map(str::trim_start).collect();
        assert!(joined.concat().contains(&policy("{views}")));
    }

    #[test]
    fn the_types_are_the_real_hosts() {
        let source = source("cli/src/serve.rs");
        let (_, table) = source.split_once("fn mime_of").expect("the table");
        let arms = table.lines().filter_map(|line| line.split_once(" => \""));
        let arms: Vec<_> = arms
            .map(|(of, mime)| (of, mime.trim_end_matches("\",")))
            .collect();
        assert!(arms.len() > 10, "{arms:?}");
        for (endings, mime) in arms {
            let endings = endings
                .split('|')
                .map(|ending| ending.trim().trim_matches('"'));
            endings.for_each(|ending| assert_eq!(mime_of(&format!("a.{ending}")), mime));
        }
    }
}
