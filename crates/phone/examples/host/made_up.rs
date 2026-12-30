//! The made-up answers to calls: a folder with one JSON file for each command, `overview.json` for
//! `overview`. In the repository they are in `made-up/`, and are of the shapes that
//! `ui/src/api/types.ts` gives the answers.
//!
//! - **A file is the whole answer,** whatever the command is called with. Where that depends on an
//!   argument, the file is `{ "by": "<argument>", "answers": { "<its value>": ... } }`. A value that
//!   is not among them is answered with what stands under `"else"` beside them, as for a task that a
//!   phone has started, and refused where there is none.
//! - **Its times count from the start of this program,** below zero for what is past: a page shows
//!   how long ago something was, and what is made up should not grow old ([`TIMES`]).
//! - **Nothing real is in them:** no person, no employer, no path and no project of anybody's.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use crate::folder;

/// The command that every folder of answers has, so that no other folder is taken for one.
const FIRST_ASKED: &str = "overview";

/// The fields that hold a time, with how many of its units are a second.
const TIMES: [(&str, i64); 6] = [
    ("at", 1),
    ("active_at", 1),
    ("status_since", 1),
    ("heard_at", 1),
    ("resets_at", 1),
    ("at_ms", 1000),
];

/// The answers by command.
pub(crate) struct MadeUp(BTreeMap<String, Value>);

impl MadeUp {
    /// Reads the answers in `folder`, whose times count from `now`, in seconds since 1970. A file
    /// that is no answer to a command is an error.
    pub(crate) fn read(folder: &Path, now: i64) -> Result<Self, String> {
        let files = folder::read(folder)?;
        let answers = files
            .into_iter()
            .map(|(name, bytes)| answer(&name, &bytes, now));
        let answers: BTreeMap<_, _> = answers
            .collect::<Result<_, _>>()
            .map_err(|why| format!("{} holds no made-up answers: {why}", folder.display()))?;
        if answers.contains_key(FIRST_ASKED) {
            return Ok(Self(answers));
        }
        let folder = folder.display();
        Err(format!(
            "{folder} holds no made-up answers: it has no {FIRST_ASKED}.json"
        ))
    }

    /// Takes the answer to `command` out, for one that this program answers itself.
    pub(crate) fn takes(&mut self, command: &str) -> Value {
        self.0.remove(command).unwrap_or_default()
    }

    pub(crate) fn commands(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    /// What `command` is answered with these arguments. None if it has no file.
    pub(crate) fn answer(&self, command: &str, arguments: &Value) -> Option<Result<Value, String>> {
        let answer = self.0.get(command)?;
        let Some((by, answers)) = by_argument(answer) else {
            return Some(Ok(answer.clone()));
        };
        let asked = &arguments[by];
        let asked = asked
            .as_str()
            .map_or_else(|| asked.to_string(), str::to_owned);
        let found = answers.get(&asked).or_else(|| answer.get("else")).cloned();
        Some(found.ok_or_else(|| format!("Nothing is made up for this {by}.")))
    }
}

/// The argument that `answer` depends on, and the answers by its values, if it does.
pub(crate) fn by_argument(answer: &Value) -> Option<(&str, &serde_json::Map<String, Value>)> {
    Some((
        answer.get("by")?.as_str()?,
        answer.get("answers")?.as_object()?,
    ))
}

fn answer(name: &str, bytes: &[u8], now: i64) -> Result<(String, Value), String> {
    let command = name.strip_suffix(".json").filter(|command| {
        let mut signs = command.bytes();
        signs.all(|sign| sign.is_ascii_lowercase() || sign == b'_')
    });
    let command = command.ok_or_else(|| format!("{name} is not named after a command"))?;
    let read = serde_json::from_slice(bytes);
    let mut answer = read.map_err(|error| format!("{name} is no JSON: {error}"))?;
    counts_from(now, &mut answer);
    Ok((command.to_owned(), answer))
}

/// Makes the times in `value`, which count from `now`, count from 1970 as all others do.
fn counts_from(now: i64, value: &mut Value) {
    match value {
        Value::Array(all) => all.iter_mut().for_each(|one| counts_from(now, one)),
        Value::Object(fields) => {
            for (name, value) in fields {
                let time = TIMES.iter().find(|(time, _)| time == name);
                match (time, value.as_i64()) {
                    (Some((_, units)), Some(after)) => *value = (now * units + after).into(),
                    _ => counts_from(now, value),
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use serde_json::{Value, json};
    use tempfile::TempDir;

    use super::MadeUp;

    fn folder(files: &[(&str, &Value)]) -> TempDir {
        let folder = tempfile::tempdir().expect("a folder");
        for (name, answer) in files {
            fs::write(folder.path().join(name), answer.to_string()).expect("a file");
        }
        folder
    }

    fn read(files: &[(&str, &Value)]) -> MadeUp {
        MadeUp::read(folder(files).path(), 1000).expect("answers")
    }

    #[test]
    fn an_answer_is_the_whole_file_or_goes_by_an_argument() {
        let by = json!({ "by": "id", "answers": { "7": "seven" } });
        let others = json!({ "by": "id", "answers": { "7": "seven" }, "else": [] });
        let files = [
            ("overview.json", &json!([])),
            ("named.json", &by),
            ("others.json", &others),
        ];
        let made_up = read(&files);
        let asked = |command, arguments| made_up.answer(command, &arguments);
        assert_eq!(asked("overview", json!({ "id": 7 })), Some(Ok(json!([]))));
        assert_eq!(asked("named", json!({ "id": 7 })), Some(Ok(json!("seven"))));
        assert_eq!(
            asked("named", json!({ "id": "7" })),
            Some(Ok(json!("seven")))
        );
        let refused = Some(Err("Nothing is made up for this id.".to_owned()));
        assert_eq!(asked("named", json!({ "id": 8 })), refused);
        assert_eq!(asked("named", json!({})), refused);
        assert_eq!(
            asked("others", json!({ "id": 7 })),
            Some(Ok(json!("seven")))
        );
        assert_eq!(asked("others", json!({ "id": 8 })), Some(Ok(json!([]))));
        assert_eq!(asked("other", json!({})), None);
    }

    #[test]
    fn times_count_from_the_start() {
        let overview = json!([{ "active_at": -10, "deep": { "at_ms": -500, "at": -7 }, "id": 3 }]);
        let made_up = read(&[("overview.json", &overview)]);
        let counted =
            json!([{ "active_at": 990, "deep": { "at_ms": 999_500, "at": 993 }, "id": 3 }]);
        assert_eq!(made_up.answer("overview", &json!({})), Some(Ok(counted)));
    }

    #[test]
    fn another_folder_is_not_taken_for_one_of_answers() {
        let none = json!([]);
        for (name, why) in [
            ("roles.json", "it has no overview.json"),
            ("package-lock.json", "is not named after a command"),
            ("overview.txt", "is not named after a command"),
        ] {
            let folder = folder(&[(name, &none)]);
            let said = MadeUp::read(folder.path(), 0).err().expect("no answers");
            assert!(said.contains(why), "{said}");
        }
        let repository = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(MadeUp::read(repository, 0).is_err());
    }
}
