//! Prompts the user keeps to send again: a name, a text and maybe a label, the same for every
//! agent.
//!
//! They live in one file in the data directory, `templates.toml`, and are put into the message
//! box by a front end. The core never sends one by itself, and agents are not told about them.
//!
//! The order they are written in is the order they are offered in, and the user changes it
//! (`template_move`): New task shows the first few as chips, each by its label or else by
//! `/name`. A prompt saved again keeps its place; a new one goes last.
//!
//! Swarmeds of different versions may share the file, so it is read as `lenient.rs` reads
//! configuration. An entry that cannot be read is not offered, and a key this version does not
//! know is left out of its prompt; both are named in `Core::config_problems`, and both are
//! written back as they were whenever the file is written anew. A file that is not TOML offers
//! none, and is kept beside it before a prompt is saved over it. Nothing new goes at the top of
//! the file: a Swarmed from before the label refuses a key it does not know there, but passes
//! over one inside an entry, such as `label`. Saving a prompt, such a Swarmed writes the file
//! anew in its own way: by name, and without labels.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::lenient::{self, Problems};
use crate::{Core, Result, actions, paths, whole_file};

/// How long a kept prompt may be, in bytes.
const MAX_TEMPLATE_BYTES: usize = 50_000;
/// How long a prompt's label may be, in characters: a few words, for a chip.
const MAX_LABEL_CHARS: usize = 40;

/// The key a file's prompts are listed under.
const ENTRIES: &str = "template";
/// The keys of an entry this version reads. Any other is kept for whoever wrote it.
const KNOWN: [&str; 3] = ["name", "label", "text"];

/// A prompt kept to be sent again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Template {
    /// What it is called, and found by after a `/` in the message box.
    pub name: String,
    /// What New task's chip says in place of `/name`: a few words of one line. Empty for none.
    #[serde(default)]
    pub label: String,
    /// What goes into the message box. `{{something}}` marks a place to fill in.
    pub text: String,
}

/// A prompt as it was read, with what else its entry holds.
#[derive(Debug)]
struct Entry {
    template: Template,
    /// The keys of its entry this version does not know, written back with it.
    others: toml::Table,
}

/// The file the prompts are kept in, as read.
#[derive(Debug, Default)]
struct Kept {
    /// The prompts that could be read, in the order they are written in.
    entries: Vec<Entry>,
    /// The entries that could not be read as a prompt. They are not offered, and they are not
    /// thrown away either: they are written back as they were, after the others.
    unread: Vec<toml::Value>,
    /// Whatever else the file holds, which is written back too.
    rest: toml::Table,
    /// What could not be understood, each said once, for the user.
    problems: Problems,
}

impl Kept {
    /// What the text of a file holds. Only a file that is not TOML at all is an error: one
    /// entry gone wrong costs that one prompt and no other.
    fn parse(text: &str) -> std::result::Result<Self, toml::de::Error> {
        let mut rest: toml::Table = toml::from_str(text)?;
        let entries = match rest.remove(ENTRIES) {
            Some(toml::Value::Array(entries)) => entries,
            // Not a list of prompts: kept as it is, to be put right by hand.
            Some(other) => vec![other],
            None => Vec::new(),
        };
        let mut kept = Self {
            rest,
            ..Self::default()
        };
        for (at, entry) in entries.into_iter().enumerate() {
            kept.take(at + 1, entry);
        }
        let unknown: Problems = kept
            .rest
            .keys()
            .map(|key| lenient::unknown_said(key))
            .collect();
        kept.say(unknown);
        Ok(kept)
    }

    /// What is kept of a file that is not TOML: no prompt, and why.
    fn not_toml(text: &str, error: &toml::de::Error, path: &Path) -> Self {
        let meanwhile = format!(
            "No saved prompt is offered until it is fixed, and saving a prompt keeps a copy of \
             it as `{}`.",
            lenient::unreadable_name(path)
        );
        Self {
            problems: vec![lenient::not_toml(text, error, &meanwhile)],
            ..Self::default()
        }
    }

    /// Takes the `number`th entry of the file: as a prompt if it reads as one, else as it is.
    fn take(&mut self, number: usize, entry: toml::Value) {
        match lenient::read_as::<Template>(entry.clone(), ENTRIES) {
            Ok((template, unknown)) => {
                let others = entry.as_table().map_or_default(others_in);
                self.say(unknown);
                self.entries.push(Entry { template, others });
            }
            Err(why) => {
                let name = entry.get("name").and_then(toml::Value::as_str);
                let which = name.map_or_else(
                    || format!("Prompt number {number}"),
                    |name| format!("The prompt `{name}`"),
                );
                self.say(vec![format!(
                    "{which} could not be read ({why}), so it is not offered. It stays in the \
                     file."
                )]);
                self.unread.push(entry);
            }
        }
    }

