//! A view as a file for the user's browser: a page of Swarmed's own that holds nothing but one
//! sandboxed frame, with the view in it.
//!
//! - **The frame, not the page, is the view's.** `sandbox="allow-scripts"` and nothing more gives
//!   the view an origin of its own, as in the window, and leaves it no say over the page: it
//!   cannot send that elsewhere, open a tab or put up a dialog.
//! - **The page is under [`VIEW_POLICY`] too,** no narrower one: a frame made from `srcdoc` takes
//!   its page's policy over, and the view's own scripts have to run.
//! - **What the window does for a view, the page does here** (`opened.html`), by the messages of
//!   the view's own script (`REPORT_HEIGHT` in `ui/src/htmlview.ts`). It has the view scroll. It
//!   makes the frame as large as the view is on paper when it is printed, since a frame prints
//!   only what is in sight. And it shows the address of a pressed link, which opens only once the
//!   user presses Open in the page itself. What a press opens is not the view's to choose: an
//!   address that is shown stays until it is answered, its host stands by itself where nothing can
//!   push it out of sight, and Open waits a moment as it comes up.
//! - **The page's own parts come first,** so that it listens before the view says anything, and
//!   what the agent wrote is the last thing in the file.
//!
//! A file has no server to send headers for it, so the rules are in `<meta>` elements. They hold
//! what a page may load and where it may go, not all that a browser does by itself:
//! `SECURITY.md` says what that leaves.

use std::path::PathBuf;

use super::{VIEW_POLICY, id_of};
use crate::error::Result;

/// The page, with a place for [`rules`] and one for the view.
const PAGE: &str = include_str!("opened.html");

/// The policy, and the word that no name in the document is to be looked up ahead of a press, as
/// the page and the view in it each carry them: neither takes the second from the other.
fn rules() -> String {
    format!(
        r#"<meta http-equiv="Content-Security-Policy" content="{VIEW_POLICY}"><meta http-equiv="x-dns-prefetch-control" content="off">"#
    )
}

/// Keeps the view's scroll bar off the paper, where it would take room that the size the view told
/// for paper knows nothing of: the text would need more lines, and its end would be cut off. It has
/// to win over the view's own script, which has the view scroll here.
const NO_BAR_ON_PAPER: &str =
    "<style>@media print { html { overflow-y: hidden !important; } }</style>";

/// What the view carries before anything of its own.
fn first_in_view() -> String {
    format!("{}{NO_BAR_ON_PAPER}", rules())
}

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

/// `document` carrying the [`rules`] inside it, and what it needs to be printed.
///
/// Both go before everything the agent wrote but a doctype, where a browser takes them into the
/// head it makes up for a document that has not opened one yet. Nothing is looked for in the
/// document: a `<head` found there may be a `<header>`, or sit in a comment or a script, and a
/// policy put after it would be in the body, where browsers ignore it.
fn with_rules(document: &str) -> String {
    let first = first_in_view();
    match after_doctype(document) {
        Some(at) => format!("{}{first}{}", &document[..at], &document[at..]),
        None => format!("<!doctype html>{first}{document}"),
    }
}

/// `document` as the value of an attribute in double quotes, where nothing else can end it or
/// stand for another character.
fn as_attribute(document: &str) -> String {
    document.replace('&', "&amp;").replace('"', "&quot;")
}

/// The page that shows `document`.
fn page(document: &str) -> String {
    // The view goes in last: text in it that reads like one of the places is not one.
    PAGE.replacen("{{rules}}", &rules(), 1).replacen(
        "{{view}}",
        &as_attribute(&with_rules(document)),
        1,
    )
}

