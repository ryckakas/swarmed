//! `swarmed link`: reads a `swarmed://` link and says what it opens, or writes one.
//!
//! What a link may do is the core's to say (`links.rs`): it opens the window on a repository, a
//! task or a session, or fills New task with text for the user to read and send, and never
//! does anything by itself.
//!
//! `swarmed link URL` says what the link opens here now, the parameters it gave that are not
//! used, and fails with why if it opens nothing. Its text is anyone's, so it is printed without
//! the characters that would make the terminal do something. `swarmed link session ID`, `open
//! REPOSITORY [TASK]`, `new REPOSITORY TEXT` and `chat TEXT` print a link, encoded, as the app
//! reads it back, its text without what a reader could not see. One that would open nothing
//! here now is printed all the same, since it may be meant for another Swarmed, with why on
//! stderr. One that could never be opened is refused, and so is an `--agent` or `--model` the
//! app would leave out, such as one that starts with `-`.

use anyhow::{Result, bail};
use clap::{Args, Subcommand};
use swarmed_core::{CHATS, Core, Link, LinkOpened, LinkTarget, ParsedLink, parse_link};

use crate::{aside, printable, say};

/// What `swarmed link` is given: a link to read, or which one to write.
#[derive(Debug, Args)]
#[command(args_conflicts_with_subcommands = true, arg_required_else_help = true)]
pub(crate) struct LinkArgs {
    /// A link to read, such as `swarmed://session/12`: what it opens here now.
    url: Option<String>,
    #[command(subcommand)]
    command: Option<LinkCommand>,
}

#[derive(Debug, Subcommand)]
pub(crate) enum LinkCommand {
    /// Write a link to a session, by its id.
    Session { id: i64 },
    /// Write a link to a repository's New task, or with TASK to one of its tasks.
    Open {
        project: String,
        task: Option<String>,
    },
    /// Write a link that fills New task in a repository with TEXT, for whoever opens it to read
    /// and send.
    New {
        project: String,
        #[arg(allow_hyphen_values = true)]
        text: String,
        #[command(flatten)]
        picks: Picks,
    },
    /// Write a link that fills a new chat with TEXT, for whoever opens it to read and send.
    Chat {
        #[arg(allow_hyphen_values = true)]
        text: String,
        #[command(flatten)]
        picks: Picks,
    },
}

/// What a link that fills New task may preselect. Never supervision: a link widens nothing.
#[derive(Debug, Args)]
pub(crate) struct Picks {
    /// The agent to preselect, by its id, such as `claude` or `codex`.
    #[arg(long)]
    agent: Option<String>,
    /// The model to preselect, if the agent offers it.
    #[arg(long)]
    model: Option<String>,
}

/// Runs `swarmed link`.
pub(crate) fn run(core: &Core, args: LinkArgs) -> Result<()> {
    match (args.command, args.url) {
        (Some(command), _) => write(core, command),
        (None, Some(url)) => read(core, &url),
        (None, None) => {
            bail!("give a link to read, or say which to write: see `swarmed link --help`")
        }
    }
}

/// Says what `url` opens here now, or fails with why it opens nothing.
fn read(core: &Core, url: &str) -> Result<()> {
    let LinkOpened {
        target,
        refused,
        ignored,
    } = core.link_open(url);
    let ignored = (!ignored.is_empty()).then(|| format!("ignored: {}", ignored.join(", ")));
    let Some(target) = target else {
        if let Some(line) = &ignored {
            aside(line);
        }
        bail!("{}", refused.unwrap_or_default());
    };
    for line in said(&target).iter().chain(&ignored) {
        say(line);
    }
    Ok(())
}

