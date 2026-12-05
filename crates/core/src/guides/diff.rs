//! A pull request's diff, as `gh pr diff` prints it, split into its files.
//!
//! The paths are read as the window's `splitDiff` reads them (`ui/src/diff.ts`), rule for rule,
//! so that a guide's places name the files the window draws: from the `---` and `+++` lines
//! (`/dev/null` for a new or a deleted file), from `rename` and `copy` lines, and failing those
//! from the `diff --git` line; a path git quoted is unquoted. One fixture is read on both sides
//! (`tests/integration/fixtures/guide.diff`).

/// One file of a pull request's diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiffFile {
    /// Where the file is now, or where it was for one that was deleted.
    pub(crate) path: String,
    /// Where it was before: another path for a renamed file, the same for one changed in
    /// place, none for a new one.
    pub(crate) old_path: Option<String>,
    /// Whether it is new.
    pub(crate) added: bool,
    /// Whether it was deleted.
    pub(crate) deleted: bool,
    /// Whether git shows no lines for it, as for an image.
    pub(crate) binary: bool,
    /// The lines of the new file each hunk shows, first and last; none for a hunk that only
    /// takes lines out.
    pub(crate) hunks: Vec<(u32, u32)>,
    /// How many lines it adds.
    pub(crate) additions: u32,
    /// How many lines it takes out.
    pub(crate) deletions: u32,
    /// Its own part of the diff, from its `diff --git` line on.
    pub(crate) text: String,
}

impl DiffFile {
    /// How long its part of the diff is, in characters.
    pub(crate) fn len(&self) -> usize {
        self.text.chars().count()
    }

    /// Whether it was renamed, or copied, from another path.
    pub(crate) fn renamed_from(&self) -> Option<&str> {
        self.old_path.as_deref().filter(|old| *old != self.path)
    }

    /// Whether lines `from` to `to` of the new file are among those a hunk shows.
    pub(crate) fn shows(&self, from: u32, to: u32) -> bool {
        self.hunks
            .iter()
            .any(|&(first, last)| from <= last && to >= first)
    }
}

/// The files of `diff`, in the order they come. What comes before the first `diff --git` line
/// is no file's, and is left out.
pub(crate) fn split(diff: &str) -> Vec<DiffFile> {
    let mut files = Vec::new();
    let mut lines: Option<Vec<&str>> = None;
    for raw in diff.split('\n') {
        // Every line of a hunk starts with a sign or a space: this starts a file.
        if raw.starts_with("diff --git ") {
            files.extend(lines.take().map(|lines| file_of(&lines)));
            lines = Some(vec![raw]);
        } else if let Some(lines) = lines.as_mut() {
            lines.push(raw);
        }
    }
    files.extend(lines.map(|lines| file_of(&lines)));
    files
}

/// The files that are read whole within `limit` characters, in the order they come, and those
/// that are not. A file that does not fit is passed over, and later ones that fit still are
/// read: a lockfile must not keep out the code after it.
pub(crate) fn fitted(files: &[DiffFile], limit: usize) -> (Vec<&DiffFile>, Vec<&DiffFile>) {
    let mut left = limit;
    let mut read = Vec::new();
    let mut unread = Vec::new();
    for file in files {
        let len = file.len();
        if len <= left {
            left -= len;
            read.push(file);
        } else {
            unread.push(file);
        }
    }
    (read, unread)
}

/// What a file's header says of one side of it.
#[derive(Debug, Default)]
enum Side {
    /// Nothing.
    #[default]
    Unsaid,
    /// `/dev/null`: there is no file on that side.
    Nothing,
    /// A path.
    Path(String),
}

impl Side {
    fn path(self) -> Option<String> {
        match self {
            Self::Path(path) => Some(path),
            Self::Unsaid | Self::Nothing => None,
        }
    }
}

/// What the lines before a file's first hunk say of it.
#[derive(Debug, Default)]
struct Header {
    from: Side,
    to: Side,
    added: bool,
    deleted: bool,
    binary: bool,
}

const DEV_NULL: &str = "/dev/null";

impl Header {
    /// What the lines before the first hunk say.
    fn read(lines: &[&str]) -> Self {
        let mut header = Self::default();
        for line in lines.iter().take_while(|line| !line.starts_with("@@")) {
            header.take(line);
        }
        header
    }

