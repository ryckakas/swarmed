//! Every command served is the app's command of its name. Both are read from their sources, as
//! `listed.rs` reads `tauri.ts`, and must agree on three things: the arguments the command
//! takes, by name and type, the methods of the core it calls and how it runs. A command changed
//! in `crates/app/src/commands.rs` fails here until `table.rs` changes with it, and the other
//! way round. Without this, a new argument the window sends would be dropped without a word, as
//! serde passes over fields it does not know.
//!
//! The app also registers in `generate_handler!` exactly the commands it defines and the window
//! invokes. With `listed.rs`, a command added to the app fails until it is classified.
//!
//! The app's commands and the server's argument structs are read in the shapes rustfmt gives
//! them. The table's entries are `#[rustfmt::skip]` and kept to one line each by hand: an entry
//! over several lines fails. Comments and what is inside quotes are left out before calls are
//! read, a raw string being read as a plain one. Of a chain such as `core.store().sessions()`,
//! only the first method is read. A `core` handed on rather than called fails, as what it is
//! handed to is not followed, but for the table's closures and its functions named after their
//! commands. What cannot be read fails the test with the command's name: nothing is passed by.
//!
//! A call by way of `core.from_device()` is one of the method after it: what a paired device may
//! ask less of is still the app's command. Which commands have to go that way, `bypass.rs` holds,
//! with the reading here.
//!
//! The commands of [`APART`] ask the core for something else on each side, as they have to. They
//! are held to that instead.

use std::collections::{BTreeMap, BTreeSet};
use std::iter::Peekable;
use std::str::Chars;

use super::listed::{TAURI_TS, invoked};
use crate::table::{Command, Run, SERVED, SHELL};

/// The app's commands.
const COMMANDS_RS: &str = include_str!("../../../app/src/commands.rs");

/// The app's `main.rs`, which registers its commands in `generate_handler!`.
const MAIN_RS: &str = include_str!("../../../app/src/main.rs");

/// The server's commands.
pub(super) const TABLE_RS: &str = include_str!("../table.rs");

/// The types of the parameters Tauri hands a command itself, by name: the window sends none of
/// them. A parameter of any other type is an argument, so a new kind Tauri hands over shows up
/// as an argument the server does not take, until it is named here. A type goes by the last
/// segment of its path, so a type of our own named `State` or `Window` would be taken for
/// Tauri's: loudly, as an argument the server's side alone has.
const INJECTED: &[&str] = &["CoreState", "State", "AppHandle", "WebviewWindow", "Window"];

/// The commands that the app answers otherwise than the server, each with the one method of the core
/// that the app calls and the one that the server does. The window's answer must not be had from
/// elsewhere, so neither side may call the other's. The UI calls both by the same arguments, and
/// what they are is each side's own: a page finds out something else in the window than elsewhere.
const APART: &[(&str, &str, &str)] = &[("view_rule", "view_rule_in_window", "view_rule_elsewhere")];

/// The attribute every argument struct of the server's has, as Tauri takes arguments in
/// camelCase.
const CAMEL_CASE: &str = "#[serde(rename_all = \"camelCase\")]";

/// How a command runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Way {
    /// A plain `#[tauri::command]`: in order, on the thread with no runtime.
    Ordered,
    /// A `#[tauri::command(async)]`: on a blocking thread.
    Blocking,
    /// An `async fn`: on the runtime.
    Awaited,
}

impl Way {
    /// How it is said in a disagreement.
    const fn said(self) -> &'static str {
        match self {
            Self::Ordered => "in order",
            Self::Blocking => "on a blocking thread",
            Self::Awaited => "on the runtime",
        }
    }
}

/// How the server runs `command`.
fn served_way(command: &Command) -> Way {
    match command.run() {
        Run::Ordered(_) | Run::Shown(..) => Way::Ordered,
        Run::Blocking(_) | Run::Screens(_) => Way::Blocking,
        Run::Awaited(_) => Way::Awaited,
    }
}

/// A method of the core that is called.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Call {
    pub(super) method: String,
    /// Whether it is called by way of `core.from_device()`.
    pub(super) from_device: bool,
}

/// A command as one side writes it.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Shape {
    way: Way,
    /// Its arguments: each one's name, in `snake_case`, and its type, without whitespace.
    pub(super) arguments: BTreeMap<String, String>,
    /// The methods of the core it calls.
    pub(super) calls: BTreeSet<Call>,
}

impl Shape {
    /// The names of the methods it calls, whichever way.
    fn methods(&self) -> BTreeSet<String> {
        self.calls.iter().map(|call| call.method.clone()).collect()
    }
}

/// A function at the top of a file, from its `fn` line to the line `}`.
struct Function {
    /// What is between the parentheses after its name.
    parameters: String,
    /// What follows them.
    body: String,
}

/// A command of the app's, as `commands.rs` writes it.
struct AppCommand<'a> {
    /// Its `#[tauri::command…]` line.
    attribute: &'a str,
    /// Whether it is an `async fn`.
    awaited: bool,
    function: Function,
}

