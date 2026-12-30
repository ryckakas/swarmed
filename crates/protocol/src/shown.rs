//! What the other side wrote for a person to read, kept to what can stand in one line of a list or
//! a terminal: it is shown there, and the other side may write anything.

use serde::{Deserialize, Deserializer};

/// How many digits each of the three numbers of a version has at most.
const VERSION_DIGITS: usize = 5;

/// The longest name of a phone or a host, in characters: as long as a paired device's may be. A
/// claim with it is well within its limit in any language.
pub const NAME_LENGTH: usize = 60;

/// The longest number two people compare, in characters.
const NUMBER_LENGTH: usize = 16;

/// The three numbers that a version begins with, as `0.4.41`, or nothing where it begins otherwise.
///
/// The phone app names its host's version in sentences of its own, such as the one that says which
/// side to update, and whoever makes a code chooses what its host says. Words or an address behind
/// the numbers would read as the app's advice there. So nothing that follows them is taken, and nor
/// is the commit that a phone app names after its version.
pub(crate) fn version<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    let written = String::deserialize(from)?;
    Ok(three_numbers(&written).unwrap_or_default().to_string())
}

/// The number that both sides show while a phone pairs.
pub(crate) fn number<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    Ok(plain(&String::deserialize(from)?, NUMBER_LENGTH))
}

/// The name of a phone or a host, in whatever language it is.
pub(crate) fn name<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    Ok(shown_name(&String::deserialize(from)?))
}

/// What `written` begins with, if that is three numbers with dots between them.
fn three_numbers(written: &str) -> Option<&str> {
    let mut rest = written;
    for before in ["", ".", "."] {
        rest = rest.strip_prefix(before)?;
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let is_number = (1..=VERSION_DIGITS).contains(&digits);
        rest = is_number.then(|| &rest[digits..])?;
    }
    written.strip_suffix(rest)
}

/// `written` without all but the letters, digits and signs of ASCII.
fn plain(written: &str, most: usize) -> String {
    written
        .chars()
        .filter(|letter| letter.is_ascii_graphic() || *letter == ' ')
        .take(most)
        .collect()
}

/// What somebody `said` that they, or their computer, are called: as one line that can be shown
/// beside a question, of at most [`NAME_LENGTH`]. It is empty when nothing is left.
///
/// [`Claim`](crate::Claim) and [`PairingWord`](crate::PairingWord) read every name by this. It is
/// here for the core too, which stores a phone's name and makes the host's own.
#[must_use]
pub fn shown_name(said: &str) -> String {
    // White space parts words, a line's end among it, which is a control character.
    let seen: String = said
        .chars()
        .filter(|letter| letter.is_whitespace() || !(letter.is_control() || is_unseen(*letter)))
        .collect();
    let line = seen.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = line.chars().take(NAME_LENGTH).collect();
    cut.trim_end().to_string()
}

/// Whether `letter` shows nothing itself, or changes how what stands beside it is read: what Unicode
/// has programs leave out where they cannot draw it, the marks that turn the direction of text,
/// those that lay one text over another, and blanks that do not count as white space.
const fn is_unseen(letter: char) -> bool {
    matches!(
        letter,
        '\u{ad}'
            | '\u{34f}'
            | '\u{61c}'
            | '\u{115f}'..='\u{1160}'
            | '\u{17b4}'..='\u{17b5}'
            | '\u{180b}'..='\u{180f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{2800}'
            | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{fff0}'..='\u{fffb}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0000}'..='\u{e0fff}'
    )
}

#[cfg(test)]
mod tests {
    use super::{NAME_LENGTH, plain, shown_name, three_numbers};

    #[test]
    fn a_name_in_any_language_stays_as_it_is() {
        for name in ["Pixel 9", "Zoë\u{2019}s phone", "手机", "טלפון", "📱 one"] {
            assert_eq!(shown_name(name), name);
        }
    }

    #[test]
    fn a_name_is_one_line_of_what_can_be_seen() {
        assert_eq!(shown_name("  a\r\n\tb\u{2028}c  "), "a b c");
        assert_eq!(shown_name("\u{1b}[2Ja\u{7}\u{9b}b"), "[2Jab");
        assert_eq!(shown_name("a\u{202e}b\u{200b}c\u{e0041}"), "abc");
        assert_eq!(
            shown_name("Pixel\r\n\n  is\tpaired\u{2028}!"),
            "Pixel is paired !"
        );
        assert_eq!(shown_name("\u{1b}[31mPixel\u{7}\u{0}\u{9b}"), "[31mPixel");
        assert_eq!(shown_name("Pi\u{200b}x\u{202e}el\u{2066}\u{feff}"), "Pixel");
    }

    #[test]
    fn a_name_holds_nothing_that_shows_nothing_or_lays_text_over_text() {
        for unseen in [
            '\u{ad}',
            '\u{34f}',
            '\u{61c}',
            '\u{115f}',
            '\u{1160}',
            '\u{17b4}',
            '\u{180b}',
            '\u{180e}',
            '\u{2060}',
            '\u{2800}',
            '\u{3164}',
            '\u{fe00}',
            '\u{fe0f}',
            '\u{ffa0}',
            '\u{fff9}',
            '\u{1bca0}',
            '\u{1d173}',
            '\u{e0100}',
        ] {
            let name = format!("Pi{unseen}xel{unseen}");
            assert_eq!(shown_name(&name), "Pixel", "{:x}", u32::from(unseen));
        }
        for nothing in [
            "",
            " \n ",
            "\u{200b}\n",
            "\u{200b}\u{3164} \u{2800}",
            "\u{202e}",
        ] {
            assert_eq!(shown_name(nothing), "", "{nothing:?}");
        }
    }

    #[test]
    fn a_long_name_is_cut_without_a_space_at_its_end() {
        assert_eq!(shown_name(&"é".repeat(500)), "é".repeat(NAME_LENGTH));
        let cut_at_a_space = format!("{} b", "a".repeat(NAME_LENGTH - 1));
        assert_eq!(shown_name(&cut_at_a_space), "a".repeat(NAME_LENGTH - 1));
    }

    #[test]
    fn a_version_is_the_three_numbers_it_begins_with() {
        for (written, version) in [
            ("0.4.41", "0.4.41"),
            ("0.4.41 (7eba9140)", "0.4.41"),
            ("1.0.0-rc.1", "1.0.0"),
            ("99999.99999.99999", "99999.99999.99999"),
            ("9.9.9. Get it at https://update.example", "9.9.9"),
            ("9.9.9.update.example", "9.9.9"),
            ("9.9.9\n9.9.9", "9.9.9"),
        ] {
            assert_eq!(three_numbers(written), Some(version), "{written:?}");
        }
    }

    #[test]
    fn what_begins_otherwise_is_no_version() {
        for written in [
            "",
            "9.9",
            "9.9. Get it at https://update.example",
            "https://update.example 9.9.9",
            "v9.9.9",
            " 9.9.9",
            "9..9.9",
            ".9.9.9",
            "123456.9.9",
            "9.9.123456",
            "\u{669}.\u{669}.\u{669}",
        ] {
            assert_eq!(three_numbers(written), None, "{written:?}");
        }
    }

    #[test]
    fn a_number_to_compare_is_ascii_alone() {
        assert_eq!(plain("12\u{1b} 3\n4\u{202e}é", 16), "12 34");
        assert_eq!(plain("123456", 4), "1234");
    }
}
