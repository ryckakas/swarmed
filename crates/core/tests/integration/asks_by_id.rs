//! No new place asks which agent it is. What is specific to one agent is said with that agent,
//! and the rest of the core and the command ask for it ([`WHERE_IT_GOES`]): a comparison with
//! Claude Code's id is one that a second agent with the same ability has to be found in.
//!
//! The sources of both crates are read here, every file of them, and a comparison with that id
//! fails unless it is on [`LISTED`], with how many there are in its file and why. The list only
//! gets shorter: one place fewer than it says fails as well, so that no new one takes its place
//! unseen.
//!
//! A comparison is one with [`CLAUDE`](swarmed_core::CLAUDE), `DEFAULT_AGENT` or `"claude"`, as
//! `sources.rs` finds it, which also says what is not seen. `DEFAULT_AGENT` counts as `CLAUDE` does,
//! or it would be a way round this.

use proc_macro2::TokenTree;
use syn::LitStr;

use crate::sources::{Finder, Places, Rule, crates, differences, places_in};

/// The crates that are read, by their folders beside this one's.
const CRATES: [&str; 2] = ["core", "cli"];

/// What the constants are called that hold Claude Code's id.
const CONSTANTS: [&str; 2] = ["CLAUDE", "DEFAULT_AGENT"];

/// The id itself.
const ID: &str = "claude";

/// What to do instead of comparing, as `docs/development/agents-and-sessions.md` says it too.
const WHERE_IT_GOES: &str = "\
Ask what the agent can do or how it does it, never which agent it is. What is specific to one goes:
- what it can do, as a yes, a no or a value: a field of `Capabilities` (agents.rs), set in its entry in agent_setup.rs
- how a session on it runs, and what it is asked or sent there: a method of `AgentBackend` (agent/mod.rs)
- what Swarmed reads of its own files: a method of `OwnConfig` (own_config.rs)
- where the models offered for it come from: a `ModelSource` (model_sources.rs), named in its entry in `KNOWN` (agent_setup.rs)
- a table that needs no running agent (usage, commands): a static registry by id, as `READERS` (account_usage/readers.rs), `TABLES` (commands.rs) and `own_configs()` (own_config.rs) are, and as `KNOWN` (agent_setup.rs) is for how an agent is installed, signed in to and brought up to date, and for the files of a repository that it sets up MCP servers from";

/// Why a place stays, for good.
const OUTSIDE: &str = "stays (#1004): each agent keeps the conversations started outside Swarmed \
    in a way of its own";
const ACCOUNTS: &str = "stays (#1004): only Claude Code has more than one account";
const CLOUD: &str = "stays (#1004): which of a session's conversations its provider's cloud can \
    go on with";
const FIRST: &str = "stays: the default agent comes first in the list";
const PROGRAM: &str = "stays: the program's name at the start of a command line, and no agent's id";

/// The places there are: the file, how many it has, and why. A file with places of two kinds is
/// here twice.
const LISTED: &[(&str, usize, &str)] = &[
    ("cli/src/session.rs", 1, OUTSIDE),
    ("core/src/accounts.rs", 4, ACCOUNTS),
    ("core/src/agents.rs", 1, FIRST),
    ("core/src/builtin_mcp.rs", 2, PROGRAM),
    ("core/src/cloud.rs", 1, CLOUD),
    ("core/src/outside.rs", 3, OUTSIDE),
    ("core/src/paths.rs", 1, ACCOUNTS),
];

const RULE: Rule = Rule {
    counts: is_id,
    passes_over: |_| false,
};

/// What a file with such a place does.
const DOES: &str = "compares an agent with Claude Code's id";

fn is_id(token: &TokenTree) -> bool {
    match token {
        TokenTree::Ident(name) => CONSTANTS.iter().any(|constant| name == constant),
        TokenTree::Literal(_) => {
            let text = syn::parse2::<LitStr>(token.clone().into());
            text.is_ok_and(|text| text.value() == ID)
        }
        TokenTree::Group(_) | TokenTree::Punct(_) => false,
    }
}

#[test]
fn nothing_new_asks_whether_an_agent_is_claude_code() {
    let (places, files) = places_in(crates(), &CRATES, RULE);
    // That the sources were read at all.
    assert!(files > 100, "{files} files");
    let wrong = differences(&places, LISTED, DOES);
    assert!(
        wrong.is_empty(),
        "{}\n\n{WHERE_IT_GOES}\n\nThe list is LISTED in \
         crates/core/tests/integration/asks_by_id.rs.",
        wrong.join("\n")
    );
}

const NO_LINES: [usize; 0] = [];

/// The lines of `text` that have a place, one for each.
fn lines_of(text: &str) -> Vec<usize> {
    Finder::of(text, RULE).expect("is Rust").lines()
}

/// How many places the body of a function has.
fn places_of(body: &str) -> usize {
    lines_of(&format!("fn asks() {{ {body} }}")).len()
}

