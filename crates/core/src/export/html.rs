//! An export as one HTML file that holds all it shows and runs and loads nothing.
//!
//! Its styles are one inline stylesheet, on the system's fonts, light or dark as the system
//! is, with no `url(` and no `@import`. It has no script and no `<link>`, and a policy in a
//! `<meta>` lets it load nothing but `data:` images, so that nothing in it could fetch an
//! address even if something got through. A second `<meta>` tells a browser to look up no name of a
//! link that nobody touched. Every text is escaped. What was typed is shown as typed. Replies and
//! thinking are Markdown, drawn by `pulldown-cmark` with what could run or load taken out first:
//! HTML written in them is shown as text, an image is a link to it, and a link stays one only to an
//! `http`, `https` or `mailto` address. Thinking, tool calls, results and terminal output are
//! folded in `<details>`, which folds without a script.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use pulldown_cmark::{CodeBlockKind, Event, LinkType, Parser, Tag, TagEnd};

use super::{Entry, Head, Who, markdown_options, runs};

/// What the file may load: nothing but its own styles and the `data:` images in it. No base
/// address and no form can send it elsewhere either.
const POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; img-src data:; base-uri \
                      'none'; form-action 'none'";

/// The file's one stylesheet: the system's fonts, light or dark as the system is.
const STYLE: &str = "
:root { color-scheme: light dark; --text: #1f2328; --muted: #59636e; --line: #d1d9e0;
  --back: #ffffff; --soft: #f6f8fa; --accent: #0969da; --error: #cf222e; }
@media (prefers-color-scheme: dark) {
  :root { --text: #d5dae3; --muted: #939cab; --line: #3a4352; --back: #1c222d;
    --soft: #252c39; --accent: #6cb0ff; --error: #ff7b72; }
}
body { margin: 0; background: var(--back); color: var(--text);
  font: 15px/1.6 -apple-system, BlinkMacSystemFont, \"Segoe UI\", system-ui, sans-serif; }
main { max-width: 52rem; margin: 0 auto; padding: 2rem 1rem 4rem; }
h1 { font-size: 1.6rem; margin: 0 0 0.25rem; }
.byline { color: var(--muted); margin: 0 0 2rem; }
section { border-top: 1px solid var(--line); padding: 1rem 0; }
section > h2 { font-size: 0.8rem; letter-spacing: 0.06em; text-transform: uppercase;
  color: var(--muted); margin: 0 0 0.5rem; }
section.from-user > h2 { color: var(--accent); }
.message { white-space: pre-wrap; overflow-wrap: anywhere; }
pre { background: var(--soft); border: 1px solid var(--line); border-radius: 6px;
  padding: 0.75rem; overflow-x: auto; }
code { font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size: 0.9em; }
details { margin: 0.5rem 0; }
summary { cursor: pointer; color: var(--muted); }
details.failed > summary { color: var(--error); }
.shown, .file { color: var(--muted); font-style: italic; }
img { display: block; max-width: 100%; margin: 0.5rem 0; border: 1px solid var(--line);
  border-radius: 6px; }
blockquote { margin: 0; padding-left: 1rem; border-left: 3px solid var(--line);
  color: var(--muted); }
table { border-collapse: collapse; }
th, td { border: 1px solid var(--line); padding: 0.25rem 0.5rem; }
a { color: var(--accent); }
";

/// The HTML file of a conversation that `head` heads and is made of `entries`. A pasted
/// image is carried as the `data:` address `image` gives for its path, or named where it
/// gives none.
pub(super) fn written(
    head: &Head<'_>,
    entries: &[Entry],
    image: impl Fn(&Path) -> Option<String>,
) -> String {
    let title = escaped(&head.title());
    let mut out = format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta \
         name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta \
         http-equiv=\"Content-Security-Policy\" content=\"{POLICY}\">\n<meta \
         http-equiv=\"x-dns-prefetch-control\" content=\"off\">\n<title>{title}</title>\n\
         <style>{STYLE}</style>\n</head>\n<body>\n<main>\n<h1>{title}</h1>\n<p \
         class=\"byline\">{}</p>\n",
        escaped(&head.byline())
    );
    for (who, run) in runs(entries) {
        let class = if who == Who::Assistant {
            "from-agent"
        } else {
            "from-user"
        };
        // Writing to a `String` cannot fail.
        write!(
            out,
            "<section class=\"{class}\">\n<h2>{}</h2>\n",
            escaped(&who.heading())
        )
        .ok();
        for entry in run {
            out.push_str(&block(entry, &image));
        }
        out.push_str("</section>\n");
    }
    out.push_str("</main>\n</body>\n</html>\n");
    out
}

/// One entry as HTML.
fn block(entry: &Entry, image: &impl Fn(&Path) -> Option<String>) -> String {
    match entry {
        Entry::Message { text, images, .. } => message(text, images, image),
        Entry::Terminal(text) => folded("", "Terminal output sent to the agent", &code(text)),
        Entry::Reply(text) => format!("<div class=\"reply\">\n{}</div>\n", drawn(text)),
        Entry::Thinking(text) => folded("", "Thought", &drawn(text)),
        Entry::ToolCall { name, input } => folded(
            "",
            &format!("Tool call: <code>{}</code>", escaped(name)),
            &code(input),
        ),
        Entry::ToolResult {
            name,
            content,
            is_error,
        } => {
            let (said, of, class) = if *is_error {
                ("Error", "from", "failed")
            } else {
                ("Result", "of", "")
            };
            let of = name.as_deref().map_or_else(String::new, |name| {
                format!(" {of} <code>{}</code>", escaped(name))
            });
            folded(class, &format!("{said}{of}"), &code(content))
        }
        Entry::Shown(shown) => format!("<p class=\"shown\">{}</p>\n", escaped(&shown.said())),
    }
}

/// A message as typed, and its pasted images: each carried as the `data:` address `image`
/// gives, or named by its path where it gives none.
fn message(text: &str, images: &[PathBuf], image: &impl Fn(&Path) -> Option<String>) -> String {
    let mut out = String::new();
    if !text.is_empty() {
        writeln!(out, "<div class=\"message\">{}</div>", escaped(text)).ok();
    }
    for path in images {
        let data = image(path).filter(|data| data.starts_with("data:image/"));
        match data {
            Some(data) => writeln!(out, "<img alt=\"Pasted image\" src=\"{}\">", escaped(&data)),
            None => writeln!(
                out,
                "<p class=\"file\">Pasted image: {}</p>",
                escaped(&path.display().to_string())
            ),
        }
        .ok();
    }
    out
}

/// `inside`, folded away under `summary`, which is HTML already.
fn folded(class: &str, summary: &str, inside: &str) -> String {
    let class = if class.is_empty() {
        String::new()
    } else {
        format!(" class=\"{class}\"")
    };
    format!("<details{class}><summary>{summary}</summary>\n{inside}</details>\n")
}

/// `text` as a block of code.
fn code(text: &str) -> String {
    format!(
        "<pre><code>{}</code></pre>\n",
        escaped(text.trim_end_matches('\n'))
    )
}

/// The Markdown of a reply or of thinking as HTML that runs and loads nothing.
fn drawn(markdown: &str) -> String {
    let mut inert = Inert::default();
    let events =
        Parser::new_ext(markdown, markdown_options()).filter_map(|event| inert.event(event));
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, events);
    html
}

/// What of a Markdown text could run or load, taken out as its events go by. Which links and
/// images were kept is remembered, so that each one's end goes the way its start went.
#[derive(Default)]
struct Inert {
    /// Whether each link open now was kept, the innermost last.
    links: Vec<bool>,
    /// Whether each image open now was kept as a link, the innermost last.
    images: Vec<bool>,
}

impl Inert {
    /// Whether a link is open now, kept as one: a link in it would be one in another.
    fn in_a_link(&self) -> bool {
        self.links.contains(&true) || self.images.contains(&true)
    }

    /// `event` as it may be drawn, or `None` for one left out.
    fn event<'a>(&mut self, event: Event<'a>) -> Option<Event<'a>> {
        match event {
            // HTML written in Markdown is shown as what it says, a block of it as code.
            Event::Html(html) | Event::InlineHtml(html) => Some(Event::Text(html)),
            Event::Start(Tag::HtmlBlock) => {
                Some(Event::Start(Tag::CodeBlock(CodeBlockKind::Indented)))
            }
            Event::End(TagEnd::HtmlBlock) => Some(Event::End(TagEnd::CodeBlock)),
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                let goes = link_type == LinkType::Email || links_out(&dest_url, true);
                let kept = goes && !self.in_a_link();
                self.links.push(kept);
                kept.then_some(Event::Start(Tag::Link {
                    link_type,
                    dest_url,
                    title,
                    id,
                }))
            }
            Event::End(TagEnd::Link) => kept(self.links.pop(), TagEnd::Link),
            // An image is a link to it, for an address on the web and outside another link;
            // else its words alone.
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                let kept = links_out(&dest_url, false) && !self.in_a_link();
                self.images.push(kept);
                kept.then_some(Event::Start(Tag::Link {
                    link_type,
                    dest_url,
                    title,
                    id,
                }))
            }
            Event::End(TagEnd::Image) => kept(self.images.pop(), TagEnd::Link),
            other => Some(other),
        }
    }
}

