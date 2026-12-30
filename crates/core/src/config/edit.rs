//! Changing a repository's own `commit` and `push` hooks in its config file, as whoever wrote
//! the file would.
//!
//! People write that file by hand, and the template it starts from is mostly comments. So a
//! change touches only the keys it names: every other key, every comment and the order stay.
//!
//! - **Set**, a key keeps its place and the comment beside it; a new one goes after the last key
//!   of its table, however that table is written. A command of several lines is written over
//!   several lines.
//! - **Taken away**, a key goes from the text itself: with the TOML editor, the comments above
//!   and beside it would go with it, and they may say why it was there.
//! - **Written whole or not at all** (`whole_file.rs`), also where the file is read-only.
//!
//! The file is read again for each change, so nothing the user wrote in it meanwhile is lost.
//! One that is not TOML is left as it is, and the change refused.

use std::path::Path;

use toml_edit::{Document, DocumentMut, Item, TableLike, TomlError, Value};

use super::ProjectConfig;
use crate::error::{Error, Result};
use crate::{Core, lenient, whole_file};

/// A change of a repository's own `commit` and `push` hooks. What is `None` stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct HooksChange {
    /// The command before a commit; blank for none.
    pub(crate) commit: Option<String>,
    /// The command before a push; blank for none.
    pub(crate) push: Option<String>,
    /// How many of them may run at once; 0 for no limit.
    pub(crate) max_hooks: Option<u32>,
}

/// Where a key stands in the file: the table it is in, unless it is in none, and its name.
pub(crate) type Place = (Option<&'static str>, &'static str);

