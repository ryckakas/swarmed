//! A session's conversation as a Markdown or HTML file, to keep or hand on (#711).
//!
//! Swarmed has no server, so a conversation leaves it as a file the user saves: the core writes
//! its text, the command line prints it and the window saves it where its save dialog says.
//! What goes in follows from what an export is: the user's own copy of what was said, which
//! they may pass to anyone.
//!
//! - **What was said** always goes in: the messages and the replies, each under who said it.
//!   What a rewind took back is left out ([`rewind::counted`]), as everything that hands a
//!   conversation on leaves it out.
//! - **Asked for, off by default:** what the model thought, the tools it called with their
//!   input, what they returned (which can hold anything a file or a command showed, secrets
//!   included), what the session's terminal printed that went to the agent with a message, and
//!   the images pasted into messages: the Markdown file names them, the HTML file carries them
//!   as `data:` images ([`Core::session_image`]).
//! - **Never in:** what is only the user's to look at
//!   (`docs/development/secrets-and-untrusted-content.md`): Claude Code's screens and
//!   the images tools returned, whose results keep only their `[image]` placeholders. A
//!   sub-agent is only its call and the report it ended with, under the tool choices: nothing
//!   of [`AgentEvent::Sub`] goes in.
//! - **Views and MCP apps never run in the file.** Each is a line saying it was shown, with
//!   its title or, for an app, its server and tool. An `html-view` block in a reply is such a
//!   line too. Nothing of an app's document is read.
//! - **The HTML file is inert** (`export/html.rs`): one inline stylesheet, no script, no link,
//!   nothing loaded from anywhere, and a policy in a `<meta>` that says so again. Every text is
//!   escaped; HTML written in Markdown shows as text, an image in Markdown is a link, and only
//!   `http`, `https` and `mailto` links stay links. The core draws it, so the command line can
//!   export it too: math shows as its TeX source, and code has no colours.
//! - **Where it is written:** only a whole path that ends as the format's files do, so that a
//!   window cannot have it write over a file of another kind. The native dialog has asked
//!   about one that is there already, so it is written over.

mod html;
mod markdown;

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::agent::AgentEvent;
use crate::error::{Error, Result};
use crate::{Core, attach, rewind};

/// The kind of file a conversation is exported as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    /// Markdown, the way the replies are written.
    Markdown,
    /// One HTML file that holds all it shows, and runs and loads nothing.
    Html,
}

impl ExportFormat {
    /// The endings a file of this kind may have, the usual one first, without the dot.
    #[must_use]
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Markdown => &["md", "markdown"],
            Self::Html => &["html", "htm"],
        }
    }
}

/// What goes into an export besides what was said, each left out unless asked for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a choice of its own in the export dialog, made apart from the others"
)]
pub struct ExportParts {
    /// What the model thought.
    pub thinking: bool,
    /// The tools the agent called, by name and input.
    pub tools: bool,
    /// What the tools returned, which can hold anything a file or a command showed.
    pub results: bool,
    /// What the session's terminal printed that went to the agent with a message.
    pub terminal: bool,
    /// The images pasted into messages.
    pub images: bool,
}

/// Who an entry is from: each run of entries from one is written under a heading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Who {
    /// The user.
    User,
    /// Another session, whose agent left the message.
    Session(i64),
    /// The session's agent.
    Assistant,
}

impl Who {
    /// The heading a run of entries from it is written under, in the words of `fork::turn`.
    fn heading(self) -> String {
        match self {
            Self::User => "User".to_string(),
            Self::Session(id) => format!("Session {id}"),
            Self::Assistant => "Assistant".to_string(),
        }
    }
}

/// Something a view or an app was, said in a line where it was shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Shown {
    /// A view the agent drew, with its title if it gave one.
    View(Option<String>),
    /// An MCP app, by its server and tool.
    App {
        /// The server, by the agent's name for it.
        server: String,
        /// The tool, by the server's name for it.
        tool: String,
    },
}

impl Shown {
    /// The line it is said in.
    fn said(&self) -> String {
        match self {
            Self::View(Some(title)) if !title.trim().is_empty() => {
                format!("View shown: {}", one_line(title))
            }
            Self::View(_) => "View shown".to_string(),
            Self::App { server, tool } => {
                format!("App shown: {} from {}", one_line(tool), one_line(server))
            }
        }
    }
}