    /// Adds what is said, each problem once: a key a newer Swarmed gives every prompt is one.
    fn say(&mut self, said: Problems) {
        for problem in said {
            self.say_once(problem);
        }
    }

    fn say_once(&mut self, problem: String) {
        if !self.problems.contains(&problem) {
            self.problems.push(problem);
        }
    }

    /// The text of the file that holds all of this.
    fn text(&self) -> std::result::Result<String, toml::ser::Error> {
        let read = self.entries.iter().map(|entry| Written::Read {
            name: &entry.template.name,
            label: &entry.template.label,
            text: &entry.template.text,
            others: &entry.others,
        });
        let template = read
            .chain(self.unread.iter().map(Written::Unread))
            .collect();
        toml::to_string_pretty(&File {
            rest: &self.rest,
            template,
        })
    }
}

/// The keys of an entry this version does not know.
fn others_in(entry: &toml::Table) -> toml::Table {
    let unknown = entry
        .iter()
        .filter(|(key, _)| !KNOWN.contains(&key.as_str()));
    unknown
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

/// The file as it is written: whatever else it held, then the prompts.
#[derive(Serialize)]
struct File<'a> {
    #[serde(flatten)]
    rest: &'a toml::Table,
    template: Vec<Written<'a>>,
}

/// An entry as it is written: a prompt, with only what was given it and the keys of others, or
/// one that could not be read, as it was.
#[derive(Serialize)]
#[serde(untagged)]
enum Written<'a> {
    Read {
        name: &'a str,
        #[serde(skip_serializing_if = "str::is_empty")]
        label: &'a str,
        text: &'a str,
        #[serde(flatten)]
        others: &'a toml::Table,
    },
    Unread(&'a toml::Value),
}

fn refused(why: impl Into<String>) -> Error {
    Error::Template(why.into())
}

/// The prompt as it is kept, if it is one that can be: a name, some text, and a label of one
/// short line or none.
fn checked(name: &str, text: &str, label: &str) -> Result<Template> {
    paths::validate_name(name)?;
    let text = text.trim();
    if text.is_empty() {
        return Err(refused("a prompt needs some text"));
    }
    if text.len() > MAX_TEMPLATE_BYTES {
        return Err(refused(format!(
            "a prompt can hold at most {MAX_TEMPLATE_BYTES} bytes"
        )));
    }
    let label = label.trim();
    if label.contains(['\n', '\r']) || label.chars().count() > MAX_LABEL_CHARS {
        return Err(refused(format!(
            "a prompt's label is one line of at most {MAX_LABEL_CHARS} characters"
        )));
    }
    Ok(Template {
        name: name.to_string(),
        label: label.to_string(),
        text: text.to_string(),
    })
}

/// What of the `templates.toml` at `path` cannot be understood, said for the user.
pub(crate) fn problems_in(path: &Path) -> Result<Problems> {
    Ok(read(path)?.problems)
}

/// What the file at `path` holds. Nothing if it is not there.
fn read(path: &Path) -> Result<Kept> {
    let Some(text) = lenient::read_if_there(path)? else {
        return Ok(Kept::default());
    };
    Ok(Kept::parse(&text).unwrap_or_else(|error| Kept::not_toml(&text, &error, path)))
}

impl Core {
    /// The kept prompts, in the order the user keeps them in. None if there are none, or if the
    /// file is not TOML (`config_problems` says so).
    pub fn templates(&self) -> Result<Vec<Template>> {
        let kept = read(&self.paths.templates())?;
        Ok(kept
            .entries
            .into_iter()
            .map(|entry| entry.template)
            .collect())
    }

    fn templates_write(&self, kept: &Kept) -> Result<Vec<Template>> {
        let path = self.paths.templates();
        let text = kept.text().map_err(|error| Error::Config {
            path: path.clone(),
            message: error.to_string(),
        })?;
        std::fs::create_dir_all(&self.paths.data_dir)?;
        lenient::keep_if_unreadable(&path)?;
        whole_file::write(&path, &text)?;
        self.templates()
    }

    /// Keeps a prompt, in place of the one called `name` if there is one, and returns them all.
    /// It keeps its place among the others; a new one goes last. Without a `label`, one already
    /// kept under `name` keeps its own; an empty one takes it away.
    pub fn template_save(
        &self,
        name: &str,
        text: &str,
        label: Option<&str>,
    ) -> Result<Vec<Template>> {
        let mut kept = read(&self.paths.templates())?;
        let place = kept
            .entries
            .iter()
            .position(|entry| entry.template.name == name);
        let before = place.and_then(|at| kept.entries.get(at));
        let label = label.or_else(|| before.map(|entry| entry.template.label.as_str()));
        let template = checked(name, text, label.unwrap_or_default())?;
        let others = before.map_or_default(|entry| entry.others.clone());
        kept.entries.retain(|entry| entry.template.name != name);
        let place = place.unwrap_or(kept.entries.len());
        kept.entries.insert(place, Entry { template, others });
        self.templates_write(&kept)
    }

