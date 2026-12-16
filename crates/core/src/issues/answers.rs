//! Reading what a tracker's tools answer, which neither Linear nor Atlassian promise the shape
//! of: a list may come bare or under a key, a person or a state as a name or an object, a time
//! in another zone. These helpers take each of those, and what is not there as empty; a reader
//! (`linear.rs`, `jira.rs`) says it cannot read an answer only when what names an issue is
//! missing.

use serde_json::Value;

/// The list `answer` holds: itself when it is one, else the first of `keys` that holds one.
pub(super) fn list_in<'a>(answer: &'a Value, keys: &[&str]) -> Option<&'a Vec<Value>> {
    answer
        .as_array()
        .or_else(|| keys.iter().find_map(|key| answer.get(key)?.as_array()))
}

/// The first of `keys` in `value` that holds text, as it is.
pub(super) fn text_at(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| value.get(key)?.as_str())
        .map(str::to_string)
}

/// A person's name as a tracker gives it: the text itself, or an object's name, display name,
/// nickname or address, or the same of the user, viewer or account it holds.
pub(crate) fn person_name(value: &Value) -> Option<String> {
    person_within(value, 3)
}

fn person_within(value: &Value, depth: u8) -> Option<String> {
    if let Some(name) = value.as_str().filter(|name| !name.trim().is_empty()) {
        return Some(name.trim().to_string());
    }
    let keys = ["displayName", "display_name", "name", "nickname", "email"];
    let own = text_at(value, &keys).filter(|name| !name.trim().is_empty());
    if own.is_some() || depth == 0 {
        return own;
    }
    ["user", "viewer", "me", "account", "data"]
        .iter()
        .find_map(|key| person_within(value.get(key)?, depth - 1))
}

/// The person at the first of `keys` in `value`, by name; empty when there is none.
pub(super) fn person_at(value: &Value, keys: &[&str]) -> String {
    let at = keys.iter().find_map(|key| value.get(key));
    at.and_then(person_name).unwrap_or_default()
}

/// The names of the labels at `key`: a list of names, of objects with one, or such a list
/// under `nodes`.
pub(super) fn labels_at(value: &Value, key: &str) -> Vec<String> {
    let Some(labels) = value.get(key) else {
        return Vec::new();
    };
    let Some(labels) = list_in(labels, &["nodes"]) else {
        return Vec::new();
    };
    labels.iter().filter_map(person_name).collect()
}

/// How Jira writes a time: to the second (`2026-11-20T10:00:00.000+0100`), or to the minute
/// (`2026-11-20T10:00+0100`), as its comments come.
const JIRA_TIMES: [&str; 2] = ["%Y-%m-%dT%H:%M:%S%.f%z", "%Y-%m-%dT%H:%M%z"];

/// A time as RFC 3339 in UTC (`2026-11-20T09:00:00Z`), so that every source's times read and
/// sort alike: from RFC 3339, or as Jira writes it ([`JIRA_TIMES`]); as it is when it is
/// neither.
pub(super) fn when(at: Option<String>) -> String {
    let at = at.unwrap_or_default();
    let jira = |format: &&str| {
        jiff::fmt::strtime::parse(format, &at)
            .and_then(|parsed| parsed.to_timestamp())
            .ok()
    };
    let read = at
        .parse::<jiff::Timestamp>()
        .ok()
        .or_else(|| JIRA_TIMES.iter().find_map(jira));
    read.map_or(at, |at| at.to_string())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_list_comes_bare_or_under_a_key() {
        let bare = json!([1, 2]);
        assert_eq!(list_in(&bare, &["issues"]).map(Vec::len), Some(2));
        let wrapped = json!({"nodes": [1]});
        assert_eq!(
            list_in(&wrapped, &["issues", "nodes"]).map(Vec::len),
            Some(1)
        );
        assert_eq!(list_in(&json!({"other": []}), &["issues"]), None);
    }

    #[test]
    fn a_person_is_a_name_or_an_object_with_one() {
        assert_eq!(person_name(&json!("Ada")), Some("Ada".to_string()));
        assert_eq!(
            person_name(&json!({"displayName": "Ada Example", "email": "a@example.com"})),
            Some("Ada Example".to_string())
        );
        assert_eq!(
            person_name(&json!({"viewer": {"id": "u1", "name": "Bob"}})),
            Some("Bob".to_string())
        );
        assert_eq!(person_name(&json!({"accountId": "x"})), None);
        assert_eq!(person_name(&json!(" ")), None);
        assert_eq!(person_at(&json!({"creator": null}), &["creator"]), "");
        assert_eq!(
            labels_at(&json!({"labels": ["bug", {"name": "ui"}]}), "labels"),
            ["bug", "ui"]
        );
        assert_eq!(
            labels_at(&json!({"labels": {"nodes": [{"name": "x"}]}}), "labels"),
            ["x"]
        );
    }

    #[test]
    fn times_are_written_in_utc() {
        let at = |text: &str| when(Some(text.to_string()));
        assert_eq!(at("2026-11-20T10:00:00.000+0100"), "2026-11-20T09:00:00Z");
        assert_eq!(at("2026-11-20T10:00:00.000Z"), "2026-11-20T10:00:00Z");
        assert_eq!(at("2026-12-15T16:29+0100"), "2026-12-15T15:29:00Z");
        assert_eq!(at("yesterday"), "yesterday");
        assert_eq!(when(None), "");
    }
}
