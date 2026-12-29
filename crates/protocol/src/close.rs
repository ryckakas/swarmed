//! Why a connection between a host and a phone app ended.

/// Why one side ended the connection, as the number that goes with its end.
///
/// The end carries this number and no words, so that it says nothing else of either side. Numbers
/// are only added, never given another meaning. One a side does not know says only that the
/// connection ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseCode {
    /// Nothing is wrong: the phone is done, or a side went away without a word.
    Done,
    /// The phone was paired once and is not any more: it was revoked, or took itself off the list. A
    /// phone the host never knew gets no connection that could end.
    NotPaired,
    /// The host cannot tell whether it knows the phone, or has no room for it now.
    TryAgain,
    /// The two have no protocol number in common.
    VersionsDoNotFit,
    /// The host stops answering phones: it quits, or its user turned the phone app off. Another
    /// Swarmed on the same data may take over within a few seconds.
    Going,
    /// The other side did not say what the protocol asks for, or not in time.
    NotUnderstood,
}

/// Every code, for finding one by its number.
const ALL: [CloseCode; 6] = [
    CloseCode::Done,
    CloseCode::NotPaired,
    CloseCode::TryAgain,
    CloseCode::VersionsDoNotFit,
    CloseCode::Going,
    CloseCode::NotUnderstood,
];

impl CloseCode {
    /// The number that goes with the connection's end.
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Self::Done => 0,
            Self::NotPaired => 1,
            Self::TryAgain => 2,
            Self::VersionsDoNotFit => 3,
            Self::Going => 4,
            Self::NotUnderstood => 5,
        }
    }

    /// The code a connection ended with, or none for a number this version does not know.
    #[must_use]
    pub fn from_number(number: u64) -> Option<Self> {
        ALL.into_iter()
            .find(|code| u64::from(code.number()) == number)
    }
}

#[cfg(test)]
mod tests {
    use super::{ALL, CloseCode};

    #[test]
    fn a_code_is_found_by_its_number_and_an_unknown_number_is_none() {
        for code in ALL {
            assert_eq!(CloseCode::from_number(u64::from(code.number())), Some(code));
        }
        assert_eq!(CloseCode::from_number(6), None);
        assert_eq!(CloseCode::from_number(1 << 40), None);
    }

    /// What a phone or a host out there already sends.
    #[test]
    fn a_number_never_gets_another_meaning() {
        assert_eq!(
            ALL.map(CloseCode::number),
            [0, 1, 2, 3, 4, 5],
            "add a number at the end instead"
        );
    }
}