/// One thing of a conversation, as an export writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Entry {
    /// A message sent into the session, as typed but for the pasted images it listed, which
    /// are in `images` when they were asked for.
    Message {
        /// The session whose agent left it, if it was not the user.
        from: Option<i64>,
        /// The words, and what else it lists.
        text: String,
        /// The pasted images, each by its path.
        images: Vec<PathBuf>,
    },
    /// What the session's terminal printed, which went to the agent with the next message.
    Terminal(String),
    /// A part of a reply, in Markdown.
    Reply(String),
    /// What the model thought, in Markdown.
    Thinking(String),
    /// A tool the agent called.
    ToolCall {
        /// The tool's name.
        name: String,
        /// Its input, as JSON laid out to be read.
        input: String,
    },
    /// What a tool returned.
    ToolResult {
        /// The name of the tool, from its call, if the call is there.
        name: Option<String>,
        /// What it returned, as text.
        content: String,
        /// Whether the tool said it failed.
        is_error: bool,
    },
    /// A view or an app that was shown.
    Shown(Shown),
}

impl Entry {
    /// Who it is from.
    fn who(&self) -> Who {
        match self {
            Self::Message { from: Some(id), .. } => Who::Session(*id),
            Self::Message { .. } | Self::Terminal(_) => Who::User,
            _ => Who::Assistant,
        }
    }
}

/// `entries` in runs, each from one who, in order.
pub(crate) fn runs(entries: &[Entry]) -> impl Iterator<Item = (Who, &[Entry])> {
    entries
        .chunk_by(|one, next| one.who() == next.who())
        .filter_map(|run| Some((run.first()?.who(), run)))
}

/// What a session's export is headed with.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Head<'a> {
    /// The session's title.
    pub(crate) title: &'a str,
    /// The name of the agent that ran it.
    pub(crate) agent: &'a str,
}

impl Head<'_> {
    /// The title, or what stands for one when the session has none.
    fn title(&self) -> String {
        let title = one_line(self.title);
        if title.is_empty() {
            "Conversation".to_string()
        } else {
            title
        }
    }

    /// The line under the title, naming the agent.
    fn byline(&self) -> String {
        format!("A conversation with {}, exported from Swarmed.", self.agent)
    }
}

/// `text` on one line, its runs of white space each one space.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// How the Markdown of replies and thinking is read: as the window reads it, with tables,
/// strikethrough and task lists. Never with heading attributes, which would let attributes of
/// the agent's into the HTML.
fn markdown_options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

/// What of `events` an export writes, in order, with what `parts` asks for. Images pasted
/// into messages are told by being right in `folder`, the session's own. A view drawn again
/// under its id is said once, where it was first shown.
pub(crate) fn entries(events: &[AgentEvent], parts: ExportParts, folder: &Path) -> Vec<Entry> {
    let calls: HashMap<&str, &str> = events
        .iter()
        .filter_map(|event| match event {
            AgentEvent::ToolUse { id, name, .. } => Some((id.as_str(), name.as_str())),
            _ => None,
        })
        .collect();
    let read = Read {
        parts,
        folder,
        calls: &calls,
    };
    let mut drawn = HashSet::new();
    rewind::counted(events)
        .filter(|event| first_drawing(event, &mut drawn))
        .flat_map(|event| read.entries_of(event))
        .collect()
}

/// Whether `event` is anything but a view drawn again under an id one of those before it had:
/// the ids of those are `drawn`. A view without an id is a drawing of its own each time.
fn first_drawing<'a>(event: &'a AgentEvent, drawn: &mut HashSet<&'a str>) -> bool {
    match event {
        AgentEvent::View {
            html, id: Some(id), ..
        } if !html.trim().is_empty() => drawn.insert(id.as_str()),
        _ => true,
    }
}

/// What [`entries`] reads each event with.
struct Read<'a> {
    parts: ExportParts,
    folder: &'a Path,
    /// The tools called, by name, by the id of each call.
    calls: &'a HashMap<&'a str, &'a str>,
}

