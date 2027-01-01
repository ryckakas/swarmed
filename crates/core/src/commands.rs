//! What Swarmed does with a message that is one of an agent's own `/` commands.
//!
//! In a terminal, many of Claude Code's commands open a screen: `/usage`, `/status`, `/model`.
//! Run as Swarmed runs it, Claude Code has no screen. Each command it has is therefore one of
//! six kinds here, in one table: sent on as a message, shown as a screen whose contents
//! Claude Code is asked for, put to the user as a question whose answer Swarmed applies, done
//! by Swarmed itself with nothing to ask (Remote Control), a choice of Swarmed's own that the
//! window opens (`/rewind`), or refused because Swarmed has its own way to do it. A command
//! the table does not name is
//! sent on: a skill, a command of the user's own, or one that only opens a screen in the
//! terminal, which Claude Code answers itself, marked as such. A screen, a setting's
//! questions and a refusal start no turn and record no message.
//!
//! What is sent on is of two halves, which the table keeps apart and the window does not. Some
//! are prompts of Claude Code's own (`/init`, `/review`): the model reads them, with all that
//! follows. Any other command Claude Code carries out itself and reads all that follows as part
//! of it: `/config verbose=true`, `/mcp reconnect docs`, `/compact keep the plan`. Such a one goes
//! alone, with nothing of Swarmed's below it ([`carried_out_itself`], `sessions/handover.rs`).
//! `/goal` is one of these and a little more: its condition is Claude Code's, but its turn is the
//! agent at work ([`sets_to_work`]). For most, which they are was tried with Claude Code 2.1.358.
//! The others, such as `/import` and `/skill-doctor`, stand as sent alone, since nothing is lost if
//! that is wrong: what was held back only comes one message later.
//!
//! `/config key=value` is sent on, whatever the key, but for the one that sets Claude Code's own
//! permission mode ([`leaves_mode_alone`]). Claude Code 2.1.333 takes it even without its screen
//! and writes it into the user's own settings, for every session after; 2.1.348 and 2.1.358
//! refuse it. How an agent is supervised is the session's own, so it is refused as `/permissions`
//! and `/plan` are, whoever sends it. The whole message is looked at, on every way to the agent:
//! what one answer to `/config`'s questions says can hold further pairs.
//!
//! The `/model` question lists the models the session's agent offers its account
//! (`Core::models_offered`), by the names the agent gives them, each with its description; an
//! answer is taken back to the model's value, or else as it was typed. The `/effort` question
//! lists only the efforts the session's model takes, where that is known.
//!
//! A few commands are Swarmed's own on every agent, checked before the agent's table
//! ([`OWN_COMMANDS`]): `/btw` opens a side question (`side.rs`) in the window and is never
//! sent, whatever the agent, and whether or not the agent lists a `/btw` of its own.

use std::collections::{BTreeMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::agent::{AgentCommand, AgentEvent, Asked, AskedOption, Auth, Effort, ScreenKind};
use crate::agents::ModelList;
use crate::error::{Error, Result};
use crate::sessions::{Reached, Session, SessionStatus, skill_called};
use crate::{CLAUDE, Core};

/// What Swarmed does with a command when it is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandKind {
    /// It is sent to the agent as a message: a skill, or a command the agent answers in words.
    Prompt,
    /// Swarmed asks the agent for the screen's contents and shows them.
    Screen,
    /// Swarmed puts the choices to the user and makes the change itself.
    Setting,
    /// Swarmed does it itself, with nothing to ask.
    Own,
    /// The window opens a choice of Swarmed's own for it, as it does for `/rewind`. It is never
    /// sent: from anywhere else it is refused, with what to do instead.
    Choice,
    /// It only means something in the agent's own terminal, and is not sent.
    Terminal,
}

/// A command or skill a message can call by starting with `/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SlashCommand {
    /// The name, without its slash.
    pub name: String,
    /// What Swarmed does with it.
    pub kind: CommandKind,
    /// For one Swarmed does not send on, what to do instead; empty for any other.
    pub note: String,
}

/// A setting a command changes, and so what Swarmed asks when the command is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Setting {
    Model,
    Effort,
    /// Claude Code's own settings, a few of which matter when it runs without its screen.
    Config,
}