impl AppCommand<'_> {
    /// The command as the app writes it.
    fn shape(&self) -> Result<Shape, String> {
        let way = match (self.attribute, self.awaited) {
            ("#[tauri::command]" | "#[tauri::command(async)]", true) => Way::Awaited,
            ("#[tauri::command]", false) => Way::Ordered,
            ("#[tauri::command(async)]", false) => Way::Blocking,
            (attribute, _) => return Err(format!("`{attribute}` is not understood")),
        };
        Ok(Shape {
            way,
            arguments: app_arguments(&self.function.parameters)?,
            calls: core_calls(&self.function.body, |_, _| false)?,
        })
    }
}

/// A struct of the server's, as `table.rs` writes it.
struct Written<'a> {
    /// Its generic parameters: `T` of `struct Input<T>`.
    generics: Vec<&'a str>,
    /// The lines of its fields.
    fields: Vec<&'a str>,
}

/// Whether `c` may be part of a name.
pub(super) const fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// `written` without its whitespace, as types are compared.
fn bare(written: &str) -> String {
    written.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Whether `line` begins an item at the top of a file, as no line inside a function does.
fn starts_item(line: &str) -> bool {
    ["#[", "///", "pub(", "fn ", "async fn ", "struct "]
        .iter()
        .any(|start| line.starts_with(start))
}

/// The name of the function `line` declares at the top of a file, `pub(crate)` or not, and
/// whether it is an `async fn`.
fn declared(line: &str) -> Option<(&str, bool)> {
    let line = line.strip_prefix("pub(crate) ").unwrap_or(line);
    let (line, awaited) = line
        .strip_prefix("async ")
        .map_or((line, false), |line| (line, true));
    let named = line.strip_prefix("fn ")?;
    Some((&named[..named.find(['(', '<'])?], awaited))
}

/// Where the bracket is that closes the one that `text` starts with, those of every sort inside
/// it closed too.
pub(super) fn closing(text: &str) -> Option<usize> {
    let mut depth = 0;
    for (at, c) in text.char_indices() {
        depth += match c {
            '(' | '[' | '{' => 1,
            ')' | ']' | '}' => -1,
            _ => 0,
        };
        if depth == 0 {
            return Some(at);
        }
    }
    None
}

/// Where the function that the first of `lines` declares ends: at the line `}`, or at once if
/// the line that declares it ends with `{}`.
fn function_end(lines: &[&str]) -> Result<usize, String> {
    if lines[0].trim_end().ends_with("{}") {
        return Ok(0);
    }
    let end = 1 + lines[1..]
        .iter()
        .position(|line| *line == "}")
        .ok_or("no line `}` ends it")?;
    if lines[1..end].iter().any(|line| starts_item(line)) {
        return Err("it runs into the next item before a line `}`".to_owned());
    }
    Ok(end)
}

/// The function `name` that the first of `lines` declares.
fn read_function(lines: &[&str], name: &str) -> Result<Function, String> {
    let text = lines[..=function_end(lines)?].join("\n");
    let named = text
        .find(&format!("fn {name}"))
        .ok_or("no `fn` of its name")?
        + "fn ".len()
        + name.len();
    let open = named + text[named..].find('(').ok_or("no `(` after its name")?;
    let close = open + closing(&text[open..]).ok_or("no `)` closes its parameters")?;
    Ok(Function {
        parameters: text[open + 1..close].to_owned(),
        body: text[close + 1..].to_owned(),
    })
}

/// `list` split at each comma outside `<…>` and `(…)`, each part trimmed, empty ones left out.
fn split_top(list: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0;
    let mut start = 0;
    for (at, c) in list.char_indices() {
        match c {
            '<' | '(' => depth += 1,
            '>' | ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&list[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&list[start..]);
    parts
        .into_iter()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect()
}

/// The name of the type `written`, without its path or generics: `State` for
/// `tauri::State<'_, Updates>`.
fn type_name(written: &str) -> &str {
    let written = written.trim();
    let bare = written.find('<').map_or(written, |at| &written[..at]);
    bare.rsplit_once("::").map_or(bare, |(_, name)| name).trim()
}

/// The types between the outer `<…>` of `written`: `MouseInput` of `Input<MouseInput>`, and
/// none of `OfSession`.
fn generic_args(written: &str) -> Vec<&str> {
    let Some((_, inside)) = written.split_once('<') else {
        return Vec::new();
    };
    split_top(inside.strip_suffix('>').unwrap_or(inside))
}

/// `typed` with each of the `given` generic parameters, where it is a name of its own, in place
/// of the type given it: `MouseInput` for `T`.
fn substituted(typed: &str, given: &[(&str, &str)]) -> String {
    let mut substituted = String::with_capacity(typed.len());
    for part in typed.split_inclusive(|c: char| !is_word(c)) {
        let word = part.trim_end_matches(|c: char| !is_word(c));
        let found = given.iter().find(|(parameter, _)| *parameter == word);
        substituted.push_str(found.map_or(word, |(_, given)| given));
        substituted.push_str(&part[word.len()..]);
    }
    substituted
}

/// The arguments the window sends a command with these `parameters`, by name and type: each
/// parameter but those of the types Tauri hands over itself.
fn app_arguments(parameters: &str) -> Result<BTreeMap<String, String>, String> {
    let mut arguments = BTreeMap::new();
    for parameter in split_top(parameters) {
        let (named, typed) = parameter
            .split_once(':')
            .ok_or_else(|| format!("no type on the parameter `{parameter}`"))?;
        if !INJECTED.contains(&type_name(typed)) {
            let named = named.trim();
            let named = named.strip_prefix("mut ").unwrap_or(named);
            arguments.insert(named.to_owned(), bare(typed));
        }
    }
    Ok(arguments)
}

/// Moves `chars` past the end of the line they are on, a comment's.
fn past_line(chars: &mut Peekable<Chars<'_>>) {
    while chars.next_if(|&next| next != '\n').is_some() {}
}

/// Moves `chars` past the quote they are inside of, escapes and all.
fn past_quote(chars: &mut Peekable<Chars<'_>>) {
    while let Some(c) = chars.next() {
        match c {
            '"' => return,
            '\\' => {
                chars.next();
            }
            _ => {}
        }
    }
}

/// `code` without its comments, from `//` to the end of the line, and with nothing left between
/// its quotes, so that neither is read as a call. A `'"'` is no quote; a raw string is read as a
/// plain one.
pub(super) fn code_only(code: &str) -> String {
    let mut kept = String::with_capacity(code.len());
    let mut chars = code.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '/' if chars.peek() == Some(&'/') => past_line(&mut chars),
            '"' => {
                kept.push_str("\"\"");
                past_quote(&mut chars);
            }
            '\'' if chars.peek() == Some(&'"') => {
                kept.push('\'');
                chars.next();
            }
            _ => kept.push(c),
        }
    }
    kept
}

/// The method called by what follows `core`: an optional `.inner()`, an optional
/// `.from_device()`, then `.method(`, with room for line breaks before each dot, as rustfmt
/// leaves them.
fn method_called(after: &str) -> Option<Call> {
    let after = after.trim_start();
    let after = after
        .strip_prefix(".inner()")
        .map_or(after, str::trim_start);
    let past = after.strip_prefix(".from_device()").map(str::trim_start);
    let after = past.unwrap_or(after).strip_prefix('.')?;
    let (method, rest) = after.split_at(after.find(|c: char| !is_word(c))?);
    (!method.is_empty() && rest.starts_with('(')).then(|| Call {
        method: method.to_owned(),
        from_device: past.is_some(),
    })
}

/// Whether the `core` between `before` and `after` is a name of its own: not the end or start
/// of a longer one, as in `swarmed_core`, nor part of a path.
fn stands_alone(before: &str, after: &str) -> bool {
    let joined = before.ends_with(is_word) || after.starts_with(is_word);
    !joined && !before.ends_with("::") && !after.starts_with("::")
}

/// The methods of the core that `code` calls, its comments and quotes left out. A `core` that
/// calls none is handed on, which is not followed: it fails, unless `passed` allows it by the
/// code before and after it.
fn core_calls(code: &str, passed: impl Fn(&str, &str) -> bool) -> Result<BTreeSet<Call>, String> {
    let code = code_only(code);
    let mut calls = BTreeSet::new();
    for (at, _) in code.match_indices("core") {
        let (before, after) = (&code[..at], &code[at + "core".len()..]);
        if !stands_alone(before, after) {
            continue;
        }
        match method_called(after) {
            Some(call) => {
                calls.insert(call);
            }
            None if passed(before, after) => {}
            None => return Err("`core` is handed on, which is not followed".to_owned()),
        }
    }
    Ok(calls)
}

/// Whether a `core` that calls nothing on the entry of the command `name`, between `before`
/// and `after`, is one the entry may hand on: a closure's parameter, as in `|core, a|`, or the
/// first argument of the function named after the command, as in `task_new(core, hooks, …)`.
fn passed_on(name: &str, before: &str, after: &str) -> bool {
    let parameter = before.ends_with('|') && after.starts_with(',');
    let call = before
        .strip_suffix(&format!("{name}("))
        .is_some_and(|rest| !rest.ends_with(is_word));
    parameter || call
}

/// The app's command whose attribute is line `at` of `lines`: its name, and the command.
fn app_command<'a>(lines: &[&'a str], at: usize) -> Result<(&'a str, AppCommand<'a>), String> {
    let attribute = lines[at];
    let rest = &lines[at + 1..];
    let next = rest
        .iter()
        .position(|line| declared(line).is_some() || line.starts_with("#[tauri::command"));
    let Some((found, (name, awaited))) =
        next.and_then(|found| Some((found, declared(rest[found])?)))
    else {
        return Err(format!(
            "line {}: `{attribute}` with no `fn` after it",
            at + 1
        ));
    };
    let function =
        read_function(&rest[found..], name).map_err(|error| format!("`{name}`: {error}"))?;
    let command = AppCommand {
        attribute,
        awaited,
        function,
    };
    Ok((name, command))
}

