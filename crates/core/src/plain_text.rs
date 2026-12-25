//! What a program wrote for a terminal, as the plain text a terminal would have shown.
//!
//! Programs colour what they print with escape sequences, and some draw progress over itself by
//! going back to the start of the line with a carriage return. Shown as text, an escape is a box
//! where no character is drawn and the rest of its sequence reads as words; read for an address
//! or a reason, a sequence cuts them in two. [`plain`] takes both away, wherever such output is
//! shown in a window or read: a stack's log, a check's log, an address a dev server printed,
//! what a `commit` or `push` hook printed, what Claude Code said when it delegated to the cloud.
//! What goes on to a terminal, as the command line's `task start` does with a stack's log, is
//! left as written, for the terminal to colour.

use std::iter::Peekable;
use std::str::Chars;

const ESC: char = '\u{1b}';
const BEL: char = '\u{7}';

/// `text` as a terminal would have shown it, as plain text: without escape sequences, without
/// control characters but line ends and tabs, and of a line a carriage return went back over,
/// only what was written over it.
pub(crate) fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    // Gone back to the start of the line: what is written next replaces the line.
    let mut back = false;
    while let Some(c) = chars.next() {
        match c {
            ESC => skip_sequence(&mut chars),
            '\r' => back = true,
            '\n' => {
                back = false;
                out.push(c);
            }
            c if c.is_control() && c != '\t' => {}
            c if back => {
                back = false;
                out.truncate(out.rfind('\n').map_or(0, |at| at + 1));
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out
}

/// Takes the rest of an escape sequence out of `chars`, the escape itself already taken. What
/// cannot belong to the sequence is left, so a broken one takes no text with it.
fn skip_sequence(chars: &mut Peekable<Chars<'_>>) {
    let Some(kind) = chars.next_if(|c| (' '..='~').contains(c)) else {
        return;
    };
    match kind {
        // A control sequence, as colours are: parameters, then one final character.
        '[' => {
            while chars.next_if(|c| (' '..='?').contains(c)).is_some() {}
            chars.next_if(|c| ('@'..='~').contains(c));
        }
        // A string, such as a link's address or a window's title.
        ']' | 'P' | 'X' | '^' | '_' => skip_string(chars),
        // Intermediates, as in choosing a character set, then one final character.
        ' '..='/' => {
            while chars.next_if(|c| (' '..='/').contains(c)).is_some() {}
            chars.next_if(|c| ('0'..='~').contains(c));
        }
        // The one character that ends the sequence.
        _ => {}
    }
}

/// Takes a string sequence out of `chars`, up to the bell that ends it, or the escape of the
/// `ESC \` that does, which is left to be taken as a sequence of its own: so is any other
/// sequence that begins before the string ends. One never ended goes no further than its line.
fn skip_string(chars: &mut Peekable<Chars<'_>>) {
    while let Some(c) = chars.next_if(|c| !matches!(*c, '\n' | ESC)) {
        if c == BEL {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_go_and_the_words_they_coloured_stay() {
        let warned = "\u{2022} \u{1b}[35;1mevaluation warning:\u{1b}[0m stdenv.isDarwin is \
                      deprecated\n";
        assert_eq!(
            plain(warned),
            "\u{2022} evaluation warning: stdenv.isDarwin is deprecated\n"
        );
        let address = "  \u{1b}[32m\u{279c}\u{1b}[39m  Local:   \u{1b}[36mhttp://localhost:\
                       \u{1b}[1m5173\u{1b}[22m/\u{1b}[39m";
        assert_eq!(
            plain(address),
            "  \u{279c}  Local:   http://localhost:5173/"
        );
        // Private parameters, as a terminal's keyboard modes have.
        assert_eq!(plain("done\u{1b}[>4m\u{1b}[<u"), "done");
    }

    #[test]
    fn links_titles_and_short_escapes_go_too() {
        let link = "see \u{1b}]8;;https://example.com\u{1b}\\the docs\u{1b}]8;;\u{1b}\\ now";
        assert_eq!(plain(link), "see the docs now");
        assert_eq!(plain("\u{1b}]0;my title\u{7}ready"), "ready");
        // Saving and restoring the cursor, and choosing a character set.
        assert_eq!(plain("\u{1b}7\u{1b}8Created\u{1b}(B it"), "Created it");
    }

    #[test]
    fn a_broken_sequence_takes_no_text_with_it() {
        assert_eq!(plain("cut \u{1b}[\nnext"), "cut \nnext");
        assert_eq!(plain("\u{1b}]0;never ended\nnext"), "\nnext");
        assert_eq!(plain("\u{1b}]0;cut\u{1b}[31mred"), "red");
        assert_eq!(plain("last\u{1b}"), "last");
    }

    #[test]
    fn control_characters_go_but_line_ends_and_tabs() {
        assert_eq!(plain("\u{4}\u{8}a\tb\u{7}\r\nc\u{7f}\n"), "a\tb\nc\n");
    }

    #[test]
    fn a_line_gone_back_over_keeps_what_was_written_over_it() {
        assert_eq!(plain("one\n50%\r100%\ndone"), "one\n100%\ndone");
        // Gone back with nothing written after, the line stays as it was.
        assert_eq!(plain("building\r"), "building");
        assert_eq!(plain("a\r\nb\r\n"), "a\nb\n");
    }
}
