//! An export as a Markdown file: the title, the agent, and each run of entries under a
//! heading saying who it is from. Replies stay the Markdown they were written in; what was
//! typed, what tools were given and returned and what the terminal printed is fenced, each
//! fence longer than any run of backticks in what it holds.

use std::fmt::Write;
use std::path::PathBuf;

use super::{Entry, Head, runs};

/// The Markdown file of a conversation that `head` heads and is made of `entries`.
pub(super) fn written(head: &Head<'_>, entries: &[Entry]) -> String {
    let mut out = format!(
        "# {}\n\n{}\n",
        inline(&head.title()),
        inline(&head.byline())
    );
    for (who, run) in runs(entries) {
        // Writing to a `String` cannot fail.
        write!(out, "\n### {}\n", who.heading()).ok();
        for entry in run {
            out.push('\n');
            out.push_str(&block(entry));
            out.push('\n');
        }
    }
    out
}

/// One entry as a block of Markdown.
fn block(entry: &Entry) -> String {
    match entry {
        Entry::Message { text, images, .. } => message(text, images),
        Entry::Terminal(text) => format!(
            "**Terminal output sent to the agent:**\n\n{}",
            fenced(text, "")
        ),
        Entry::Reply(text) => text.clone(),
        Entry::Thinking(text) => quoted(&format!("**Thought:**\n\n{text}")),
        Entry::ToolCall { name, input } => {
            format!("**Tool call:** {}\n\n{}", code(name), fenced(input, "json"))
        }
        Entry::ToolResult {
            name,
            content,
            is_error,
        } => format!(
            "**{}:**\n\n{}",
            result_label(name.as_deref(), *is_error),
            fenced(content, "")
        ),
        Entry::Shown(shown) => format!("*{}*", inline(&shown.said())),
    }
}

/// A message as typed, each pasted image under it named by its path.
fn message(text: &str, images: &[PathBuf]) -> String {
    let named = images.iter().map(|image| {
        let path = backslashed(&image.display().to_string(), "<>\\");
        format!("![Pasted image](<{path}>)")
    });
    let words = (!text.is_empty()).then(|| text.to_string());
    words
        .into_iter()
        .chain(named)
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// What a tool's result is headed with: whether it failed, and the tool's name if known.
fn result_label(name: Option<&str>, is_error: bool) -> String {
    let (said, of) = if is_error {
        ("Error", "from")
    } else {
        ("Result", "of")
    };
    name.map_or_else(
        || said.to_string(),
        |name| format!("{said} {of} {}", code(name)),
    )
}

/// The longest run of backticks in `text`.
fn longest_backticks(text: &str) -> usize {
    let mut longest = 0;
    let mut run = 0;
    for character in text.chars() {
        run = if character == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    longest
}

/// `text` in a fenced block of `language`, its fence one backtick longer than any run in it,
/// and three at least.
fn fenced(text: &str, language: &str) -> String {
    let fence = "`".repeat((longest_backticks(text) + 1).max(3));
    format!(
        "{fence}{language}\n{}\n{fence}",
        text.trim_end_matches('\n')
    )
}

/// `text` as inline code, between runs of backticks longer than any in it.
fn code(text: &str) -> String {
    let ticks = "`".repeat(longest_backticks(text) + 1);
    let pad = if text.starts_with('`') || text.ends_with('`') {
        " "
    } else {
        ""
    };
    format!("{ticks}{pad}{text}{pad}{ticks}")
}

/// `text` as a block quote.
fn quoted(text: &str) -> String {
    let line = |line: &str| {
        if line.is_empty() {
            ">".to_string()
        } else {
            format!("> {line}")
        }
    };
    text.lines().map(line).collect::<Vec<_>>().join("\n")
}

/// `text` as words in a line of Markdown: what Markdown would read as more than words is
/// escaped.
fn inline(text: &str) -> String {
    backslashed(text, "\\`*_[]<>#|~")
}

/// `text` with a backslash before each of `special`.
fn backslashed(text: &str, special: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if special.contains(character) {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::Shown;

    #[test]
    fn a_fence_is_longer_than_any_run_of_backticks_in_what_it_holds() {
        assert_eq!(fenced("plain", ""), "```\nplain\n```");
        let three = fenced("before\n```\ninside\n```\n", "");
        assert_eq!(three, "````\nbefore\n```\ninside\n```\n````");
        assert_eq!(fenced("a ````` b", "json"), "``````json\na ````` b\n``````");
        assert_eq!(code("x"), "`x`");
        assert_eq!(code("a`b"), "``a`b``");
        assert_eq!(code("`a"), "`` `a ``");
    }

    #[test]
    fn each_run_is_under_who_said_it_and_each_part_shows_what_it_is() {
        let entries = [
            Entry::Message {
                from: None,
                text: "look at **this**".to_string(),
                images: vec![PathBuf::from("/data/attachments/7/pasted-1.png")],
            },
            Entry::Reply("It is *fine*.".to_string()),
            Entry::Thinking("Is it?\n\nYes.".to_string()),
            Entry::ToolCall {
                name: "Bash".to_string(),
                input: "{\n  \"command\": \"ls\"\n}".to_string(),
            },
            Entry::ToolResult {
                name: Some("Bash".to_string()),
                content: "a\n```\nb".to_string(),
                is_error: true,
            },
            Entry::Shown(Shown::View(Some("Errors *now*".to_string()))),
            Entry::Message {
                from: Some(4),
                text: "done".to_string(),
                images: vec![],
            },
        ];
        let head = Head {
            title: "Fix the  cache",
            agent: "Claude Code",
        };
        let written = written(&head, &entries);
        let expected = "# Fix the cache\n\nA conversation with Claude Code, exported from \
                        Swarmed.\n\n### User\n\nlook at **this**\n\n![Pasted \
                        image](</data/attachments/7/pasted-1.png>)\n\n### Assistant\n\nIt is \
                        *fine*.\n\n> **Thought:**\n>\n> Is it?\n>\n> Yes.\n\n**Tool call:** \
                        `Bash`\n\n```json\n{\n  \"command\": \"ls\"\n}\n```\n\n**Error from \
                        `Bash`:**\n\n````\na\n```\nb\n````\n\n*View shown: Errors \
                        \\*now\\**\n\n### Session 4\n\ndone\n";
        assert_eq!(written, expected);
    }
}