impl HooksChange {
    /// Each key it changes, with its new value: `None` for one to take away.
    fn keys(&self) -> Vec<(Place, Option<Value>)> {
        let command = |key, command: &Option<String>| {
            let value = command_value(command.as_ref()?);
            Some(((Some("hooks"), key), value))
        };
        let limit = self.max_hooks.map(|limit| {
            let value = (limit > 0).then(|| Value::from(i64::from(limit)));
            ((None, "max_hooks"), value)
        });
        [
            command("commit", &self.commit),
            command("push", &self.push),
            limit,
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// `text`, a config file's, with the change made, or why it cannot be.
    fn made_in(&self, text: &str) -> std::result::Result<String, String> {
        let mut text = text.to_string();
        for (place, value) in self.keys() {
            text = match value {
                Some(value) => with(&text, place, value)?,
                None => without(&text, place)?,
            };
        }
        Ok(text)
    }
}

/// `command` as it is written, unless it is blank.
fn command_value(command: &str) -> Option<Value> {
    let command = command.trim();
    (!command.is_empty()).then(|| Value::from(command))
}

/// Why the TOML editor could not read the file. Never its own full message, which quotes the
/// line, where a variable's value may stand.
fn unread(error: &TomlError) -> String {
    error.message().trim().to_string()
}

/// `text` with the key at `place` set to `value`. Used for an agent's models in `agents.toml` too
/// (`agent_setup.rs`).
pub(crate) fn with(
    text: &str,
    (table, key): Place,
    value: Value,
) -> std::result::Result<String, String> {
    let mut document: DocumentMut = text.parse().map_err(|error| unread(&error))?;
    let within: &mut dyn TableLike = match table {
        None => document.as_table_mut(),
        // Added to the text, or the comments at the file's end would end up under it.
        Some(name) if !document.contains_key(name) => {
            let gap = if text.is_empty() || text.ends_with('\n') {
                "\n"
            } else {
                "\n\n"
            };
            return with(&format!("{text}{gap}[{name}]\n"), (table, key), value);
        }
        Some(name) => {
            let there = document.get_mut(name).and_then(Item::as_table_like_mut);
            there.ok_or_else(|| format!("`{name}` is not a table"))?
        }
    };
    if let Some(there) = within.get_mut(key).and_then(Item::as_value_mut) {
        let around = there.decor().clone();
        *there = value;
        *there.decor_mut() = around;
    } else {
        within.insert(key, Item::Value(value));
    }
    Ok(document.to_string())
}

/// `text` without the key at `place`, and with every comment around it.
fn without(text: &str, (table, key): Place) -> std::result::Result<String, String> {
    let document = Document::parse(text).map_err(|error| unread(&error))?;
    let within: Option<&dyn TableLike> = match table {
        None => Some(document.as_table()),
        Some(name) => document.get(name).and_then(Item::as_table_like),
    };
    let Some((name, item)) = within.and_then(|within| within.get_key_value(key)) else {
        return Ok(text.to_string());
    };
    let inline = table.and_then(|table| document.get(table)?.as_inline_table());
    if inline.is_some() {
        return without_inline(text, (table, key));
    }
    let (Some(name), Some(value)) = (name.span(), item.span()) else {
        return Err(format!("where `{key}` stands could not be told"));
    };
    // A key and its value have their lines to themselves, but for a comment after them.
    let start = text[..name.start].rfind('\n').map_or(0, |end| end + 1);
    let after = &text[value.end..];
    let (beside, below) = after.split_at(after.find('\n').map_or(after.len(), |end| end + 1));
    let beside = beside.trim_start();
    Ok(format!("{}{beside}{below}", &text[..start]))
}

/// [`without`] for a key of a table written in one line, whose commas the editor knows.
fn without_inline(text: &str, (table, key): Place) -> std::result::Result<String, String> {
    let mut document: DocumentMut = text.parse().map_err(|error| unread(&error))?;
    let within = table.and_then(|table| document.get_mut(table)?.as_table_like_mut());
    within.and_then(|within| within.remove(key));
    Ok(document.to_string())
}

/// Makes `change` in the config file at `path`, which starts from the template if it is not
/// there.
fn change_in(path: &Path, change: &HooksChange) -> Result<()> {
    let unchanged = |why: String| Error::Config {
        path: path.to_path_buf(),
        message: why,
    };
    ProjectConfig::write_template_if_missing(path)?;
    let text = std::fs::read_to_string(path)?;
    text.parse::<toml::Table>().map_err(|error| {
        unchanged(lenient::not_toml(
            &text,
            &error,
            "Nothing in it was changed.",
        ))
    })?;
    let changed = change
        .made_in(&text)
        .map_err(|why| unchanged(format!("{why}. Nothing in it was changed.")))?;
    Ok(whole_file::replace(path, &changed)?)
}

impl Core {
    /// Changes `project`'s own `commit` and `push` hooks, and how many may run at once, in its
    /// config file. Only what `change` names is touched; a file that is not TOML is refused.
    pub(crate) fn project_hooks_set(&self, project: &str, change: &HooksChange) -> Result<()> {
        let project = self.project(project)?;
        project.repo()?;
        change_in(&self.paths.project_config(&project.name), change)
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn set(commit: &str) -> HooksChange {
        HooksChange {
            commit: Some(commit.to_string()),
            ..HooksChange::default()
        }
    }

    fn made(change: &HooksChange, text: &str) -> String {
        change.made_in(text).expect("changes")
    }

    /// What the config file `text` sets, as Swarmed reads it.
    fn read(text: &str) -> ProjectConfig {
        toml::from_str(text).expect("still a config")
    }

    #[test]
    fn a_hook_set_in_the_template_keeps_every_line_of_it() {
        let change = HooksChange {
            commit: Some("make lint".to_string()),
            push: Some("set -e\nmake lint\nmake test".to_string()),
            max_hooks: Some(2),
        };
        let text = made(&change, super::super::TEMPLATE);
        let mut left: Vec<&str> = text.lines().collect();
        for new in [
            "max_hooks = 2",
            "commit = \"make lint\"",
            // Several lines are written as such, for a person to read.
            "push = \"\"\"",
            "set -e",
            "make lint",
            "make test\"\"\"",
        ] {
            let at = left.iter().position(|line| *line == new).expect(new);
            left.remove(at);
        }
        let before: Vec<&str> = super::super::TEMPLATE.lines().collect();
        assert_eq!(left, before);
        let config = read(&text);
        assert_eq!(config.hooks.commit, "make lint");
        assert_eq!(config.hooks.push, "set -e\nmake lint\nmake test");
        assert_eq!(config.max_hooks, 2);
        // Taken away again, the file is as it was.
        let none = HooksChange {
            commit: Some(String::new()),
            push: Some(" ".to_string()),
            max_hooks: Some(0),
        };
        assert_eq!(made(&none, &text), super::super::TEMPLATE);
    }

    #[test]
    fn only_the_named_key_is_touched() {
        let text = "# Ours.\nmax_stacks = 3\n\n[hooks]\nsetup = 'make deps'  # slow\n\
                    # As CI does it.\ncommit = 'make lint' # quick\nlater = 1\n\n[env]\n# A = 'b'\n";
        assert_eq!(
            made(&set("make check"), text),
            text.replace("'make lint'", "\"make check\"")
        );
        // Its comments stay when it goes: they may say why it was there.
        assert_eq!(
            made(&set(""), text),
            text.replace("commit = 'make lint' # quick", "# quick")
        );
        // What was not there is not taken away, and nothing named changes nothing.
        let push = HooksChange {
            push: Some(String::new()),
            ..HooksChange::default()
        };
        assert_eq!(made(&push, text), text);
        assert_eq!(made(&HooksChange::default(), text), text);
    }

    #[test]
    fn a_hook_is_set_and_cleared_however_its_table_is_written() {
        for (before, after) in [
            ("", "\n[hooks]\ncommit = \"x\"\n"),
            // The comments at its end stay where they were.
            (
                "[env]\n# A = 'b'",
                "[env]\n# A = 'b'\n\n[hooks]\ncommit = \"x\"\n",
            ),
            ("hooks = {}\n", "hooks = { commit = \"x\" }\n"),
            (
                "hooks.setup = 'y' # why\n[env]\n",
                "hooks.setup = 'y' # why\nhooks.commit = \"x\"\n[env]\n",
            ),
        ] {
            assert_eq!(made(&set("x"), before), after);
            assert_eq!(read(&made(&set(""), after)).hooks.commit, "");
        }
        let inline = "hooks = { setup = 'y', commit = 'z', push = 'w' } # why\n";
        let changed = made(&set("x"), inline);
        assert_eq!(changed, inline.replace("'z'", "\"x\""));
        assert_eq!(
            made(&set(""), inline),
            "hooks = { setup = 'y', push = 'w' } # why\n"
        );
        assert!(set("x").made_in("hooks = 3\n").is_err());
    }

    #[test]
    fn a_command_reads_back_as_it_was_given() {
        for command in [
            "echo \"a\" \\\n  && echo 'b'",
            "printf '''x'''\n\"\"\" \\d",
            "a\n\tb",
            "commit = \"\"\"",
        ] {
            assert_eq!(read(&made(&set(command), "")).hooks.commit, command);
        }
    }

    #[test]
    fn a_file_is_replaced_with_its_permissions_and_through_a_link() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (file, link) = (dir.path().join("own.toml"), dir.path().join("demo.toml"));
        std::fs::write(&file, "max_stacks = 3\n").expect("writes");
        std::fs::set_permissions(&file, PermissionsExt::from_mode(0o640)).expect("sets");
        std::os::unix::fs::symlink(&file, &link).expect("links");
        change_in(&link, &set("x")).expect("changes");
        assert!(link.is_symlink());
        let text = std::fs::read_to_string(&file).expect("reads");
        assert_eq!(text, "max_stacks = 3\n\n[hooks]\ncommit = \"x\"\n");
        let mode = file.metadata().expect("there").permissions().mode();
        assert_eq!(mode & 0o777, 0o640);
        // Nothing is left beside it.
        assert_eq!(dir.path().read_dir().expect("lists").count(), 2);
    }

    #[test]
    fn a_read_only_file_is_replaced_and_stays_read_only() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("demo.toml");
        std::fs::write(&path, "max_stacks = 3\n").expect("writes");
        std::fs::set_permissions(&path, PermissionsExt::from_mode(0o444)).expect("sets");
        change_in(&path, &set("x")).expect("changes");
        let text = std::fs::read_to_string(&path).expect("reads");
        assert_eq!(text, "max_stacks = 3\n\n[hooks]\ncommit = \"x\"\n");
        let mode = path.metadata().expect("there").permissions().mode();
        assert_eq!(mode & 0o777, 0o444);
    }

    #[test]
    fn a_missing_file_starts_from_the_template_and_one_that_is_not_toml_is_left_alone() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("projects").join("demo.toml");
        change_in(&path, &set("x")).expect("changes");
        let text = std::fs::read_to_string(&path).expect("reads");
        assert!(text.starts_with("# Swarmed project config."), "{text}");
        assert_eq!(read(&text).hooks.commit, "x");

        let broken = "[env]\nTOKEN = \"s3cret\n[hooks\n";
        std::fs::write(&path, broken).expect("writes");
        let refused = change_in(&path, &set("x"))
            .expect_err("not TOML")
            .to_string();
        assert!(refused.contains("Nothing in it was changed."), "{refused}");
        assert!(!refused.contains("s3cret"), "{refused}");
        assert_eq!(std::fs::read_to_string(&path).expect("reads"), broken);
    }
}
