//! What a paired device may not choose: a supervision in which the agent asks nothing.
//!
//! **The rule:** no paired device puts a session in one, neither a browser nor the phone app,
//! whatever `remote_shell` says. Only the Mac itself does, in its window or on its command line.
//! Whoever got hold of a paired device could else have anything run on the Mac without a single
//! question. What the user chose on the Mac holds: a session in one stays in it, and a device
//! sends it messages as before.
//!
//! Which supervision that is on which agent, [`asks_nothing`] alone says: Bypass, on every agent.
//! Every check below goes through it.
//!
//! [`Core::from_device`] has the commands of the core that could put a session in one, by their
//! own names. Each does what the core's own does, but for this:
//!
//! - **A start in one is refused** ([`FromDevice::session_new`], [`FromDevice::task_start`]),
//!   before anything is made. What was asked counts, not what the session would start in: a role
//!   that holds a supervision keeps the one asked for (`supervision_before_role`), and the sessions
//!   its agent starts later get that one.
//! - **No session is put in one** ([`FromDevice::session_configure`]). A session that is in it
//!   keeps it while a device changes its model or its effort, and can be taken out of it, which
//!   then holds. Whether it is in it is looked at as the change is written, in one statement: what
//!   the user takes away on the Mac at that very moment is not put back, by this process or
//!   another.
//! - **A plan approved from a device goes on in Ask where new sessions start in one**
//!   ([`FromDevice::session_allow`]), as it does where they start in plan mode. An answer to it
//!   ([`FromDevice::session_answer`]) leaves the session in plan mode, as it does on the Mac.
//! - **A schedule or a watch whose sessions start in one is not made by a device's yes**
//!   ([`FromDevice::config_answer`]). The proposal stays open for the Mac, and a no works.
//!
//! [`default_from_device`] says what the default supervision is on a device. `swarmed-serve` gives
//! it to one in the settings, so that what a device starts by itself starts in it.
//!
//! **It is decided on the typed value, never on the JSON a device sent**, which writes the same
//! value in several ways: serde also reads a struct from a list and an enum from an object.
//!
//! **What this does not do** is in `SECURITY.md`: a device answers each request itself, types into
//! a shell while `remote_shell` is on, and can choose Auto, in which some agents ask nothing
//! either. And what agents start and approve by themselves follows the Mac's settings.
//!
//! A new command that puts a session in a supervision goes in here. The tests in `swarmed-serve`
//! (`tests/bypass.rs`) hold what is served to that.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::agent::{AgentCommand, Auth, Supervision};
use crate::deciding::DecidedBy;
use crate::error::{Error, Result};
use crate::hooks::OutputSink;
use crate::sessions::{Session, SessionOptions, SessionSettings};
use crate::starting::{FirstSession, SetupGoing, TaskStarted};
use crate::tasks::NewTaskOptions;
use crate::{CLAUDE, Core};

/// The core as a paired device drives it, where that differs from the Mac itself.
#[derive(Debug, Clone, Copy)]
pub struct FromDevice<'a> {
    core: &'a Arc<Core>,
}

/// Whether an agent asks nothing in `supervision`, on `agent`, its id: the one place that says
/// what falls under the rule. Bypass does on every agent, and nothing else on any.
pub(crate) const fn asks_nothing(_agent: &str, supervision: Supervision) -> bool {
    matches!(supervision, Supervision::Bypass)
}

/// What `default`, the supervision new sessions start in on the Mac, is on a paired device for a
/// session of `agent`: Ask for one in which that asks nothing, else itself.
///
/// Ask suits every agent: one with modes of its own is put in one that reads or asks, and one
/// without has each of its requests shown.
#[must_use]
pub const fn default_from_device(agent: &str, default: Supervision) -> Supervision {
    if asks_nothing(agent, default) {
        Supervision::Ask
    } else {
        default
    }
}

/// Refuses a session as `options` ask for it if its agent, Claude Code if none is named, would
/// ask nothing in it.
fn refuse_start(options: &SessionOptions) -> Result<()> {
    let agent = options.agent.as_deref().unwrap_or(CLAUDE);
    if asks_nothing(agent, options.supervision) {
        return Err(Error::AsksNothingFromDevice);
    }
    Ok(())
}

