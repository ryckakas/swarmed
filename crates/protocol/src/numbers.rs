//! The protocol numbers, which one two sides go by, and which side has to be updated.
//!
//! **Each side keeps the other's numbers ([`noted`]), and never what came of comparing them.** That is
//! worked out anew each time somebody looks ([`fit`]), against what this version speaks. So it is
//! right after either side was updated, also before the two meet again.

/// The protocol numbers this version speaks, the newest first.
///
/// When one is added, the one two before it goes, and its recorded examples with it. Only a
/// security hole is a reason to drop the older of the two at once.
pub const SPOKEN: &[u32] = &[1];

/// How many of the other side's protocol numbers are kept. A side speaks two at most, but the other
/// may name any number of them. Of one that names more than these, a low number in common may be among
/// those left out: then [`fit`] says that the two are apart, though they can talk.
const MOST_NOTED: usize = 8;

/// Which of two sides that do not speak the same protocol numbers is older, and so has to be updated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Older {
    /// The side that asks.
    Ours,
    /// The other side.
    Theirs,
}

/// How the protocol numbers of two sides fit together, now and after the next break.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// The newest number of both is the same.
    Fits,
    /// They have a number in common, but this side's newest is lower: it works now, and stops once the
    /// other side drops that number at a later break.
    Behind(Older),
    /// They have no number in common, so nothing works until this side is updated.
    Apart(Older),
}

/// The number two sides go by: the newest that both speak, or none.
#[must_use]
pub fn picked(ours: &[u32], theirs: &[u32]) -> Option<u32> {
    ours.iter()
        .copied()
        .filter(|number| theirs.contains(number))
        .max()
}

/// Which side is older, by the newest number of each. Only asked when these differ, as they do where
/// the two have none in common.
#[must_use]
pub fn older(ours: &[u32], theirs: &[u32]) -> Older {
    if ours.iter().max() < theirs.iter().max() {
        Older::Ours
    } else {
        Older::Theirs
    }
}

/// How two sides that speak these numbers fit together.
#[must_use]
pub fn fit(ours: &[u32], theirs: &[u32]) -> Fit {
    if picked(ours, theirs).is_none() {
        Fit::Apart(older(ours, theirs))
    } else if ours.iter().max() == theirs.iter().max() {
        Fit::Fits
    } else {
        Fit::Behind(older(ours, theirs))
    }
}

/// What is kept of the numbers that the other side `speaks`: the newest first, each once, and no more
/// than a few.
#[must_use]
pub fn noted(speaks: &[u32]) -> Vec<u32> {
    let mut noted = speaks.to_vec();
    noted.sort_unstable_by(|one, other| other.cmp(one));
    noted.dedup();
    noted.truncate(MOST_NOTED);
    noted
}

#[cfg(test)]
mod tests {
    use super::{Fit, MOST_NOTED, Older, SPOKEN, fit, noted, older, picked};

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

    /// Sees that a `host` and an `app` that speak these numbers fit as the host sees it (`by_host`),
    /// and that the app sees the same from its side.
    fn both_see(host: &[u32], app: &[u32], by_host: Fit) {
        let other = |older| match older {
            Older::Ours => Older::Theirs,
            Older::Theirs => Older::Ours,
        };
        let by_app = match by_host {
            Fit::Fits => Fit::Fits,
            Fit::Behind(older) => Fit::Behind(other(older)),
            Fit::Apart(older) => Fit::Apart(other(older)),
        };
        assert_eq!(fit(host, app), by_host, "host {host:?}, app {app:?}");
        assert_eq!(fit(app, host), by_app, "app {app:?}, host {host:?}");
    }

    #[test]
    fn two_sides_whose_newest_number_is_the_same_fit() {
        both_see(&[1], &[1], Fit::Fits);
        both_see(&[2, 1], &[2, 1], Fit::Fits);
        // The host dropped the older one for a security hole.
        both_see(&[3], &[3, 2], Fit::Fits);
    }

    #[test]
    fn with_another_newest_number_the_side_with_the_lower_one_is_behind() {
        both_see(&[2, 1], &[1], Fit::Behind(Older::Theirs));
        both_see(&[3, 2], &[2, 1], Fit::Behind(Older::Theirs));
        both_see(&[1], &[2, 1], Fit::Behind(Older::Ours));
        both_see(&[2, 1], &[3, 2], Fit::Behind(Older::Ours));
    }

    #[test]
    fn with_no_number_in_common_the_older_side_is_too_old() {
        both_see(&[3, 2], &[1], Fit::Apart(Older::Theirs));
        both_see(&[1], &[3, 2], Fit::Apart(Older::Ours));
        // The host dropped the older one for a security hole.
        both_see(&[3], &[2, 1], Fit::Apart(Older::Theirs));
        // The app named none.
        both_see(&[1], &[], Fit::Apart(Older::Theirs));
    }

    #[test]
    fn numbers_fit_the_same_in_any_order_and_as_they_are_kept() {
        assert_eq!(fit(&[1, 2], &[2, 3]), Fit::Behind(Older::Ours));
        for (ours, theirs) in [(vec![2, 1], vec![1, 1]), (vec![2, 1], vec![1, 2, 1])] {
            assert_eq!(fit(&ours, &noted(&theirs)), fit(&ours, &theirs));
        }
    }

    #[test]
    fn of_the_other_sides_numbers_a_few_are_kept_the_newest_first_and_each_once() {
        assert_eq!(noted(&[]), Vec::<u32>::new());
        assert_eq!(noted(&[1, 3, 2, 3, 1]), [3, 2, 1]);
        let many: Vec<u32> = (0..100).chain(0..100).collect();
        let kept = noted(&many);
        assert_eq!(kept.len(), MOST_NOTED);
        assert_eq!((kept[0], kept[MOST_NOTED - 1]), (99, 92));
    }

    #[test]
    fn this_version_speaks_at_most_two_numbers_one_after_the_other() {
        let newest = SPOKEN[0];
        assert!(SPOKEN == [newest] || SPOKEN == [newest, newest - 1]);
    }
}
