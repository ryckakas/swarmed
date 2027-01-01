//! No new place asks which agent it is. What is specific to one agent is said with that agent,
//! and the rest of the core and the command ask for it ([`WHERE_IT_GOES`]): a comparison with
//! Claude Code's id is one that a second agent with the same ability has to be found in.
//!
//! The sources of both crates are read here, every file of them, and a comparison with that id
//! fails unless it is on [`LISTED`], with how many there are in its file and why. The list only
//! gets shorter: one place fewer than it says fails as well, so that no new one takes its place
//! unseen.
//!
//! A comparison is [`CLAUDE`](swarmed_core::CLAUDE), `DEFAULT_AGENT` or `"claude"`
//!
//! - beside `==` or `!=`, or on either side of `.eq(…)` or `.ne(…)`, also inside `Some(…)` or a
//!   tuple there;
//! - in a pattern: an arm of a `match`, `if let`, `let … else`, `matches!`;
//! - in an array that is asked with `.contains(…)`.
//!
//! `DEFAULT_AGENT` counts as `CLAUDE` does, or it would be a way round this.
//!
//! What is there for tests alone is left out: what stands under `#[test]` or `#[cfg(test)]`, and
//! the files that only such a `mod` names. Of a macro the compiler knows only the tokens, so
//! what it is given is read as the statements or the expressions it mostly is, and where it is
//! neither, token by token ([`Finder::within`]).
//!
//! What this does not see is for whoever reads the change:
//!
//! - an id that goes by way of another constant, a variable or a function;
//! - what `assert_eq!`, `assert_ne!` and their like compare;
//! - an array behind a reference, or asked with anything but `contains`;
//! - in a macro that is read token by token, `Some(CLAUDE)` beside `==`, and `.eq(…)`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use proc_macro2::{Spacing, Span, TokenStream, TokenTree};
use syn::parse::{ParseStream, Parser};
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{
    Attribute, BinOp, Block, Expr, ExprBinary, ExprMethodCall, ExprPath, ImplItem, Item, ItemMod,
    Lit, LitStr, Macro, Meta, Pat, Stmt, Token,
};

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
- a table that needs no running agent (usage, commands, models): a static registry by id, as `READERS` (account_usage/readers.rs) and `own_configs()` (own_config.rs) are, and as `KNOWN` (agent_setup.rs) is for how an agent is installed, signed in to and brought up to date";

/// Why a place stays, for good.
const OUTSIDE: &str = "stays (#1004): each agent keeps the conversations started outside Swarmed \
    in a way of its own";
const ACCOUNTS: &str = "stays (#1004): only Claude Code has more than one account";
const CLOUD: &str = "stays (#1004): which of a session's conversations its provider's cloud can \
    go on with";
const FIRST: &str = "stays: the default agent comes first in the list";
const PROGRAM: &str = "stays: the program's name at the start of a command line, and no agent's id";

/// Why a place is still there: the issue that ends it.
const SHORT_TEXT: &str = "until #998: asking an agent for a short text";
const MCP_SERVERS: &str = "until #999: Claude Code's MCP servers behind `OwnConfig`";
const SKILLS: &str = "until #1000: Claude Code's skills behind `OwnConfig`";
const MODELS: &str = "until #1001: one source of models per agent";
const COMMANDS: &str = "until #1002: an agent's `/` commands as its own table";

