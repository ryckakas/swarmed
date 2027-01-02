//! Nothing new compares with a bare word. A value from a set Swarmed knows has a type that names
//! the set (`docs/decisions/0016-closed-sets-are-types.md`): the compiler finds each place that
//! misses one of an enum's values, and none that misses a word.
//!
//! The sources of every crate are read as `sources.rs` says. A word is a written-out string as the
//! names of such values are written: lowercase letters, digits, `_` and `-`, two or more of them,
//! such as `changes_requested`. What GitHub writes in capitals, a method with a dot or a slash, a
//! flag and a sentence are none.
//!
//! Text from outside has to be compared somewhere. So three things pass:
//!
//! - a function that makes the type it belongs to out of text: it is given a `&str` alone and
//!   gives `Self`, in an `Option` or a `Result` or not ([`reads_itself`]);
//! - the files on [`READS`], which read what others wrote, or ask for one name that is of no set,
//!   such as a file's extension. A new one is added with its reason;
//! - the places on [`LISTED`], with how many words there are in a file and why. Most are still to
//!   be given a type. The list only gets shorter: a word fewer than it says fails as well.
//!
//! What this does not see is for whoever reads the change:
//!
//! - a set that is only passed on, as a field that is set to a word here and compared in the UI,
//!   where `ui/src/bareWords.test.ts` finds it;
//! - a word that goes by way of a constant;
//! - a set of Swarmed's own in a file on [`READS`].

use proc_macro2::TokenTree;
use syn::{FnArg, GenericArgument, LitStr, PathArguments, ReturnType, Signature, Type};

use crate::sources::{Finder, Places, Rule, crates, differences, every_crate, places_in};

const RULE: Rule = Rule {
    counts: is_word,
    passes_over: reads_itself,
};

/// What a file with such a place does.
const DOES: &str = "compares with a bare word";

/// What to do instead, as `docs/development/core.md` says it too.
const WHAT_TO_DO: &str = "\
A value from a set Swarmed knows is an enum, and no string (docs/decisions/0016-closed-sets-are-types.md):
- give the field or the parameter that type, and match on it
- make it out of text in one place, where the text is read: a function of the type's own that is given the `&str` and gives `Self`
- a set of another program's keeps the words Swarmed does not know in a variant of their own
- a file that only reads what others wrote, or asks for a name that is of no set, goes on READS with its reason";

/// The files that pass, by why they do. One that ends with `/` is every file below that folder.
const READS: &[(&str, &[&str])] = &[
    (
        "what an agent says on its protocol, in its transcripts or in its lists",
        &[
            "core/src/agent/acp.rs",
            "core/src/agent/acp/",
            "core/src/agent/claude.rs",
            "core/src/agent/claude/",
            "core/src/agent_models.rs",
            "core/src/agent_models/",
        ],
    ),
    (
        "the message a test sends the scripted agent, which says what it is to do",
        &["core/src/agent/fake.rs"],
    ),
    (
        "an agent's own configuration, which has its words",
        &[
            "core/src/agent_upkeep/updating.rs",
            "core/src/browser/servers.rs",
            "core/src/mcp.rs",
            "core/src/mcp_cursor.rs",
            "core/src/mcp_opencode.rs",
            "core/src/mcp_plugins.rs",
            "core/src/skills.rs",
        ],
    ),
    (
        "what a browser says on its protocol, and the address a request names",
        &[
            "core/src/browser/address.rs",
            "core/src/browser/hold.rs",
            "core/src/browser/page.rs",
            "core/src/browser/watch.rs",
        ],
    ),
    (
        "what git, GitHub or a tracker answered",
        &[
            "core/src/check_summaries.rs",
            "core/src/checkpoints/trees.rs",
            "core/src/git.rs",
            "core/src/issues/jira.rs",
        ],
    ),
    (
        "an address: its scheme, its host or a part of its path",
        &[
            "core/src/apps.rs",
            "core/src/browser/sites.rs",
            "core/src/groups/pulls.rs",
            "core/src/links.rs",
            "core/src/phone_push/address.rs",
            "core/src/phone_relays.rs",
            "core/src/reach.rs",
            "phone/src/host.rs",
        ],
    ),
    (
        "the headers of a request, and the command it calls",
        &["serve/src/guard.rs", "serve/src/watched.rs"],
    ),
    (
        "a tool call of an agent's: which tool, and its arguments",
        &[
            "core/src/deciding.rs",
            "core/src/peers.rs",
            "core/src/toolserver.rs",
        ],
    ),
    (
        "a column or a file that Swarmed wrote, made a type as it is read",
        &[
            "core/src/checkpoints.rs",
            "core/src/devices/android/avd.rs",
            "core/src/devices/records.rs",
            "core/src/phone_app.rs",
        ],
    ),
    (
        "what the user typed",
        &[
            "cli/src/phone_pairing.rs",
            "core/src/commands.rs",
            "core/src/compacting.rs",
            "core/src/issues/source.rs",
        ],
    ),
    (
        "a file's name or its extension",
        &[
            "app/src/notify.rs",
            "cli/src/serve.rs",
            "core/src/background.rs",
            "core/src/git_hooks.rs",
            "core/src/notices.rs",
            "core/src/repo_servers.rs",
            "core/src/usage.rs",
        ],
    ),
    (
        "one name that is of no set: a shell, a program with its arguments, a fence, an article",
        &[
            "core/src/action_runs/process.rs",
            "core/src/builtin_mcp.rs",
            "core/src/export.rs",
            "core/src/roles.rs",
        ],
    ),
];