/// What `target` opens, in lines: what is there, and a New task's picks and text.
fn said(target: &LinkTarget) -> Vec<String> {
    match target {
        LinkTarget::Repository { project } => vec![format!("opens New task in {project}")],
        LinkTarget::Task {
            project,
            task,
            put_away,
        } => {
            let away = if *put_away {
                ", put away: the window offers to bring it back"
            } else {
                ""
            };
            vec![format!("opens task {task} of {project}{away}")]
        }
        LinkTarget::Session {
            session_id,
            project,
            task,
            closed,
        } => {
            let place = if project == CHATS {
                format!("chat {task}")
            } else {
                format!("task {task} of {project}")
            };
            let closed = if *closed {
                ", closed: the window offers to reopen it"
            } else {
                ""
            };
            vec![format!("opens session {session_id}, in {place}{closed}")]
        }
        LinkTarget::NewTask {
            project,
            text,
            agent,
            model,
        } => filled(project.as_deref(), text, agent.as_deref(), model.as_deref()),
    }
}

/// What a link that fills New task opens, its picks, and its text, each line set apart.
fn filled(
    project: Option<&str>,
    text: &str,
    agent: Option<&str>,
    model: Option<&str>,
) -> Vec<String> {
    let place = project.map_or_else(
        || "a new chat".to_string(),
        |project| format!("New task in {project}"),
    );
    let mut lines = vec![format!("fills {place} for you to read: nothing is sent")];
    lines.extend(agent.map(|agent| format!("agent: {agent}")));
    lines.extend(model.map(|model| format!("model: {model}")));
    if text.is_empty() {
        lines.push("no text".to_string());
    }
    lines.extend(printable(text).lines().map(|line| format!("  | {line}")));
    lines
}

/// Prints the link `command` asks for, as the app reads it back.
fn write(core: &Core, command: LinkCommand) -> Result<()> {
    let link = match command {
        LinkCommand::Session { id } => Link::Session { id },
        LinkCommand::Open {
            project,
            task: None,
        } => Link::Repository { project },
        LinkCommand::Open {
            project,
            task: Some(task),
        } => Link::Task { project, task },
        LinkCommand::New {
            project,
            text,
            picks,
        } => new_task(Some(project), text, picks),
        LinkCommand::Chat { text, picks } => new_task(None, text, picks),
    };
    let parsed = written(&link)?;
    say(&parsed.link.url());
    match core.link_resolve(&parsed.link) {
        Err(why) => aside(&format!("It opens nothing here now: {why}.")),
        Ok(LinkTarget::NewTask { agent: None, .. }) if picked_agent(&parsed.link) => {
            aside("Its agent is none here: the window here would leave it out.");
        }
        Ok(_) => {}
    }
    Ok(())
}

/// What `--agent` and `--model` take, as a refusal says it.
const PLAIN_NAME: &str = "letters, digits and `._:/@-[]`, at most 100, the first no `-`";

/// `link` as the app reads it back, its text without what the reader of the link could not
/// see. Refused if the app would refuse it, or would leave out its agent or model: what it
/// would not use is not written.
fn written(link: &Link) -> Result<ParsedLink> {
    let parsed = parse_link(&link.url())?;
    if let Some(name) = parsed.ignored.first() {
        bail!("--{name} takes a plain name: {PLAIN_NAME}");
    }
    Ok(parsed)
}

fn new_task(project: Option<String>, text: String, picks: Picks) -> Link {
    Link::NewTask {
        project,
        text,
        agent: picks.agent,
        model: picks.model,
    }
}