/// The places there are: the file, how many it has, and why. A file with places of two kinds is
/// here twice.
const LISTED: &[(&str, usize, &str)] = &[
    ("cli/src/main.rs", 1, MODELS),
    ("cli/src/session.rs", 1, OUTSIDE),
    ("core/src/accounts.rs", 4, ACCOUNTS),
    ("core/src/agent_upkeep/reading.rs", 1, MODELS),
    ("core/src/agent_upkeep/updating.rs", 1, MCP_SERVERS),
    ("core/src/agents.rs", 1, FIRST),
    ("core/src/browser/agents.rs", 1, MCP_SERVERS),
    ("core/src/builtin_mcp.rs", 4, MCP_SERVERS),
    ("core/src/builtin_mcp.rs", 2, PROGRAM),
    ("core/src/claude_models.rs", 5, MODELS),
    ("core/src/cloud.rs", 1, CLOUD),
    ("core/src/commands.rs", 4, COMMANDS),
    ("core/src/devices/agents.rs", 1, MCP_SERVERS),
    ("core/src/guides.rs", 1, SHORT_TEXT),
    ("core/src/lib.rs", 1, MODELS),
    ("core/src/mcp_cursor.rs", 1, SKILLS),
    ("core/src/mcp_grok.rs", 1, SKILLS),
    ("core/src/mcp_own.rs", 1, MCP_SERVERS),
    ("core/src/mcp_pool.rs", 2, MCP_SERVERS),
    ("core/src/naming.rs", 1, SHORT_TEXT),
    ("core/src/outside.rs", 3, OUTSIDE),
    ("core/src/paths.rs", 1, ACCOUNTS),
    ("core/src/publish.rs", 2, SHORT_TEXT),
    ("core/src/side.rs", 1, SHORT_TEXT),
    ("core/src/skills.rs", 5, SKILLS),
];

/// The lines of the places each file has.
type Places = BTreeMap<String, Vec<usize>>;

/// Where an id stands in a file: its line and its column.
type Place = (usize, usize);

/// Finds the places in one file, and the files that it names for tests alone.
#[derive(Default)]
struct Finder {
    places: BTreeSet<Place>,
    /// The modules, each with those it is in, that are there for tests alone.
    for_tests: Vec<PathBuf>,
    /// The modules written out in the file that what is read now stands in.
    within: PathBuf,
}

impl Finder {
    /// What a file holds, from its text.
    fn of(text: &str) -> syn::Result<Self> {
        let file = syn::parse_file(text)?;
        let mut finder = Self::default();
        finder.visit_file(&file);
        Ok(finder)
    }

    fn lines(&self) -> Vec<usize> {
        self.places.iter().map(|(line, _)| *line).collect()
    }

    fn found(&mut self, at: Span) {
        let start = at.start();
        self.places.insert((start.line, start.column));
    }

    /// An id that stands there by itself.
    fn named(&mut self, token: &TokenTree) {
        if is_id(token) {
            self.found(token.span());
        }
    }

    /// Every id that `side` of a comparison is made of: itself, borrowed or turned into a `String`,
    /// or what is inside a `Some(…)`, a tuple or an array.
    fn compared(&mut self, side: &Expr) {
        match side {
            Expr::Path(path) => self.path(path),
            Expr::Lit(literal) => self.literal(&literal.lit),
            Expr::Paren(inner) => self.compared(&inner.expr),
            Expr::Group(inner) => self.compared(&inner.expr),
            Expr::Reference(inner) => self.compared(&inner.expr),
            Expr::Unary(inner) => self.compared(&inner.expr),
            Expr::MethodCall(call) => self.compared(&call.receiver),
            Expr::Call(call) if wraps(&call.func) => self.all_compared(&call.args),
            Expr::Tuple(tuple) => self.all_compared(&tuple.elems),
            Expr::Array(array) => self.all_compared(&array.elems),
            _ => {}
        }
    }