/// Why a place stays, for good.
const TYPED: &str = "stays: what the user typed";
const KEYS: &str = "stays: the keys of a keyboard, and the name of this machine";
const REPORT: &str = "stays: a field of Claude Code's report, where it is read";

/// What is still to be given a type.
const CONFIGURE: &str = "to be moved: the `op` and the `kind` of a `configure` call";
const USAGE: &str = "to be moved: the kind and the status of a usage limit";
const REVIEW: &str = "to be moved: what a pull request's reviewers decided";
const MERGE_STATE: &str = "to be moved: whether GitHub would merge a pull request";
const MCP_STATUS: &str = "to be moved: what was last said of an MCP server";
const SCOPE: &str = "to be moved: where in an agent a server is registered";
const KEY_SOURCE: &str = "to be moved: where an agent found its credentials";
const BUTTON: &str = "to be moved: the button of a mouse";

/// The places there are: the file, how many words it has, and why. A file with words of two kinds
/// is here twice.
const LISTED: &[(&str, usize, &str)] = &[
    ("cli/src/limits.rs", 1, USAGE),
    ("cli/src/pr.rs", 3, REVIEW),
    ("cli/src/session.rs", 1, KEY_SOURCE),
    ("cli/src/session.rs", 1, TYPED),
    ("cli/src/session.rs", 2, USAGE),
    ("core/src/account_usage.rs", 1, REPORT),
    ("core/src/account_usage.rs", 10, USAGE),
    ("core/src/browser/input.rs", 5, BUTTON),
    ("core/src/browser/input.rs", 9, KEYS),
    ("core/src/configure.rs", 59, CONFIGURE),
    ("core/src/configure/devices.rs", 2, CONFIGURE),
    ("core/src/configure/hooks.rs", 2, CONFIGURE),
    ("core/src/configure/issues.rs", 2, CONFIGURE),
    ("core/src/configure/notifying.rs", 2, CONFIGURE),
    ("core/src/configure/secret.rs", 3, CONFIGURE),
    ("core/src/configure/watching.rs", 2, CONFIGURE),
    ("core/src/mcp_claude.rs", 2, SCOPE),
    ("core/src/mcp_codex.rs", 1, SCOPE),
    ("core/src/mcp_own.rs", 2, MCP_STATUS),
    ("core/src/merging.rs", 3, MERGE_STATE),
];

/// Whether `token` is a written-out string that reads as the name of a value.
fn is_word(token: &TokenTree) -> bool {
    let TokenTree::Literal(_) = token else {
        return false;
    };
    let text = syn::parse2::<LitStr>(token.clone().into());
    text.is_ok_and(|text| {
        let text = text.value();
        let fits = |one: char| {
            one.is_ascii_lowercase() || one.is_ascii_digit() || matches!(one, '_' | '-')
        };
        text.len() > 1
            && text.starts_with(|first: char| first.is_ascii_lowercase())
            && text.chars().all(fits)
    })
}

/// Whether a function makes the type it belongs to out of text: it is given a `&str` alone and
/// gives `Self`, in an `Option` or a `Result` or not.
fn reads_itself(signature: &Signature) -> bool {
    let ReturnType::Type(_, given) = &signature.output else {
        return false;
    };
    let takes_text = |taken: &FnArg| matches!(taken, FnArg::Typed(one) if is_text(&one.ty));
    signature.inputs.len() == 1 && signature.inputs.iter().all(takes_text) && names_self(given)
}

/// Whether the type `written` is `&str`.
fn is_text(written: &Type) -> bool {
    let Type::Reference(to) = written else {
        return false;
    };
    matches!(&*to.elem, Type::Path(path) if path.path.is_ident("str"))
}

/// Whether the type `written` is `Self`, or has it between its `<…>`.
fn names_self(written: &Type) -> bool {
    let Type::Path(path) = written else {
        return false;
    };
    let within = |arguments: &PathArguments| {
        let PathArguments::AngleBracketed(given) = arguments else {
            return false;
        };
        let mut given = given.args.iter();
        given.any(|one| matches!(one, GenericArgument::Type(one) if names_self(one)))
    };
    let mut parts = path.path.segments.iter();
    parts.any(|part| part.ident == "Self" || within(&part.arguments))
}