/// Writes the page that shows `document` to a file a browser can open and returns it.
pub(super) fn file(document: &str) -> Result<PathBuf> {
    let folder = std::env::temp_dir().join("swarmed-views");
    std::fs::create_dir_all(&folder)?;
    let file = folder.join(format!("{}.html", id_of(document)));
    std::fs::write(&file, page(document))?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page that shows `document`, in two: all that is Swarmed's own before the view, and what
    /// is in the frame, read as a browser reads an attribute.
    fn shown(document: &str) -> (String, String) {
        let page = page(document);
        let (own, rest) = page.split_once(" srcdoc=\"").expect("has a frame");
        let (view, after) = rest.split_once('"').expect("the attribute ends");
        assert_eq!(after, "></iframe>\n</body>\n</html>\n", "{document}");
        let view = view.replace("&quot;", "\"").replace("&amp;", "&");
        (own.to_owned(), view)
    }

    #[test]
    fn a_view_for_the_browser_is_a_file_that_the_same_view_goes_to_again() {
        let first = file("<p>for the browser</p>").expect("writes");
        assert_eq!(first.extension().and_then(|e| e.to_str()), Some("html"));
        let written = std::fs::read_to_string(&first).expect("reads");
        assert_eq!(written, page("<p>for the browser</p>"));
        // Instead of piling up copies.
        assert_eq!(file("<p>for the browser</p>").expect("writes"), first);
        std::fs::remove_file(first).expect("cleans up");
    }

    #[test]
    fn the_page_holds_one_frame_that_may_run_scripts_and_nothing_more() {
        let (own, view) = shown("<p>hi</p>");
        assert!(own.ends_with("<iframe sandbox=\"allow-scripts\" title=\"The agent's view\""));
        assert_eq!(own.matches("<iframe").count(), 1, "{own}");
        assert!(!own.contains("allow-same-origin"), "{own}");
        assert_eq!(view, format!("<!doctype html>{}<p>hi</p>", first_in_view()));
    }

    // What the page's script does is tested by running it: `openedView.test.ts` in the UI.
    #[test]
    fn an_address_is_never_a_link_and_no_press_begins_on_open_while_it_waits() {
        for absent in [
            "<a",
            "<form",
            "href=",
            "createElement",
            "innerHTML",
            "location",
        ] {
            assert!(!PAGE.contains(absent), "{absent}");
        }
        assert!(PAGE.contains("#open:disabled { pointer-events: none; }"));
    }

    #[test]
    fn a_view_that_scrolls_here_has_no_scroll_bar_on_paper() {
        let rule = "@media print { html { overflow-y: hidden !important; } }";
        let (own, view) = shown("<html><head></head><body><p>hi</p></body></html>");
        assert_eq!(view.matches(rule).count(), 1, "{view}");
        assert!(!own.contains(rule), "{own}");
    }

    #[test]
    fn the_page_and_the_view_are_both_under_the_rules_before_anything_else() {
        let (own, view) = shown("<script>first()</script>");
        for (part, first) in [(&own, "<style>"), (&view, "<script>")] {
            let (before, _) = part.split_once(first).expect("has what the rules hold");
            assert!(before.contains(VIEW_POLICY), "{part}");
            assert!(
                before.contains(r#"<meta http-equiv="x-dns-prefetch-control" content="off">"#),
                "{part}"
            );
            assert_eq!(part.matches("Content-Security-Policy").count(), 1, "{part}");
        }
        // Read as UTF-8, whatever the view says of itself.
        assert!(own.starts_with(
            "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta http-equiv"
        ));
    }

    #[test]
    fn a_document_cannot_leave_its_frame() {
        let documents = [
            r#""></iframe><script>top.out = 1</script>"#,
            r#"'></iframe></body></html><p title="x">after</p>"#,
            "&quot;></iframe><p>written as an entity</p>&amp;quot;",
            "<p>Tom &amp; Jerry &lt;b&gt; & more</p>",
            // Text that reads like a place in the page stays text.
            "{{rules}} {{view}}",
            "é\n\t\"\u{2028}",
        ];
        for document in documents {
            let (own, view) = shown(document);
            assert_eq!(own, shown("").0, "{document}");
            assert_eq!(
                view,
                format!("<!doctype html>{}{document}", first_in_view())
            );
        }
    }

    #[test]
    fn the_rules_come_before_everything_the_document_holds() {
        // What stands before the rules, and what after them.
        let split = |document: &str| {
            let shown = with_rules(document);
            let (before, after) = shown.split_once(&first_in_view()).expect("has the rules");
            (before.to_owned(), after.to_owned())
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
}