/// Whether `link` preselects an agent.
fn picked_agent(link: &Link) -> bool {
    matches!(link, Link::NewTask { agent: Some(_), .. })
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;

    #[derive(Debug, Parser)]
    struct Cli {
        #[command(flatten)]
        args: LinkArgs,
    }

    /// `swarmed link` with `words` after it, as read, or `None` if it is refused.
    fn parsed(words: &[&str]) -> Option<LinkArgs> {
        let words = ["link"].iter().chain(words);
        Cli::try_parse_from(words).ok().map(|cli| cli.args)
    }

    fn command(words: &[&str]) -> LinkCommand {
        match parsed(words) {
            Some(LinkArgs {
                command: Some(command),
                url: None,
            }) => command,
            other => panic!("{words:?} writes no link: {other:?}"),
        }
    }

    #[test]
    fn a_link_is_read_or_written_never_both() {
        let read = parsed(&["swarmed://session/12"]).expect("reads");
        assert_eq!(read.url.as_deref(), Some("swarmed://session/12"));
        assert!(read.command.is_none());
        assert!(matches!(
            command(&["session", "12"]),
            LinkCommand::Session { id: 12 }
        ));
        assert!(
            parsed(&[]).is_none(),
            "nothing to do is refused, with the help"
        );
        assert!(parsed(&["swarmed://session/12", "session", "12"]).is_none());
    }

    #[test]
    fn each_kind_is_written() {
        let open = |words: &[&str]| match command(words) {
            LinkCommand::Open { project, task } => (project, task),
            other => panic!("not open: {other:?}"),
        };
        assert_eq!(open(&["open", "shop"]), ("shop".into(), None));
        assert_eq!(
            open(&["open", "shop", "fix-login"]),
            ("shop".into(), Some("fix-login".into()))
        );
        match command(&[
            "new", "shop", "-fix it", "--agent", "codex", "--model", "o3",
        ]) {
            LinkCommand::New {
                project,
                text,
                picks,
            } => {
                assert_eq!((project.as_str(), text.as_str()), ("shop", "-fix it"));
                assert_eq!(picks.agent.as_deref(), Some("codex"));
                assert_eq!(picks.model.as_deref(), Some("o3"));
            }
            other => panic!("not new: {other:?}"),
        }
        match command(&["chat", "hello"]) {
            LinkCommand::Chat { text, picks } => {
                assert_eq!(text, "hello");
                assert!(picks.agent.is_none() && picks.model.is_none());
            }
            other => panic!("not a chat: {other:?}"),
        }
        assert!(parsed(&["new", "shop"]).is_none(), "new takes text");
        assert!(
            parsed(&["chat", "hi", "--mode", "bypass"]).is_none(),
            "nor supervision"
        );
    }

    fn picked(agent: Option<&str>, model: Option<&str>) -> Link {
        Link::NewTask {
            project: Some("shop".to_string()),
            text: "hi\u{200B}\u{E0041}".to_string(),
            agent: agent.map(String::from),
            model: model.map(String::from),
        }
    }

    #[test]
    fn a_link_is_written_as_the_app_reads_it_or_not_at_all() {
        let link = written(&picked(Some("codex"), Some("o3"))).expect("written");
        assert_eq!(
            link.link.url(),
            "swarmed://new/shop?q=hi&agent=codex&model=o3",
            "what the reader could not see is not written"
        );
        // A value that starts with `-` reaches clap only joined to its option, and is refused
        // all the same: a program could take it for an option of its own.
        match command(&["new", "shop", "hi", "--model=-x"]) {
            LinkCommand::New { picks, .. } => assert_eq!(picks.model.as_deref(), Some("-x")),
            other => panic!("not new: {other:?}"),
        }
        for (agent, model, refused) in [
            (None, Some("-x"), "--model"),
            (None, Some("--dangerously-skip-permissions"), "--model"),
            (Some("-codex"), None, "--agent"),
            (Some("co dex"), None, "--agent"),
        ] {
            let why = written(&picked(agent, model)).expect_err("refused");
            assert!(why.to_string().starts_with(refused), "{why}");
        }
        assert!(written(&Link::Session { id: 0 }).is_err());
    }

    #[test]
    fn what_a_link_opens_is_said_with_its_text_set_apart_and_printable() {
        let target = LinkTarget::NewTask {
            project: Some("shop".to_string()),
            text: "fix it\n\u{1b}]0;owned\u{7}now".to_string(),
            agent: Some("codex".to_string()),
            model: None,
        };
        assert_eq!(
            said(&target),
            [
                "fills New task in shop for you to read: nothing is sent",
                "agent: codex",
                "  | fix it",
                "  | ]0;ownednow",
            ]
        );
        let chat = LinkTarget::Session {
            session_id: 3,
            project: CHATS.to_string(),
            task: "ideas".to_string(),
            closed: true,
        };
        assert_eq!(
            said(&chat),
            ["opens session 3, in chat ideas, closed: the window offers to reopen it"]
        );
        let away = LinkTarget::Task {
            project: "shop".to_string(),
            task: "one".to_string(),
            put_away: true,
        };
        assert_eq!(
            said(&away),
            ["opens task one of shop, put away: the window offers to bring it back"]
        );
    }
}