    /// Moves the prompt called `name` `by` places among the others, earlier for a negative
    /// number and no further than either end, and returns them all: New task offers the first
    /// few as chips.
    pub fn template_move(&self, name: &str, by: i32) -> Result<Vec<Template>> {
        let mut kept = read(&self.paths.templates())?;
        let found = kept
            .entries
            .iter()
            .position(|entry| entry.template.name == name);
        let at = found.ok_or_else(|| refused(format!("there is no prompt `{name}`")))?;
        kept.entries = actions::shifted(kept.entries, at, by);
        self.templates_write(&kept)
    }

    /// Drops the prompt called `name` and returns the rest. Dropping one that is not there is
    /// not an error.
    pub fn template_remove(&self, name: &str) -> Result<Vec<Template>> {
        let mut kept = read(&self.paths.templates())?;
        kept.entries.retain(|entry| entry.template.name != name);
        self.templates_write(&kept)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "note = \"mine\"\n\n\
        [[template]]\nname = \"review\"\nlabel = \"Review this strain\"\ntext = \"Review it.\"\n\
        pinned = true\n\n\
        [[template]]\nname = \"broken\"\ntext = 5\n\n\
        [[template]]\nname = \"explain\"\ntext = \"Explain it.\"\npinned = false\n";

    #[test]
    fn prompts_are_read_in_their_order_and_what_is_not_understood_is_said_once() {
        let kept = Kept::parse(FILE).expect("reads");
        let names: Vec<&str> = kept
            .entries
            .iter()
            .map(|e| e.template.name.as_str())
            .collect();
        assert_eq!(names, ["review", "explain"]);
        assert_eq!(kept.entries[0].template.label, "Review this strain");
        assert_eq!(kept.entries[1].template.label, "");
        assert_eq!(kept.unread.len(), 1);
        assert_eq!(kept.problems.len(), 3, "{:?}", kept.problems);
        assert!(kept.problems[0].starts_with("`template.pinned` is not something"));
        assert!(kept.problems[1].starts_with("The prompt `broken` could not be read"));
        assert!(kept.problems[2].starts_with("`note` is not something"));
    }

    #[test]
    fn what_is_not_understood_is_written_back_as_it_was() {
        let mut kept = Kept::parse(FILE).expect("reads");
        kept.entries.reverse();
        let written = kept.text().expect("writes");
        // The name leads each entry, as a person would write it.
        assert!(
            written.contains("[[template]]\nname = \"explain\""),
            "{written}"
        );
        let again = Kept::parse(&written).expect("reads");
        let names: Vec<&str> = again
            .entries
            .iter()
            .map(|e| e.template.name.as_str())
            .collect();
        assert_eq!(names, ["explain", "review"]);
        assert_eq!(again.entries[1].template.label, "Review this strain");
        assert_eq!(
            again.entries[1].others.get("pinned"),
            Some(&toml::Value::Boolean(true))
        );
        assert_eq!(again.unread, kept.unread);
        assert_eq!(again.rest.get("note"), kept.rest.get("note"));
        // No label is written where there is none.
        assert!(!written.contains("label = \"\""), "{written}");
    }

    #[test]
    fn a_swarmed_from_before_the_label_still_reads_the_file() {
        // The file as the Swarmed before the label read it: a key it does not know at the top
        // is refused, one inside an entry passed over.
        #[derive(Debug, Default, Deserialize)]
        #[serde(default, deny_unknown_fields)]
        struct Before {
            template: Vec<BeforeTemplate>,
        }
        #[derive(Debug, Deserialize)]
        struct BeforeTemplate {
            name: String,
            text: String,
        }
        let kept = Kept {
            entries: vec![Entry {
                template: checked("review", "Review it.", "Review this strain").expect("valid"),
                others: toml::Table::new(),
            }],
            ..Kept::default()
        };
        let written = kept.text().expect("writes");
        assert!(
            written.contains("label = \"Review this strain\""),
            "{written}"
        );
        let before: Before = toml::from_str(&written).expect("an older Swarmed reads it");
        assert_eq!(before.template[0].name, "review");
        assert_eq!(before.template[0].text, "Review it.");
    }

    #[test]
    fn a_label_is_one_short_line() {
        assert_eq!(
            checked("r", "x", "  Review  ").expect("valid").label,
            "Review"
        );
        assert!(checked("r", "x", "two\nlines").is_err());
        assert!(checked("r", "x", &"a".repeat(MAX_LABEL_CHARS + 1)).is_err());
        assert!(checked("r", "   ", "").is_err());
        assert!(checked("Not A Name", "x", "").is_err());
    }
}
