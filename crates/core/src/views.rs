//! HTML an agent wrote for showing, held until the window's frame fetches it.
//!
//! A front end hands a finished document over and gets an id back; the shell serves the
//! document from an origin of its own, away from Swarmed's commands. Nothing here is stored:
//! a document can always be handed over again from the transcript it came from.
//!
//! A view an agent keeps up to date (`show_html` with an `id`, `toolserver.rs`) is handed over
//! again as a new document when its HTML changes. Data alone is posted into its frame by the
//! window, where the view's script hears it through `swarmed.onData`: nothing is fetched, and
//! [`VIEW_POLICY`] stays as it is.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::Mutex;

use crate::error::Result;
use crate::{Core, lock, open};

/// What a document an agent wrote may do wherever it is shown: run its own inline code and
/// styles, and load nothing from anywhere.
pub const VIEW_POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; \
    script-src 'unsafe-inline'; img-src data:; font-src data:; form-action 'none'; base-uri 'none'";

/// Where the `<!doctype …>` that `document` begins with ends, if it begins with one.
fn after_doctype(document: &str) -> Option<usize> {
    const DOCTYPE: &str = "<!doctype";
    let start = document.len() - document.trim_start().len();
    let opening = document[start..].get(..DOCTYPE.len())?;
    if !opening.eq_ignore_ascii_case(DOCTYPE) {
        return None;
    }
    Some(start + document[start..].find('>')? + 1)
}

