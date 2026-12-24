//! Front matter: the `key: value` lines between the first two `---` lines of a Markdown file,
//! as a skill's `SKILL.md` and Claude Code's memories have them.
//!
//! Read leniently and by hand, not as YAML: only a name, a description and whether a key is
//! set are wanted, and a file whose front matter is missing or of another shape is still read,
//! as having none.

/// The name and the description in a file's front matter. A value may be quoted, as YAML
/// quotes it, or folded over indented lines after `>` or `|`.
pub(crate) fn front_matter(text: &str) -> (Option<String>, String) {
    let head = head_of(text);
    (
        value_of(&head, "name"),
        value_of(&head, "description").unwrap_or_default(),
    )
}

/// Whether a file's front matter sets `key` to `true`.
pub(crate) fn is_set(text: &str, key: &str) -> bool {
    let value = value_of(&head_of(text), key).unwrap_or_default();
    // The first word alone: a comment may follow it.
    let first = value.split_whitespace().next();
    first.is_some_and(|word| word.eq_ignore_ascii_case("true"))
}

/// The lines of a file's front matter; none, if it has none.
fn head_of(text: &str) -> Vec<&str> {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return vec![];
    }
    lines.take_while(|line| line.trim() != "---").collect()
}

/// The value of `key` among front-matter `lines`, with the indented lines that continue it.
fn value_of(lines: &[&str], key: &str) -> Option<String> {
    let prefix = format!("{key}:");
    let at = lines.iter().position(|line| line.starts_with(&prefix))?;
    let first = lines[at][prefix.len()..].trim();
    let continued = lines[at + 1..]
        .iter()
        .take_while(|line| line.starts_with([' ', '\t']) || line.is_empty());
    let folded = matches!(first, ">" | "|" | ">-" | "|-" | "");
    let start = (!folded).then_some(first);
    let words: Vec<&str> = start
        .into_iter()
        .chain(continued.map(|line| line.trim()))
        .filter(|piece| !piece.is_empty())
        .collect();
    let value = unquoted(&words.join(" "));
    let value = value.trim().to_string();
    (!value.is_empty()).then_some(value)
}

/// `value` without the quotes around it, read as YAML reads a quoted value: in double quotes
/// `\"` is a quote and `\\` a backslash, with any other escape left as it is; in single
/// quotes `''` is one quote. A quote at one end only is taken off as well.
fn unquoted(value: &str) -> String {
    let inside = |quote: char| value.strip_prefix(quote)?.strip_suffix(quote);
    if let Some(inner) = inside('"') {
        let pieces = inner.split("\\\\").map(|piece| piece.replace("\\\"", "\""));
        return pieces.collect::<Vec<_>>().join("\\");
    }
    if let Some(inner) = inside('\'') {
        return inner.replace("''", "'");
    }
    value.trim_matches(['"', '\'']).to_string()
}

/// A file's text after its front matter; all of it, if it has none.
pub(crate) fn without_front_matter(text: &str) -> &str {
    let Some(rest) = text.strip_prefix("---") else {
        return text;
    };
    rest.split_once("\n---")
        .map_or(text, |(_, body)| body.trim_start_matches('-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_set_only_by_true_in_the_front_matter() {
        let says = |line: &str| format!("---\nname: a\n{line}\n---\n\nkept: true\n");
        for set in [
            "kept: true",
            "kept: True",
            "kept: \"true\"",
            "kept: true # mine",
        ] {
            assert!(is_set(&says(set), "kept"), "{set}");
        }
        for unset in ["kept: false", "kept:", "other: true", ""] {
            assert!(!is_set(&says(unset), "kept"), "{unset}");
        }
        assert!(!is_set("kept: true", "kept"));
    }

    #[test]
    fn name_and_description_are_read_from_the_front_matter() {
        let plain =
            "---\nname: bug-hunter\ndescription: Find the bug. Use for defects.\n---\n\n# Body\n";
        let read = front_matter(plain);
        assert_eq!(read.0.as_deref(), Some("bug-hunter"));
        assert_eq!(read.1, "Find the bug. Use for defects.");
        assert_eq!(without_front_matter(plain).trim(), "# Body");

        let folded = "---\nname: \"review\"\ndescription: >\n  Review a change\n  for quality.\nlicense: MIT\n---\nbody";
        let read = front_matter(folded);
        assert_eq!(read.0.as_deref(), Some("review"));
        assert_eq!(read.1, "Review a change for quality.");

        // Quoted as YAML quotes: escapes in double quotes, a doubled quote in single ones.
        let quoted =
            "---\nname: 'it''s'\ndescription: \"Never name (core, \\\"x\\\") or C:\\\\x\"\n---\n";
        let read = front_matter(quoted);
        assert_eq!(read.0.as_deref(), Some("it's"));
        assert_eq!(read.1, "Never name (core, \"x\") or C:\\x");
        // Any other escape is left as it is, and a quote at one end only is taken off.
        let odd = "---\nname: \"a\\nb\"\ndescription: \"half\n---\n";
        let read = front_matter(odd);
        assert_eq!(read.0.as_deref(), Some("a\\nb"));
        assert_eq!(read.1, "half");

        // No front matter: the caller's own name will do, and the whole text is the body.
        assert_eq!(front_matter("# Just words"), (None, String::new()));
        assert_eq!(without_front_matter("# Just words"), "# Just words");
    }
}