    fn all_compared<'a>(&mut self, sides: impl IntoIterator<Item = &'a Expr>) {
        for side in sides {
            self.compared(side);
        }
    }

    fn path(&mut self, path: &ExprPath) {
        if let Some(last) = path.path.segments.last() {
            self.named(&last.ident.clone().into());
        }
    }

    fn literal(&mut self, literal: &Lit) {
        if matches!(literal, Lit::Str(text) if text.value() == ID) {
            self.found(literal.span());
        }
    }

    /// What a macro is given, or a part of it: read as statements or as expressions between commas
    /// where it is that, as of `assert!` and of a branch of `select!`, else token by token.
    fn within(&mut self, tokens: &TokenStream) {
        let values = || Punctuated::<Expr, Token![,]>::parse_terminated.parse2(tokens.clone());
        if let Ok(statements) = Block::parse_within.parse2(tokens.clone()) {
            self.statements(&statements);
        } else if let Ok(values) = values() {
            self.values(&values);
        } else {
            self.token_by_token(tokens);
        }
    }

    fn statements(&mut self, given: &[Stmt]) {
        for statement in given {
            self.visit_stmt(statement);
        }
    }

    fn values(&mut self, given: &Punctuated<Expr, Token![,]>) {
        for value in given {
            self.visit_expr(value);
        }
    }

    /// The ids beside `==` and `!=`, and what is in brackets by itself.
    fn token_by_token(&mut self, tokens: &TokenStream) {
        let tokens: Vec<TokenTree> = tokens.clone().into_iter().collect();
        for at in 0..tokens.len() {
            let (before, rest) = tokens.split_at(at);
            self.token(before, rest);
        }
    }

    /// The token that `rest` begins with, and what belongs to it on either side.
    fn token(&mut self, before: &[TokenTree], rest: &[TokenTree]) {
        if compares(rest) {
            let sides = [before.last(), end_of_path(&rest[2..])];
            sides.into_iter().flatten().for_each(|id| self.named(id));
        }
        match rest.first() {
            Some(TokenTree::Group(group)) if follows_matches(before) => {
                self.matched(&group.stream());
            }
            Some(TokenTree::Group(group)) => self.within(&group.stream()),
            _ => {}
        }
    }

    /// What `matches!` is given: a value, and a pattern that may have a condition.
    fn matched(&mut self, tokens: &TokenStream) {
        let parts = |input: ParseStream<'_>| {
            let value: Expr = input.parse()?;
            input.parse::<Token![,]>()?;
            let pattern = Pat::parse_multi_with_leading_vert(input)?;
            let guard = input.parse::<Option<Token![if]>>()?;
            let condition = guard.map(|_| input.parse::<Expr>()).transpose()?;
            input.parse::<Option<Token![,]>>()?;
            Ok((value, pattern, condition))
        };
        let (value, pattern, condition) = parts
            .parse2(tokens.clone())
            .expect("`matches!` is given a value and a pattern");
        self.visit_expr(&value);
        self.visit_pat(&pattern);
        if let Some(condition) = condition {
            self.visit_expr(&condition);
        }
    }

    /// Notes the files of a module that is there for tests alone.
    fn leaves_out(&mut self, module: &ItemMod) {
        self.for_tests
            .push(self.within.join(module.ident.to_string()));
    }
}

impl<'ast> Visit<'ast> for Finder {
    fn visit_item(&mut self, item: &'ast Item) {
        if !for_tests(attributes(item)) {
            visit::visit_item(self, item);
        } else if let Item::Mod(module) = item {
            self.leaves_out(module);
        }
    }

    fn visit_impl_item(&mut self, item: &'ast ImplItem) {
        let alone = matches!(item, ImplItem::Fn(function) if for_tests(&function.attrs));
        if !alone {
            visit::visit_impl_item(self, item);
        }
    }

    fn visit_item_mod(&mut self, module: &'ast ItemMod) {
        self.within.push(module.ident.to_string());
        visit::visit_item_mod(self, module);
        self.within.pop();
    }

    fn visit_expr_binary(&mut self, binary: &'ast ExprBinary) {
        if matches!(binary.op, BinOp::Eq(_) | BinOp::Ne(_)) {
            self.compared(&binary.left);
            self.compared(&binary.right);
        }
        visit::visit_expr_binary(self, binary);
    }

    fn visit_expr_method_call(&mut self, call: &'ast ExprMethodCall) {
        let compares = call.method == "eq" || call.method == "ne";
        let asks = call.method == "contains" && matches!(*call.receiver, Expr::Array(_));
        if compares || asks {
            self.compared(&call.receiver);
        }
        if compares {
            self.all_compared(&call.args);
        }
        visit::visit_expr_method_call(self, call);
    }