/// Takes the files that `reads` names out of `places`, and says which of its names stand for no
/// file that compares with a word any more.
fn pass(places: &mut Places, reads: &[(&str, &[&str])]) -> Vec<String> {
    let mut gone = Vec::new();
    for name in reads.iter().flat_map(|(_, names)| *names) {
        let named = |file: &str| file == *name || (name.ends_with('/') && file.starts_with(name));
        let before = places.values().filter(|lines| !lines.is_empty()).count();
        places.retain(|file, _| !named(file));
        if places.values().filter(|lines| !lines.is_empty()).count() == before {
            gone.push(format!(
                "crates/{name} is on READS and compares with no word: take it off."
            ));
        }
    }
    gone
}

#[test]
fn nothing_new_compares_with_a_bare_word() {
    let (mut places, files) = places_in(crates(), &every_crate(), RULE);
    // That the sources were read at all.
    assert!(files > 300, "{files} files");
    let mut wrong = pass(&mut places, READS);
    wrong.extend(differences(&places, LISTED, DOES));
    assert!(
        wrong.is_empty(),
        "{}\n\n{WHAT_TO_DO}\n\nThe lists are READS and LISTED in \
         crates/core/tests/integration/bare_words.rs.",
        wrong.join("\n")
    );
}

/// How many words the body of a function compares with.
fn words_of(body: &str) -> usize {
    let text = format!("fn asks() {{ {body} }}");
    Finder::of(&text, RULE).expect("is Rust").lines().len()
}

#[test]
fn a_word_is_found_wherever_something_is_compared_with_it() {
    for body in [
        "window.status == \"rejected\"",
        "\"rejected\" != window.status.as_str()",
        "pull.review.as_deref() == Some(\"changes_requested\")",
        "if let Some(\"clean\") = pull.merge_state.as_deref() {}",
        "[\"new-task\", \"\"].contains(&item)",
    ] {
        assert_eq!(words_of(body), 1, "{body}");
    }
    for body in [
        "match op { \"list\" => 1, \"save\" => 2, _ => 3 }",
        "matches!(status, \"allowed\" | \"allowed_warning\")",
    ] {
        assert_eq!(words_of(body), 2, "{body}");
    }
}

#[test]
fn what_is_no_word_is_passed_over() {
    for body in [
        "raw.state == \"MERGED\"",
        "method == \"session/update\"",
        "method == \"Target.targetCreated\"",
        "arg == \"--browser\"",
        "unit == \"B\" || key == \"a\" || text == \"\"",
        "said == \"not now\"",
        "state == PullState::Merged",
        "count == 2",
        "text.contains(\"rejected\")",
        "let kind = \"rejected\".to_string();",
    ] {
        assert_eq!(words_of(body), 0, "{body}");
    }
}

#[test]
fn a_type_that_is_made_out_of_text_by_a_function_of_its_own_passes_and_no_other_function_does() {
    let words = |signature: &str| {
        let text =
            format!("impl Op {{ {signature} {{ match text {{ \"list\" => 1, _ => 2 }} }} }}");
        Finder::of(&text, RULE).expect("is Rust").lines().len()
    };
    for passes in [
        "fn parse(text: &str) -> Option<Self>",
        "pub(crate) fn of(text: &str) -> Self",
        "fn from_str(text: &str) -> Result<Self, Error>",
        "fn named(text: &'static str) -> crate::Result<Option<Self>>",
    ] {
        assert_eq!(words(passes), 0, "{passes}");
    }
    for counts in [
        "fn run(&self, text: &str) -> Self",
        "fn run(text: &str, scope: &str) -> Self",
        "fn run(text: &str) -> bool",
        "fn run(text: &str)",
        "fn run(text: &Session) -> Self",
        "fn run(text: String) -> Self",
    ] {
        assert_eq!(words(counts), 1, "{counts}");
    }
}

#[test]
fn a_file_that_reads_passes_as_every_file_below_a_folder_does_and_one_that_is_gone_fails() {
    let found = |file: &str, lines: &[usize]| (file.to_string(), lines.to_vec());
    let mut places = Places::from([
        found("core/src/agent.rs", &[1]),
        found("core/src/agent/claude.rs", &[2]),
        found("core/src/git.rs", &[3, 4]),
        found("core/src/quiet.rs", &[]),
    ]);
    let reads: &[(&str, &[&str])] = &[
        ("agents", &["core/src/agent/", "core/src/quiet.rs"]),
        ("git", &["core/src/git.rs", "core/src/gone.rs"]),
    ];
    let gone = pass(&mut places, reads);
    assert!(places.keys().eq(["core/src/agent.rs"]), "{places:?}");
    assert_eq!(gone.len(), 2, "{gone:?}");
    assert!(
        gone[0].contains("quiet.rs") && gone[1].contains("gone.rs"),
        "{gone:?}"
    );
}