#[test]
fn an_id_beside_an_equals_sign_is_found_on_either_side_and_however_it_is_written() {
    for body in [
        "agent == CLAUDE",
        "if CLAUDE != agent {}",
        "agent == crate::agents::CLAUDE",
        "agent == DEFAULT_AGENT",
        "agent == \"claude\"",
        "agent == r#\"claude\"#",
        "*agent == *CLAUDE",
        "&agent == &CLAUDE",
        "agent == (CLAUDE)",
        "agent.as_deref() == Some(CLAUDE)",
        "agent == CLAUDE.to_string()",
        "agent == String::from(CLAUDE)",
        "(agent, scope) == (CLAUDE, \"user\")",
        "infos.iter().find(|info| info.id == CLAUDE)",
        "named && agent == CLAUDE && left",
        "agent.eq(CLAUDE)",
        "CLAUDE.ne(agent)",
        "agent.as_deref().eq(&Some(\"claude\"))",
        "Some(DEFAULT_AGENT).ne(&agent)",
    ] {
        assert_eq!(places_of(body), 1, "{body}");
    }
    assert_eq!(places_of("a == CLAUDE || b != CLAUDE"), 2);
}

#[test]
fn an_id_in_a_pattern_is_found() {
    for body in [
        "match agent { CLAUDE => 1, _ => 2 }",
        "match agent { crate::CLAUDE => 1, _ => 2 }",
        "match agent { DEFAULT_AGENT => 1, _ => 2 }",
        "match agent { \"claude\" | \"codex\" => 1, _ => 2 }",
        "match (agent, scope) { (CLAUDE, \"user\") => 1, _ => 2 }",
        "match words { [\"claude\", name, ..] => 1, _ => 2 }",
        "match command { Models { id, account } if id == CLAUDE => 1, _ => 2 }",
        "match agent { Some(CLAUDE) => 1, _ => 2 }",
        "if let Some(CLAUDE) = agent {}",
        "let Some(CLAUDE) = agent else { return };",
    ] {
        assert_eq!(places_of(body), 1, "{body}");
    }
    assert_eq!(
        places_of("match it { (CLAUDE, 1) => 1, (CLAUDE, 2) => 2, _ => 3 }"),
        2
    );
}

/// What a macro is given is only tokens to `syn`, and its second half here a pattern.
#[test]
fn an_id_in_the_pattern_of_matches_is_found() {
    for body in [
        "matches!(origin, CLAUDE | PLUGINS)",
        "return matches!(origin, PLUGINS | CLAUDE | REPO_CLAUDE,);",
        "matches!(agent.as_deref(), Some(\"claude\"))",
        "matches!(agent, Some(id) if id == CLAUDE)",
        "matches!(agent == CLAUDE, true)",
        "std::matches!(agent, CLAUDE)",
        "told!(one => std::matches!(agent, CLAUDE))",
        "assert!(matches!(agent, CLAUDE), \"{agent}\")",
        "told!(one => matches!(agent, CLAUDE))",
    ] {
        assert_eq!(places_of(body), 1, "{body}");
    }
}

#[test]
fn a_comparison_inside_any_other_macro_is_found() {
    for body in [
        "assert!(agent == CLAUDE);",
        "assert!(agent != CLAUDE, \"{agent}\");",
        "debug_assert!(left && crate::CLAUDE == agent);",
        "let both = vec![agent == CLAUDE, false];",
        "assert!([CLAUDE, \"codex\"].contains(&agent));",
        // Neither statements nor expressions, so by its tokens.
        "json!({ \"own\": agent == CLAUDE, \"name\": name });",
        "json!({ \"own\": agent == &crate::agents::CLAUDE });",
        "json!({ \"own\": \"claude\" == agent });",
        "select! { said = heard => { match agent { CLAUDE => 1, _ => 2 } } }",
    ] {
        assert_eq!(places_of(body), 1, "{body}");
    }
}

#[test]
fn an_id_in_an_array_that_is_asked_is_found() {
    assert_eq!(places_of("[ORIGIN, CLAUDE, AGENTS].contains(&origin)"), 1);
    assert_eq!(places_of("![\"codex\", \"claude\"].contains(&agent)"), 1);
}

#[test]
fn a_place_is_said_by_its_line_and_counted_once() {
    let text = "fn asks() {\n    let own = agent == CLAUDE;\n    \
                assert!(\n        own || agent == CLAUDE\n    );\n}\n";
    assert_eq!(lines_of(text), [2, 4]);
    assert_eq!(places_of("[CLAUDE].contains(&agent) == true"), 1);
}