/// What is done with one of Claude Code's commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Handling {
    /// Sent on for the model: a prompt of Claude Code's own, which the model reads together with
    /// what follows the command.
    ForModel,
    /// Sent on for Claude Code, which carries it out itself, takes all that follows as part of the
    /// command, and is done with it at once: its turn holds no work of the agent's.
    ForClaudeCode,
    /// Sent on for Claude Code as [`Handling::ForClaudeCode`] is, but it then sets the agent to
    /// work.
    SetsToWork,
    Show(ScreenKind),
    Ask(Setting),
    /// Remote Control turned on, or off with `off` after it: Swarmed asks Claude Code itself.
    Remote,
    /// A choice the window opens, never sent: refused anywhere else, with what to do there.
    Choice(&'static str),
    /// Refused, with what to do in Swarmed instead.
    Terminal(&'static str),
}

use Handling::{Ask, Choice, ForClaudeCode, ForModel, Remote, SetsToWork, Show, Terminal};

const MODE_MENU: &str = "What an agent may do without asking is chosen in the session's mode menu.";
const FORK: &str = "A session is forked from one of its messages.";
const REWIND: &str = "A session is taken back with Edit from here on one of its messages, or with \
                      `swarmed session rewind`.";
const BTW: &str = "A side question is asked with /btw in the window's message box, or with \
                   `swarmed session btw`.";
const SIGN_IN: &str = "Swarmed handles no sign-in: run `claude` in a terminal for it.";
const CLOSE: &str = "A session is closed with the button in its header.";
const NEW_SESSION: &str = "For an empty conversation, start a new session in the task.";
const WORKTREE: &str = "A session works in its task's worktree and nowhere else.";
const IN_SWARMED: &str = "A session runs in Swarmed, and is not handed to another app.";
/// Why `/remote-control` does not wait in the queue.
const AT_ONCE: &str = "Remote Control is turned on and off at once, from the session's header \
                       or with /rc and /rc off.";

/// What `/remote-control` takes after it, for one followed by anything else.
const ON_OR_OFF: &str = "Type it alone or with `on` to turn Remote Control on, or with `off` to \
                         turn it off.";

/// Claude Code's own commands, each in the one kind it is handled as.
///
/// A command Claude Code gains goes in here on purpose: the test below holds every command a
/// known version reports, and fails for one this table does not name. A command that only
/// opens a screen in the terminal needs no place here unless Swarmed has its own way to do it:
/// sent, it is answered by Claude Code itself, marked, and shown as [`AgentEvent::TerminalOnly`].
const CLAUDE_COMMANDS: &[(&str, Handling)] = &[
    // Screens Claude Code describes to a host on request.
    ("usage", Show(ScreenKind::Usage)),
    // Buying usage credits and setting their cap is left to the terminal: the figures are shown.
    ("usage-credits", Show(ScreenKind::Usage)),
    ("extra-usage", Show(ScreenKind::Usage)),
    ("cost", Show(ScreenKind::Cost)),
    ("status", Show(ScreenKind::Status)),
    ("context", Show(ScreenKind::Context)),
    ("memory", Show(ScreenKind::Memory)),
    ("skills", Show(ScreenKind::Skills)),
    ("hooks", Show(ScreenKind::Hooks)),
    ("mcp", Show(ScreenKind::Mcp)),
    // Settings, which Swarmed keeps or passes on.
    ("model", Ask(Setting::Model)),
    ("effort", Ask(Setting::Effort)),
    ("config", Ask(Setting::Config)),
    // Turned on and off by Swarmed, which records what is typed on claude.ai.
    ("remote-control", Remote),
    // Carried out by Claude Code itself, or prompts of its own.
    ("advisor", ForClaudeCode),
    ("agents", ForClaudeCode),
    ("auto-mode-setup", ForClaudeCode),
    ("autocompact", ForClaudeCode),
    ("compact", ForClaudeCode),
    ("design-consent", ForClaudeCode),
    ("design-revoke", ForClaudeCode),
    ("focus", ForClaudeCode),
    ("goal", SetsToWork),
    ("heapdump", ForClaudeCode),
    ("import", ForClaudeCode),
    ("init", ForModel),
    ("insights", ForModel),
    ("list-agents", ForClaudeCode),
    ("output-style", ForClaudeCode),
    ("recap", ForClaudeCode),
    ("reload-plugins", ForClaudeCode),
    ("reload-skills", ForClaudeCode),
    ("review", ForModel),
    ("security-review", ForModel),
    ("skill-doctor", ForClaudeCode),
    ("team-onboarding", ForModel),
    ("ultrareview", ForClaudeCode),
    // Screens and switches of the terminal that Swarmed has its own way to do.
    ("clear", Terminal(NEW_SESSION)),
    // Where a session works, and what runs it, are Swarmed's: these are refused whether or not
    // Claude Code could do them without its screen, as it can `/add-dir` behind a switch.
    ("add-dir", Terminal(WORKTREE)),
    ("cd", Terminal(WORKTREE)),
    ("desktop", Terminal(IN_SWARMED)),
    ("teleport", Terminal(IN_SWARMED)),
    ("branch", Terminal(FORK)),
    (
        "color",
        Terminal("Colours are chosen in Swarmed's settings."),
    ),
    (
        "continue",
        Terminal("A closed session is reopened from its task."),
    ),
    ("diff", Terminal("A task's changes are in its Changes tab.")),
    ("exit", Terminal(CLOSE)),
    (
        "fast",
        Terminal("Fast mode is switched beside the session's model."),
    ),
    ("fork", Terminal(FORK)),
    (
        "help",
        Terminal("The message box lists the commands as you type `/`."),
    ),
    (
        "keybindings",
        Terminal("Swarmed's shortcuts are listed in its settings."),
    ),
    ("login", Terminal(SIGN_IN)),
    ("logout", Terminal(SIGN_IN)),
    ("permissions", Terminal(MODE_MENU)),
    ("plan", Terminal(MODE_MENU)),
    (
        "rename",
        Terminal("A session is renamed by pressing its title."),
    ),
    (
        "resume",
        Terminal("A closed session is reopened from its task."),
    ),
    // Opens the choice of a message to take the session back to before, and its files with it.
    ("rewind", Choice(REWIND)),
    (
        "statusline",
        Terminal("The status line is set in Swarmed's settings."),
    ),
    (
        "tasks",
        Terminal("What an agent left running is listed with its task."),
    ),
    (
        "theme",
        Terminal("Colours are chosen in Swarmed's settings."),
    ),
];

/// Swarmed's own commands, the same on every agent, each in the one kind it is handled as. They
/// are looked up before an agent's own table, so they stand in for a command of the agent's by
/// the same name.
const OWN_COMMANDS: &[(&str, Handling)] = &[
    // Opens a side question about the session, which adds nothing to its conversation.
    ("btw", Choice(BTW)),
];

/// The other names Claude Code takes for commands in the table, each with the command it
/// stands for: `/new` clears a conversation as `/clear` does.
const CLAUDE_ALIASES: &[(&str, &str)] = &[
    ("allowed-tools", "permissions"),
    ("app", "desktop"),
    ("bashes", "tasks"),
    ("checkpoint", "rewind"),
    ("name", "rename"),
    ("new", "clear"),
    ("quit", "exit"),
    ("rc", "remote-control"),
    ("reset", "clear"),
    ("settings", "config"),
    ("stats", "usage"),
    ("tp", "teleport"),
    ("undo", "rewind"),
];

/// What is done with command `name` of `agent`, by its name or another it goes by: one of
/// Swarmed's own on any agent, or one of the agent's if its commands are known here.
fn handling(agent: &str, name: &str) -> Option<Handling> {
    let own = OWN_COMMANDS.iter().find(|(own, _)| *own == name);
    if let Some((_, how)) = own {
        return Some(*how);
    }
    (agent == CLAUDE).then(|| claude_handling(name)).flatten()
}

/// Whether `name` is one of Swarmed's own commands ([`OWN_COMMANDS`]), which win over a skill
/// by the same name: the window opens Swarmed's own for it, so nothing else may send it.
fn is_own(name: &str) -> bool {
    OWN_COMMANDS.iter().any(|(own, _)| *own == name)
}

/// What is done with Claude Code's command `name`, by its name or another it goes by.
fn claude_handling(name: &str) -> Option<Handling> {
    let alias = CLAUDE_ALIASES.iter().find(|(alias, _)| *alias == name);
    let name = alias.map_or(name, |(_, command)| *command);
    let known = CLAUDE_COMMANDS.iter().find(|(known, _)| *known == name);
    known.map(|(_, how)| *how)
}

/// Whether `name` is one of Claude Code's own commands, by any name it goes by. Swarmed's own
/// ([`OWN_COMMANDS`]) are not.
pub(crate) fn is_claude_command(name: &str) -> bool {
    claude_handling(name).is_some()
}

/// What is done with `text` if it is one of Claude Code's own commands and `agent` is that.
fn claude_command(agent: &str, text: &str) -> Option<Handling> {
    let (name, _) = called(text).filter(|_| agent == CLAUDE)?;
    claude_handling(name)
}

/// Whether `text`, sent to `agent`, is a command its agent carries out itself, reading all that
/// follows as part of it: any of Claude Code's own but its prompts to the model. One that Swarmed
/// shows, asks about or refuses is among them for when it is sent on all the same, as with words
/// after it or from a queue. A skill by such a name is for the caller to look for.
pub(crate) fn carried_out_itself(agent: &str, text: &str) -> bool {
    claude_command(agent, text).is_some_and(|how| how != ForModel)
}

/// Whether `text`, sent to `agent`, is a command that its agent carries out itself and whose turn
/// is the agent at work all the same, maybe for hours.
pub(crate) fn sets_to_work(agent: &str, text: &str) -> bool {
    claude_command(agent, text) == Some(SetsToWork)
}

/// Commands Swarmed shows a part of, whose screen in Claude Code's terminal does the rest:
/// `/usage-credits` buys credits and sets their cap, which Swarmed leaves to Claude Code.
const SHOWN_IN_PART: &[&str] = &["usage-credits"];

/// Whether Swarmed opens the agent's own screen for `name`, without its slash: a command of
/// Claude Code's that the table leaves to Claude Code, or one it shows only in part, by a name
/// that is only a name. The others the table names have a way of Swarmed's, or are refused, as
/// `/login` and `/cd` are.
pub(crate) fn opens_its_screen(agent: &str, name: &str) -> bool {
    // Lower case only, as the table is: `Login` must not pass for a name it does not hold.
    let letter = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    let plain = |c: char| letter(c) || matches!(c, '-' | '_' | ':');
    let named = name.starts_with(letter) && name.chars().all(plain);
    let left = handling(agent, name).is_none() || SHOWN_IN_PART.contains(&name);
    agent == CLAUDE && named && left
}

/// Whether Claude Code splits a command at `c`: at what JavaScript counts as a blank, which has
/// U+FEFF besides those Rust knows.
fn is_blank(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

/// A message taken apart as a command: its name without the slash, and what follows it. Before
/// the slash only Rust's blanks are passed over: after a U+FEFF, Claude Code reads the message as
/// text for the model.
fn called(text: &str) -> Option<(&str, &str)> {
    let rest = text.trim().strip_prefix('/')?;
    let (name, argument) = rest.split_once(is_blank).unwrap_or((rest, ""));
    (!name.is_empty()).then_some((name, argument.trim_matches(is_blank)))
}

/// The setting of `/config` that is Claude Code's own permission mode, by the name it takes in any
/// case.
const MODE_KEY: &str = "permissionMode";

/// Whether `pairs`, what follows `/config`, set `key`. Claude Code takes several pairs in one
/// command, apart by any whitespace, so a key is what stands right before a `=`.
fn sets(pairs: &str, key: &str) -> bool {
    let mut before: Vec<&str> = pairs.split('=').collect();
    // What follows the last `=` is a value.
    before.pop();
    before.iter().any(|before| {
        let before = before.trim_end_matches(is_blank);
        let mut words = before.rsplit(|c: char| !c.is_alphanumeric());
        words
            .next()
            .is_some_and(|word| word.eq_ignore_ascii_case(key))
    })
}

/// Refuses `text`, all that `agent` is about to be told, with [`Error::TerminalOnly`] if it is a
/// `/config` that sets Claude Code's permission mode. The one place that says so. Every message to
/// a session's agent passes it as it goes (`sessions::send_text`, [`Core::session_tell_now`]), and
/// one that is to wait, or to have an agent, a session or a task started for it, before that.
pub(crate) fn leaves_mode_alone(agent: &str, text: &str) -> Result<()> {
    let Some((name, argument)) = called(text) else {
        return Ok(());
    };
    let config = handling(agent, name) == Some(Ask(Setting::Config));
    if !config || !sets(argument, MODE_KEY) {
        return Ok(());
    }
    Err(Error::TerminalOnly {
        command: name.to_string(),
        instead: MODE_MENU.to_string(),
    })
}

fn kind_of(how: Handling) -> (CommandKind, &'static str) {
    match how {
        ForModel | ForClaudeCode | SetsToWork => (CommandKind::Prompt, ""),
        Show(_) => (CommandKind::Screen, ""),
        Ask(_) => (CommandKind::Setting, ""),
        Remote => (CommandKind::Own, ""),
        Choice(instead) => (CommandKind::Choice, instead),
        Terminal(instead) => (CommandKind::Terminal, instead),
    }
}

/// The commands a message box offers for `agent`: the `names` it reported and the skills
/// handed to it, each with what Swarmed does with it, then the screens, settings and switches
/// Swarmed has for the agent that the agent did not list itself. Run without its screen, Claude Code
/// leaves out the commands that need one, such as `/status`, which Swarmed can still show.
/// Swarmed's own commands ([`OWN_COMMANDS`]) are offered for every agent, as Swarmed's even
/// where the agent lists one by the same name.
pub(crate) fn offered(agent: &str, names: Vec<String>) -> Vec<SlashCommand> {
    let entry = |name: String, how: Option<Handling>| {
        let (kind, note) = how.map_or((CommandKind::Prompt, ""), kind_of);
        let note = note.to_string();
        SlashCommand { name, kind, note }
    };
    let listed: HashSet<String> = names.iter().cloned().collect();
    let claude = CLAUDE_COMMANDS.iter().filter(|_| agent == CLAUDE);
    let own = OWN_COMMANDS
        .iter()
        .chain(claude)
        .filter(|(name, how)| {
            let own = matches!(how, Show(_) | Ask(_) | Remote | Choice(_));
            own && !listed.contains(*name)
        })
        .map(|(name, how)| entry((*name).to_string(), Some(*how)));
    let reported = names.into_iter().map(|name| {
        let how = handling(agent, &name);
        entry(name, how)
    });
    reported.chain(own).collect()
}

/// One of Claude Code's own settings that Swarmed asks about: the name `/config` knows it by,
/// a word for it, the question, and the answers with the value each stands for.
struct ConfigChoice {
    key: &'static str,
    header: &'static str,
    question: &'static str,
    answers: &'static [(&'static str, &'static str, &'static str)],
}

