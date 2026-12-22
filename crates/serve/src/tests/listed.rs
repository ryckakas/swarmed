//! Every command the window invokes is either served or not, by name: a command added to
//! `tauri.ts` fails here until it is put in one list or the other in `table.rs`.

use std::collections::BTreeSet;

use crate::table::{NOT_SERVED, SERVED};

/// The window's commands, each as it invokes it.
const TAURI_TS: &str = include_str!("../../../../ui/src/api/tauri.ts");

/// The name of every command `source` invokes: each `invoke("name"` or `invoke<T>("name"`.
fn invoked(source: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut rest = source;
    while let Some(at) = rest.find("invoke") {
        rest = &rest[at + "invoke".len()..];
        if let Some(name) = name_called(rest) {
            names.insert(name.to_owned());
        }
    }
    names
}

/// The name called by what follows `invoke`: an optional `<…>`, then `("name"`.
fn name_called(after: &str) -> Option<&str> {
    let after = after.strip_prefix('<').map_or(Some(after), past_type)?;
    let quoted = after.strip_prefix('(')?.trim_start().strip_prefix('"')?;
    let name = &quoted[..quoted.find('"')?];
    name.chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        .then_some(name)
}

/// What follows the `<…>` that `rest` is inside of, nested ones included.
fn past_type(rest: &str) -> Option<&str> {
    let mut depth = 1;
    for (at, c) in rest.char_indices() {
        depth += match c {
            '<' => 1,
            '>' => -1,
            _ => 0,
        };
        if depth == 0 {
            return Some(&rest[at + 1..]);
        }
    }
    None
}

#[test]
fn the_calls_are_read_as_the_window_writes_them() {
    let source = r#"
        a: () => invoke<Project[]>("overview"),
        b: (x) => invoke<Record<string, Environment>>("environments", { project }),
        c: () => invoke("session_send", { id }),
        d: () =>
            invoke<BackgroundOutput | null>(
                "action_run_output", { run }),
        import { invoke } from "@tauri-apps/api/core";
        export type Invoke = <T>(command: string) => Promise<T>;
        `invoke`: Tauri's, commandsOver(invoke)
    "#;
    let names: Vec<String> = invoked(source).into_iter().collect();
    assert_eq!(
        names,
        [
            "action_run_output",
            "environments",
            "overview",
            "session_send"
        ]
    );
}

#[test]
fn every_command_the_window_invokes_is_served_or_not_and_none_is_both() {
    let invoked = invoked(TAURI_TS);
    assert!(invoked.len() > 200, "{} found", invoked.len());
    let served: BTreeSet<String> = SERVED
        .iter()
        .map(|command| command.name.to_owned())
        .collect();
    let not_served: BTreeSet<String> = NOT_SERVED.iter().map(|name| (*name).to_owned()).collect();
    assert_eq!(served.len(), SERVED.len(), "a command served twice");
    assert_eq!(
        not_served.len(),
        NOT_SERVED.len(),
        "a command refused twice"
    );

    let both: Vec<_> = served.intersection(&not_served).collect();
    assert!(both.is_empty(), "served and not: {both:?}");
    let listed: BTreeSet<String> = served.union(&not_served).cloned().collect();
    let unlisted: Vec<_> = invoked.difference(&listed).collect();
    assert!(
        unlisted.is_empty(),
        "invoked by tauri.ts but in neither list of table.rs: {unlisted:?}"
    );
    let stray: Vec<_> = listed.difference(&invoked).collect();
    assert!(
        stray.is_empty(),
        "listed in table.rs but never invoked: {stray:?}"
    );
}
