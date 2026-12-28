//! Which types of the core can hold which, read from its sources, as `alike.rs` reads the
//! commands: so that `bypass.rs` finds each command whose arguments can hold a supervision,
//! however deep in them.
//!
//! A type goes by its name alone, and two of one name are read as one that holds what either
//! does. All that stands in a type counts as held by it, its generic parameters too. So a type
//! may be said to hold more than it does, never less: a name that is neither a type of the
//! core's nor one of [`PLAIN`] is an error, and so is a value that can hold anything.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::alike::{closing, code_only, is_word};

/// The types of others that hold nothing of their own but what stands between their `<…>`.
const PLAIN: &[&str] = &[
    "BTreeMap", "BTreeSet", "Box", "HashMap", "HashSet", "Option", "PathBuf", "String", "Vec",
];

/// The types of the core, each with the names of the types in it.
#[derive(Default)]
pub(super) struct Types(BTreeMap<String, BTreeSet<String>>);

impl Types {
    /// Every type in the core's sources.
    pub(super) fn of_core() -> Self {
        let mut types = Self::default();
        for source in sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/src")) {
            types.read(&source);
        }
        types
    }

    /// Adds every type `source` declares.
    fn read(&mut self, source: &str) {
        let code = without_attributes(&code_only(source));
        for (name, held) in declared(&code, "struct ").chain(declared(&code, "enum ")) {
            self.0.entry(name.to_owned()).or_default().extend(held);
        }
    }

    /// Whether a value of the type `written` can hold one of the type `wanted`, or be one.
    pub(super) fn can_hold(&self, written: &str, wanted: &str) -> Result<bool, String> {
        let mut held = BTreeSet::new();
        let mut unread = None;
        let mut next: Vec<&str> = type_names(written).collect();
        while let Some(name) = next.pop() {
            let named = held.insert(name).then(|| self.named(name));
            match named.transpose() {
                Ok(named) => next.extend(named.into_iter().flatten()),
                Err(why) => unread = Some(why),
            }
        }
        match unread {
            // Found, whatever else is in there.
            _ if held.contains(wanted) => Ok(true),
            Some(why) => Err(why),
            None => Ok(false),
        }
    }

    /// The names of the types in the type `name`.
    fn named(&self, name: &str) -> Result<Vec<&str>, String> {
        if name == "Value" {
            return Err("`Value` can hold anything".to_owned());
        }
        if PLAIN.contains(&name) {
            return Ok(Vec::new());
        }
        let held = self.0.get(name);
        let held = held.ok_or_else(|| format!("`{name}` is no type of the core's"))?;
        Ok(held.iter().map(String::as_str).collect())
    }
}

/// Every source in `folder` and in the folders in it.
fn sources(folder: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(folder).expect("the core's sources");
    let paths = entries.map(|entry| entry.expect("one of them").path());
    let read = |path: PathBuf| {
        if path.is_dir() {
            return sources(&path);
        }
        let source = path.extension().is_some_and(|ending| ending == "rs");
        let source = source.then(|| std::fs::read_to_string(&path).expect("reads"));
        source.into_iter().collect()
    };
    paths.flat_map(read).collect()
}

/// Each type `code` declares with `keyword`, `struct ` or `enum `, by its name, and the names of
/// the types in it.
fn declared<'a>(
    code: &'a str,
    keyword: &'static str,
) -> impl Iterator<Item = (&'a str, BTreeSet<String>)> {
    let places = code.match_indices(keyword);
    let own = places.filter(|(at, _)| !code[..*at].ends_with(is_word));
    own.map(move |(at, _)| {
        let declared = &code[at + keyword.len()..];
        let end = declared.find(|c: char| !is_word(c));
        let (name, rest) = declared.split_at(end.unwrap_or(declared.len()));
        (name, types_in(rest, keyword == "enum "))
    })
}

/// `code` without its attributes, `#[…]`.
fn without_attributes(code: &str) -> String {
    let mut kept = String::with_capacity(code.len());
    let mut rest = code;
    while let Some(at) = rest.find("#[") {
        kept.push_str(&rest[..at]);
        let attribute = &rest[at + 1..];
        let end = closing(attribute).expect("an attribute ends");
        rest = &attribute[end + 1..];
    }
    kept.push_str(rest);
    kept
}

/// The names of the types in `written`: each word that begins with a capital, but for one of a
/// single letter, a generic parameter.
fn type_names(written: &str) -> impl Iterator<Item = &str> {
    written
        .split(|c: char| !is_word(c))
        .filter(|word| word.len() > 1 && word.starts_with(|c: char| c.is_ascii_uppercase()))
}

/// The names of the types in a declaration, by what follows the name it declares: up to its `;`
/// or the end of its `{…}`. Of an `enum` the names of its variants are left out, which stand in
/// no bracket of their own.
fn types_in(rest: &str, variants: bool) -> BTreeSet<String> {
    let mut held = BTreeSet::new();
    let mut depth = 0;
    let mut start = 0;
    for (at, c) in rest.char_indices().filter(|(_, c)| !is_word(*c)) {
        if !(variants && depth == 1) {
            held.extend(type_names(&rest[start..at]).map(str::to_owned));
        }
        start = at + c.len_utf8();
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 && matches!(c, ';' | '}') {
            break;
        }
    }
    held
}

/// Types as the core declares them, in each shape the reading has to follow.
const WRITTEN: &str = r#"
/// How much an agent asks: a struct Told { not: Supervision }.
#[derive(Debug, Clone)]
#[serde(rename_all = "snake_case")]
pub enum Supervision {
    #[default]
    Ask,
    Bypass,
}

/// What a session runs with.
pub struct Running {
    /// Its model, never a `Supervision`.
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supervision: Option<crate::agent::Supervision>,
}

pub(crate) struct Wrapped(pub Vec<Running>);

pub struct Around<T> {
    inside: BTreeMap<String, Box<T>>,
    next: Option<Box<Around<T>>>,
}

pub enum Place {
    Running,
    Named(String),
    Started { task: i64, start: Wrapped },
}

pub enum Kind {
    Supervision,
    Place,
}

struct Unit;

struct Odd {
    of: Unheard,
    all: Value,
}
"#;

#[test]
fn what_a_type_can_hold_is_read_as_the_core_writes_it() {
    let mut types = Types::default();
    types.read(WRITTEN);
    let can = |written: &str| types.can_hold(written, "Supervision");
    for holding in [
        "Supervision",
        "Running",
        "Option<Vec<Wrapped>>",
        "Place",
        "Around<Running>",
        "BTreeMap<String,Place>",
    ] {
        assert_eq!(can(holding), Ok(true), "{holding}");
    }
    for free in ["i64", "Option<String>", "Kind", "Unit", "Around<PathBuf>"] {
        assert_eq!(can(free), Ok(false), "{free}");
    }
    assert_eq!(can("(Unheard, Running)"), Ok(true));
    let unread = Err("`Told` is no type of the core's".to_owned());
    assert_eq!(can("Option<Told>"), unread);
    assert_eq!(
        types.can_hold("Value", "Running"),
        Err("`Value` can hold anything".to_owned())
    );
    assert!(can("Odd").is_err());
}