impl Read<'_> {
    /// What of `event` an export writes: nothing, for most kinds.
    fn entries_of(&self, event: &AgentEvent) -> Vec<Entry> {
        let parts = self.parts;
        match event {
            AgentEvent::UserMessage {
                text, from_session, ..
            } => vec![self.message(text, *from_session)],
            AgentEvent::Text { text } => reply(text),
            AgentEvent::Thinking { text } if parts.thinking && !text.trim().is_empty() => {
                vec![Entry::Thinking(text.clone())]
            }
            AgentEvent::ToolUse { name, input, .. } if parts.tools => vec![Entry::ToolCall {
                name: name.clone(),
                input: laid_out(input),
            }],
            // What a tool returned as images never goes in: only its text, placeholders and all.
            AgentEvent::ToolResult {
                tool_use_id,
                content,
                is_error,
                ..
            } if parts.results => vec![Entry::ToolResult {
                name: self
                    .calls
                    .get(tool_use_id.as_str())
                    .map(|&name| name.into()),
                content: content.clone(),
                is_error: *is_error,
            }],
            AgentEvent::TerminalShared { text } if parts.terminal => {
                vec![Entry::Terminal(text.clone())]
            }
            // An update that only hands a view data shows nothing new.
            AgentEvent::View { html, title, .. } if !html.trim().is_empty() => {
                vec![Entry::Shown(Shown::View(title.clone()))]
            }
            AgentEvent::App { server, tool, .. } => vec![Entry::Shown(Shown::App {
                server: server.clone(),
                tool: tool.clone(),
            })],
            _ => Vec::new(),
        }
    }

    /// A message, its pasted images taken out of its list of files, and kept if asked for.
    fn message(&self, text: &str, from: Option<i64>) -> Entry {
        let (text, pasted) = attach::without_pasted(text, self.folder);
        let images = if self.parts.images {
            pasted
        } else {
            Vec::new()
        };
        Entry::Message { from, text, images }
    }
}

/// `input` as JSON laid out to be read.
fn laid_out(input: &Value) -> String {
    serde_json::to_string_pretty(input).unwrap_or_else(|_| input.to_string())
}

/// A reply as entries: its Markdown, with each `html-view` block in it, a view the agent drew
/// right in its words, said in a line instead.
fn reply(text: &str) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut from = 0;
    for block in view_blocks(text) {
        push_reply(&mut entries, &text[from..block.start]);
        entries.push(Entry::Shown(Shown::View(None)));
        from = block.end;
    }
    push_reply(&mut entries, &text[from..]);
    entries
}

/// Adds `part` of a reply to `entries`, unless there is nothing in it.
fn push_reply(entries: &mut Vec<Entry>, part: &str) {
    let part = part.trim_start_matches(['\n', '\r']).trim_end();
    if !part.is_empty() {
        entries.push(Entry::Reply(part.to_string()));
    }
}

/// Where the `html-view` blocks of a reply are, found as Markdown reads them: a fence inside
/// another block of code, or one that is only quoted in words, is none.
fn view_blocks(text: &str) -> Vec<Range<usize>> {
    let is_view = |info: &str| info.split_whitespace().next() == Some("html-view");
    Parser::new_ext(text, markdown_options())
        .into_offset_iter()
        .filter_map(|(event, range)| match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) if is_view(&info) => {
                Some(range)
            }
            _ => None,
        })
        .collect()
}

/// Refuses `path` unless it is a whole path ending as files of `format` do.
fn check_path(format: ExportFormat, path: &Path) -> Result<()> {
    let extensions = format.extensions();
    let fits = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extensions
                .iter()
                .any(|allowed| extension.eq_ignore_ascii_case(allowed))
        });
    if path.is_absolute() && fits {
        return Ok(());
    }
    let endings: Vec<String> = extensions
        .iter()
        .map(|ending| format!(".{ending}"))
        .collect();
    Err(Error::ExportPath {
        path: path.to_path_buf(),
        endings: endings.join(" or "),
    })
}

impl Core {
    /// The conversation of session `id` as the text of a Markdown or HTML file, with what
    /// `parts` asks for besides what was said. What a rewind took back, Claude Code's screens,
    /// the images tools returned and what sub-agents said are never in it, and views and apps
    /// are only a line each (`export.rs`).
    pub fn session_export(
        &self,
        id: i64,
        format: ExportFormat,
        parts: ExportParts,
    ) -> Result<String> {
        let session = self.session(id)?;
        let events = self.session_events(id)?;
        let entries = entries(&events, parts, &self.paths.attachments(id));
        let agent = self.agents_now().name(&session.agent);
        let head = Head {
            title: &session.title,
            agent: agent.as_deref().unwrap_or(&session.agent),
        };
        Ok(match format {
            ExportFormat::Markdown => markdown::written(&head, &entries),
            ExportFormat::Html => {
                html::written(&head, &entries, |path| self.session_image(id, path).ok())
            }
        })
    }

