//! Who calls: a device the user paired, and by which way in it came.
//!
//! **Whether shells are served to it is asked here and nowhere else** ([`Caller::shells`]):
//! terminals, Claude Code's screens, and the tasks' browsers and emulators. To a browser they are
//! while the user has `remote_shell` on, and to a phone never, whatever that setting says. The
//! answer goes into the `shell` that `table.rs` and `kept.rs` ask for.

/// A paired device that asks for something, once it is known to be one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Caller {
    /// A browser, over HTTP.
    Browser {
        /// Its id in the list of paired devices.
        device: i64,
        /// Whether `remote_shell` was on as it asked.
        shell: bool,
    },
    /// A phone app, over iroh.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "a phone's requests are not taken yet (#859)")
    )]
    Phone {
        /// Its id in the list of paired devices.
        device: i64,
    },
}

impl Caller {
    /// Its id in the list of paired devices, which what it is handed is kept with.
    pub(crate) const fn device(self) -> i64 {
        match self {
            Self::Browser { device, .. } | Self::Phone { device } => device,
        }
    }

    /// Whether shells are served to it.
    pub(crate) const fn shells(self) -> bool {
        match self {
            Self::Browser { shell, .. } => shell,
            Self::Phone { .. } => false,
        }
    }
}