/// The end `end`, if the start it closes was `kept`.
fn kept<'a>(kept: Option<bool>, end: TagEnd) -> Option<Event<'a>> {
    kept.unwrap_or(false).then_some(Event::End(end))
}

/// Whether `address` may stay a link: one to the web, or for `mail` an address to write to.
/// Nothing is trimmed off first: pulldown-cmark has taken off what Markdown does, and anything
/// left before the scheme makes an address a browser reads as one on the file's own disk.
fn links_out(address: &str, mail: bool) -> bool {
    let address = address.to_ascii_lowercase();
    let web = address.starts_with("http://") || address.starts_with("https://");
    web || (mail && address.starts_with("mailto:"))
}

/// `text` escaped to stand anywhere in HTML: in an element or in a quoted attribute.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_character_html_reads_as_more_than_text_is_escaped() {
        assert_eq!(
            escaped(r#"<a href="x" title='y'>Tom & Jerry</a>"#),
            "&lt;a href=&quot;x&quot; title=&#39;y&#39;&gt;Tom &amp; Jerry&lt;/a&gt;"
        );
        assert_eq!(escaped("plain words"), "plain words");
    }

    /// Whether `html` holds each of `present` and none of `absent`, saying which not.
    fn holds(html: &str, present: &[&str], absent: &[&str]) {
        let missing: Vec<&&str> = present.iter().filter(|p| !html.contains(*p)).collect();
        let there: Vec<&&str> = absent.iter().filter(|a| html.contains(*a)).collect();
        assert!(
            missing.is_empty() && there.is_empty(),
            "{missing:?} {there:?}: {html}"
        );
    }

    #[test]
    fn markdown_keeps_its_shape_and_its_links_to_the_web() {
        let html = drawn(
            "**bold** and `<code>`\n\n| a | b |\n| - | - |\n| 1 | 2 |\n\n- [x] done\n\n\
             [web](https://example.com) [mail](mailto:a@example.com) <b@example.com>\n",
        );
        let present = [
            "<strong>bold</strong>",
            "<code>&lt;code&gt;</code>",
            "<table>",
            "checked",
            "<a href=\"https://example.com\">web</a>",
            "<a href=\"mailto:a@example.com\">mail</a>",
            "href=\"mailto:b@example.com\"",
        ];
        holds(&html, &present, &[]);
    }

    #[test]
    fn markdown_loses_what_could_run_or_load() {
        let html = drawn(
            "[script](javascript:alert(1)) [file](file:///etc/hosts) [JS](  JavaScript:x) \
             [nbsp](\u{a0}http://relative.example)\n\n\
             ![shot](https://example.com/a.png) ![local](/etc/a.png) and <i onclick=x>hi</i>\n\n\
             <div onmouseover=\"x\">block</div>\n",
        );
        let present = [
            // Links anywhere but the web and mail are their words alone.
            "script ",
            " JS",
            " nbsp",
            // An image is a link to it, or its words.
            "<a href=\"https://example.com/a.png\">shot</a>",
            " local ",
            // HTML written in Markdown is text.
            "&lt;i onclick=x&gt;hi&lt;/i&gt;",
            "<pre><code>&lt;div onmouseover=",
        ];
        let absent = [
            "javascript:",
            "JavaScript:",
            "file://",
            "relative.example",
            "<img",
            "<i ",
            "<div",
        ];
        holds(&html, &present, &absent);
    }

    #[test]
    fn an_image_in_a_link_is_its_words_so_that_no_link_is_in_another() {
        let html = drawn(
            "[![shot](https://example.com/a.png)](https://example.com) and \
             ![see [more](https://example.com/more)](https://example.com/b.png)\n",
        );
        assert_eq!(html.matches("<a ").count(), 2, "{html}");
        let present = [
            "<a href=\"https://example.com\">shot</a>",
            "<a href=\"https://example.com/b.png\">see more</a>",
        ];
        holds(&html, &present, &["a.png", "/more"]);
    }
}