/// Every command `source` defines, by name: each function after a `#[tauri::command…]` line,
/// past the attributes and docs in between.
fn app_commands(source: &str) -> Result<BTreeMap<&str, AppCommand<'_>>, String> {
    let lines: Vec<&str> = source.lines().collect();
    let mut commands = BTreeMap::new();
    let attributes = lines.iter().enumerate();
    for (at, _) in attributes.filter(|(_, line)| line.starts_with("#[tauri::command")) {
        let (name, command) = app_command(&lines, at)?;
        if commands.insert(name, command).is_some() {
            return Err(format!("`{name}`: defined twice"));
        }
    }
    Ok(commands)
}

/// Every command `main` registers: each `commands::name` in its `generate_handler![…]`.
fn registered(main: &str) -> Result<BTreeSet<String>, String> {
    let (_, list) = main
        .split_once("generate_handler![")
        .ok_or("no `generate_handler![` in main.rs")?;
    let (list, _) = list
        .split_once(']')
        .ok_or("no `]` ends `generate_handler![`")?;
    list.split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            let name = entry.strip_prefix("commands::");
            name.map(str::to_owned)
                .ok_or_else(|| format!("`{entry}` in `generate_handler!` is not `commands::…`"))
        })
        .collect()
}

/// The line of `table` that serves the command `name`, which holds the whole of its entry.
fn entry<'a>(table: &'a str, name: &str) -> Result<&'a str, String> {
    let start = format!("Command {{ name: \"{name}\", run: Run::");
    let line = table
        .lines()
        .find(|line| line.trim_start().starts_with(&start))
        .ok_or("no entry in table.rs")?;
    if line.trim_end().ends_with("},") {
        Ok(line)
    } else {
        Err("its entry is not on one line".to_owned())
    }
}