/// The answer that changes nothing: every question has it, so that one can be changed alone.
const UNCHANGED: &str = "Leave as it is";

/// The answer that puts a setting back to the agent's own choice.
const DEFAULT: &str = "Default";

/// The settings of Claude Code's `/config` that matter when it runs under Swarmed. The rest
/// are about its terminal screen. `/config key=value` reaches all of them, but for its
/// permission mode ([`leaves_mode_alone`]).
const CONFIG: &[ConfigChoice] = &[
    ConfigChoice {
        key: "autoCompact",
        header: "Auto-compact",
        question: "Should Claude Code compact a conversation by itself when its context fills up?",
        answers: &[
            ("On", "true", "It sums up what was said and carries on."),
            ("Off", "false", "It stops when the context is full."),
        ],
    },
    ConfigChoice {
        key: "thinking",
        header: "Thinking",
        question: "Should Claude Code think before it answers?",
        answers: &[
            ("On", "true", ""),
            ("Off", "false", "Not every model can go without."),
        ],
    },
    ConfigChoice {
        key: "outputStyle",
        header: "Output style",
        question: "How should Claude Code write its answers?",
        answers: &[
            ("Default", "default", ""),
            ("Proactive", "Proactive", "Acts at once and asks little."),
            ("Concise", "Concise", "Short, with the result first."),
            ("Explanatory", "Explanatory", "Explains its choices."),
            (
                "Learning",
                "Learning",
                "Leaves small pieces for you to write.",
            ),
        ],
    },
];

fn option(label: &str, description: &str) -> AskedOption {
    AskedOption {
        label: label.to_string(),
        description: description.to_string(),
    }
}

fn asked(question: &str, header: &str, options: Vec<AskedOption>) -> Asked {
    Asked {
        question: question.to_string(),
        header: header.to_string(),
        options,
        multi_select: false,
    }
}

const MODEL_QUESTION: &str = "Which model should this session run on?";
const EFFORT_QUESTION: &str = "How hard should the model think in this session?";

/// What a setting's command asks. `offered` are the models the session's agent offers its
/// account, and `model` the one the session runs on, `None` for the default, whose efforts
/// the effort question lists.
fn questions(setting: Setting, offered: &ModelList, model: Option<&str>) -> Vec<Asked> {
    match setting {
        Setting::Model => {
            let about = |model: &crate::ModelInfo| model.description.clone().unwrap_or_default();
            let named = offered
                .models
                .iter()
                .map(|model| option(&model.name, &about(model)));
            let own = option(DEFAULT, "The agent's own choice.");
            let options = std::iter::once(own).chain(named).collect();
            vec![asked(MODEL_QUESTION, "Model", options)]
        }
        Setting::Effort => {
            let taken = efforts_taken(offered, model).into_iter();
            let named = taken.map(|level| option(level.as_str(), ""));
            let own = option(DEFAULT, "The model's own choice.");
            let options = std::iter::once(own).chain(named).collect();
            vec![asked(EFFORT_QUESTION, "Effort", options)]
        }
        Setting::Config => CONFIG
            .iter()
            .map(|choice| {
                let answers = choice.answers.iter();
                let named = answers.map(|(label, _, about)| option(label, about));
                let options = std::iter::once(option(UNCHANGED, "")).chain(named);
                asked(choice.question, choice.header, options.collect())
            })
            .collect(),
    }
}