    /// Writes the export of session `id` ([`Core::session_export`]) to `path`, over a file
    /// that is there. Only a whole path ending as files of `format` do is written to:
    /// anything else is [`Error::ExportPath`].
    pub fn session_export_to(
        &self,
        id: i64,
        format: ExportFormat,
        parts: ExportParts,
        path: &Path,
    ) -> Result<()> {
        check_path(format, path)?;
        let text = self.session_export(id, format, parts)?;
        std::fs::write(path, text)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const FOLDER: &str = "/data/attachments/7";

    /// What a part says in Markdown and in HTML, and how it is asked for.
    type Asked = (&'static str, &'static str, fn(&mut ExportParts));

    fn user(text: &str) -> AgentEvent {
        AgentEvent::UserMessage {
            text: text.to_string(),
            remote: false,
            outside: false,
            at_reset: false,
            after_error: false,
            from_session: None,
            scheduled: None,
            watched: None,
            pull_fix: None,
        }
    }

    fn reply(text: &str) -> AgentEvent {
        AgentEvent::Text {
            text: text.to_string(),
        }
    }

    fn call(id: &str, name: &str) -> AgentEvent {
        AgentEvent::ToolUse {
            id: id.to_string(),
            name: name.to_string(),
            input: json!({ "command": "cat .env" }),
        }
    }

    fn result(id: &str, content: &str, images: Vec<PathBuf>) -> AgentEvent {
        AgentEvent::ToolResult {
            tool_use_id: id.to_string(),
            content: content.to_string(),
            is_error: false,
            images,
            returned: Vec::new(),
        }
    }

    fn view(html: &str, title: Option<&str>) -> AgentEvent {
        AgentEvent::View {
            html: html.to_string(),
            id: Some("errors".to_string()),
            title: title.map(String::from),
            data: html.is_empty().then(|| json!({ "errors": 3 })),
        }
    }

    fn every_part() -> ExportParts {
        ExportParts {
            thinking: true,
            tools: true,
            results: true,
            terminal: true,
            images: true,
        }
    }

    fn both(events: &[AgentEvent], parts: ExportParts) -> (String, String) {
        let entries = entries(events, parts, Path::new(FOLDER));
        let head = Head {
            title: "Demo",
            agent: "Claude Code",
        };
        let image = |_: &Path| Some("data:image/png;base64,iVBORw0KGgo=".to_string());
        (
            markdown::written(&head, &entries),
            html::written(&head, &entries, image),
        )
    }

    #[test]
    fn what_a_rewind_took_back_is_left_out() {
        let events = [
            user("first"),
            reply("one"),
            user("taken back"),
            reply("gone"),
            AgentEvent::Rewound {
                to: 1,
                files: false,
                resume_at: None,
                commits_since: None,
            },
            user("instead"),
            reply("kept"),
        ];
        let (markdown, html) = both(&events, every_part());
        for written in [&markdown, &html] {
            let kept = ["first", "one", "instead", "kept"];
            assert!(kept.iter().all(|said| written.contains(said)), "{written}");
            assert!(!written.contains("taken back"), "{written}");
            assert!(!written.contains("gone"), "{written}");
        }
    }

    #[test]
    fn screens_returned_images_and_what_sub_agents_said_never_go_in() {
        let screen = AgentEvent::Screen {
            command: "usage".to_string(),
            title: "Usage screen".to_string(),
            note: "screen note".to_string(),
            sections: Vec::new(),
        };
        let sub = AgentEvent::Sub {
            parent: "task-1".to_string(),
            event: Box::new(reply("what the sub-agent said")),
        };
        // Named as the images tools return are, in the same folder as pasted ones.
        let shot = PathBuf::from(FOLDER).join("tool-shot-1-1.png");
        let attached = format!("go\n\nAttached files:\n- {FOLDER}/tool-x-1.png");
        let events = [
            user(&attached),
            call("task-1", "Task"),
            sub,
            result("task-1", "the report it ended with", Vec::new()),
            screen,
            call("shot-1", "browser_take_screenshot"),
            result("shot-1", "Took it\n[image]", vec![shot]),
        ];
        let (markdown, html) = both(&events, every_part());
        for written in [&markdown, &html] {
            assert!(!written.contains("Usage screen"), "{written}");
            assert!(!written.contains("screen note"), "{written}");
            assert!(!written.contains("what the sub-agent said"), "{written}");
            assert!(!written.contains("tool-shot-1-1"), "{written}");
            // The sub-agent's call and report, and the placeholder of the image, stay.
            assert!(written.contains("the report it ended with"), "{written}");
            assert!(written.contains("[image]"), "{written}");
        }
        // An image a tool returned, attached to a message by its path, is no pasted image:
        // its line stays in the list as any file's, and the file never goes in.
        assert!(!markdown.contains("![Pasted image]"), "{markdown}");
        assert!(
            markdown.contains(&format!("- {FOLDER}/tool-x-1.png")),
            "{markdown}"
        );
        assert!(!html.contains("<img"), "{html}");
        assert!(!html.contains("data:image"), "{html}");
    }

    #[test]
    fn a_view_drawn_again_under_its_id_is_said_once_where_it_was_first_shown() {
        let loose = AgentEvent::View {
            html: "<p>loose</p>".to_string(),
            id: None,
            title: Some("Loose".to_string()),
            data: None,
        };
        let events = [
            user("watch it"),
            view("<p>3 errors</p>", Some("Sentry errors")),
            reply("between"),
            view("<p>4 errors</p>", Some("Sentry errors redrawn")),
            view("", None),
            loose.clone(),
            loose,
        ];
        let (markdown, html) = both(&events, every_part());
        for written in [&markdown, &html] {
            assert_eq!(written.matches("View shown: Sentry errors").count(), 1);
            assert!(!written.contains("redrawn"), "{written}");
            // A view with no id is a drawing of its own each time.
            assert_eq!(written.matches("View shown: Loose").count(), 2);
            let first = written.find("View shown: Sentry").expect("shown");
            let between = written.find("between").expect("said");
            assert!(first < between, "{written}");
        }
    }

    #[test]
    fn each_part_is_left_out_unless_asked_for() {
        let pasted = format!("{FOLDER}/pasted-1.png");
        let events = [
            AgentEvent::TerminalShared {
                text: "$ make\nterminal output".to_string(),
            },
            user(&format!("look\n\nAttached files:\n- {pasted}")),
            AgentEvent::Thinking {
                text: "model thought".to_string(),
            },
            call("bash-1", "Bash"),
            result("bash-1", "SECRET=1", Vec::new()),
            reply("answer"),
        ];
        // What each part says, in Markdown and in HTML, and how it is asked for. The HTML
        // file carries a pasted image as such, not by its name.
        let said: [Asked; 5] = [
            ("terminal output", "terminal output", |parts| {
                parts.terminal = true;
            }),
            ("model thought", "model thought", |parts| {
                parts.thinking = true;
            }),
            ("cat .env", "cat .env", |parts| parts.tools = true),
            ("SECRET=1", "SECRET=1", |parts| parts.results = true),
            ("pasted-1.png", "src=\"data:image/png;base64,", |parts| {
                parts.images = true;
            }),
        ];
        let (markdown, html) = both(&events, ExportParts::default());
        for written in [&markdown, &html] {
            assert!(written.contains("look") && written.contains("answer"));
            let found = said.iter().find(|(what, ..)| written.contains(what));
            assert_eq!(found.map(|(what, ..)| what), None, "{written}");
            assert!(!written.contains("Attached files"), "{written}");
        }
        for (in_markdown, in_html, ask) in &said {
            let mut parts = ExportParts::default();
            ask(&mut parts);
            let (markdown, html) = both(&events, parts);
            assert!(markdown.contains(in_markdown), "{in_markdown}: {markdown}");
            assert!(html.contains(in_html), "{in_html}: {html}");
        }
    }

    #[test]
    fn views_and_apps_are_never_live_only_a_line_each() {
        let fence = "Here:\n\n```html-view\n<script>alert('fence')</script>\n```\n\nThat is all.";
        let events = [
            user("show me"),
            view(
                "<script>alert(1)</script><p>errors</p>",
                Some("Sentry errors"),
            ),
            view("", None),
            reply(fence),
            reply("```html\n<b>only code</b>\n```"),
            AgentEvent::App {
                tool_use_id: "app-1".to_string(),
                server: "charts".to_string(),
                tool: "draw".to_string(),
                uri: "ui://charts/draw".to_string(),
                document: Some(PathBuf::from("/data/attachments/7/app-1.html")),
                note: None,
                csp: crate::apps::AppCsp::default(),
                permissions: Vec::new(),
                prefers_border: None,
                callable: Vec::new(),
                result: None,
                html: None,
            },
        ];
        let (markdown, html) = both(&events, every_part());
        for written in [&markdown, &html] {
            assert!(!written.contains("<script"), "{written}");
            assert!(!written.contains("alert("), "{written}");
            assert!(!written.contains("html-view"), "{written}");
            assert!(written.contains("View shown: Sentry errors"), "{written}");
            assert!(written.contains("Here:") && written.contains("That is all."));
            assert!(written.contains("App shown: draw from charts"), "{written}");
            assert!(!written.contains("app-1.html"), "{written}");
            assert_eq!(written.matches("View shown").count(), 2, "{written}");
        }
        // A block of code that is not a view stays code.
        assert!(
            markdown.contains("```html\n<b>only code</b>\n```"),
            "{markdown}"
        );
        assert!(html.contains("&lt;b&gt;only code&lt;/b&gt;"), "{html}");
    }

    #[test]
    fn the_html_file_is_escaped_and_loads_nothing() {
        let events = [
            user("<b>bold?</b> & more"),
            reply(
                "<script>alert(1)</script>\n\nSee <img src=http://example.com/x.png \
                 onerror=alert(2)> and ![x](http://example.com/a.png) and \
                 [x](javascript:alert(3)).\n\n<link rel=stylesheet href=http://example.com/s.css>",
            ),
        ];
        let entries = entries(&events, every_part(), Path::new(FOLDER));
        let head = Head {
            title: "<title> & \"quotes\"",
            agent: "Claude Code",
        };
        let html = html::written(&head, &entries, |_| None);
        assert!(html.starts_with("<!doctype html>\n"), "{html}");
        assert!(html.contains(
            "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; \
             style-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'\">"
        ));
        // Nothing of the conversation comes before what is said of its links.
        let (before, _) = html
            .split_once("<meta http-equiv=\"x-dns-prefetch-control\" content=\"off\">")
            .expect("says it");
        assert!(!before.contains("title"), "{before}");
        assert!(html.contains("<title>&lt;title&gt; &amp; &quot;quotes&quot;</title>"));
        assert!(
            html.contains("&lt;b&gt;bold?&lt;/b&gt; &amp; more"),
            "{html}"
        );
        for absent in [
            "<script",
            "<link",
            "<img",
            "src=\"http",
            "javascript:",
            "url(",
            "@import",
            "<b>",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        // The image is a link to it, which loads nothing until followed.
        assert!(
            html.contains("<a href=\"http://example.com/a.png\">x</a>"),
            "{html}"
        );
    }

    #[test]
    fn a_path_is_written_to_only_if_it_is_whole_and_ends_as_the_format_does() {
        for (format, path) in [
            (ExportFormat::Markdown, "/tmp/a.md"),
            (ExportFormat::Markdown, "/tmp/a.MARKDOWN"),
            (ExportFormat::Html, "/tmp/a.html"),
            (ExportFormat::Html, "/tmp/a.htm"),
        ] {
            assert!(check_path(format, Path::new(path)).is_ok(), "{path}");
        }
        for (format, path) in [
            (ExportFormat::Markdown, "a.md"),
            (ExportFormat::Markdown, "/tmp/a.html"),
            (ExportFormat::Markdown, "/Users/me/.zshrc"),
            (ExportFormat::Html, "/tmp/a.md"),
            (ExportFormat::Html, "/tmp/html"),
        ] {
            let refused = check_path(format, Path::new(path));
            assert!(matches!(refused, Err(Error::ExportPath { .. })), "{path}");
        }
        let said = check_path(ExportFormat::Markdown, Path::new("/x.txt"))
            .expect_err("refused")
            .to_string();
        assert_eq!(
            said,
            "an export goes to a whole path ending in .md or .markdown, not /x.txt"
        );
    }

    #[test]
    fn the_formats_and_parts_are_named_as_the_window_sends_them() {
        let format: ExportFormat = serde_json::from_value(json!("html")).expect("reads");
        assert_eq!(format, ExportFormat::Html);
        assert_eq!(json!(ExportFormat::Markdown), json!("markdown"));
        let parts: ExportParts =
            serde_json::from_value(json!({ "results": true, "images": true })).expect("reads");
        assert_eq!(
            parts,
            ExportParts {
                results: true,
                images: true,
                ..ExportParts::default()
            }
        );
    }
}
