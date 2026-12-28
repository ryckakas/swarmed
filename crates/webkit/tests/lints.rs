//! The crate's own list of lints is the workspace's, but for the one line.

use toml::{Table, Value};

/// The table at `path` in the manifest `text`.
fn table(text: &str, path: &[&str]) -> Table {
    let manifest: Table = text.parse().expect("a manifest");
    path.iter().fold(manifest, |table, name| {
        let within = table.get(*name).and_then(Value::as_table);
        within.expect("the table is there").clone()
    })
}

#[test]
fn the_lints_are_the_workspaces_but_for_unsafe_code() {
    let mut workspace = table(include_str!("../../../Cargo.toml"), &["workspace", "lints"]);
    let own = table(include_str!("../Cargo.toml"), &["lints"]);
    let rust = workspace.get_mut("rust").and_then(Value::as_table_mut);
    let was = rust
        .expect("the compiler's lints")
        .insert("unsafe_code".to_owned(), "deny".into());
    assert_eq!(was, Some("forbid".into()), "every other crate forbids it");
    assert_eq!(own, workspace);
}
