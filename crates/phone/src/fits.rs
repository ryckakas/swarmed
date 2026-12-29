//! Which of this app and a host has to be updated, and whether there is still time for that.

use swarmed_protocol::{self as protocol, SPOKEN};

use crate::phone::Side;

/// How this app and a host fit together by the protocol numbers they speak.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// Neither has to be updated.
    Fits,
    /// The two work together, and stop once the other side is updated often enough: so this one has
    /// to be updated in time.
    Behind(Side),
    /// The two do not work together before this side is updated.
    Apart(Side),
}

/// How a host that `speaks` these numbers fits this version of the app.
///
/// The app keeps the numbers and asks this each time it shows the host: the answer is another one
/// after an update of the app.
#[must_use]
pub fn fit(speaks: &[u32]) -> Fit {
    fit_of(SPOKEN, speaks)
}

/// How a host that speaks `host` fits an app that speaks `app`.
fn fit_of(app: &[u32], host: &[u32]) -> Fit {
    match protocol::fit(app, host) {
        protocol::Fit::Fits => Fit::Fits,
        protocol::Fit::Behind(older) => Fit::Behind(older.into()),
        protocol::Fit::Apart(older) => Fit::Apart(older.into()),
    }
}

#[cfg(test)]
mod tests {
    use swarmed_protocol::SPOKEN;

    use super::{Fit, fit, fit_of};
    use crate::phone::Side;

    #[test]
    fn it_names_the_side_that_has_to_be_updated() {
        for (host, app, fits) in [
            (&[1][..], &[1][..], Fit::Fits),
            (&[2, 1], &[2, 1], Fit::Fits),
            (&[3], &[3, 2], Fit::Fits),
            (&[2, 1], &[1], Fit::Behind(Side::App)),
            (&[3, 2], &[2, 1], Fit::Behind(Side::App)),
            (&[1], &[2, 1], Fit::Behind(Side::Host)),
            (&[2, 1], &[3, 2], Fit::Behind(Side::Host)),
            (&[3, 2], &[1], Fit::Apart(Side::App)),
            (&[3], &[2, 1], Fit::Apart(Side::App)),
            (&[1], &[3, 2], Fit::Apart(Side::Host)),
            (&[], &[1], Fit::Apart(Side::Host)),
        ] {
            assert_eq!(fit_of(app, host), fits, "host {host:?}, app {app:?}");
        }
    }

    #[test]
    fn a_host_is_held_to_what_this_version_speaks() {
        let next = SPOKEN[0] + 1;
        assert_eq!(fit(SPOKEN), Fit::Fits);
        assert_eq!(fit(&[next, SPOKEN[0]]), Fit::Behind(Side::App));
        assert_eq!(fit(&[next]), Fit::Apart(Side::App));
        assert_eq!(fit(&[0]), Fit::Apart(Side::Host));
    }
}