/// The `/config` message that makes the changes `answers` choose, by each question's text;
/// `None` if they leave everything as it is. An answer that is none of a question's own is
/// passed on as the user wrote it, for Claude Code to take or refuse.
fn config_message(answers: &BTreeMap<String, String>) -> Option<String> {
    let changes: Vec<String> = CONFIG
        .iter()
        .filter_map(|choice| {
            let answer = answers.get(choice.question)?.trim();
            let known = choice.answers.iter().find(|(label, _, _)| *label == answer);
            let value = known.map_or(answer, |(_, value, _)| value);
            let changed = !(value.is_empty() || answer == UNCHANGED);
            changed.then(|| format!("{}={value}", choice.key))
        })
        .collect();
    (!changes.is_empty()).then(|| format!("/config {}", changes.join(" ")))
}

/// The efforts model `model` takes, by what `offered` says of it, the default model's for
/// `None`, the least first: every one where that is not known, as for a model not listed.
fn efforts_taken(offered: &ModelList, model: Option<&str>) -> Vec<Effort> {
    let entry = model.map_or(offered.default.as_ref(), |model| offered.find(model));
    let Some(levels) = entry.and_then(|entry| entry.efforts.as_ref()) else {
        return Effort::ALL.to_vec();
    };
    let taken = |effort: &Effort| levels.iter().any(|level| level == effort.as_str());
    Effort::ALL.into_iter().filter(taken).collect()
}

/// The value of the model `answer` names, by its value or by the name the question listed it
/// by; else `answer` as it was typed, for the agent to take or refuse.
fn value_named(offered: &ModelList, answer: &str) -> String {
    let answer = answer.trim();
    let models = &offered.models;
    let by_value = models.iter().find(|model| model.value == answer);
    let by_name = || {
        let named = |model: &&crate::ModelInfo| model.name.eq_ignore_ascii_case(answer);
        models.iter().find(named)
    };
    let found = by_value.or_else(by_name);
    found
        .map_or(answer, |model| model.value.as_str())
        .to_string()
}

/// The one thing `answer` names, unless it is the default: a model's name or an effort.
fn named(command: &str, answer: &str) -> Result<Option<String>> {
    let answer = answer.trim();
    if answer.is_empty() || answer.contains(char::is_whitespace) {
        return Err(Error::NotAChoice {
            command: command.to_string(),
            answer: answer.to_string(),
        });
    }
    let own = answer.eq_ignore_ascii_case(DEFAULT);
    Ok((!own).then(|| answer.to_string()))
}

/// The effort `level` names.
fn effort_named(level: &str) -> Result<Effort> {
    Effort::parse(&level.to_lowercase()).ok_or_else(|| Error::NotAChoice {
        command: "effort".to_string(),
        answer: level.to_string(),
    })
}

/// An id for a question no other of the session has: the command, then the time.
fn request_id(command: &str) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    format!("{command}-{}", now.map_or(0, |since| since.as_nanos()))
}

/// The command a [`request_id`] was made for.
fn command_of(request_id: &str) -> &str {
    request_id
        .rsplit_once('-')
        .map_or("", |(command, _)| command)
}

/// What stands open under `request_id` among `events`: the questions, unless they were
/// answered already or never asked.
fn open_questions(events: &[AgentEvent], request_id: &str) -> Option<Vec<Asked>> {
    let about = |event: &&AgentEvent| match event {
        AgentEvent::CommandAsked { request_id: id, .. }
        | AgentEvent::CommandAnswered { request_id: id, .. } => id == request_id,
        _ => false,
    };
    match events.iter().rev().find(about)? {
        AgentEvent::CommandAsked { questions, .. } => Some(questions.clone()),
        _ => None,
    }
}

impl Core {
    /// Refuses `text` with [`Error::TerminalOnly`] if it is a command Swarmed does not send
    /// on. For a message about to wait in a queue: what waits there is sent as typed, and
    /// never comes by [`Core::command_taken`].
    pub(crate) fn may_wait(&self, id: i64, text: &str) -> Result<()> {
        let session = self.session(id)?;
        leaves_mode_alone(&session.agent, text)?;
        let Some((name, _)) = called(text) else {
            return Ok(());
        };
        let instead = match handling(&session.agent, name) {
            Some(Terminal(instead) | Choice(instead)) => instead,
            // Sent as typed, Claude Code would only say it cannot do it without its screen.
            Some(Remote) => AT_ONCE,
            _ => return Ok(()),
        };
        if !is_own(name) && self.calls_skill(id, text) {
            return Ok(());
        }
        Err(Error::TerminalOnly {
            command: name.to_string(),
            instead: instead.to_string(),
        })
    }

