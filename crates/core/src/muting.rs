//! A muted repository: none of its notices interrupts the user (#701).
//!
//! A side repository need not notify as loudly as the one in hand. Muted, nothing of it is
//! shown as a notification (`notices.rs`): not a session that needs the user, not a finished
//! turn, a failure or a pull request's news, not a task of it removed by itself, nor a
//! schedule or a watch of it that paused. Below a repository, snoozing a session is the tool
//! (`snooze.rs`).
//!
//! - **Interruptions only.** A mute is about what interrupts, not about what waits: its
//!   sessions still count on the Dock and in the inbox (`inbox.rs`), are marked unread as
//!   ever, and are listed and drawn as before. Nothing of its agents is stopped, sent or held.
//! - **A column, not a key in the repository's file.** An older Swarmed on the same data would
//!   name a key it does not know to the user as a problem (`lenient.rs`); a column it reads
//!   past, and it notifies of the repository as before.
//! - **Not an event.** As a pin or a snooze, a mute is in the tree: the change is published as
//!   [`AgentEvent::TreeChanged`] on session 0, and another Swarmed sees the row change through
//!   the tree's fingerprint (`elsewhere.rs`).
//! - **The chats are never muted**: they have no repository, so muting their home is refused
//!   ([`Error::NoRepository`]), and a chat's notices are told by their levels alone.

use crate::Core;
use crate::agent::AgentEvent;
use crate::error::{Error, Result};

impl Core {
    /// Mutes the repository called `name`, or with `muted` false lets it notify again, and has
    /// every front end read the tree again. Muting one that is muted changes nothing. Refused
    /// for the chats' home, which is no repository ([`Error::NoRepository`]).
    pub fn project_mute(&self, name: &str, muted: bool) -> Result<()> {
        let project = self.project(name)?;
        if project.chats {
            return Err(Error::NoRepository);
        }
        self.store().project_set_muted(project.id, muted)?;
        self.live.publish_apart(AgentEvent::TreeChanged);
        Ok(())
    }
}