    /// What one line says, by how it starts.
    fn take(&mut self, line: &str) {
        if let Some(rest) = line.strip_prefix("--- ") {
            self.from = side_path(rest, "a/");
        } else if let Some(rest) = line.strip_prefix("+++ ") {
            self.to = side_path(rest, "b/");
        } else if let Some(rest) = ["rename from ", "copy from "]
            .iter()
            .find_map(|start| line.strip_prefix(start))
        {
            self.from = Side::Path(unquoted(rest));
        } else if let Some(rest) = ["rename to ", "copy to "]
            .iter()
            .find_map(|start| line.strip_prefix(start))
        {
            self.to = Side::Path(unquoted(rest));
        } else if line.starts_with("new file mode") {
            self.added = true;
        } else if line.starts_with("deleted file mode") {
            self.deleted = true;
        } else if line.starts_with("Binary files ") || line.starts_with("GIT binary patch") {
            self.binary = true;
        }
    }
}

/// One file from its lines, its `diff --git` line first.
fn file_of(lines: &[&str]) -> DiffFile {
    let header = Header::read(lines);
    let (named_from, named_to) = names_of(lines.first().copied().unwrap_or_default());
    let added = header.added || matches!(header.from, Side::Nothing);
    let deleted = header.deleted || matches!(header.to, Side::Nothing);
    let old_path = if added {
        None
    } else {
        Some(header.from.path().unwrap_or_else(|| named_from.clone()))
    };
    let path = if deleted {
        old_path.clone().unwrap_or(named_from)
    } else {
        header.to.path().unwrap_or(named_to)
    };
    let mut kept = lines.len();
    // The empty string after the last newline is no line of the file's.
    while kept > 1 && lines.get(kept - 1).is_some_and(|line| line.is_empty()) {
        kept -= 1;
    }
    let lines = lines.get(..kept).unwrap_or(lines);
    let (hunks, additions, deletions) = counted(lines);
    DiffFile {
        path,
        old_path,
        added,
        deleted,
        binary: header.binary,
        hunks,
        additions,
        deletions,
        text: lines.join("\n"),
    }
}

/// The new file's lines each hunk shows, and how many lines are added and taken out.
fn counted(lines: &[&str]) -> (Vec<(u32, u32)>, u32, u32) {
    let mut hunks = Vec::new();
    let (mut additions, mut deletions) = (0, 0);
    let mut in_hunk = false;
    for line in lines {
        if line.starts_with("@@") {
            in_hunk = true;
            hunks.extend(new_span(line));
        } else if in_hunk && line.starts_with('+') {
            additions += 1;
        } else if in_hunk && line.starts_with('-') {
            deletions += 1;
        }
    }
    (hunks, additions, deletions)
}

/// The first and last line of the new file a hunk's `@@ -a,b +c,d @@` line says it shows;
/// none for one that shows none.
fn new_span(line: &str) -> Option<(u32, u32)> {
    let rest = line.strip_prefix("@@ -")?;
    let (_, rest) = rest.split_once(" +")?;
    let (span, _) = rest.split_once(" @@")?;
    let (start, count) = span.split_once(',').unwrap_or((span, "1"));
    let start: u32 = start.parse().ok()?;
    let count: u32 = count.parse().ok()?;
    (count > 0).then(|| (start, start.saturating_add(count - 1)))
}

/// The path a `---` or `+++` line names, without git's `a/` or `b/`.
fn side_path(rest: &str, prefix: &str) -> Side {
    // A name with a space in it is followed by a tab.
    let named = rest.split_once('\t').map_or(rest, |(path, _)| path);
    let path = unquoted(named);
    if path == DEV_NULL {
        return Side::Nothing;
    }
    Side::Path(strip(&path, prefix).to_string())
}