/// The type an entry takes its arguments as: `T` of its `|a: T|` or `|_: T|`.
fn taken_type(entry: &str) -> Option<&str> {
    let at = ["|a: ", "|_: "]
        .iter()
        .filter_map(|open| entry.find(open))
        .min()?;
    let taken = &entry[at + "|a: ".len()..];
    Some(taken[..taken.find('|')?].trim())
}

/// The type of the last of `parameters`.
fn last_type(parameters: &str) -> Option<&str> {
    let (_, typed) = split_top(parameters).pop()?.split_once(':')?;
    Some(typed.trim())
}

/// The function of `table` named `name`, if there is one: written at the top of the file, as
/// `task_new` and `task_start` are.
fn table_function(table: &str, name: &str) -> Result<Option<Function>, String> {
    let lines: Vec<&str> = table.lines().collect();
    let at = lines
        .iter()
        .position(|line| declared(line).is_some_and(|(named, _)| named == name));
    at.map(|at| read_function(&lines[at..], name)).transpose()
}

/// `struct name` in `table`: from `struct name {`, or `struct name<…> {`, to the line `}`, with
/// no fields for `struct name {}`. Among the attributes above it, one renames its fields to
/// camelCase.
fn written_struct<'a>(table: &'a str, name: &str) -> Result<Written<'a>, String> {
    let lines: Vec<&str> = table.lines().collect();
    let opens = |line: &&str| {
        let named = line
            .strip_prefix("struct ")
            .and_then(|rest| rest.strip_prefix(name));
        named.is_some_and(|rest| rest.starts_with(" {") || rest.starts_with('<'))
    };
    let open = lines
        .iter()
        .position(opens)
        .ok_or_else(|| format!("no `struct {name}` in table.rs"))?;
    let mut above = lines[..open]
        .iter()
        .rev()
        .take_while(|line| line.starts_with("#[") || line.starts_with("///"));
    if !above.any(|line| *line == CAMEL_CASE) {
        let why = "as Tauri takes arguments";
        return Err(format!(
            "`struct {name}` is not renamed to camelCase, {why}"
        ));
    }
    let head = lines[open]["struct ".len()..].trim_end_matches(['{', '}', ' ']);
    let generics = generic_args(head);
    if lines[open].ends_with("{}") {
        let fields = Vec::new();
        return Ok(Written { generics, fields });
    }
    let fields = &lines[open + 1..];
    let end = fields
        .iter()
        .position(|line| *line == "}")
        .ok_or_else(|| format!("no line `}}` ends `struct {name}`"))?;
    let fields = fields[..end].to_vec();
    Ok(Written { generics, fields })
}

/// Each of the `lines` of the fields of `struct name`: its name, its type and whether it is
/// under `#[serde(flatten)]`.
fn field_lines<'a>(lines: &[&'a str], name: &str) -> Result<Vec<(&'a str, &'a str, bool)>, String> {
    let mut written = Vec::new();
    let mut flatten = false;
    for line in lines.iter().map(|line| line.trim()) {
        if line == "#[serde(flatten)]" {
            flatten = true;
            continue;
        }
        if line.starts_with("#[") {
            return Err(format!("`{line}` in `struct {name}` is not understood"));
        }
        if line.starts_with("//") {
            continue;
        }
        let (field, typed) = line
            .trim_end_matches(',')
            .split_once(':')
            .ok_or_else(|| format!("`{line}` in `struct {name}` is not a field"))?;
        written.push((field.trim(), typed, std::mem::take(&mut flatten)));
    }
    Ok(written)
}