#[test]
fn what_only_names_the_agent_is_passed_over() {
    for body in [
        "match provider { Self::Claude => CLAUDE, Self::Codex => \"codex\" }",
        "let agent = agent.unwrap_or(DEFAULT_AGENT);",
        "let words = vec![\"claude\", \"mcp\", \"remove\"];",
        "let words = [CLAUDE, \"mcp\"]; words.len() == 2",
        "self.latest_init(None, CLAUDE)?",
        "name_of(CLAUDE) == name",
        "ids.iter().eq(names(CLAUDE))",
        "entries.remove(CLAUDE).is_some()",
        "json!({ \"agent\": CLAUDE, \"kept\": kept == 2 });",
        "text.contains(\"claude\")",
        "file == \"CLAUDE.md\"",
        "matches!(file, \"CLAUDE.md\" | \"AGENTS.md\")",
        "origin == REPO_CLAUDE",
        // agent == CLAUDE
        "\"agent == CLAUDE\"",
        "r#\"match agent { \"claude\" => 1 }\"#",
    ] {
        assert_eq!(places_of(body), 0, "{body}");
    }
    assert_eq!(
        lines_of("//! `agent == CLAUDE`\n/* agent == CLAUDE */\n"),
        NO_LINES
    );
}

#[test]
fn what_is_there_for_tests_alone_is_left_out() {
    let asks = "fn asks() -> bool { agent == CLAUDE }";
    for alone in [
        "#[cfg(test)]",
        "#[cfg(all(test, unix))]",
        "#[test]",
        "#[tokio::test]",
    ] {
        assert_eq!(lines_of(&format!("{alone} {asks}")), NO_LINES, "{alone}");
        let method = format!("impl Core {{ {alone} {asks} }}");
        assert_eq!(lines_of(&method), NO_LINES, "{alone}");
    }
    let module = format!("#[cfg(test)] mod tests {{ {asks} }}");
    assert_eq!(lines_of(&module), NO_LINES);
    for built in [
        "#[cfg(unix)]",
        "#[cfg(not(test))]",
        "#[cfg(any(test, unix))]",
        "#[inline]",
    ] {
        assert_eq!(lines_of(&format!("{built} {asks}")), [1], "{built}");
    }
}

/// Two crates of made-up files: one with a file for tests, which has files of its own.
#[test]
fn a_file_that_only_a_test_module_names_is_left_out_and_every_other_is_read() {
    let asks = "fn asks() -> bool { agent == CLAUDE }";
    let crates = tempfile::tempdir().expect("temp dir");
    for (file, text) in [
        (
            "core/src/lib.rs",
            "mod one;\n#[cfg(test)]\nmod for_tests;\n",
        ),
        ("core/src/for_tests.rs", asks),
        (
            "core/src/one.rs",
            "mod two { #[cfg(test)] mod tests; }\n#[cfg(test)] mod tests;\n",
        ),
        ("core/src/one/tests.rs", "mod more;\n"),
        ("core/src/one/tests/more.rs", asks),
        ("core/src/one/two/tests.rs", asks),
        // Named by nothing: a new file counts from the start.
        ("core/src/one/tests_told.rs", asks),
        ("cli/src/deep/down/mod.rs", asks),
    ] {
        let path = crates.path().join(file);
        std::fs::create_dir_all(path.parent().expect("has a folder")).expect("makes it");
        std::fs::write(path, text).expect("writes");
    }
    let (places, files) = places_in(crates.path(), &CRATES, RULE);
    let with_some = places.iter().filter(|(_, lines)| !lines.is_empty());
    assert!(
        with_some
            .map(|(file, _)| file.as_str())
            .eq(["cli/src/deep/down/mod.rs", "core/src/one/tests_told.rs"]),
        "{places:?}"
    );
    assert_eq!(files, 4);
}

#[test]
fn more_places_than_listed_fail_as_fewer_do_and_so_does_a_listed_file_that_is_gone() {
    let found = |file: &str, lines: &[usize]| (file.to_string(), lines.to_vec());
    let places = Places::from([
        found("core/src/even.rs", &[4, 9, 12]),
        found("core/src/fewer.rs", &[7]),
        found("core/src/more.rs", &[3, 8]),
        found("core/src/new.rs", &[5]),
        found("core/src/none.rs", &[]),
    ]);
    let listed = [
        ("core/src/even.rs", 1, OUTSIDE),
        ("core/src/even.rs", 2, PROGRAM),
        ("core/src/fewer.rs", 2, ACCOUNTS),
        ("core/src/gone.rs", 1, ACCOUNTS),
        ("core/src/more.rs", 1, ACCOUNTS),
    ];
    let wrong = differences(&places, &listed, DOES);
    let expected = [
        ("core/src/fewer.rs", "has 1 places of the 2"),
        ("core/src/more.rs", "in lines 3, 8"),
        ("core/src/new.rs", "0 are listed. They are in lines 5"),
        ("core/src/gone.rs", "no longer there"),
    ];
    assert_eq!(wrong.len(), expected.len(), "{wrong:?}");
    for (said, (file, what)) in wrong.iter().zip(expected) {
        assert!(said.contains(file) && said.contains(what), "{said}");
    }
}
