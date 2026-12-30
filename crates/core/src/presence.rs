//! Which Swarmed looks after what an earlier one left behind.
//!
//! Two can run on one data directory: the installed app beside one built for development, or
//! the app beside a command. To the second, a session that counts as busy and a stack it did
//! not start are the first one's work, not leftovers. So only the first to arrive settles
//! sessions when it starts and ends stacks it finds when it quits. It is known by a lock on a
//! file, which the system lets go of when the process ends, however it ends. A front end that
//! stays and arrived second takes the lock once it is free (`Core::notice_others`): from then on
//! it ends every stack when it quits, and an app shows the notices of what other processes run.
//! It also settles then what the first one left busy, as arriving first would have: the first
//! one, opened again, finds its place taken and settles nothing. The sessions whose agent runs,
//! here or in another Swarmed, are passed over. So is settled an action run in the background
//! that a Swarmed that went left un-ended (`action_runs.rs`). Taking the lock is published as
//! [`AgentEvent::TreeChanged`](crate::agent::AgentEvent::TreeChanged), so that what only the
//! house shows, such as the menu bar's icon ([`Core::house_here`]), shows there at once.
//!
//! Two kinds of front end stay ([`Core::set_stays`]): the app, which has a window and
//! [`arrive`](Core::arrive)s, and `swarmed serve`, which has none and
//! [`arrive_without_window`](Core::arrive_without_window)s. Each keeps house when it is first,
//! and takes the house once it is free. Only one with a window shows notices, and says so in
//! the locks of the agents it runs (`elsewhere.rs`), so that an app keeping house beside
//! `swarmed serve` shows the notices of `serve`'s agents.

use std::fs::{File, TryLockError};
use std::sync::atomic::Ordering;

use crate::error::Result;
use crate::{Core, lock};

impl Core {
    /// Says a front end with a window, such as the app, has started: sessions left busy by a
    /// Swarmed that ended in the middle of a turn are put back to idle, unless another Swarmed
    /// is running on the same data, whose sessions they may be. Says how many there were.
    /// Worktrees that removals moved aside and did not see deleted are deleted.
    pub fn arrive(&self) -> Result<usize> {
        // A window shows notices, and says so in the locks on the sessions it runs, so that
        // another Swarmed does not show them too; and it shows an interactive helper's terminal.
        self.live.window.store(true, Ordering::Relaxed);
        self.arrive_without_window()
    }

    /// Says a front end with no window, such as `swarmed serve`, has started: as
    /// [`arrive`](Core::arrive), it keeps house if it is first, settling what was left busy,
    /// and, as one that stays ([`Core::set_stays`]), takes the house once it is free
    /// (`Core::notice_others`). The locks of the agents it runs do not say it shows their
    /// notices, so an app that keeps house beside it shows them. It starts no interactive
    /// helper, having no terminal to show it in (`helpers.rs`).
    pub fn arrive_without_window(&self) -> Result<usize> {
        if self.keeps_house()? {
            self.finish_removals();
            self.sessions_settle()
        } else {
            Ok(0)
        }
    }

    /// Ends the setups, hooks, stacks, browsers and devices Swarmed leaves behind when it quits:
    /// the setups and the `commit` and `push` hooks it runs (`publish_hooks.rs`), and every
    /// stack, browser and device if this Swarmed keeps house, and otherwise only the ones it
    /// started itself. The built-in repolore's page goes too, which only the house starts, and
    /// so do the actions it runs in the background (`action_runs.rs`), which only the one that
    /// started them holds, the dictation it runs (`dictation.rs`), and the pairing of a phone app
    /// that a window has open (`phone_settings.rs`). The agents' navigations it holds fail first,
    /// which Chrome would let through once its connections go (`browser/hold.rs`). Before any of it
    /// goes what keeps this Mac awake (`keep_awake.rs`), so that nothing slow after it does so for
    /// longer. The phones are told right after that (`remote_access.rs`), and that is waited for
    /// beside all the rest, for a second at most. So is an agent's new version that Homebrew is
    /// putting in place, for twenty at most, after which Homebrew is left to finish by itself
    /// (`agent_upkeep.rs`); any other update of an agent ends.
    pub async fn leave(&self) {
        self.keep_awake.leave();
        // Begun before the rest, some of which holds this thread up.
        let phones_told = self.phones_leave();
        tokio::join!(
            phones_told,
            self.upkeep_leave(),
            self.leave_nothing_behind()
        );
    }

    /// Ends what [`Core::leave`] says.
    async fn leave_nothing_behind(&self) {
        lock(&self.session_tools).take();
        lock(&self.git_hooks).take();
        self.browsers_hold_leave().await;
        // The microphone goes off with the window that asked for it, and a phone's pairing code is
        // void with the one that shows it.
        self.dictate_stop();
        self.phone_pairing_leave();
        self.repolore_page_leave();
        // A setup under way goes first: it would start its stack once done. So does a `commit` or
        // `push` hook, which may be using that stack.
        tokio::join!(self.setups_stop_all(), self.publish_hooks_stop_all());
        let first = lock(&self.house).is_some();
        if first {
            tokio::join!(
                self.stacks_stop_all(),
                self.browsers_stop_all(),
                self.devices_stop_all(),
                self.action_runs_stop_started()
            );
        } else {
            tokio::join!(
                self.stacks_stop_started(),
                self.browsers_stop_started(),
                self.devices_stop_started(),
                self.action_runs_stop_started()
            );
        }
    }

    /// Whether a Swarmed keeps house now, this one or another, without taking that place: one
    /// is there to send schedules and continuations (`schedules.rs`, `continuation.rs`).
    #[must_use]
    pub fn house_kept(&self) -> bool {
        lock(&self.house).is_some() || crate::elsewhere::held_elsewhere(&self.house_lock())
    }

    /// Whether this process keeps house now, without taking that place if nobody does: what
    /// only the house shows, such as the menu bar's icon ([`Core::menu_bar_icon_shown`]),
    /// shows here. A front end that stays and arrived second takes the house at a look once
    /// the first has gone, and says so with
    /// [`AgentEvent::TreeChanged`](crate::agent::AgentEvent::TreeChanged)
    /// (`Core::notice_others`).
    #[must_use]
    pub fn house_here(&self) -> bool {
        lock(&self.house).is_some()
    }

    /// The file whose lock says which Swarmed keeps house.
    fn house_lock(&self) -> std::path::PathBuf {
        self.paths.data_dir.join("run").join("first.lock")
    }

    /// Whether this is the Swarmed that arrived first, taking that place if nobody has it.
    pub(crate) fn keeps_house(&self) -> Result<bool> {
        let mut house = lock(&self.house);
        if house.is_some() {
            return Ok(true);
        }
        let path = self.house_lock();
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let file = File::create(path)?;
        match file.try_lock() {
            Ok(()) => {
                *house = Some(file);
                Ok(true)
            }
            Err(TryLockError::WouldBlock) => Ok(false),
            Err(TryLockError::Error(error)) => Err(error.into()),
        }
    }
}