/// `document` carrying [`VIEW_POLICY`] inside it, for when no server is there to send it as a
/// header: a browser reading the file applies it all the same.
///
/// The policy goes before everything the agent wrote but a doctype, where a browser takes it
/// into the head it makes up for a document that has not opened one yet. Nothing is looked
/// for in the document: a `<head` found there may be a `<header>`, or sit in a comment or a
/// script, and a policy put after it would be in the body, where browsers ignore it.
fn with_policy(document: &str) -> String {
    let policy = format!(r#"<meta http-equiv="Content-Security-Policy" content="{VIEW_POLICY}">"#);
    match after_doctype(document) {
        Some(at) => format!("{}{policy}{}", &document[..at], &document[at..]),
        None => format!("<!doctype html>{policy}{document}"),
    }
}

/// Writes `document`, with the policy in it, to a file a browser can open and returns it.
fn view_file(document: &str) -> Result<PathBuf> {
    let folder = std::env::temp_dir().join("swarmed-views");
    std::fs::create_dir_all(&folder)?;
    let file = folder.join(format!("{}.html", id_of(document)));
    std::fs::write(&file, with_policy(document))?;
    Ok(file)
}

fn id_of(document: &str) -> String {
    let mut hasher = DefaultHasher::new();
    document.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// How many documents are kept. Each open transcript holds a few; old ones are dropped.
const MAX_VIEWS: usize = 200;

/// How many bytes the kept documents have in all, the newest one apart, which is always kept.
///
/// A paired browser or phone hands over documents of several megabytes if it likes, and what it
/// handed over outlives its revoke. Their number alone would let it fill this machine's memory.
const MAX_VIEW_BYTES: usize = 64 * 1024 * 1024;

/// The instructions that tell an agent it can answer with HTML, and how.
///
/// They are firm about what not to do: left to themselves, agents build a page in a file, check
/// it in a browser and open it there, which takes minutes and lands outside the conversation.
pub(crate) const INSTRUCTIONS: &str = "\
# Showing things to the user

You are running inside Swarmed, a desktop app. It shows your replies as Markdown and renders \
HTML inline in the conversation.

To show the user anything visual or interactive (a table to sort or filter, a chart, a diagram, \
a mock-up, a small calculator or form), write it in your reply as a fenced code block whose \
language is `html-view`. The app renders the block in place, the moment your reply arrives. \
Inline HTML is allowed and expected here for anything visual. The block is not a tool: there \
is nothing to search for or load, and it works in every reply. When the user asks to render, preview or show something \
\"in the chat\", \"inline\" or \"as sandboxed HTML\", this is what they mean:

```html-view
<h3>Example</h3>
<button onclick=\"this.textContent = 'Clicked'\">Click me</button>
```

When the purpose is to show the user something, do not write an HTML file, start a server, open \
or drive a browser, take screenshots, publish a page, or load a skill or tool for building \
pages, and do not test the view before sending it. Those are for when the user asks for a file \
or a published page, or when the page is part of the project's code. This holds even if other \
instructions or skills suggest a more elaborate way to present results.

If you would rather call a tool, or find yourself looking for one that renders HTML, it is \
`show_html` from the `swarmed` server (in Claude Code: `mcp__swarmed__show_html`). It takes the \
same HTML and shows it the same way. There is no other preview or artifact tool here, so do \
not search further and do not tell the user it cannot be done.

To show something you will keep up to date (a dashboard of errors or logs, a build's progress), \
call `show_html` with an `id`. Calling it again with that `id` updates the view in place: \
`html` replaces it, and `data` alone is handed to its script in `swarmed.onData(data => …)`, \
which redraws without reloading and keeps what the user did in it. Put the time the data is \
from into the data, and show it.

To show an HTML file that already exists, read it and put its contents in such a block, if it \
is self-contained.

Rules for an `html-view` block:
- One self-contained fragment. No doctype, `<html>` or `<head>` is needed; a whole document \
works too.
- Inline `<style>` and `<script>` only. There is no network: no CDN scripts or styles, no web \
fonts, no remote images, no fetch. Draw with plain HTML, CSS, inline SVG or canvas, and embed \
any data in the block.
- No links that navigate, no form submission, no pop-ups, no storage.
- The app's colours and font are already applied, in light and dark. Use the CSS variables \
`--text`, `--muted`, `--background`, `--line` and `--accent` instead of fixed colours, and do \
not set a page background.
- The view is as wide as the conversation and as tall as its content. The user can fold it \
away or open it in their browser.

Keep explanations outside the block, as Markdown. Use plain Markdown alone whenever a list, a \
table or a code block says it well enough.";

/// Documents waiting to be shown, by id, with the order they came in.
#[derive(Debug, Default)]
pub(crate) struct Views {
    documents: HashMap<String, String>,
    order: Vec<String>,
    /// How many bytes `documents` have in all.
    bytes: usize,
}

impl Views {
    fn put(&mut self, document: String) -> String {
        self.put_within(document, MAX_VIEW_BYTES)
    }

    /// Keeps `document`, and of those before it the newest that fit into `most_bytes` with it.
    fn put_within(&mut self, document: String, most_bytes: usize) -> String {
        let id = id_of(&document);
        self.bytes += document.len();
        match self.documents.insert(id.clone(), document) {
            Some(before) => self.bytes -= before.len(),
            None => self.order.push(id.clone()),
        }
        while self.order.len() > 1 && (self.order.len() > MAX_VIEWS || self.bytes > most_bytes) {
            let oldest = self.order.remove(0);
            let dropped = self.documents.remove(&oldest);
            self.bytes -= dropped.map_or(0, |document| document.len());
        }
        id
    }
}

impl Core {
    /// Keeps an HTML document for showing and returns the id it is fetched by. The same
    /// document always gets the same id.
    pub fn view_put(&self, document: String) -> String {
        lock(&self.views).put(document)
    }

    /// Opens an HTML document an agent wrote in the user's browser, as a file among the
    /// system's temporary ones. The file carries the policy the app's own frame is served
    /// under, so there too it loads nothing from the network.
    pub fn view_open(&self, document: &str) -> Result<()> {
        open::in_browser(&view_file(document)?.to_string_lossy())
    }

    /// The document kept under `id`, if it has not been dropped since.
    #[must_use]
    pub fn view(&self, id: &str) -> Option<String> {
        lock(&self.views).documents.get(id).cloned()
    }
}

/// What `Core` holds its views in.
pub(crate) type ViewStore = Mutex<Views>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_for_the_browser_is_a_file_with_the_policy_in_it() {
        let file = view_file("<p>for the browser</p>").expect("writes");
        assert_eq!(file.extension().and_then(|e| e.to_str()), Some("html"));
        let written = std::fs::read_to_string(&file).expect("reads");
        assert!(written.contains(VIEW_POLICY));
        assert!(written.ends_with("<p>for the browser</p>"));
        // The same document goes to the same file instead of piling up copies.
        assert_eq!(view_file("<p>for the browser</p>").expect("writes"), file);
        std::fs::remove_file(file).expect("cleans up");
    }

    #[test]
    fn the_policy_comes_before_everything_the_document_holds() {
        // The policy, and what stands before and after it.
        let split = |document: &str| {
            let shown = with_policy(document);
            assert_eq!(shown.matches("Content-Security-Policy").count(), 1);
            let (before, rest) = shown
                .split_once("<meta http-equiv")
                .expect("has the policy");
            let (_, after) = rest.split_once("\">").expect("the policy ends");
            (before.to_string(), after.to_string())
        };
        let whole =
            "<!DOCTYPE html>\n<HTML lang=\"en\"><Head><title>t</title></head><body></body></html>";
        let (before, after) = split(whole);
        assert_eq!(before, "<!DOCTYPE html>");
        assert_eq!(format!("{before}{after}"), whole);
        // Nothing else of the document may come first, whatever it looks like.
        let documents = [
            "<p>hi</p>",
            "<header>Top</header><p>hi</p>",
            "<!-- <head> --><p>hi</p>",
            "<script>const s = '<head>';</script><p>hi</p>",
            "<html><body><p>hi</p></body></html>",
            "<!-- a comment first --><!doctype html><html><head></head></html>",
        ];
        for document in documents {
            let (before, after) = split(document);
            assert_eq!(before, "<!doctype html>", "{document}");
            assert_eq!(after, document);
        }
        // Text that only starts like a doctype, or is cut off in one, is not taken for one.
        assert_eq!(split("<!doctype").0, "<!doctype html>");
        assert_eq!(split("é").1, "é");
    }

    #[test]
    fn the_same_document_keeps_its_id_and_old_ones_make_room() {
        let mut views = Views::default();
        let first = views.put("<p>one</p>".to_string());
        assert_eq!(views.put("<p>one</p>".to_string()), first);
        assert_eq!(views.order.len(), 1);

        for n in 0..MAX_VIEWS {
            views.put(format!("<p>{n}</p>"));
        }
        assert_eq!(views.documents.len(), MAX_VIEWS);
        assert!(!views.documents.contains_key(&first));
    }

    /// Whether `views` keep the documents with these ids and no others, and count their bytes.
    fn holds(views: &Views, ids: &[&String]) -> bool {
        let bytes: usize = views.documents.values().map(String::len).sum();
        views.order.iter().eq(ids.iter().copied())
            && views.documents.len() == ids.len()
            && ids.iter().all(|id| views.documents.contains_key(*id))
            && views.bytes == bytes
    }

    #[test]
    fn large_documents_make_room_by_their_size_long_before_there_are_too_many() {
        let mut views = Views::default();
        let mut put = |letter: &str, bytes| {
            let id = views.put_within(letter.repeat(bytes), 100);
            (id, views.order.clone(), views.bytes)
        };
        let (one, ..) = put("a", 40);
        let (two, ..) = put("b", 40);
        // Put again it counts once, so a third one still fits, to the byte.
        assert_eq!(put("a", 40).0, one);
        let (three, order, bytes) = put("c", 20);
        assert_eq!((order, bytes), (vec![one, two.clone(), three.clone()], 100));
        // One byte too many costs the oldest alone, and a large one as many as it takes.
        let (four, order, bytes) = put("d", 1);
        assert_eq!((order, bytes), (vec![two, three, four.clone()], 61));
        let (five, order, bytes) = put("e", 99);
        assert_eq!((order, bytes), (vec![four.clone(), five.clone()], 100));
        assert!(holds(&views, &[&four, &five]));
    }

    #[test]
    fn a_document_larger_than_the_limit_is_kept_while_it_is_the_newest() {
        let mut views = Views::default();
        views.put_within("a".repeat(40), 100);
        let large = views.put_within("b".repeat(101), 100);
        assert!(holds(&views, &[&large]));
        // The window may hand it over again, and is shown it again.
        assert_eq!(views.put_within("b".repeat(101), 100), large);
        assert!(holds(&views, &[&large]));
        let small = views.put_within("c".to_string(), 100);
        assert!(holds(&views, &[&small]));
    }
}