/// The paths of a `diff --git a/old b/new` line. A name with a space in it is not quoted there,
/// so where both are the same, as they are unless the file was renamed, the line is cut in
/// half.
fn names_of(line: &str) -> (String, String) {
    let rest = line.strip_prefix("diff --git ").unwrap_or(line);
    if rest.starts_with('"')
        && let Some((first, second)) = two_quoted(rest)
    {
        return (
            strip(&unquoted(first), "a/").to_string(),
            strip(&unquoted(second), "b/").to_string(),
        );
    }
    // As the window does, a line too short to hold two names names nothing.
    if rest.len() < 5 && rest.len() % 2 == 1 {
        return (String::new(), String::new());
    }
    if rest.len() >= 5 && (rest.len() - 5).is_multiple_of(2) {
        let half = (rest.len() - 5) / 2;
        let first = rest.get(2..2 + half);
        if first.is_some() && first == rest.get(5 + half..) {
            let same = first.unwrap_or_default().to_string();
            return (same.clone(), same);
        }
    }
    match rest.find(" b/") {
        None => (rest.to_string(), rest.to_string()),
        Some(cut) => (
            strip(&rest[..cut], "a/").to_string(),
            rest[cut + 3..].to_string(),
        ),
    }
}

/// The two names of `rest`, each a quoted string or a word, with one space between them and
/// nothing else.
fn two_quoted(rest: &str) -> Option<(&str, &str)> {
    let first = name_at(rest)?;
    let after = rest.get(first.len()..)?.strip_prefix(' ')?;
    let second = name_at(after)?;
    (second.len() == after.len()).then_some((first, second))
}

/// The quoted string or the word `text` starts with.
fn name_at(text: &str) -> Option<&str> {
    if !text.starts_with('"') {
        let end = text.find(char::is_whitespace).unwrap_or(text.len());
        return (end > 0).then(|| &text[..end]);
    }
    let mut escaped = false;
    for (at, c) in text.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return Some(&text[..=at]),
            _ => {}
        }
    }
    None
}

fn strip<'a>(path: &'a str, prefix: &str) -> &'a str {
    path.strip_prefix(prefix).unwrap_or(path)
}