impl Core {
    /// The core for what a paired device asks: it can put no session in a
    /// supervision in which its agent asks nothing.
    #[must_use]
    pub const fn from_device(self: &Arc<Self>) -> FromDevice<'_> {
        FromDevice { core: self }
    }
}

impl FromDevice<'_> {
    /// Creates a session as [`Core::session_new`] does. One whose agent would ask nothing is
    /// refused ([`Error::AsksNothingFromDevice`]), with a role too.
    pub fn session_new(
        self,
        project: &str,
        task: &str,
        options: &SessionOptions,
    ) -> Result<Session> {
        refuse_start(options)?;
        self.core.session_new(project, task, options)
    }

    /// Starts a task as [`Core::task_start`] does. One whose first session's agent would ask
    /// nothing is refused ([`Error::AsksNothingFromDevice`]) before anything is made. Must be
    /// called from within a tokio runtime.
    pub async fn task_start(
        self,
        project: &str,
        name: &str,
        options: NewTaskOptions<'_>,
        first: FirstSession,
        auth: Auth,
        sink: OutputSink<'_>,
    ) -> Result<(TaskStarted, SetupGoing)> {
        refuse_start(&first.options)?;
        self.core
            .task_start(project, name, options, first, auth, sink)
            .await
    }

    /// Changes a session's settings as [`Core::session_configure`] does. A supervision in which
    /// its agent asks nothing is refused ([`Error::AsksNothingFromDevice`]), with nothing changed,
    /// unless the session is in it already.
    pub fn session_configure(self, id: i64, settings: &SessionSettings) -> Result<Session> {
        let agent = self.core.session(id)?.agent;
        if !asks_nothing(&agent, settings.supervision) {
            return self.core.session_configure(id, settings);
        }
        let changed = self.core.session_configure_as_supervised(id, settings)?;
        changed.ok_or(Error::AsksNothingFromDevice)
    }

    /// Lets a pending permission request go ahead as [`Core::session_allow`] does. A plan approved
    /// this way goes on in the default supervision as it is on a device ([`default_from_device`]).
    pub fn session_allow(self, id: i64, request_id: &str) -> Result<()> {
        let request_id = request_id.to_string();
        self.decide(id, AgentCommand::Allow { request_id })
    }

    /// Answers the questions of a pending request as [`Core::session_answer`] does.
    pub fn session_answer(
        self,
        id: i64,
        request_id: &str,
        answers: BTreeMap<String, String>,
    ) -> Result<()> {
        let request_id = request_id.to_string();
        self.decide(
            id,
            AgentCommand::Answer {
                request_id,
                answers,
            },
        )
    }

    /// Answers a change an agent proposed as [`Core::config_answer`] does. A yes to a schedule or
    /// a watch that starts sessions whose agent asks nothing is refused
    /// ([`Error::AsksNothingFromDevice`]): nothing is made, and the proposal stays open.
    pub fn config_answer(self, request_id: &str, accepted: bool) -> Result<()> {
        self.core.config_answer_from_device(request_id, accepted)
    }

    fn decide(self, id: i64, command: AgentCommand) -> Result<()> {
        self.core.decide(id, command, DecidedBy::Device).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AGENTS: [&str; 3] = [CLAUDE, "codex", "grok"];

    #[test]
    fn a_default_of_bypass_asks_on_a_device_and_any_other_is_itself_there() {
        for agent in AGENTS {
            let bypass = default_from_device(agent, Supervision::Bypass);
            assert_eq!(bypass, Supervision::Ask);
            let others = [Supervision::Ask, Supervision::Auto, Supervision::Plan];
            assert_eq!(others.map(|it| default_from_device(agent, it)), others);
        }
    }

    #[test]
    fn a_device_is_told_which_mode_it_is_and_where_to_choose_it() {
        let said = Error::AsksNothingFromDevice.to_string();
        for part in [
            "Never ask",
            "`bypass`",
            "only on the Mac",
            "nothing was changed",
        ] {
            assert!(said.contains(part), "{said}");
        }
    }
}