/// The fields of the struct that `written` names in `table`, as `OfSession` or
/// `Input<MouseInput>`, by name and type: its generic parameters given the types `written`
/// names, and the fields of a `#[serde(flatten)]` field's own type in its place.
fn fields(table: &str, written: &str) -> Result<BTreeMap<String, String>, String> {
    let name = type_name(written);
    let found = written_struct(table, name)?;
    let given = generic_args(written);
    if given.len() != found.generics.len() {
        return Err(format!(
            "`{written}` does not give `struct {name}` its types"
        ));
    }
    let given: Vec<(&str, &str)> = found.generics.iter().copied().zip(given).collect();
    let mut named = BTreeMap::new();
    for (field, typed, flatten) in field_lines(&found.fields, name)? {
        let typed = substituted(&bare(typed), &given);
        if flatten {
            named.extend(fields(table, &typed)?);
        } else {
            named.insert(field.to_owned(), typed);
        }
    }
    Ok(named)
}

/// The command `name` as `table` writes it, run the way `way` says: the fields of what its
/// entry takes, and the methods of the core called by the entry and by the function of `table`
/// named after it, if there is one.
pub(super) fn served_shape(table: &str, name: &str, way: Way) -> Result<Shape, String> {
    let line = entry(table, name)?;
    let function = table_function(table, name)?;
    let taken = match (taken_type(line), &function) {
        (Some(taken), _) => taken,
        (None, Some(function)) => {
            last_type(&function.parameters).ok_or("no argument type on its function")?
        }
        (None, None) => return Err("no argument type on its entry, nor a function".to_owned()),
    };
    let mut calls = core_calls(line, |before, after| passed_on(name, before, after))?;
    if let Some(function) = &function {
        calls.extend(core_calls(&function.body, |_, _| false)?);
    }
    Ok(Shape {
        way,
        arguments: fields(table, &bare(taken))?,
        calls,
    })
}

/// What only the app has of two sets, and what only the server has.
fn apart(app: &BTreeSet<String>, served: &BTreeSet<String>) -> String {
    let only = |one: &BTreeSet<String>, other| one.difference(other).cloned().collect::<Vec<_>>();
    format!(
        "the app's alone {:?}, the server's alone {:?}",
        only(app, served),
        only(served, app)
    )
}

/// How the names of the `served` arguments differ from the `app`'s, in words.
fn other_names(
    app: &BTreeMap<String, String>,
    served: &BTreeMap<String, String>,
) -> Option<String> {
    let names = |arguments: &BTreeMap<String, String>| arguments.keys().cloned().collect();
    (!app.keys().eq(served.keys())).then(|| {
        let said = apart(&names(app), &names(served));
        format!("takes other arguments: {said}")
    })
}

/// How the `served` arguments differ from the `app`'s, each in words: by name, then by the type
/// of each argument both have.
fn argument_differences(
    app: &BTreeMap<String, String>,
    served: &BTreeMap<String, String>,
) -> Vec<String> {
    let mut found = Vec::from_iter(other_names(app, served));
    for (name, typed) in app {
        if let Some(other) = served.get(name).filter(|other| *other != typed) {
            found.push(format!(
                "`{name}` is `{typed}` in the app, `{other}` on the server"
            ));
        }
    }
    found
}

/// Every command served, `remote_shell` or not, with how the server runs it.
pub(super) fn every_served() -> Vec<(&'static str, Way)> {
    SERVED
        .iter()
        .chain(SHELL)
        .map(|command| (command.name, served_way(command)))
        .collect()
}

/// How `app` and `served` are not what a command of [`APART`] has to be, where the app calls the
/// core's `in_app` and the server its `on_server`.
fn not_apart(app: &Shape, served: &Shape, in_app: &str, on_server: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (side, shape, method) in [("app", app, in_app), ("server", served, on_server)] {
        let calls = shape.methods();
        if !calls.iter().eq([method]) {
            found.push(format!("the {side} calls {calls:?}, not `{method}` alone"));
        }
    }
    found.extend(other_names(&app.arguments, &served.arguments));
    found
}

/// How the command `name` differs between the `app` and what is `served`, each in words.
fn differences(name: &str, app: &Shape, served: &Shape) -> Vec<String> {
    let mut found = Vec::new();
    if app.way != served.way {
        let (app, served) = (app.way.said(), served.way.said());
        found.push(format!("runs {app} in the app, {served} on the server"));
    }
    if let Some((_, in_app, on_server)) = APART.iter().find(|(apart, ..)| *apart == name) {
        found.extend(not_apart(app, served, in_app, on_server));
        return found;
    }
    found.extend(argument_differences(&app.arguments, &served.arguments));
    let (called, by_server) = (app.methods(), served.methods());
    if called != by_server {
        found.push(format!(
            "calls the core otherwise: {}",
            apart(&called, &by_server)
        ));
    }
    found
}

