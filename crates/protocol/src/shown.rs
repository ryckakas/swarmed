//! What the other side wrote for a person to read, kept to what can stand in one line of a list or
//! a terminal: it is shown there, and the other side may write anything.

use serde::{Deserialize, Deserializer};

/// The longest version one side takes from the other, in characters.
const VERSION_LENGTH: usize = 64;

/// The longest name of a phone or a host, in characters: as long as a paired device's may be.
const NAME_LENGTH: usize = 60;

/// The longest number two people compare, in characters.
const NUMBER_LENGTH: usize = 16;

/// A version.
pub(crate) fn version<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    Ok(plain(&String::deserialize(from)?, VERSION_LENGTH))
}

/// The number that both sides show while a phone pairs.
pub(crate) fn number<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    Ok(plain(&String::deserialize(from)?, NUMBER_LENGTH))
}

/// The name of a phone or a host, in whatever language it is.
pub(crate) fn name<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    Ok(named(&String::deserialize(from)?))
}

/// `written` without all but the letters, digits and signs of ASCII.
fn plain(written: &str, most: usize) -> String {
    written
        .chars()
        .filter(|letter| letter.is_ascii_graphic() || *letter == ' ')
        .take(most)
        .collect()
}

/// `written` as one line, without what moves a terminal's cursor or is not seen.
fn named(written: &str) -> String {
    let seen: String = written
        .chars()
        .filter(|letter| letter.is_whitespace() || !(letter.is_control() || is_unseen(*letter)))
        .collect();
    let line = seen.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = line.chars().take(NAME_LENGTH).collect();
    cut.trim_end().to_string()
}

/// Whether `letter` shows nothing itself, but may hide in a name or turn the direction it is drawn
/// in, so that it reads otherwise than it is written.
fn is_unseen(letter: char) -> bool {
    matches!(
        letter,
        '\u{ad}'
            | '\u{61c}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
            | '\u{e0000}'..='\u{e007f}'
    )
}

#[cfg(test)]
mod tests {
    use super::{NAME_LENGTH, named, plain};

    #[test]
    fn a_name_in_any_language_stays_as_it_is() {
        for name in ["Pixel 9", "Zoë\u{2019}s phone", "手机", "טלפון", "📱 one"] {
            assert_eq!(named(name), name);
        }
    }

    #[test]
    fn a_name_is_one_line_of_what_can_be_seen() {
        assert_eq!(named("  a\r\n\tb\u{2028}c  "), "a b c");
        assert_eq!(named("\u{1b}[2Ja\u{7}\u{9b}b"), "[2Jab");
        assert_eq!(named("a\u{202e}b\u{200b}c\u{e0041}"), "abc");
        assert_eq!(named("\u{200b}\n"), "");
    }

    #[test]
    fn a_long_name_is_cut_without_a_space_at_its_end() {
        assert_eq!(named(&"é".repeat(500)), "é".repeat(NAME_LENGTH));
        let cut_at_a_space = format!("{} b", "a".repeat(NAME_LENGTH - 1));
        assert_eq!(named(&cut_at_a_space), "a".repeat(NAME_LENGTH - 1));
    }

    #[test]
    fn a_version_or_number_is_ascii_alone() {
        assert_eq!(plain("12\u{1b} 3\n4\u{202e}é", 16), "12 34");
        assert_eq!(plain("123456", 4), "1234");
    }
}
