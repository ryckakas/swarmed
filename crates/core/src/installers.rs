//! Programs that install or update others: how one is run through a shell, and what of all it
//! prints says why it failed. Shared by the built-in repolore, which `uv` and Homebrew install
//! (`builtin_mcp.rs`), and by the agents' own updaters (`agent_upkeep/updating.rs`).

use std::collections::VecDeque;
use std::path::Path;
use std::sync::Mutex;

use crate::lock;

/// A command for `sh -c` that runs `program` with `args`, each a word of its own whatever is
/// in it: every word is handed over as a variable, never written into the command.
pub(crate) fn argv_for_shell(program: &Path, args: &[String]) -> (String, Vec<(String, String)>) {
    let words = std::iter::once(program.to_string_lossy().into_owned()).chain(args.iter().cloned());
    let named = |(at, word)| (format!("SWARMED_WORD_{at}"), word);
    let env: Vec<(String, String)> = words.enumerate().map(named).collect();
    let quoted: Vec<String> = env.iter().map(|(name, _)| format!("\"${name}\"")).collect();
    (quoted.join(" "), env)
}

/// What an installer printed last: enough to say why it failed.
#[derive(Debug, Default)]
pub(crate) struct Printed(Mutex<VecDeque<String>>);

impl Printed {
    pub(crate) const KEPT: usize = 200;

    pub(crate) fn keep(&self, line: &str) {
        let mut lines = lock(&self.0);
        if lines.len() == Self::KEPT {
            lines.pop_front();
        }
        lines.push_back(line.to_string());
    }

    /// Why it failed, as it said it: see [`installer_said`].
    pub(crate) fn said(&self) -> Option<String> {
        installer_said(lock(&self.0).iter().map(String::as_str))
    }

    /// Whether any line kept has `word` in it.
    pub(crate) fn mentions(&self, word: &str) -> bool {
        lock(&self.0).iter().any(|line| line.contains(word))
    }
}

/// The installer's last error, from what it printed, `lines`, on one line: from the last line
/// that opens one (uv's `×` or `error:`, Homebrew's `Error:`) to the end, with uv's tree
/// drawing left out; else its last line that holds anything. One too long keeps its start and
/// its end, where uv puts its hint.
pub(crate) fn installer_said<'a>(lines: impl Iterator<Item = &'a str>) -> Option<String> {
    const HALF: usize = 300;
    let lines: Vec<&str> = lines
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let opens = |line: &&str| line.starts_with('×') || line.to_lowercase().starts_with("error:");
    let last = lines.len().saturating_sub(1);
    let start = lines.iter().rposition(opens).unwrap_or(last);
    let drawing = |c: char| "×│├╰─▶ ".contains(c);
    let words: Vec<&str> = lines
        .get(start..)?
        .iter()
        .flat_map(|line| line.trim_start_matches(drawing).split_whitespace())
        .collect();
    let said = words.join(" ");
    let chars: Vec<char> = said.chars().collect();
    if chars.is_empty() {
        return None;
    }
    if chars.len() <= 2 * HALF {
        return Some(said);
    }
    let head: String = chars.iter().take(HALF).collect();
    let tail: String = chars.iter().skip(chars.len() - HALF).collect();
    Some(format!("{} … {}", head.trim_end(), tail.trim_start()))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// uv 0.11.8's answer when a cooldown (`exclude-newer = "3 days"`) hides what is asked for.
    pub(crate) const UV_COOLDOWN: [&str; 10] = [
        "Resolving dependencies",
        "  × No solution found when resolving dependencies:",
        "  ╰─▶ Because only repolore-mcp<=0.5.0 is available and you require",
        "      repolore-mcp>=0.5.1, we can conclude that your requirements are",
        "      unsatisfiable.",
        "",
        "      hint: `repolore-mcp` was filtered by `exclude-newer` to only",
        "      include packages uploaded before 2026-11-25T10:29:31.437782Z. The",
        "      latest version satisfying the requirement is v0.5.1, published at",
        "      2026-11-28T09:07:49.984Z.",
    ];

    #[test]
    fn a_command_is_run_with_each_word_whole() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (command, env) =
            argv_for_shell(Path::new("/bin/echo"), &["a b".into(), "$HOME;x".into()]);
        assert_eq!(
            command,
            "\"$SWARMED_WORD_0\" \"$SWARMED_WORD_1\" \"$SWARMED_WORD_2\""
        );
        let output = std::process::Command::new("sh")
            .arg("-c")
            .arg(&command)
            .envs(env)
            .current_dir(dir.path())
            .output()
            .expect("runs");
        assert_eq!(String::from_utf8_lossy(&output.stdout), "a b $HOME;x\n");
    }

    #[test]
    fn a_failed_install_says_the_installers_last_error() {
        assert_eq!(
            installer_said(UV_COOLDOWN.into_iter()).as_deref(),
            Some(
                "No solution found when resolving dependencies: Because only \
                 repolore-mcp<=0.5.0 is available and you require repolore-mcp>=0.5.1, we can \
                 conclude that your requirements are unsatisfiable. hint: `repolore-mcp` was \
                 filtered by `exclude-newer` to only include packages uploaded before \
                 2026-11-25T10:29:31.437782Z. The latest version satisfying the requirement is \
                 v0.5.1, published at 2026-11-28T09:07:49.984Z."
            )
        );
        let brew = [
            "==> Fetching uv",
            "Error: No such keg: /opt/homebrew/Cellar/uv",
        ];
        assert_eq!(
            installer_said(brew.into_iter()).as_deref(),
            Some("Error: No such keg: /opt/homebrew/Cellar/uv")
        );
        // No error opened: its last line.
        let plain = ["Downloading cpython", "connection reset by peer", "  "];
        assert_eq!(
            installer_said(plain.into_iter()).as_deref(),
            Some("connection reset by peer")
        );
        assert_eq!(installer_said(["", " "].into_iter()), None);
    }

    #[test]
    fn a_long_error_keeps_its_start_and_its_hint() {
        let long = format!(
            "× No solution found: {} hint: filtered by `exclude-newer`",
            "because a depends on b ".repeat(60)
        );
        let said = installer_said(std::iter::once(long.as_str())).expect("said");
        assert!(said.starts_with("No solution found: because"), "{said}");
        assert!(said.contains(" … "), "{said}");
        assert!(
            said.ends_with("hint: filtered by `exclude-newer`"),
            "{said}"
        );
        assert!(said.chars().count() <= 603, "{said}");
    }

    #[test]
    fn what_an_installer_printed_is_kept_to_its_last_lines() {
        let printed = Printed::default();
        printed.keep("error: an old one");
        for line in 0..Printed::KEPT {
            printed.keep(&format!("line {line}"));
        }
        assert_eq!(printed.said().as_deref(), Some("line 199"));
        assert!(!printed.mentions("an old one"));
    }
}