/// How the served command `name`, run the way `way` says, differs from the app's of its name,
/// or what of either could not be read, each said with the command's name.
fn compared(
    commands: &BTreeMap<&str, AppCommand<'_>>,
    table: &str,
    name: &str,
    way: Way,
) -> Vec<String> {
    let app = commands
        .get(name)
        .ok_or_else(|| "no `#[tauri::command]` of its name in commands.rs".to_owned())
        .and_then(AppCommand::shape);
    let found = match (app, served_shape(table, name, way)) {
        (Ok(app), Ok(served)) => differences(name, &app, &served),
        (app, served) => app.err().into_iter().chain(served.err()).collect(),
    };
    found
        .into_iter()
        .map(|found| format!("`{name}`: {found}"))
        .collect()
}

/// How each of the `served` commands, named with how the server runs it, differs from the app's
/// of its name, as `app` (`commands.rs`) and `table` (`table.rs`) write them.
fn disagreements(app: &str, table: &str, served: &[(&str, Way)]) -> Vec<String> {
    match app_commands(app) {
        Ok(commands) => served
            .iter()
            .flat_map(|&(name, way)| compared(&commands, table, name, way))
            .collect(),
        Err(error) => vec![error],
    }
}

/// Each name one of two sets holds and the other does not, said with what each set is.
fn unlike(one: (&str, &BTreeSet<String>), other: (&str, &BTreeSet<String>)) -> Vec<String> {
    [(one, other), (other, one)]
        .into_iter()
        .flat_map(|((said, names), (not, others))| {
            let alone = names.difference(others);
            alone.map(move |name| format!("`{name}`: {said}, not {not}"))
        })
        .collect()
}

#[test]
fn the_app_registers_what_it_defines_and_the_window_invokes() {
    let registered = registered(MAIN_RS).expect("main.rs read");
    let defined: BTreeSet<String> = app_commands(COMMANDS_RS)
        .expect("commands.rs read")
        .into_keys()
        .map(str::to_owned)
        .collect();
    let invoked = invoked(TAURI_TS);
    assert!(registered.len() > 200, "{} registered", registered.len());

    let handler = ("registered in `generate_handler!`", &registered);
    let mut found = unlike(handler, ("a `#[tauri::command]` of commands.rs", &defined));
    found.extend(unlike(handler, ("invoked by tauri.ts", &invoked)));
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn every_served_command_is_the_apps_of_its_name() {
    let found = disagreements(COMMANDS_RS, TABLE_RS, &every_served());
    assert!(
        found.is_empty(),
        "served otherwise than the app's command of its name:\n{}",
        found.join("\n")
    );
}

/// A shape as a test expects it: each of its `calls` written `from_device().x` if it is by way
/// of that.
fn expected(way: Way, arguments: &[(&str, &str)], calls: &[&str]) -> Shape {
    let arguments = arguments
        .iter()
        .map(|&(name, typed)| (name.to_owned(), typed.to_owned()));
    let calls = calls.iter().map(|call| {
        let past = call.strip_prefix("from_device().");
        Call {
            method: past.unwrap_or(call).to_owned(),
            from_device: past.is_some(),
        }
    });
    Shape {
        way,
        arguments: arguments.collect(),
        calls: calls.collect(),
    }
}

/// Commands as `commands.rs` writes them, in each shape the reading has to follow.
const APP_WRITTEN: &str = r#"
#[tauri::command]
/// Answers a question, by what each part was answered.
#[allow(
    clippy::too_many_arguments,
    reason = "as the window sends them"
)]
pub(crate) fn session_answer(
    core: CoreState<'_>,
    id: i64,
    answers: BTreeMap<String, String>,
) -> Command<()> {
    Ok(core.session_answer(id, answers)?)
}

#[tauri::command]
pub(crate) fn device_hide(core: CoreState<'_>, task_id: i64) {}

#[tauri::command]
pub(crate) async fn task_start<R: Runtime>(
    app: AppHandle<R>,
    core: CoreState<'_>,
    mut project: String,
    windows: State<'_, SessionWindows>,
) -> Command<TaskStarted> {
    let sink = hook_sink(&app, &project);
    let starting = core.inner().task_start(
        &project,
        &sink,
    );
    Ok(core
        .task_named(&project)
        .await?)
}

#[tauri::command(async)]
pub(crate) fn overview(core: CoreState<'_>, window: WebviewWindow<R>) -> Vec<Project> {
    // Sorted as core.sorted( would, and as the core does.
    let said = "the core.said(, \" and core";
    let quote = '"';
    swarmed_core::sorted(score.overview(), core.overview())
}
"#;

#[test]
fn the_apps_commands_are_read_as_commands_rs_writes_them() {
    let commands = app_commands(APP_WRITTEN).expect("read");
    let names: Vec<&str> = commands.keys().copied().collect();
    assert_eq!(
        names,
        ["device_hide", "overview", "session_answer", "task_start"]
    );
    let shape = |name: &str| commands.get(name).expect(name).shape().expect(name);

    let answers = ("answers", "BTreeMap<String,String>");
    let answer = expected(Way::Ordered, &[answers, ("id", "i64")], &["session_answer"]);
    assert_eq!(shape("session_answer"), answer);
    let hide = expected(Way::Ordered, &[("task_id", "i64")], &[]);
    assert_eq!(shape("device_hide"), hide);
    let calls = ["task_named", "task_start"];
    let start = expected(Way::Awaited, &[("project", "String")], &calls);
    assert_eq!(shape("task_start"), start);
    assert_eq!(
        shape("overview"),
        expected(Way::Blocking, &[], &["overview"])
    );
}

/// Commands as `table.rs` writes them, in each shape the reading has to follow.
const TABLE_WRITTEN: &str = r#"
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Nothing {}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Message {
    id: i64,
    text: String,
    files: Option<Vec< PathBuf >>,
}

/// A queued message changed.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct QueueEdit {
    message: u64,
    #[serde(flatten)]
    edited: Message,
}

