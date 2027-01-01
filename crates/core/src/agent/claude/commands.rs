//! Claude Code's own `/` commands: what Swarmed does with each, and what Claude Code must not be
//! sent. The kinds there are, and what becomes of each, are in `commands.rs`, which finds this
//! table by Claude Code's id.
//!
//! Of the commands that are sent on, some are prompts of Claude Code's own (`/init`, `/review`):
//! the model reads them, with all that follows. Any other Claude Code carries out itself and reads
//! all that follows as part of it: `/config verbose=true`, `/mcp reconnect docs`,
//! `/compact keep the plan`. `/goal` is one of these and a little more: its condition is Claude
//! Code's, but its turn is the agent at work. For most, which they are was tried with Claude Code
//! 2.1.358. The others, such as `/import` and `/skill-doctor`, stand as sent alone, since nothing
//! is lost if that is wrong: what was held back only comes one message later.
//!
//! `/config key=value` is sent on, whatever the key, but for the one that sets Claude Code's own
//! permission mode ([`never_sent`]). Claude Code 2.1.333 takes it even without its screen and
//! writes it into the user's own settings, for every session after; 2.1.348 and 2.1.358 refuse it.
//! How an agent is supervised is the session's own, so it is refused as `/permissions` and `/plan`
//! are, whoever sends it.

use crate::agent::ScreenKind;
use crate::commands::Handling::{
    self, Ask, CarriedOutItself, Choice, ForModel, Remote, SetsToWork, Show, Terminal,
};
use crate::commands::{
    CLOSE, CommandTable, ConfigChoice, FORK, IN_SWARMED, MODE_MENU, NEW_SESSION, REWIND, Setting,
    WORKTREE, is_blank,
};

/// What is known of Claude Code's commands.
pub(crate) static CLAUDE_COMMANDS: CommandTable = CommandTable {
    commands: COMMANDS,
    aliases: ALIASES,
    // `/usage-credits` buys credits and sets their cap, which Swarmed leaves to Claude Code.
    shown_in_part: &["usage-credits"],
    has_screens: true,
    // Claude Code goes by what JavaScript counts as a blank. Before the slash it does not: after a
    // U+FEFF there, it reads the message as text for the model.
    splits_at: is_blank,
    never_sent,
};

const SIGN_IN: &str = "Swarmed handles no sign-in: run `claude` in a terminal for it.";

/// Claude Code's own commands, each in the one kind it is handled as.
///
/// A command Claude Code gains goes in here on purpose: the test below holds every command a
/// known version reports, and fails for one this table does not name. A command that only
/// opens a screen in the terminal needs no place here unless Swarmed has its own way to do it:
/// sent, it is answered by Claude Code itself, marked, and shown as `AgentEvent::TerminalOnly`.
const COMMANDS: &[(&str, Handling)] = &[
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
    ("config", Ask(Setting::Config(CONFIG))),
    // Turned on and off by Swarmed, which records what is typed on claude.ai.
    ("remote-control", Remote),
    // Carried out by Claude Code itself, or prompts of its own.
    ("advisor", CarriedOutItself),
    ("agents", CarriedOutItself),
    ("auto-mode-setup", CarriedOutItself),
    ("autocompact", CarriedOutItself),
    ("compact", CarriedOutItself),
    ("design-consent", CarriedOutItself),
    ("design-revoke", CarriedOutItself),
    ("focus", CarriedOutItself),
    ("goal", SetsToWork),
    ("heapdump", CarriedOutItself),
    ("import", CarriedOutItself),
    ("init", ForModel),
    ("insights", ForModel),
    ("list-agents", CarriedOutItself),
    ("output-style", CarriedOutItself),
    ("recap", CarriedOutItself),
    ("reload-plugins", CarriedOutItself),
    ("reload-skills", CarriedOutItself),
    ("review", ForModel),
    ("security-review", ForModel),
    ("skill-doctor", CarriedOutItself),
    ("team-onboarding", ForModel),
    ("ultrareview", CarriedOutItself),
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

/// The other names Claude Code takes for commands in the table, each with the command it
/// stands for: `/new` clears a conversation as `/clear` does.
const ALIASES: &[(&str, &str)] = &[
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

/// What to do instead of a `/config` that sets Claude Code's permission mode. After any other
/// command the same words mean something else.
fn never_sent(command: &str, argument: &str) -> Option<&'static str> {
    (command == "config" && sets(argument, MODE_KEY)).then_some(MODE_MENU)
}

/// The settings of Claude Code's `/config` that matter when it runs under Swarmed. The rest
/// are about its terminal screen. `/config key=value` reaches all of them, but for its
/// permission mode ([`never_sent`]).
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::CLAUDE;
    use crate::commands::{
        CommandKind, carried_out_itself, config_message, handling, kind_of, leaves_mode_alone,
        offered, opens_its_screen, sets_to_work,
    };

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
        let mut names: Vec<&str> = COMMANDS.iter().map(|(name, _)| *name).collect();
        let all = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all, "a command is in the table twice");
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
    fn a_command_called_by_another_name_is_handled_as_itself() {
        for (alias, command) in ALIASES {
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
                COMMANDS.iter().all(|(name, _)| name != alias),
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
        for (name, how) in COMMANDS {
            let itself = !for_model.contains(name);
            let goal = *name == "goal";
            let [bare, more] = [format!("/{name}"), format!(" /{name}\nmore below")];
            assert_eq!(carried_out_itself(CLAUDE, &bare), itself, "{bare}");
            assert_eq!(carried_out_itself(CLAUDE, &more), itself, "{more}");
            assert_eq!(sets_to_work(CLAUDE, &bare), goal, "{bare}");
            assert_eq!(sets_to_work(CLAUDE, &more), goal, "{more}");
            // The window is told nothing of it: either way the command is sent.
            let sent = matches!(how, ForModel | CarriedOutItself | SetsToWork);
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
        // Not tried with Claude Code, as those above were: refused since it takes U+FEFF for a
        // blank elsewhere in a command.
        let before_the_sign = "/config permissionMode\u{feff}=auto";
        assert!(leaves_mode_alone(CLAUDE, before_the_sign).is_err());
        // What an answer adds to the one pair it was asked for is looked at with it.
        let more = "Concise permissionMode=auto".to_string();
        let answers = BTreeMap::from([(CONFIG[2].question.to_string(), more)]);
        let message = config_message(CONFIG, &answers).expect("changes something");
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
}