    /// Does what `text` asks itself, if it is one of the agent's own commands that is not
    /// simply sent on, and says whether it did. With `auth` the session's agent is started
    /// where the command needs it; without, it must be running.
    ///
    /// A command Swarmed does not send on is refused with [`Error::TerminalOnly`].
    pub(crate) fn command_taken(&self, id: i64, text: &str, auth: Option<Auth>) -> Result<bool> {
        let session = self.session(id)?;
        let Some((name, argument)) = called(text) else {
            return Ok(false);
        };
        let how = match handling(&session.agent, name) {
            None | Some(ForModel | ForClaudeCode | SetsToWork) => return Ok(false),
            // A skill of the user's by a command's name is what they call: it is sent. Not by
            // the name of one of Swarmed's own, which the window opens whatever skill there is.
            Some(_) if !is_own(name) && self.calls_skill(id, text) => return Ok(false),
            Some(Terminal(instead) | Choice(instead)) => {
                return Err(Error::TerminalOnly {
                    command: name.to_string(),
                    instead: instead.to_string(),
                });
            }
            Some(how) => how,
        };
        match (how, argument.is_empty()) {
            (Remote, _) => self.remote_command(id, (name, argument), auth)?,
            (Show(kind), true) => self.show(id, kind, auth)?,
            // With something after it, Claude Code takes the command in words itself:
            // `/mcp reconnect docs`, `/config thinking=false`.
            (Show(_) | Ask(Setting::Config), false) => {
                self.deliver(id, text.trim(), auth)?;
            }
            (Ask(setting), true) => self.ask(&session, name, setting)?,
            (Ask(setting), false) => {
                let said = self.set_as_chosen(&session, setting, name, argument)?;
                self.live.note(&self.store, id, said_plainly(name, said))?;
            }
            (ForModel | ForClaudeCode | SetsToWork | Choice(_) | Terminal(_), _) => {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Passes the changes `answers` choose on to Claude Code, and says what came of it. They
    /// are sent before anything is said: a conversation must not hold that Claude Code was
    /// told what never left.
    fn tell_config(
        &self,
        id: i64,
        answers: &BTreeMap<String, String>,
        auth: Auth,
    ) -> Result<String> {
        let Some(message) = config_message(answers) else {
            return Ok(NOTHING_CHANGED.to_string());
        };
        Ok(match self.deliver(id, &message, Some(auth))? {
            Delivered::Sent => format!("Claude Code was told: {message}"),
            Delivered::Queued => format!("Claude Code is told once it is free: {message}"),
            Delivered::Left => format!(
                "Claude Code ended before it was told. It is told once this session goes on: \
                 {message}"
            ),
        })
    }

    /// Whether `text` calls a skill that Swarmed sends to the session's agent by name.
    fn calls_skill(&self, id: i64, text: &str) -> bool {
        skill_called(&self.store, &self.paths, id, text.trim()).is_some()
    }

    /// Turns Remote Control on, for the command alone or with `on`, or off for `off`. Any
    /// other word is refused: `/rc stop` must not turn on what it was meant to end. With
    /// `auth` the agent is started to turn it on; without, it must be running.
    fn remote_command(
        &self,
        id: i64,
        (name, argument): (&str, &str),
        auth: Option<Auth>,
    ) -> Result<()> {
        let on = match argument.to_ascii_lowercase().as_str() {
            "" | "on" => true,
            "off" => false,
            _ => {
                return Err(Error::TerminalOnly {
                    command: name.to_string(),
                    instead: ON_OR_OFF.to_string(),
                });
            }
        };
        let auth = match auth {
            Some(auth) => auth,
            None if on && !self.live.is_running(id) => return Err(Error::SessionNotRunning(id)),
            // A running agent, or nothing to start: what it signs in with is not asked.
            None => Auth::default(),
        };
        self.session_remote_control(id, on, auth)
    }

    /// Asks the session's agent for one of its screens, which arrives as an event.
    fn show(&self, id: i64, kind: ScreenKind, auth: Option<Auth>) -> Result<()> {
        if let Some(auth) = auth {
            self.session_start(id, auth)?;
        }
        let commands = self.live.sender(id)?;
        commands
            .send(AgentCommand::Show(kind))
            .map_err(|_| Error::SessionNotRunning(id))
    }

    /// Sends `text` to the session's agent as it stands, or has it wait while the agent is at
    /// work: sent into a turn, it would take an open request away.
    fn deliver(&self, id: i64, text: &str, auth: Option<Auth>) -> Result<Delivered> {
        let session = self.session(id)?;
        leaves_mode_alone(&session.agent, text)?;
        if matches!(
            session.status,
            SessionStatus::Working | SessionStatus::Waiting
        ) {
            self.session_enqueue(id, text)?;
            return Ok(Delivered::Queued);
        }
        let origin = crate::sessions::Origin::default();
        let reached = match auth {
            Some(auth) => self.send_starting((id, auth), text, &origin),
            None => self.send_as(id, text, origin),
        }?;
        Ok(match reached {
            Reached::Agent => Delivered::Sent,
            Reached::Queue => Delivered::Left,
        })
    }

    /// Puts the choices of a setting's command to the user, in the conversation.
    fn ask(&self, session: &Session, command: &str, setting: Setting) -> Result<()> {
        if self.store().session_is_closed(session.id)? {
            return Err(Error::SessionClosed(session.id));
        }
        let offered = self.models_offered(&session.agent, session.account.as_deref());
        let asked = AgentEvent::CommandAsked {
            request_id: request_id(command),
            command: command.to_string(),
            questions: questions(setting, &offered, session.model.as_deref()),
        };
        self.live.note(&self.store, session.id, asked)
    }

    /// Makes the change a setting's command stands for, and says what was done in a line. Only
    /// that one setting is written: `session` was read earlier, and what the user changed of the
    /// others since, such as taking the session out of Bypass, is not put back.
    fn set_as_chosen(
        &self,
        session: &Session,
        setting: Setting,
        command: &str,
        answer: &str,
    ) -> Result<String> {
        // A model is listed by its name, and chosen by its value.
        let answer = match setting {
            Setting::Model => {
                let offered = self.models_offered(&session.agent, session.account.as_deref());
                value_named(&offered, answer)
            }
            Setting::Effort | Setting::Config => answer.to_string(),
        };
        let chosen = named(command, &answer)?;
        let shown = chosen.clone().unwrap_or_else(|| "the default".to_string());
        match setting {
            Setting::Model => {
                self.session_set_model(session.id, chosen.as_deref())?;
                Ok(format!("This session's model is now {shown}."))
            }
            Setting::Effort => {
                let effort = chosen.as_deref().map(effort_named).transpose()?;
                self.session_set_effort(session.id, effort)?;
                Ok(format!("This session's effort is now {shown}."))
            }
            Setting::Config => Ok(String::new()),
        }
    }

    /// Answers the questions a command put to the user, each by its text, and makes the
    /// change they choose. `None` puts the questions aside and changes nothing. Does nothing
    /// if they are no longer open. Must be called from within a tokio runtime.
    pub fn session_command_answer(
        &self,
        id: i64,
        request_id: &str,
        answers: Option<BTreeMap<String, String>>,
        auth: Auth,
    ) -> Result<()> {
        let session = self.session(id)?;
        let Some(questions) = open_questions(&self.session_events(id)?, request_id) else {
            return Ok(());
        };
        let command = command_of(request_id);
        let Some(Ask(setting)) = handling(&session.agent, command) else {
            return Ok(());
        };
        let answered = |said: String| AgentEvent::CommandAnswered {
            request_id: request_id.to_string(),
            said,
        };
        let Some(answers) = answers else {
            let aside = answered(NOTHING_CHANGED.to_string());
            return self.live.note(&self.store, id, aside);
        };
        if setting == Setting::Config {
            let said = self.tell_config(id, &answers, auth)?;
            return self.live.note(&self.store, id, answered(said));
        }
        let first = questions
            .first()
            .and_then(|asked| answers.get(&asked.question));
        // A question the user skipped is left out of the answers: its setting stays as it is.
        let Some(first) = first else {
            let aside = answered(NOTHING_CHANGED.to_string());
            return self.live.note(&self.store, id, aside);
        };
        let said = self.set_as_chosen(&session, setting, command, first)?;
        self.live.note(&self.store, id, answered(said))
    }
}

const NOTHING_CHANGED: &str = "Nothing was changed.";

/// What became of something handed to a session's agent.
enum Delivered {
    /// It went to the agent.
    Sent,
    /// The agent is at work, and it waits in the queue.
    Queued,
    /// The agent ended before it had it, and it waits in the queue.
    Left,
}

/// A setting changed by a command that named its value: the question it would have asked is
/// recorded as answered at once, so the conversation says what was done.
fn said_plainly(command: &str, said: String) -> AgentEvent {
    AgentEvent::CommandAnswered {
        request_id: request_id(command),
        said,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use super::*;
    use crate::Paths;
    use crate::agent::{FakeBackend, Supervision};
    use crate::sessions::{Origin, SessionOptions, SessionSettings};
    use crate::store::NewTask;

    /// Every command of its own that Claude Code 2.1.330 reports when it starts without its
    /// screen. A later version's new command is added here and to the table together.
    const REPORTED: &[&str] = &[
        "advisor",
        "agents",
        "auto-mode-setup",
        "autocompact",
        "clear",
        "color",
        "compact",
        "config",
        "output-style",
        "context",
        "effort",
        "fast",
        "focus",
        "heapdump",
        "init",
        "mcp",
        "import",
        "model",
        "reload-plugins",
        "reload-skills",
        "rename",
        "ultrareview",
        "security-review",
        "usage-credits",
        "extra-usage",
        "usage",
        "insights",
        "recap",
        "skill-doctor",
        "goal",
        "design-consent",
        "design-revoke",
        "list-agents",
        "team-onboarding",
    ];

    #[test]
    fn every_command_claude_code_reports_is_in_the_table_once() {
        for name in REPORTED {
            assert!(
                handling(CLAUDE, name).is_some(),
                "/{name} is in none of the six kinds"
            );
        }
        let mut names: Vec<&str> = CLAUDE_COMMANDS.iter().map(|(name, _)| *name).collect();
        let all = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all, "a command is in the table twice");
    }

    #[test]
    fn every_refused_command_says_what_to_do_instead() {
        for (name, how) in CLAUDE_COMMANDS {
            assert!(
                !matches!(how, Terminal(instead) | Choice(instead) if instead.is_empty()),
                "/{name}"
            );
        }
    }

    #[test]
    fn every_screen_has_its_command_and_no_screen_command_reaches_the_model() {
        for kind in ScreenKind::ALL {
            assert_eq!(handling(CLAUDE, kind.command()), Some(Show(kind)));
        }
        // What opens a screen in the terminal is never among what is sent on as a message.
        for screen in [
            "usage",
            "status",
            "config",
            "model",
            "memory",
            "hooks",
            "permissions",
        ] {
            assert_ne!(
                handling(CLAUDE, screen).map(|how| kind_of(how).0),
                Some(CommandKind::Prompt),
                "/{screen}"
            );
        }
    }

    #[test]
    fn taking_a_session_back_opens_swarmeds_own_choice_under_every_name() {
        // Never sent: Claude Code would rewind a conversation Swarmed shows whole.
        for name in ["rewind", "checkpoint", "undo"] {
            assert_eq!(handling(CLAUDE, name), Some(Choice(REWIND)), "/{name}");
        }
        // Offered whether or not Claude Code lists it.
        let offered = offered(CLAUDE, vec![]);
        let rewind = offered.iter().find(|command| command.name == "rewind");
        assert_eq!(
            rewind.map(|command| command.kind),
            Some(CommandKind::Choice)
        );
    }

    #[test]
    fn a_side_question_is_swarmeds_own_choice_on_every_agent() {
        // Never sent: on Claude Code, on any other agent, and in place of an agent's own.
        for agent in [CLAUDE, "codex", "cursor", "scripted"] {
            assert_eq!(handling(agent, "btw"), Some(Choice(BTW)), "{agent}");
            let menu = offered(agent, vec![]);
            let btw = menu.iter().find(|command| command.name == "btw");
            assert_eq!(
                btw.map(|command| (command.kind, command.note.as_str())),
                Some((CommandKind::Choice, BTW)),
                "{agent}"
            );
            let listed = offered(agent, vec!["btw".to_string(), "plan".to_string()]);
            let btws: Vec<_> = listed.iter().filter(|c| c.name == "btw").collect();
            assert_eq!(btws.len(), 1, "{agent}: {listed:?}");
            assert_eq!(btws[0].kind, CommandKind::Choice, "{agent}");
        }
    }

    #[test]
    fn swarmeds_own_commands_are_apart_from_claude_codes_and_say_what_to_do() {
        // It is Swarmed's, not Claude Code's: a skill by its name is not taken for one of
        // Claude Code's commands, and no screen of Claude Code's is opened for it.
        assert!(is_own("btw"));
        assert!(!is_own("rewind"));
        assert!(!is_claude_command("btw"));
        assert!(!opens_its_screen(CLAUDE, "btw"));
        let names: Vec<&str> = OWN_COMMANDS.iter().map(|(name, _)| *name).collect();
        for (name, _) in CLAUDE_COMMANDS {
            assert!(!names.contains(name), "/{name} is in both tables");
        }
        for (name, how) in OWN_COMMANDS {
            assert!(
                !matches!(how, Terminal(instead) | Choice(instead) if instead.is_empty()),
                "/{name}"
            );
        }
    }

    #[test]
    fn a_command_called_by_another_name_is_handled_as_itself() {
        for (alias, command) in CLAUDE_ALIASES {
            assert!(
                handling(CLAUDE, command).is_some(),
                "/{alias} stands for no command"
            );
            assert_eq!(
                handling(CLAUDE, alias),
                handling(CLAUDE, command),
                "/{alias}"
            );
            assert!(
                CLAUDE_COMMANDS.iter().all(|(name, _)| name != alias),
                "/{alias} is in the table as well"
            );
        }
        // Run under Swarmed, Claude Code would empty its conversation while the session went on
        // showing it: a new session is an empty one.
        for name in ["clear", "new", "reset"] {
            assert_eq!(
                handling(CLAUDE, name),
                Some(Terminal(NEW_SESSION)),
                "/{name}"
            );
        }
        // Where a session works, and what runs it, are never left to Claude Code.
        for name in ["cd", "add-dir", "teleport", "desktop"] {
            assert!(
                matches!(handling(CLAUDE, name), Some(Terminal(note)) if !note.is_empty()),
                "/{name}"
            );
        }
        // Without its screen, Claude Code only says to run it in a terminal.
        assert_eq!(
            handling(CLAUDE, "usage-credits"),
            Some(Show(ScreenKind::Usage))
        );
        // A command that only opens a screen is Claude Code's to say so of, and one that has
        // come to work without a screen, as `/doctor` has, is not refused by an old guess.
        assert_eq!(handling(CLAUDE, "privacy-settings"), None);
        assert_eq!(handling(CLAUDE, "doctor"), None);
    }

    #[test]
    fn remote_control_is_swarmeds_to_turn_on_by_either_name() {
        // Asked of Claude Code by Swarmed, which records what comes of it.
        assert_eq!(handling(CLAUDE, "remote-control"), Some(Remote));
        assert_eq!(handling(CLAUDE, "rc"), Some(Remote));
        assert_eq!(kind_of(Remote), (CommandKind::Own, ""));
        assert_eq!(handling("codex", "rc"), None);
    }

    #[test]
    fn only_a_command_left_to_claude_code_opens_its_screen() {
        assert!(opens_its_screen(CLAUDE, "vim"));
        assert!(opens_its_screen(CLAUDE, "privacy-settings"));
        // Shown here in part: Claude Code's own screen buys the credits.
        assert!(opens_its_screen(CLAUDE, "usage-credits"));
        // Swarmed's own way, or refused: colours, sign-in, where the session works, what runs it.
        for name in [
            "model", "usage", "theme", "login", "cd", "add-dir", "clear", "new", "rc",
        ] {
            assert!(!opens_its_screen(CLAUDE, name), "/{name}");
        }
        // Only a name: nothing that would be read as an option or a path.
        for name in ["", "-p", "--resume", "../x", "theme dark", "the/me"] {
            assert!(!opens_its_screen(CLAUDE, name), "{name:?}");
        }
        // Nor a refused command in other letters, should Claude Code take it for the same.
        for name in ["Login", "CD", "Clear", "Vim"] {
            assert!(!opens_its_screen(CLAUDE, name), "/{name}");
        }
        assert!(!opens_its_screen("codex", "vim"));
    }

    #[test]
    fn a_command_is_for_the_model_or_carried_out_by_claude_code_itself() {
        let for_model = [
            "init",
            "insights",
            "review",
            "security-review",
            "team-onboarding",
        ];
        for (name, how) in CLAUDE_COMMANDS {
            let itself = !for_model.contains(name);
            let goal = *name == "goal";
            let [bare, more] = [format!("/{name}"), format!(" /{name}\nmore below")];
            assert_eq!(carried_out_itself(CLAUDE, &bare), itself, "{bare}");
            assert_eq!(carried_out_itself(CLAUDE, &more), itself, "{more}");
            assert_eq!(sets_to_work(CLAUDE, &bare), goal, "{bare}");
            assert_eq!(sets_to_work(CLAUDE, &more), goal, "{more}");
            // The window is told nothing of it: either way the command is sent.
            let sent = matches!(how, ForModel | ForClaudeCode | SetsToWork);
            assert!(
                !sent || kind_of(*how) == (CommandKind::Prompt, ""),
                "{bare}"
            );
        }
        for name in for_model {
            assert_eq!(handling(CLAUDE, name), Some(ForModel), "/{name}");
        }
        // By another of its names too.
        assert!(carried_out_itself(CLAUDE, "/settings verbose=true"));
        // A skill, a command of the user's own and a message that only names one.
        for text in [
            "/my-own-skill x",
            "/plugin:compact",
            "run /compact",
            "/",
            "",
        ] {
            assert!(!carried_out_itself(CLAUDE, text), "{text:?}");
        }
        assert!(!carried_out_itself("codex", "/compact"));
        assert!(!sets_to_work("codex", "/goal the tests pass"));
    }

    #[test]
    fn other_agents_commands_and_unknown_names_are_sent_on() {
        assert_eq!(handling("codex", "usage"), None);
        assert_eq!(handling(CLAUDE, "my-own-skill"), None);
        assert_eq!(handling(CLAUDE, "plugin:review"), None);
    }

    #[test]
    fn a_message_is_a_command_by_its_first_word() {
        assert_eq!(called("/usage"), Some(("usage", "")));
        assert_eq!(called("  /model   opus \n"), Some(("model", "opus")));
        assert_eq!(
            called("/mcp reconnect docs"),
            Some(("mcp", "reconnect docs"))
        );
        assert_eq!(
            called("/config\nthinking=false"),
            Some(("config", "thinking=false"))
        );
        // Whichever blank follows the name, but only Rust's before the slash.
        for text in [
            "/config\u{a0}verbose=true",
            "/config\u{feff}verbose=true",
            "/config \u{feff} verbose=true\u{feff}\n",
        ] {
            assert_eq!(called(text), Some(("config", "verbose=true")), "{text:?}");
        }
        assert_eq!(called("/usage\u{feff}"), Some(("usage", "")));
        assert_eq!(called("\u{feff}/config verbose=true"), None);
        assert_eq!(called("look at /usage"), None);
        assert_eq!(called("/"), None);
        assert_eq!(called(""), None);
    }

    #[test]
    fn the_menu_says_what_becomes_of_each_command_and_adds_swarmeds_own_screens() {
        let reported = ["usage", "review", "my-skill", "rename"].map(String::from);
        let menu = offered(CLAUDE, reported.to_vec());
        let kind = |name: &str| {
            let found = menu.iter().find(|command| command.name == name);
            found.map(|command| command.kind)
        };
        assert_eq!(kind("usage"), Some(CommandKind::Screen));
        assert_eq!(kind("review"), Some(CommandKind::Prompt));
        assert_eq!(kind("my-skill"), Some(CommandKind::Prompt));
        assert_eq!(kind("rename"), Some(CommandKind::Terminal));
        // Not reported by Claude Code without its screen, and shown by Swarmed all the same.
        assert_eq!(kind("status"), Some(CommandKind::Screen));
        assert_eq!(kind("model"), Some(CommandKind::Setting));
        assert_eq!(kind("remote-control"), Some(CommandKind::Own));
        // What only works in a terminal is offered only where the agent offers it.
        assert_eq!(kind("login"), None);
        assert_eq!(
            menu.iter()
                .filter(|command| command.name == "usage")
                .count(),
            1
        );
        let rename = menu.iter().find(|command| command.name == "rename");
        assert_eq!(
            rename.map(|command| command.note.as_str()),
            Some("A session is renamed by pressing its title.")
        );
        // The names keep the order they came in, and the additions follow.
        assert_eq!(menu[0].name, "usage");
        assert_eq!(menu[3].name, "rename");

        // Another agent's commands are all its own to answer, and only Swarmed's own follow.
        let other = offered("codex", vec!["usage".to_string()]);
        let names: Vec<&str> = other.iter().map(|command| command.name.as_str()).collect();
        assert_eq!(names, ["usage", "btw"]);
        assert_eq!(other[0].kind, CommandKind::Prompt);
    }

    /// A list as Claude Code gives one: an alias, a pinned version that takes fewer
    /// efforts, one that takes none, and a default entry.
    fn models_listed() -> ModelList {
        let model = |value: &str, name: &str, efforts: Option<&[&str]>| crate::ModelInfo {
            name: name.to_string(),
            description: Some(format!("About {name}")),
            efforts: efforts.map(|levels| levels.iter().map(ToString::to_string).collect()),
            ..crate::ModelInfo::plain(value)
        };
        ModelList {
            default: Some(model("default", "Default", Some(&["low", "high"]))),
            models: vec![
                model("fable", "Fable 5.2", None),
                model(
                    "claude-opus-4-6",
                    "Opus 4.6",
                    Some(&["low", "medium", "high", "max"]),
                ),
                model("claude-haiku-4-5-20251001", "Haiku 4.5", Some(&[])),
            ],
        }
    }

    fn labels(asked: &[Asked]) -> Vec<&str> {
        asked[0].options.iter().map(|o| o.label.as_str()).collect()
    }

    #[test]
    fn a_settings_command_asks_with_the_default_first_and_the_models_of_the_agent() {
        let offered = models_listed();
        let asked = questions(Setting::Model, &offered, None);
        assert_eq!(
            labels(&asked),
            ["Default", "Fable 5.2", "Opus 4.6", "Haiku 4.5"]
        );
        assert_eq!(asked[0].options[1].description, "About Fable 5.2");
        assert_eq!(asked[0].question, MODEL_QUESTION);

        // Only the efforts the session's model takes: all where that is not known.
        let efforts = |model| labels(&questions(Setting::Effort, &offered, model)).len();
        let asked = questions(Setting::Effort, &offered, Some("fable"));
        assert_eq!(
            labels(&asked),
            ["Default", "low", "medium", "high", "xhigh", "max"]
        );
        let asked = questions(Setting::Effort, &offered, Some("claude-opus-4-6"));
        assert_eq!(labels(&asked), ["Default", "low", "medium", "high", "max"]);
        assert_eq!(efforts(Some("claude-haiku-4-5-20251001")), 1);
        assert_eq!(efforts(None), 3);
        assert_eq!(efforts(Some("opusplan")), 6);

        let asked = questions(Setting::Config, &offered, None);
        assert_eq!(asked.len(), CONFIG.len());
        assert!(asked.iter().all(|one| one.options[0].label == UNCHANGED));
        assert!(asked.iter().all(|one| !one.multi_select));
        // The questions are told apart by their text, which is what answers are filed under.
        let mut texts: Vec<&str> = asked.iter().map(|one| one.question.as_str()).collect();
        texts.dedup();
        assert_eq!(texts.len(), CONFIG.len());
    }

    #[test]
    fn config_answers_become_one_message_of_only_what_changes() {
        let answers = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
            let pairs = pairs.iter();
            pairs
                .map(|(q, a)| ((*q).to_string(), (*a).to_string()))
                .collect()
        };
        let [compact, thinking, style] =
            [CONFIG[0].question, CONFIG[1].question, CONFIG[2].question];
        let all = answers(&[(compact, "Off"), (thinking, UNCHANGED), (style, "Concise")]);
        assert_eq!(
            config_message(&all).as_deref(),
            Some("/config autoCompact=false outputStyle=Concise")
        );
        let none = answers(&[
            (compact, UNCHANGED),
            (thinking, UNCHANGED),
            (style, UNCHANGED),
        ]);
        assert_eq!(config_message(&none), None);
        assert_eq!(config_message(&answers(&[])), None);
        // A style of the user's own is passed on as they wrote it.
        let own = answers(&[(style, "Terse")]);
        assert_eq!(
            config_message(&own).as_deref(),
            Some("/config outputStyle=Terse")
        );
        // An answer to a question that was never asked changes nothing.
        assert_eq!(config_message(&answers(&[("Shall I?", "On")])), None);
    }

    /// Each of these was tried with Claude Code 2.1.333, which wrote the mode into the user's
    /// settings.
    #[test]
    fn a_config_that_sets_claude_codes_permission_mode_is_sent_to_nobody() {
        for text in [
            "/config permissionMode=auto",
            "/config permissionMode=default",
            "/config PERMISSIONMODE=dontAsk",
            "/config\npermissionMode=auto",
            "/config\u{a0}permissionMode=auto",
            "/config verbose=true\u{feff}permissionMode=auto",
            "/config language=x permissionMode=auto outputStyle=Concise",
            "/settings permissionMode=auto",
        ] {
            let refused = leaves_mode_alone(CLAUDE, text).expect_err(text).to_string();
            let name = &text[..text.find(char::is_whitespace).expect("a name")];
            assert_eq!(refused, format!("{name} is not sent. {MODE_MENU}"));
        }
        // What an answer adds to the one pair it was asked for is looked at with it.
        let more = "Concise permissionMode=auto".to_string();
        let answers = BTreeMap::from([(CONFIG[2].question.to_string(), more)]);
        let message = config_message(&answers).expect("changes something");
        assert!(leaves_mode_alone(CLAUDE, &message).is_err(), "{message}");
    }

    #[test]
    fn every_other_config_and_every_other_message_is_sent_as_before() {
        for text in [
            "/config",
            "/config permissionMode",
            "/config thinking=false autoCompact=true",
            "/config outputStyle=permissionMode",
            "/config notPermissionMode=auto",
            "/config permissionModeNot=auto",
            "/mcp permissionMode=auto",
            "What does /config permissionMode=auto do?",
            "permissionMode=auto",
        ] {
            assert!(leaves_mode_alone(CLAUDE, text).is_ok(), "{text}");
        }
        // Another agent's `/config` is its own.
        let other = leaves_mode_alone("codex", "/config permissionMode=auto");
        assert!(other.is_ok(), "{other:?}");
    }

    /// One that waits already, left in the queue by a Swarmed that did not know this.
    #[tokio::test]
    async fn a_waiting_message_that_sets_the_permission_mode_goes_no_further() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (core, session) = with_a_session_in_bypass(dir.path());
        let id = session.id;
        core.session_start(id, Auth::Subscription).expect("starts");
        let text = "/config permissionMode=auto";
        let waits = core.live.queues.push(id, text, Origin::default());

        let refused = core.session_send_queued(id);
        assert!(
            matches!(refused, Err(Error::TerminalOnly { .. })),
            "{refused:?}"
        );
        core.session_send(id, "slow").expect("sends");
        let refused = core.session_tell_now(id, waits);
        assert!(
            matches!(refused, Err(Error::TerminalOnly { .. })),
            "{refused:?}"
        );
        assert!(core.live.queues.holds(id, waits), "it is left to the user");
        let events = core.session_events(id).expect("reads");
        let said = events.iter().filter_map(|event| match event {
            AgentEvent::UserMessage { text, .. } => Some(text.as_str()),
            _ => None,
        });
        assert_eq!(said.collect::<Vec<_>>(), ["slow"]);
        core.session_stop(id);
    }

    #[test]
    fn a_model_is_answered_by_its_name_and_chosen_by_its_value() {
        let offered = models_listed();
        assert_eq!(value_named(&offered, " Opus 4.6 "), "claude-opus-4-6");
        assert_eq!(value_named(&offered, "fable 5.2"), "fable");
        assert_eq!(
            value_named(&offered, "claude-haiku-4-5-20251001"),
            "claude-haiku-4-5-20251001"
        );
        // One not listed is taken as it was typed.
        assert_eq!(value_named(&offered, "opusplan"), "opusplan");
        assert_eq!(value_named(&offered, DEFAULT), DEFAULT);
    }

    #[test]
    fn an_answer_names_one_thing_or_the_default() {
        assert_eq!(
            named("model", " opus ").expect("a model"),
            Some("opus".to_string())
        );
        assert_eq!(named("model", "default").expect("the default"), None);
        assert_eq!(named("model", DEFAULT).expect("the default"), None);
        assert!(matches!(named("model", ""), Err(Error::NotAChoice { .. })));
        assert!(matches!(
            named("model", "two words"),
            Err(Error::NotAChoice { .. })
        ));
    }

    #[test]
    fn a_question_is_open_until_it_is_answered() {
        let id = request_id("model");
        assert_eq!(command_of(&id), "model");
        assert_eq!(command_of(&request_id("output-style")), "output-style");
        let asked = AgentEvent::CommandAsked {
            request_id: id.clone(),
            command: "model".to_string(),
            questions: questions(Setting::Model, &ModelList::default(), None),
        };
        let answered = AgentEvent::CommandAnswered {
            request_id: id.clone(),
            said: String::new(),
        };
        assert!(open_questions(std::slice::from_ref(&asked), &id).is_some());
        assert_eq!(open_questions(&[asked.clone(), answered], &id), None);
        assert_eq!(open_questions(&[asked], "model-0"), None);
        assert_eq!(open_questions(&[], &id), None);
    }

    /// A core with one session, which is in Bypass.
    pub(crate) fn with_a_session_in_bypass(dir: &Path) -> (Core, Session) {
        let paths = Paths {
            data_dir: dir.join("data"),
            worktrees_root: dir.join("worktrees"),
            claude_config: dir.join("claude.json"),
            codex_config: dir.join("codex.toml"),
            opencode_config_dir: dir.join("opencode"),
            grok_config: dir.join("grok/config.toml"),
            cursor_mcp: dir.join("cursor/mcp.json"),
            chrome_caches: None,
        };
        let core = Core::with_backend(paths, Arc::new(FakeBackend::default())).expect("opens");
        let project = core.store().project_insert("p", dir).expect("inserts").id;
        let task = NewTask {
            project_id: project,
            name: "t",
            branch: "b",
            base_ref: "main",
            worktree_path: dir,
            slot: 1,
            environment: None,
            branch_made: true,
            issue: None,
            tracker_issue: None,
            fetched_head: None,
            account: None,
            group_task: None,
        };
        let task = core.store().task_insert(&task).expect("inserts").id;
        let options = SessionOptions {
            supervision: Supervision::Bypass,
            ..SessionOptions::default()
        };
        let session = core.store().session_insert(task, &options);
        let session = session.expect("inserts");
        (core, session)
    }

    /// Both commands read the session first. What the user changes meanwhile, on the Mac as a
    /// paired device sends one of them, holds: no lost race puts a session back in Bypass.
    #[test]
    fn a_model_and_an_effort_chosen_by_a_command_put_nothing_else_back() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (core, read_earlier) = with_a_session_in_bypass(dir.path());
        let id = read_earlier.id;
        let out_of_it = SessionSettings {
            supervision: Supervision::Ask,
            fast: true,
            ..SessionSettings::of(&read_earlier)
        };
        core.session_configure(id, &out_of_it).expect("takes out");
        let before_role = Some(Supervision::Plan);
        let kept = core
            .store()
            .session_set_supervision_before_role(id, before_role);
        kept.expect("keeps");
        let mut bus = core.subscribe();

        let said = core.set_as_chosen(&read_earlier, Setting::Model, "model", "opus");
        assert_eq!(said.expect("chooses"), "This session's model is now opus.");
        let said = core.set_as_chosen(&read_earlier, Setting::Effort, "effort", "High");
        assert_eq!(said.expect("chooses"), "This session's effort is now High.");

        let now = core.session(id).expect("reads");
        assert_eq!(now.supervision, Supervision::Ask);
        assert_eq!(
            (now.model.as_deref(), now.effort),
            (Some("opus"), Some(Effort::High))
        );
        assert!(now.fast);
        let kept = core.store().session_supervision_before_role(id);
        assert_eq!(kept.expect("reads"), before_role);
        let told = bus.try_recv();
        assert!(told.is_err(), "its supervision did not change: {told:?}");
    }
}