/// What the pointer did.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Input<T> {
    task_id: i64,
    input: T,
    held: Option<T>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewTask {
    project: String,
    name: String,
}

/// Makes a task.
async fn task_new(core: Arc<Core>, hooks: Hooks, asked: NewTask) -> Answer {
    let sink = hook_sink(hooks, asked.project.clone());
    given(core.task_new(&asked.project, &asked.name, &sink).await)
}

/// Starts one.
async fn task_start(core: Arc<Core>, hooks: Hooks, asked: NewTask) -> Answer {
    core.settled().await;
    let starting =
        core.from_device()
            .task_start(&asked.project, &asked.name);
    given(starting.await)
}

pub(crate) static SERVED: &[Command] = &[
    Command { name: "roles", run: Run::Ordered(|_, a| answer(a, |_: Nothing| Ok(ROLES.to_vec()))) },
    Command { name: "session_queue_edit", run: Run::Ordered(|core, a| answer(a, |a: QueueEdit| core.session_queue_edit_message(a.edited.id))) },
    Command { name: "browser_mouse", run: Run::Ordered(|core, a| answer(a, |a: Input<MouseInput>| core.browser_mouse(a.task_id, &a.input))) },
    Command { name: "task_new", run: Run::Awaited(|core, hooks, a| Box::pin(async move { task_new(core, hooks, taken(a)?).await })) },
    Command { name: "task_start", run: Run::Awaited(|core, hooks, a| Box::pin(async move { task_start(core, hooks, taken(a)?).await })) },
    Command { name: "session_open", run: Run::Ordered(|core, a| answer(a, |a: Nothing| core.from_device().session_open(&a))) },
];
"#;

#[test]
fn the_servers_commands_are_read_as_table_rs_writes_them() {
    let shape = |name: &str, way| served_shape(TABLE_WRITTEN, name, way).expect(name);

    assert_eq!(
        shape("roles", Way::Ordered),
        expected(Way::Ordered, &[], &[])
    );
    let message = [
        ("files", "Option<Vec<PathBuf>>"),
        ("id", "i64"),
        ("message", "u64"),
        ("text", "String"),
    ];
    let edit = expected(Way::Ordered, &message, &["session_queue_edit_message"]);
    assert_eq!(shape("session_queue_edit", Way::Ordered), edit);
    let input = [
        ("held", "Option<MouseInput>"),
        ("input", "MouseInput"),
        ("task_id", "i64"),
    ];
    let mouse = expected(Way::Ordered, &input, &["browser_mouse"]);
    assert_eq!(shape("browser_mouse", Way::Ordered), mouse);
    let task = [("name", "String"), ("project", "String")];
    let new = expected(Way::Awaited, &task, &["task_new"]);
    assert_eq!(shape("task_new", Way::Awaited), new);
    let calls = ["settled", "from_device().task_start"];
    let start = expected(Way::Awaited, &task, &calls);
    assert_eq!(shape("task_start", Way::Awaited), start);
    let open = expected(Way::Ordered, &[], &["from_device().session_open"]);
    assert_eq!(shape("session_open", Way::Ordered), open);
}

#[test]
fn a_call_from_a_device_is_the_apps_call_of_that_name() {
    let same = TABLE_UNLIKE.replace("core.status_of", "core.from_device().status_line");
    let found = on_status_line(APP_UNLIKE, &same);
    assert!(
        !found.iter().any(|said| said.contains("calls the core")),
        "{found:?}"
    );
    let other = TABLE_UNLIKE.replace("core.status_of", "core.from_device().status_of");
    let found = on_status_line(APP_UNLIKE, &other);
    assert_eq!(found, on_status_line(APP_UNLIKE, TABLE_UNLIKE));
}

#[test]
fn the_registered_are_read_as_main_rs_writes_them() {
    let main = "
        builder.invoke_handler(tauri::generate_handler![
            commands::agents, commands::task_new,
            commands::session_send,
        ])
    ";
    let names: Vec<String> = registered(main).expect("read").into_iter().collect();
    assert_eq!(names, ["agents", "session_send", "task_new"]);
}

/// A command of the app's unlike the server's of its name in every way.
const APP_UNLIKE: &str = "
#[tauri::command(async)]
pub(crate) fn status_line(core: CoreState<'_>, id: i64, foo: Option<String>) -> Command<()> {
    Ok(core.status_line(id)?)
}
";

/// The server's command unlike the app's of its name.
const TABLE_UNLIKE: &str = r#"
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct OfSession {
    id: u64,
}

    Command { name: "status_line", run: Run::Awaited(|core, _, a| awaited(a, move |a: OfSession| async move { core.status_of(a.id).await })) },