    fn visit_pat(&mut self, pattern: &'ast Pat) {
        match pattern {
            // A constant by its name alone reads as a variable that is bound.
            Pat::Ident(name) => self.named(&name.ident.clone().into()),
            Pat::Path(path) => self.path(path),
            Pat::Lit(literal) => self.literal(&literal.lit),
            _ => {}
        }
        visit::visit_pat(self, pattern);
    }

    fn visit_macro(&mut self, called: &'ast Macro) {
        let name = called.path.segments.last();
        if name.is_some_and(|name| name.ident == "matches") {
            self.matched(&called.tokens);
        } else {
            self.within(&called.tokens);
        }
    }

    /// What `syn` has no shape for.
    fn visit_token_stream(&mut self, tokens: &'ast TokenStream) {
        self.token_by_token(tokens);
    }
}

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

/// Whether a call of `function` only wraps what it is given, as `Some(…)` and `String::from(…)` do.
fn wraps(function: &Expr) -> bool {
    let Expr::Path(path) = function else {
        return false;
    };
    let last = path.path.segments.last();
    last.is_some_and(|last| last.ident == "Some" || last.ident == "from")
}

/// Whether `tokens` begin with `==` or `!=`.
fn compares(tokens: &[TokenTree]) -> bool {
    let [TokenTree::Punct(first), TokenTree::Punct(second), ..] = tokens else {
        return false;
    };
    matches!(first.as_char(), '=' | '!')
        && first.spacing() == Spacing::Joint
        && second.as_char() == '='
}

/// Whether `tokens` end with `matches!`.
fn follows_matches(tokens: &[TokenTree]) -> bool {
    let [.., TokenTree::Ident(name), TokenTree::Punct(mark)] = tokens else {
        return false;
    };
    name == "matches" && mark.as_char() == '!'
}

fn is_mark(token: &TokenTree, marks: &[char]) -> bool {
    matches!(token, TokenTree::Punct(mark) if marks.contains(&mark.as_char()))
}

/// The last name of the path that `tokens` begin with, borrowed or not, or what else is there.
fn end_of_path(tokens: &[TokenTree]) -> Option<&TokenTree> {
    let borrowed = tokens
        .iter()
        .take_while(|token| is_mark(token, &['&', '*']));
    let mut rest = &tokens[borrowed.count()..];
    while let [TokenTree::Ident(_), first, second, after @ ..] = rest {
        if !(is_mark(first, &[':']) && is_mark(second, &[':'])) {
            break;
        }
        rest = after;
    }
    rest.first()
}

/// The attributes of an item that can be there for tests alone and hold a comparison, or name a
/// file that does.
fn attributes(item: &Item) -> &[Attribute] {
    match item {
        Item::Const(item) => &item.attrs,
        Item::Fn(item) => &item.attrs,
        Item::Impl(item) => &item.attrs,
        Item::Macro(item) => &item.attrs,
        Item::Mod(item) => &item.attrs,
        Item::Static(item) => &item.attrs,
        Item::Trait(item) => &item.attrs,
        _ => &[],
    }
}

/// Whether what has these attributes is built for tests alone.
fn for_tests(attributes: &[Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        let path = attribute.path();
        let a_test = path
            .segments
            .last()
            .is_some_and(|last| last.ident == "test");
        let only = || {
            attribute
                .parse_args::<Meta>()
                .is_ok_and(|on| needs_test(&on))
        };
        a_test || (path.is_ident("cfg") && only())
    })
}

/// Whether the condition `on` of a `cfg` holds in tests alone.
fn needs_test(on: &Meta) -> bool {
    let Meta::List(list) = on else {
        return on.path().is_ident("test");
    };
    let parts = list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated);
    let parts = parts.unwrap_or_default();
    if list.path.is_ident("all") {
        return parts.iter().any(needs_test);
    }
    list.path.is_ident("any") && !parts.is_empty() && parts.iter().all(needs_test)
}

