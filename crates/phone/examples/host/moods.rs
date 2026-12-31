//! What the stand-in can be told to be like, to see what the app makes of a host that is so.

use swarmed_protocol::{Hello, Numbers, SPOKEN, Welcome};

use crate::VERSION;

/// How it treats every phone from now on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Mood {
    #[default]
    Usual,
    /// It speaks no number that the app does, as a Swarmed from long ago.
    Older,
    /// The same, as a Swarmed that has left this app behind.
    Newer,
    /// It speaks the number that the app does and a newer one, as a Swarmed that leaves this app behind
    /// at its next break.
    Ahead,
    /// It turns every call away, as a real host does that of a phone it never knew.
    Refuses,
    /// It says "try again" to whoever calls.
    Later,
    /// Its calls are answered with as much as a phone just has room for, and so is one of the files
    /// of its UI.
    Huge,
    /// It does what is pressed at once and answers it late, so that the app can be ended in between.
    /// What came of a press it says late too.
    Slow,
    /// It has no way for a phone to take itself off the list, as a Swarmed from before there was one.
    /// Notices for a phone whose app is closed or locked came later still, so it knows nothing of
    /// them either.
    Keeps,
    /// It gives out views and MCP apps without the list of what they may connect to, as a Swarmed from
    /// before that was sent to a phone.
    ListsNothing,
}

impl Mood {
    /// Whether it is one of a page alone.
    pub(crate) const fn needs_a_page(self) -> bool {
        matches!(self, Self::Huge | Self::Slow | Self::ListsNothing)
    }

    /// The one that `word` stands for, if it does for any.
    pub(crate) fn of(word: &str) -> Option<Self> {
        match word {
            "usual" => Some(Self::Usual),
            "older" => Some(Self::Older),
            "newer" => Some(Self::Newer),
            "ahead" => Some(Self::Ahead),
            "refuse" => Some(Self::Refuses),
            "later" => Some(Self::Later),
            "huge" => Some(Self::Huge),
            "slow" => Some(Self::Slow),
            "keep" => Some(Self::Keeps),
            "nolist" => Some(Self::ListsNothing),
            _ => None,
        }
    }

    /// What there is to say of it as it begins. Every link has ended then.
    pub(crate) const fn said(self) -> &'static str {
        match self {
            Self::Usual => "All is as usual again.",
            Self::Older => "This host is too old for the app from now on.",
            Self::Newer => "This host is too new for the app from now on.",
            Self::Ahead => {
                "This host is one break ahead of the app from now on, which still works with it."
            }
            Self::Refuses => "Every call is refused from now on.",
            Self::Later => "Every phone is told to try again later from now on.",
            Self::Huge => {
                "Every call is answered with 64 MB from now on, and so is the first script of the \
                 UI, which a phone asks for only if it does not have this UI yet."
            }
            Self::Slow => {
                "What is pressed is done at once and answered 20 seconds later from now on. What came \
                 of it is said 6 seconds after a phone asks."
            }
            Self::Keeps => {
                "A phone that would take itself off the list, or asks about its notices, hears that \
                 nothing is here from now on. It stays paired."
            }
            Self::ListsNothing => {
                "Views and MCP apps come without the header that lists what they may connect to from \
                 now on, and an app says itself that it is nothing. So they show as before, but for \
                 one that loads from an address: that gets nothing from there."
            }
        }
    }

    /// What a phone hears that is in.
    pub(crate) fn welcomes(self, ui: Option<String>) -> Hello {
        let Numbers { version, speaks } = self.numbers();
        Hello::Welcome(Welcome {
            version,
            speaks,
            ui,
        })
    }

    /// What a phone hears that pairs.
    pub(crate) fn pairs(self) -> Hello {
        Hello::Pair(self.numbers())
    }

    fn numbers(self) -> Numbers {
        let (version, speaks) = match self {
            Self::Older => ("0.0.1", vec![0]),
            Self::Newer => ("99.0.0", vec![u32::MAX]),
            Self::Ahead => ("98.0.0", vec![SPOKEN[0] + 1, SPOKEN[0]]),
            Self::Usual
            | Self::Refuses
            | Self::Later
            | Self::Huge
            | Self::Slow
            | Self::Keeps
            | Self::ListsNothing => (VERSION, SPOKEN.to_vec()),
        };
        Numbers {
            version: version.to_owned(),
            speaks,
        }
    }
}
