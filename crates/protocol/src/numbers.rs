//! The protocol numbers, and which one two sides go by.

/// The protocol numbers this version speaks, the newest first.
///
/// When one is added, the one two before it goes, and its recorded examples with it. Only a
/// security hole is a reason to drop the older of the two at once.
pub const SPOKEN: &[u32] = &[1];

/// Which of two sides with no protocol number in common is older, and so has to be updated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Older {
    /// The side that asks.
    Ours,
    /// The other side.
    Theirs,
}

/// The number two sides go by: the newest that both speak, or none.
#[must_use]
pub fn picked(ours: &[u32], theirs: &[u32]) -> Option<u32> {
    ours.iter()
        .copied()
        .filter(|number| theirs.contains(number))
        .max()
}

/// Which side is older, by the newest number of each. Only asked when they have none in common.
#[must_use]
pub fn older(ours: &[u32], theirs: &[u32]) -> Older {
    if ours.iter().max() < theirs.iter().max() {
        Older::Ours
    } else {
        Older::Theirs
    }
}

#[cfg(test)]
mod tests {
    use super::{Older, SPOKEN, older, picked};

    #[test]
    fn two_sides_go_by_the_newest_number_both_speak() {
        assert_eq!(picked(&[1], &[1]), Some(1));
        assert_eq!(picked(&[3, 2], &[2, 1]), Some(2));
        assert_eq!(picked(&[3, 2], &[2, 3]), Some(3));
        assert_eq!(picked(&[3, 2], &[1]), None);
        assert_eq!(picked(&[1], &[]), None);
    }

    #[test]
    fn with_no_number_in_common_each_side_knows_which_is_older() {
        assert_eq!(older(&[1], &[3, 2]), Older::Ours);
        assert_eq!(older(&[3, 2], &[1]), Older::Theirs);
        assert_eq!(older(&[1], &[]), Older::Theirs);
    }

    #[test]
    fn this_version_speaks_at_most_two_numbers_one_after_the_other() {
        let newest = SPOKEN[0];
        assert!(SPOKEN == [newest] || SPOKEN == [newest, newest - 1]);
    }
}