/// Every Rust file below `folder`, wherever it is, so that a new one is never missed.
fn rust_files(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder).expect("the sources are there") {
        let path = entry.expect("reads").path();
        if path.is_dir() {
            files.extend(rust_files(&path));
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
    files
}

/// Where the modules of `file` are: beside it for a crate's root and a `mod.rs`, else in a
/// folder of its name.
fn modules_of(file: &Path) -> PathBuf {
    let root = ["lib", "main", "mod"].map(Some);
    let stem = file.file_stem().and_then(|stem| stem.to_str());
    if root.contains(&stem) {
        file.with_file_name("")
    } else {
        file.with_extension("")
    }
}

/// The places in every file below `crates` that is not there for tests alone, and how many files
/// that is.
fn places_in(crates: &Path) -> (Places, usize) {
    let mut read = Vec::new();
    let mut for_tests = Vec::new();
    for name in CRATES {
        for file in rust_files(&crates.join(name).join("src")) {
            let text = std::fs::read_to_string(&file).expect("reads");
            let found = Finder::of(&text)
                .unwrap_or_else(|error| panic!("{} cannot be read: {error}", file.display()));
            let modules = modules_of(&file);
            for_tests.extend(found.for_tests.iter().map(|module| modules.join(module)));
            read.push((file, found.lines()));
        }
    }
    // A module's own file is `<module>.rs` or `<module>/mod.rs`, and its modules' are below it.
    let left_out = |file: &Path| {
        let module = file.with_extension("");
        for_tests.iter().any(|alone| module.starts_with(alone))
    };
    read.retain(|(file, _)| !left_out(file));
    let count = read.len();
    let named = read.into_iter().map(|(file, lines)| {
        let name = file.strip_prefix(crates).expect("is below it");
        (name.to_string_lossy().into_owned(), lines)
    });
    (named.collect(), count)
}

/// What is wrong with `places` by what is `listed`, a file to a line.
fn differences(places: &Places, listed: &[(&str, usize, &str)]) -> Vec<String> {
    let mut allowed = BTreeMap::<&str, usize>::new();
    for (file, count, _) in listed {
        *allowed.entry(file).or_default() += count;
    }
    let mut wrong = Vec::new();
    for (file, lines) in places {
        let allowed = allowed.remove(file.as_str()).unwrap_or_default();
        let at: Vec<String> = lines.iter().map(ToString::to_string).collect();
        let (found, at) = (lines.len(), at.join(", "));
        if found > allowed {
            wrong.push(format!(
                "crates/{file} compares an agent with Claude Code's id in {found} places, and \
                 {allowed} are listed. They are in lines {at}: ask the new one in another way."
            ));
        } else if found < allowed {
            wrong.push(format!(
                "crates/{file} has {found} places of the {allowed} that are listed, in lines \
                 [{at}]: lower its number in LISTED, or take it off with its last one."
            ));
        }
    }
    wrong.extend(
        allowed.into_keys().map(|file| {
            format!("crates/{file} is listed and no longer there: take it off LISTED.")
        }),
    );
    wrong
}

#[test]
fn nothing_new_asks_whether_an_agent_is_claude_code() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let (places, files) = places_in(here.parent().expect("is in the folder of the crates"));
    // That the sources were read at all.
    assert!(files > 100, "{files} files");
    let wrong = differences(&places, LISTED);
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
    Finder::of(text).expect("is Rust").lines()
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
    let (places, files) = places_in(crates.path());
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
        ("core/src/even.rs", 1, MCP_SERVERS),
        ("core/src/even.rs", 2, PROGRAM),
        ("core/src/fewer.rs", 2, SKILLS),
        ("core/src/gone.rs", 1, SKILLS),
        ("core/src/more.rs", 1, SKILLS),
    ];
    let wrong = differences(&places, &listed);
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