"#;

/// The disagreements of `app` and `table` on `status_line`, run on the runtime on the server.
fn on_status_line(app: &str, table: &str) -> Vec<String> {
    disagreements(app, table, &[("status_line", Way::Awaited)])
}

#[test]
fn every_disagreement_is_said_with_the_commands_name() {
    assert_eq!(
        on_status_line(APP_UNLIKE, TABLE_UNLIKE),
        [
            "`status_line`: runs on a blocking thread in the app, on the runtime on the server",
            r#"`status_line`: takes other arguments: the app's alone ["foo"], the server's alone []"#,
            "`status_line`: `id` is `i64` in the app, `u64` on the server",
            r#"`status_line`: calls the core otherwise: the app's alone ["status_line"], the server's alone ["status_of"]"#,
        ]
    );
}

/// The app's side of a command of [`APART`].
const APP_APART: &str = r"
#[tauri::command]
pub(crate) fn view_rule(core: CoreState<'_>, found: Value) -> ViewAnswer {
    core.view_rule_in_window(&found)
}
";

/// The server's side of it.
const TABLE_APART: &str = r#"
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ViewRuleOf {
    found: PageFound,
}

    Command { name: "view_rule", run: Run::Shown(Kind::Check, |core, a| answer(a, |a: ViewRuleOf| Ok(core.view_rule_elsewhere(&a.found)))) },
"#;

#[test]
fn what_the_window_alone_is_told_is_called_by_neither_side_for_the_other() {
    let found = |app: &str, table: &str| disagreements(app, table, &[("view_rule", Way::Ordered)]);
    assert_eq!(found(APP_APART, TABLE_APART), [""; 0]);

    let claimed = TABLE_APART.replace("view_rule_elsewhere", "view_rule_in_window");
    assert_eq!(
        found(APP_APART, &claimed),
        [
            r#"`view_rule`: the server calls {"view_rule_in_window"}, not `view_rule_elsewhere` alone"#
        ]
    );
    let elsewhere = APP_APART
        .replace("found: Value", "found: PageFound")
        .replace("in_window", "elsewhere");
    assert_eq!(
        found(&elsewhere, TABLE_APART),
        [r#"`view_rule`: the app calls {"view_rule_elsewhere"}, not `view_rule_in_window` alone"#,]
    );
    let named = APP_APART.replace("found", "look");
    assert_eq!(
        found(&named, TABLE_APART),
        [
            r#"`view_rule`: takes other arguments: the app's alone ["look"], the server's alone ["found"]"#,
        ]
    );
}

#[test]
fn a_core_handed_on_fails_with_the_commands_name() {
    let handed = ["`status_line`: `core` is handed on, which is not followed"];
    let call = "Ok(core.status_line(id)?)";
    for body in [
        "Ok(helper(&core, id)?)",
        "Ok(Arc::clone(&core).status_line(id)?)",
        "let c = core.inner();\n    Ok(c.status_line(id)?)",
    ] {
        let app = APP_UNLIKE.replace(call, body);
        assert_eq!(on_status_line(&app, TABLE_UNLIKE), handed, "{body}");
    }
    for body in [
        "status_of(&core, a.id)",
        "status_of(core.from_device(), a.id)",
    ] {
        let table = TABLE_UNLIKE.replace("core.status_of(a.id)", body);
        assert_eq!(on_status_line(APP_UNLIKE, &table), handed, "{body}");
    }
}

#[test]
fn what_cannot_be_read_fails_with_the_commands_name() {
    let found = disagreements(APP_UNLIKE, TABLE_UNLIKE, &[("session_new", Way::Ordered)]);
    assert_eq!(
        found,
        [
            "`session_new`: no `#[tauri::command]` of its name in commands.rs",
            "`session_new`: no entry in table.rs",
        ]
    );

    let renamed = APP_UNLIKE.replace("(async)", "(rename_all = \"snake_case\")");
    let table = TABLE_UNLIKE.replace("struct OfSession", "struct OfTask");
    assert_eq!(
        on_status_line(&renamed, &table),
        [
            r#"`status_line`: `#[tauri::command(rename_all = "snake_case")]` is not understood"#,
            "`status_line`: no `struct OfSession` in table.rs",
        ]
    );

    let unended = APP_UNLIKE.replace("\n}\n", "\n");
    let found = on_status_line(&unended, TABLE_UNLIKE);
    assert_eq!(found, ["`status_line`: no line `}` ends it"]);

    let split = TABLE_UNLIKE.replace(".await })) },", ".await }))\n    },");
    let found = on_status_line(APP_UNLIKE, &split);
    assert_eq!(found, ["`status_line`: its entry is not on one line"]);

    let snake = TABLE_UNLIKE.replace(&format!("{CAMEL_CASE}\n"), "");
    let found = on_status_line(APP_UNLIKE, &snake);
    let why = "is not renamed to camelCase, as Tauri takes arguments";
    assert_eq!(found, [format!("`status_line`: `struct OfSession` {why}")]);
}