/// A path as git writes it, in double quotes with C escapes when it holds anything unusual:
/// its bytes in octal, so that `"Z\303\274rich"` reads `Zürich`. Anything else is as it was.
/// The escapes are those the window knows (`unquoted` in `ui/src/diff.ts`).
pub(crate) fn unquoted(path: &str) -> String {
    let Some(inner) = path
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    else {
        return path.to_string();
    };
    let mut bytes = Vec::with_capacity(inner.len());
    let mut chars = inner.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if c != '\\' {
            let mut buffer = [0; 4];
            bytes.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
            continue;
        }
        if let Some(byte) = octal(inner.get(at + 1..at + 4)) {
            bytes.push(byte);
            chars.nth(2);
            continue;
        }
        let Some((_, said)) = chars.next() else {
            bytes.push(b'\\');
            continue;
        };
        let meant = match said {
            'n' => '\n',
            't' => '\t',
            other => other,
        };
        let mut buffer = [0; 4];
        bytes.extend_from_slice(meant.encode_utf8(&mut buffer).as_bytes());
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The byte three octal digits stand for.
fn octal(digits: Option<&str>) -> Option<u8> {
    let digits = digits.filter(|digits| digits.bytes().all(|b| (b'0'..=b'7').contains(&b)))?;
    let value = u32::from_str_radix(digits, 8).ok()?;
    u8::try_from(value % 256).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fixture the window's tests read too (`ui/src/diff.test.ts`).
    const FIXTURE: &str = include_str!("../../tests/integration/fixtures/guide.diff");

    fn paths(diff: &str) -> Vec<(String, Option<String>)> {
        split(diff)
            .into_iter()
            .map(|file| (file.path, file.old_path))
            .collect()
    }

    fn named(path: &str, old: Option<&str>) -> (String, Option<String>) {
        (path.to_string(), old.map(str::to_string))
    }

    #[test]
    fn the_shared_fixture_gives_the_paths_the_window_gives() {
        assert_eq!(
            paths(FIXTURE),
            [
                named("src/cart.rs", Some("src/cart.rs")),
                named("src/basket.rs", Some("src/trolley.rs")),
                named("src/totals.rs", None),
                named("src/legacy.rs", Some("src/legacy.rs")),
                named("assets/logo.png", Some("assets/logo.png")),
                named("docs/Zürich notes.md", Some("docs/Zürich notes.md")),
                named("Cargo.lock", Some("Cargo.lock")),
            ]
        );
        let files = split(FIXTURE);
        let flags: Vec<_> = files
            .iter()
            .map(|file| (file.added, file.deleted, file.binary))
            .collect();
        assert_eq!(
            flags,
            [
                (false, false, false),
                (false, false, false),
                (true, false, false),
                (false, true, false),
                (false, false, true),
                (false, false, false),
                (false, false, false),
            ]
        );
        assert_eq!(files[1].renamed_from(), Some("src/trolley.rs"));
        assert_eq!(files[0].renamed_from(), None);
    }

    #[test]
    fn each_file_knows_its_hunks_and_counts() {
        let files = split(FIXTURE);
        let cart = &files[0];
        assert_eq!(cart.hunks, [(10, 16), (40, 44)]);
        assert_eq!((cart.additions, cart.deletions), (3, 2));
        assert!(cart.shows(12, 12) && cart.shows(1, 10) && cart.shows(44, 90));
        assert!(!cart.shows(17, 39) && !cart.shows(45, 50));
        // A deleted file shows no line of a new one.
        let legacy = &files[3];
        assert_eq!(legacy.hunks, []);
        assert_eq!((legacy.additions, legacy.deletions), (0, 3));
        assert!(!legacy.shows(1, 3));
        assert_eq!(files[2].hunks, [(1, 4)]);
        // Each file's part starts at its own line and leaves the trailing newline out.
        assert!(
            cart.text
                .starts_with("diff --git a/src/cart.rs b/src/cart.rs\n")
        );
        assert!(!files[6].text.ends_with('\n'));
        let joined: Vec<&str> = files.iter().map(|file| file.text.as_str()).collect();
        assert_eq!(joined.join("\n"), FIXTURE.trim_end_matches('\n'));
    }

    #[test]
    fn a_hunk_header_with_numbers_past_the_end_does_not_overflow() {
        assert_eq!(
            new_span("@@ -1 +4294967295,3 @@"),
            Some((u32::MAX, u32::MAX))
        );
        assert_eq!(new_span("@@ -1 +7,0 @@"), None);
        assert_eq!(new_span("@@ -1 +7 @@ fn a()"), Some((7, 7)));
        assert_eq!(new_span("@@ -1 +x,2 @@"), None);
    }

    #[test]
    fn a_name_with_spaces_is_cut_in_half_and_a_quoted_one_is_unquoted() {
        let spaced = "diff --git a/my file.txt b/my file.txt\nindex 1..2\n";
        assert_eq!(paths(spaced), [named("my file.txt", Some("my file.txt"))]);
        let quoted = "diff --git \"a/tab\\there\" \"b/tab\\there\"\n";
        assert_eq!(paths(quoted), [named("tab\there", Some("tab\there"))]);
        let renamed = "diff --git a/old name b/new name\n";
        assert_eq!(paths(renamed), [named("new name", Some("old name"))]);
        assert_eq!(unquoted("\"Z\\303\\274rich\""), "Zürich");
        assert_eq!(unquoted("\"say \\\"hi\\\"\""), "say \"hi\"");
        assert_eq!(unquoted("plain"), "plain");
        assert_eq!(unquoted("\""), "\"");
        // Nothing before the first file is a file's.
        assert_eq!(paths("From abc\n\nnot a diff\n"), []);
    }

    #[test]
    fn whole_files_are_read_within_the_limit_and_the_rest_left_out() {
        let file = |path: &str, len: usize| DiffFile {
            path: path.to_string(),
            old_path: Some(path.to_string()),
            added: false,
            deleted: false,
            binary: false,
            hunks: vec![],
            additions: 0,
            deletions: 0,
            text: "x".repeat(len),
        };
        let files = [
            file("a", 40),
            file("lock", 100),
            file("b", 50),
            file("c", 20),
        ];
        let (read, unread) = fitted(&files, 100);
        let names = |files: Vec<&DiffFile>| -> Vec<String> {
            files.into_iter().map(|file| file.path.clone()).collect()
        };
        assert_eq!(names(read), ["a", "b"]);
        assert_eq!(names(unread), ["lock", "c"]);
        let (read, unread) = fitted(&files, 1_000);
        assert_eq!((read.len(), unread.len()), (4, 0));
    }
}
