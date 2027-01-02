//! Reads the repository's own Rust sources, for the tests that hold a rule by them
//! (`asks_by_id.rs`, `bare_words.rs`).
//!
//! What a rule is about is a token that something is compared with, and each rule says which
//! tokens count ([`Rule`]). It is found
//!
//! - beside `==` or `!=`, or on either side of `.eq(…)` or `.ne(…)`, also inside `Some(…)` or a
//!   tuple there;
//! - in a pattern: an arm of a `match`, `if let`, `let … else`, `matches!`;
//! - in an array that is asked with `.contains(…)`.
//!
//! What is there for tests alone is left out: what stands under `#[test]` or `#[cfg(test)]`, and
//! the files that only such a `mod` names. Of a macro the compiler knows only the tokens, so
//! what it is given is read as the statements or the expressions it mostly is, and where it is
//! neither, token by token ([`Finder::within`]).
//!
//! What this does not see is for whoever reads the change:
//!
//! - a token that goes by way of a constant, a variable or a function the rule does not know;
//! - what `assert_eq!`, `assert_ne!` and their like compare;
//! - an array behind a reference, or asked with anything but `contains`;
//! - in a macro that is read token by token, `Some(…)` beside `==`, and `.eq(…)`.
//!
//! How each way of writing a comparison is found is tested in `asks_by_id.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use proc_macro2::{Spacing, Span, TokenStream, TokenTree};
use syn::parse::{ParseStream, Parser};
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{
    Attribute, BinOp, Block, Expr, ExprBinary, ExprMethodCall, ExprPath, ImplItem, Item, ItemMod,
    Lit, Macro, Meta, Pat, Signature, Stmt, Token,
};

/// What a rule looks for in the sources.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Rule {
    /// Whether a token counts that something is compared with.
    pub(crate) counts: fn(&TokenTree) -> bool,
    /// Whether a function is passed over with all it holds.
    pub(crate) passes_over: fn(&Signature) -> bool,
}

/// The lines of the places each file has.
pub(crate) type Places = BTreeMap<String, Vec<usize>>;

/// Where a token stands in a file: its line and its column.
type Place = (usize, usize);

/// Finds the places in one file, and the files that it names for tests alone.
pub(crate) struct Finder {
    rule: Rule,
    places: BTreeSet<Place>,
    /// The modules, each with those it is in, that are there for tests alone.
    for_tests: Vec<PathBuf>,
    /// The modules written out in the file that what is read now stands in.
    within: PathBuf,
}

impl Finder {
    /// What a file holds by `rule`, from its text.
    pub(crate) fn of(text: &str, rule: Rule) -> syn::Result<Self> {
        let file = syn::parse_file(text)?;
        let mut finder = Self {
            rule,
            places: BTreeSet::new(),
            for_tests: Vec::new(),
            within: PathBuf::new(),
        };
        finder.visit_file(&file);
        Ok(finder)
    }

    /// The line of each place.
    pub(crate) fn lines(&self) -> Vec<usize> {
        self.places.iter().map(|(line, _)| *line).collect()
    }

    fn found(&mut self, at: Span) {
        let start = at.start();
        self.places.insert((start.line, start.column));
    }

    /// A token that stands there by itself.
    fn named(&mut self, token: &TokenTree) {
        if (self.rule.counts)(token) {
            self.found(token.span());
        }
    }

    /// Every token that `side` of a comparison is made of: itself, borrowed or turned into a `String`,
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
        if let Lit::Str(text) = literal {
            self.named(&text.token().into());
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

    /// The tokens beside `==` and `!=`, and what is in brackets by itself.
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
            sides
                .into_iter()
                .flatten()
                .for_each(|token| self.named(token));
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
        match item {
            Item::Mod(module) if for_tests(&module.attrs) => self.leaves_out(module),
            Item::Fn(function) if (self.rule.passes_over)(&function.sig) => {}
            _ if for_tests(attributes(item)) => {}
            _ => visit::visit_item(self, item),
        }
    }

    fn visit_impl_item(&mut self, item: &'ast ImplItem) {
        let passed_over = matches!(item, ImplItem::Fn(one)
            if for_tests(&one.attrs) || (self.rule.passes_over)(&one.sig));
        if !passed_over {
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

/// The folder that every crate has its own in.
pub(crate) fn crates() -> &'static Path {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    here.parent().expect("is in the folder of the crates")
}

/// Every crate there is, by its folder.
pub(crate) fn every_crate() -> Vec<PathBuf> {
    let folders = std::fs::read_dir(crates()).expect("the crates are there");
    folders
        .map(|folder| folder.expect("reads").path())
        .filter(|folder| folder.join("src").is_dir())
        .collect()
}

/// The places by `rule` in every file of the crates `named` below `crates` that is not there for
/// tests alone, and how many files that is.
pub(crate) fn places_in(crates: &Path, named: &[impl AsRef<Path>], rule: Rule) -> (Places, usize) {
    let mut read = Vec::new();
    let mut for_tests = Vec::new();
    for name in named {
        for file in rust_files(&crates.join(name).join("src")) {
            let text = std::fs::read_to_string(&file).expect("reads");
            let found = Finder::of(&text, rule)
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

/// What is wrong with `places` by what is `listed`, a file to a line. `does` is what a file with
/// some does, as the line says it.
pub(crate) fn differences(
    places: &Places,
    listed: &[(&str, usize, &str)],
    does: &str,
) -> Vec<String> {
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
                "crates/{file} {does} in {found} places, and {allowed} are listed. They are in \
                 lines {at}."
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
