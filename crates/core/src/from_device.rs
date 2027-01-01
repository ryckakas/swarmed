//! What a paired device may not choose: a supervision in which the agent asks nothing.
//!
//! **The rule:** no paired device puts a session in one, neither a browser nor the phone app,
//! whatever `remote_shell` says. Only the Mac itself does, in its window or on its command line.
//! What the user chose there holds: a session in one stays in it, and a device sends it messages as
//! before. That is all the rule holds: it keeps nobody who has the device from having commands run
//! on the Mac (see below).
//!
//! Which supervision that is on which agent, [`asks_nothing`] alone says: Bypass on every agent, and
//! Auto on one that has no judgement of its own there (`agent_setup::in_auto`), an agent the
//! user set up by hand among them. Every check below goes through it. Ask is open on every agent.
//!
//! [`Core::from_device`] has the commands of the core that could put a session in one, by their
//! own names. Each does what the core's own does, but for this:
//!
//! - **A start in one is refused** ([`FromDevice::session_new`], [`FromDevice::task_start`]),
//!   before anything is made. What was asked counts, not what the session would start in: a role
//!   that holds a supervision keeps the one asked for (`supervision_before_role`), and the sessions
//!   its agent starts later get that one.
//! - **No session is put in one** ([`FromDevice::session_configure`]), nor taken from one such to
//!   another. A session that is in it keeps it while a device changes its model or its effort, and
//!   can be taken out of it, which then holds. Whether it is in it, and still on the agent this was
//!   decided for, is looked at as the change is written, in one statement: what the user takes away
//!   on the Mac at that very moment is not put back, by this process or another, and a session they
//!   put on another agent is looked at again.
//! - **A plan approved from a device goes on in Ask where its session would go on in one**
//!   ([`FromDevice::session_allow`]): in the default supervision, or in the one its role hands the
//!   plan on in. An answer to it ([`FromDevice::session_answer`]) leaves the session in plan mode,
//!   as it does on the Mac, but where its role hands the plan on: that session goes on as after an
//!   approval, by the same rule.
//! - **A schedule or a watch whose sessions start in one is not made by a device's yes**
//!   ([`FromDevice::config_answer`]). The proposal stays open for the Mac, and a no works.
//!
//! [`supervision_from_device`] says what a supervision comes to on a device. `swarmed-serve` gives
//! it the default one in the settings, so that what a device starts by itself starts in it. That is
//! one value for all agents, as for Claude Code: what Auto comes to on another is for the page to
//! show (`supervisionTaken` in the UI), and what gets past it is refused here.
//!
//! **It is decided on the typed value, never on the JSON a device sent**, which writes the same
//! value in several ways: serde also reads a struct from a list and an enum from an object.
//!
//! **What this does not do** is in `SECURITY.md`. A device answers each request itself, and types
//! into a shell while `remote_shell` is on. A command an agent runs can start sessions in any
//! supervision: `swarmed` in its shell counts as the Mac. A session an agent starts gets what its
//! starter was started in, without what its role holds it in (`Core::supervision_without_role`):
//! one that the user started in Bypass as a planner is held in plan mode, and starts others in
//! Bypass, also when a device's message has it do so. A plan an architect approves goes on by the
//! Mac's settings. Remote Control, which a device turns on with `/rc`, lets claude.ai change a
//! session's mode unseen. And Ask holds only as far as the agent keeps to it.
//!
//! A new command that puts a session in a supervision goes in here. The tests in `swarmed-serve`
//! (`tests/bypass.rs`) hold what is served to that, as far as they say there.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::agent::{AgentCommand, Auth, InAuto, Supervision};
use crate::agent_setup::{in_auto, name_of};
use crate::deciding::DecidedBy;
use crate::error::{Error, Result};
use crate::hooks::OutputSink;
use crate::sessions::{Session, SessionOptions, SessionSettings, Still};
use crate::starting::{FirstSession, SetupGoing, TaskStarted};
use crate::tasks::NewTaskOptions;
use crate::{Core, DEFAULT_AGENT};

/// The core as a paired device drives it, where that differs from the Mac itself.
#[derive(Debug, Clone, Copy)]
pub struct FromDevice<'a> {
    core: &'a Arc<Core>,
}

/// Whether `agent`, by its id, asks nothing in `supervision`: the one place that says what falls
/// under the rule.
pub(crate) fn asks_nothing(agent: &str, supervision: Supervision) -> bool {
    match supervision {
        Supervision::Bypass => true,
        Supervision::Auto => in_auto(agent) == InAuto::AsksNothing,
        Supervision::Ask | Supervision::Plan => false,
    }
}

/// What `wanted`, the supervision a session of `agent` would start or go on in on the Mac, is on a
/// paired device: Ask for one in which that asks nothing, else itself.
///
/// Ask suits every agent: one with modes of its own is put in one that reads or asks, and one
/// without has each of its requests shown.
#[must_use]
pub fn supervision_from_device(agent: &str, wanted: Supervision) -> Supervision {
    if asks_nothing(agent, wanted) {
        Supervision::Ask
    } else {
        wanted
    }
}

/// Refuses `supervision` for a session on `agent`, the default one for `None`, if that would ask
/// nothing in it ([`Error::AsksNothingFromDevice`]).
pub(crate) fn refuse_unasked(agent: Option<&str>, supervision: Supervision) -> Result<()> {
    let agent = agent.unwrap_or(DEFAULT_AGENT);
    if asks_nothing(agent, supervision) {
        return Err(refusal(agent, supervision));
    }
    Ok(())
}

/// The refusal of `supervision`, in which `agent` asks nothing, by the names users see.
fn refusal(agent: &str, supervision: Supervision) -> Error {
    let mode = match supervision {
        Supervision::Bypass => "Never ask",
        _ => "Auto mode",
    };
    Error::AsksNothingFromDevice {
        mode,
        supervision: supervision.as_str(),
        agent: name_of(agent).to_owned(),
    }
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
        refuse_unasked(options.agent.as_deref(), options.supervision)?;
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
        let asked = &first.options;
        refuse_unasked(asked.agent.as_deref(), asked.supervision)?;
        self.core
            .task_start(project, name, options, first, auth, sink)
            .await
    }

    /// Changes a session's settings as [`Core::session_configure`] does. A supervision in which
    /// its agent asks nothing is refused ([`Error::AsksNothingFromDevice`]), with nothing changed,
    /// unless the session is in it already.
    pub fn session_configure(self, id: i64, settings: &SessionSettings) -> Result<Session> {
        let agent = self.core.session(id)?.agent;
        let unasked = asks_nothing(&agent, settings.supervision);
        let still = Still {
            agent: &agent,
            supervised: unasked,
        };
        match self.core.session_configure_still(id, settings, still)? {
            Some(changed) => Ok(changed),
            None if unasked => Err(refusal(&agent, settings.supervision)),
            // The Mac put it on another agent meanwhile, which may ask nothing in this one.
            None => self.session_configure(id, settings),
        }
    }

    /// Lets a pending permission request go ahead as [`Core::session_allow`] does. A plan approved
    /// this way goes on in what the Mac has it go on in as that is on a device
    /// ([`supervision_from_device`]).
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
    use crate::CLAUDE;
    use crate::commands::tests::with_a_session_in_bypass;

    const ALL: [Supervision; 4] = [
        Supervision::Ask,
        Supervision::Auto,
        Supervision::Plan,
        Supervision::Bypass,
    ];

    /// Those that ask in Auto, and those that do not or are not known to.
    const ASKING: [&str; 3] = [CLAUDE, "codex", "cursor"];
    const UNASKED: [&str; 4] = ["opencode", "antigravity", "grok", "goose"];

    #[test]
    fn bypass_asks_nothing_on_every_agent_and_auto_on_one_not_known_to_ask_in_it() {
        let unasked = |agent: &str| ALL.map(|supervision| asks_nothing(agent, supervision));
        for agent in ASKING {
            assert_eq!(unasked(agent), [false, false, false, true], "{agent}");
        }
        for agent in UNASKED {
            assert_eq!(unasked(agent), [false, true, false, true], "{agent}");
        }
    }

    #[test]
    fn on_a_device_one_that_asks_nothing_comes_to_ask_and_any_other_is_itself() {
        let (ask, auto, plan) = (Supervision::Ask, Supervision::Auto, Supervision::Plan);
        let there = |agent: &str| ALL.map(|wanted| supervision_from_device(agent, wanted));
        for agent in ASKING {
            assert_eq!(there(agent), [ask, auto, plan, ask], "{agent}");
        }
        for agent in UNASKED {
            assert_eq!(there(agent), [ask, ask, plan, ask], "{agent}");
        }
    }

    #[test]
    fn a_device_is_told_which_mode_it_is_on_which_agent_and_where_to_choose_it() {
        let said = |agent: Option<&str>, supervision: Supervision| {
            let refused = refuse_unasked(agent, supervision);
            refused.expect_err("asks nothing").to_string()
        };
        assert_eq!(
            said(None, Supervision::Bypass),
            "\"Never ask\" (`bypass`), in which Claude Code asks nothing, can be chosen only on the \
             Mac itself: nothing was changed"
        );
        assert_eq!(
            said(Some("grok"), Supervision::Auto),
            "\"Auto mode\" (`auto`), in which Grok Build asks nothing, can be chosen only on the \
             Mac itself: nothing was changed"
        );
        let by_hand = said(Some("goose"), Supervision::Auto);
        assert!(by_hand.contains("in which goose asks nothing"), "{by_hand}");
        assert!(refuse_unasked(None, Supervision::Auto).is_ok());
    }

    /// The Mac can put a session that has not begun on another agent just after a device's change
    /// was looked at: Auto, which was fine on Claude Code, is then not written.
    #[test]
    fn what_was_decided_for_one_agent_is_not_written_once_the_session_is_on_another() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (core, session) = with_a_session_in_bypass(dir.path());
        let auto = SessionSettings {
            supervision: Supervision::Auto,
            ..SessionSettings::of(&session)
        };
        let configured = |agent: &str| {
            let still = Still {
                agent,
                supervised: false,
            };
            let changed = core.session_configure_still(session.id, &auto, still);
            changed.expect("asks").map(|now| now.supervision)
        };
        core.store()
            .session_set_agent(session.id, "grok")
            .expect("puts it there");
        assert_eq!(configured(CLAUDE), None);
        let now = core.session(session.id).expect("reads").supervision;
        assert_eq!(now, Supervision::Bypass);
        assert_eq!(configured("grok"), Some(Supervision::Auto));
    }
}
