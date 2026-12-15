//! A session a usage limit stopped, going on at once on another account of its agent's.
//!
//! A turn a usage limit refused leaves the work where it stopped. It can wait for the limit to
//! reset (`continuation.rs`), or, with `Settings::switch_account_after_limit`, go on now on
//! another account (`accounts.rs`): off unless the user turns it on, and with it off nothing
//! here happens.
//!
//! - **What a switch makes.** A fork of the stopped session ([`Core::fork_to`]), in the same
//!   task and on the same agent, on the account chosen: its conversation is carried to the new
//!   agent as text with the first message (`fork::carried`), and that message is
//!   [`crate::CONTINUE_MESSAGE`], sent first in its queue as a continuation sends it
//!   (`at_reset`). It is titled after its source and its account. The first session is left as
//!   it is; the fork does not take its place in the sidebar. Both conversations say so:
//!   [`AgentEvent::AccountSwitched`] in the first, naming the new session, and
//!   [`AgentEvent::SwitchedFrom`] in the fork.
//! - **Who it works for.** A switch's fork, unlike one the user makes, takes the first
//!   session's place under the session that one worked for ([`Core::parent_handed_on`]): it
//!   works for it from its start, its agent told so as it starts, and the first works for
//!   nobody from then on, so that as many work for the parent as before. The parent's agent
//!   is sent one message in the fork's name, written by Swarmed: which session a usage limit
//!   stopped, where its work goes on, on which account, and that that one works for it now.
//! - **Which account.** Of the agent's accounts and its main one, which counts as one of them
//!   under [`MAIN_ACCOUNT`], in name order, the stopped session's own skipped: the first not
//!   known to be at a limit. Known from what was last heard of each, never by asking
//!   (`account_usage.rs`): any of its limits reached and not yet reset, one model's weekly
//!   limit too, with nothing to pay past it, or a refusal one of its sessions recorded whose
//!   reset is still to come. An account with no figures is tried. Counting one model's limit
//!   and the refusals keeps two accounts that are both at a limit from handing the work back
//!   and forth: the account that refused is known to be at its limit from then on.
//! - **None free.** The first session's conversation says so ([`AgentEvent::AccountSwitched`]
//!   with no session), and it waits for its reset as before, if `continue_after_limit` is on.
//! - **With `continue_after_limit` on too, switching comes first**, and the work is never done
//!   twice. The first session's continuation stands until the fork's first turn has ended, and
//!   does not go while that turn is under way (`continuation.rs`); it is dropped once that
//!   turn ends well, or is refused by a limit of its own account, since the fork then carries
//!   the work with a continuation or a switch of its own ([`after_turn`]). A turn that ends in
//!   any other error, as one on an account never signed in does, leaves it standing, and the
//!   first session says that the switch did not take, naming the account
//!   ([`AgentEvent::SwitchFailed`]).
//! - **A switch that fails** before the fork goes on, its account's figures unreadable or the
//!   fork not made, says so the same way, leaves the continuation standing, and is not tried
//!   again: its mark was taken before it was tried.
//! - **Marked where the refusal is heard, made by the house.** The Swarmed whose agent was
//!   refused marks the session with the limit's reset (`switch_until`, in the database, so that
//!   another Swarmed sees it). The Swarmed that keeps house (`presence.rs`) makes the switch
//!   ([`Core::switch_due`], from `follow_resets`), once the refused turn has ended, a few
//!   seconds apart for sessions one limit stopped. A mark whose reset has passed is dropped:
//!   the session's own account is free again, and its continuation, if any, goes on there.
//!   Marks found once the setting was turned off are dropped. With no account but the
//!   session's own, nothing is marked. The command line marks, and never switches: the app
//!   does.
//! - **Written to again** while its account is still at a limit, the first session is refused
//!   again, and its work goes on in another fork, on the next account free.
//! - **Cancelled by whatever says the user is back**, as a continuation is: a message to the
//!   session, Stop, closing or deleting it, removing its task.
//! - **Only where there are limits to switch from:** only Claude Code reports a refusal with
//!   its reset, and only Claude Code has accounts.
//! - **Out of agents' reach:** `configure` cannot turn it on, not even as a proposal: it starts
//!   agents by itself, and the rest of the work is paid by another subscription.

use std::sync::Mutex;

use rusqlite::{OptionalExtension, params};

use crate::account_usage::{seconds_now, window_reached};
use crate::accounts::{AccountChoice, MAIN_ACCOUNT};
use crate::agent::AgentEvent;
use crate::continuation::{self, refused_until_reset};
use crate::error::{Error, Result};
use crate::fork::Fork;
use crate::paths::Paths;
use crate::sessions::{Live, Session, event_from_json, is_busy_status};
use crate::settings::Settings;
use crate::store::Store;
use crate::{AccountUsage, Core, lock};

/// How many of an account's latest usage reports are looked through for a refusal whose reset
/// is still to come.
const REPORTS_LOOKED_AT: i64 = 20;

/// Whether `usage`, as last heard, says the account is at a limit at `now`: a window used up
/// that has not reset yet, one model's weekly one too, with no extra usage to pay past it.
fn at_a_limit(usage: &AccountUsage, now: i64) -> bool {
    if usage.extra_can_pay(now) {
        return false;
    }
    let to_reset = |window: &&crate::UsageWindow| window.resets_at.is_some_and(|at| at > now);
    usage.windows.iter().filter(to_reset).any(window_reached)
}

/// The accounts a switch from `own` may go to, by name, the main one as [`MAIN_ACCOUNT`], in
/// the order they are tried: name order, `own` left out.
fn candidates(own: Option<&str>, accounts: Vec<String>) -> Vec<String> {
    let own = own.unwrap_or(MAIN_ACCOUNT);
    let mut names = accounts;
    names.push(MAIN_ACCOUNT.to_string());
    names.sort();
    names.retain(|name| name != own);
    names
}

/// The account named `name` as a session keeps it: `None` for the main one.
fn kept_as(name: String) -> Option<String> {
    (name != MAIN_ACCOUNT).then_some(name)
}

/// The title of the session the work of a session titled `title` on account `own`, `None` for
/// the main one, goes on in on `account`: its own, without the account a switch named it
/// after, and with the new one.
fn switch_title(title: &str, own: Option<&str>, account: &str) -> String {
    let own = format!(" (on {})", own.unwrap_or(MAIN_ACCOUNT));
    let title = title.strip_suffix(&own).unwrap_or(title);
    if title.is_empty() {
        format!("On {account}")
    } else {
        format!("{title} (on {account})")
    }
}

/// What the agent of the session a stopped one worked for is told when the work goes on in
/// session `fork` on account `name`, which works for it from then on.
fn told_parent(source: &Session, fork: i64, name: &str) -> String {
    let title = if source.title.is_empty() {
        "untitled"
    } else {
        &source.title
    };
    let on = if name == MAIN_ACCOUNT {
        "the main account".to_string()
    } else {
        format!("account {name}")
    };
    format!(
        "This is Swarmed, not this session's agent. A usage limit stopped session {} \
         (\"{title}\"), which worked for you. Its work goes on here, in session {fork}, on {on}, \
         and session {fork} works for you now in its place.",
        source.id
    )
}

impl Store {
    /// Marks session `id` to go on on another account while the limit that stopped it is
    /// still to reset, at `until`; a later reset already marked stays.
    fn session_mark_switch(&self, id: i64, until: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET switch_until = MAX(COALESCE(switch_until, 0), ?2) \
             WHERE id = ?1",
            params![id, until],
        )?;
        Ok(())
    }

    /// Takes session `id`'s mark off, and says whether it had one: one cancelled or taken
    /// since it was listed, here or in another Swarmed, is not taken twice.
    fn session_take_switch(&self, id: i64) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE sessions SET switch_until = NULL WHERE id = ?1 AND switch_until IS NOT NULL",
            params![id],
        )?;
        Ok(changed > 0)
    }

    /// Takes every session's mark off: switching was turned off since they were made.
    fn switches_drop_all(&self) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET switch_until = NULL WHERE switch_until IS NOT NULL",
            [],
        )?;
        Ok(())
    }

    /// The open sessions of current tasks marked to go on on another account, each with the
    /// reset it is marked until, the one stopped first first.
    fn switches_marked(&self) -> Result<Vec<(i64, i64)>> {
        let sql = "SELECT s.id, s.switch_until FROM sessions s JOIN tasks t ON t.id = s.task_id \
                   WHERE s.switch_until IS NOT NULL AND s.closed_at IS NULL \
                   AND t.archived_at IS NULL ORDER BY s.switch_until, s.id";
        let mut statement = self.conn.prepare(sql)?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Notes that session `source`'s work went on in session `fork`, whose first turn says
    /// whether `source` still goes on at its reset.
    fn session_set_switched_to(&self, source: i64, fork: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET switched_to = ?2 WHERE id = ?1",
            params![source, fork],
        )?;
        Ok(())
    }

    /// The session whose work went on in session `fork`, if one waits for its first turn to
    /// end, and that it no longer does: taken once, here or in another Swarmed.
    fn switch_source_taken(&self, fork: i64) -> Result<Option<i64>> {
        let sql = "SELECT id FROM sessions WHERE switched_to = ?1";
        let source: Option<i64> = self
            .conn
            .query_row(sql, params![fork], |row| row.get(0))
            .optional()?;
        let Some(source) = source else {
            return Ok(None);
        };
        let taken = self.conn.execute(
            "UPDATE sessions SET switched_to = NULL WHERE id = ?1 AND switched_to = ?2",
            params![source, fork],
        )?;
        Ok((taken > 0).then_some(source))
    }

    /// The accounts session `id`'s work may go on on, by name, as [`candidates`] lists them.
    fn switch_candidates(&self, id: i64) -> Result<Vec<String>> {
        let session = self.session_by_id(id)?;
        let accounts = self.accounts()?.into_iter();
        let own = accounts.filter(|account| account.agent == session.agent);
        let names = own.map(|account| account.name).collect();
        Ok(candidates(session.account.as_deref(), names))
    }

    /// Whether a session of `agent` on `account`, `None` for the main one, recorded a refusal
    /// among the account's latest usage reports whose reset is later than `now`.
    fn refusal_to_come(&self, agent: &str, account: Option<&str>, now: i64) -> Result<bool> {
        // The event's type is the first thing in its JSON, which keeps this a prefix match.
        let mut statement = self.conn.prepare(
            "SELECT e.event FROM session_events e JOIN sessions s ON s.id = e.session_id \
             WHERE s.agent = ?1 AND s.account IS ?2 AND e.event LIKE ?3 \
             ORDER BY e.id DESC LIMIT ?4",
        )?;
        let reports = "{\"type\":\"rate_limit\"%";
        let asked = params![agent, account, reports, REPORTS_LOOKED_AT];
        let rows = statement.query_map(asked, |row| row.get::<_, String>(0))?;
        let texts = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        let refused = texts
            .iter()
            .filter_map(|text| refused_until_reset(&event_from_json(text)));
        Ok(refused.max().is_some_and(|reset| reset > now))
    }
}

/// Marks session `id` to go on on another account while the limit that refused its turn is
/// still to reset, at `reset`, if the user's settings say so and its agent has an account
/// other than the session's own. A reset that has passed marks nothing: the session's own
/// account is free again. With no other account, nothing is marked, so that no line on every
/// refusal says none is free.
pub(crate) fn after_refusal(store: &Mutex<Store>, paths: &Paths, id: i64, reset: i64) {
    if reset <= seconds_now() {
        return;
    }
    let wanted = Settings::load(&paths.settings()).is_ok_and(|s| s.switch_account_after_limit);
    if !wanted {
        return;
    }
    let store = lock(store);
    // An error only means the session is gone.
    if store
        .switch_candidates(id)
        .is_ok_and(|names| !names.is_empty())
    {
        store.session_mark_switch(id, reset).ok();
    }
}

/// Takes the mark that session `id` is to go on on another account off, if it has one: the
/// user is back.
pub(crate) fn cancel(store: &Mutex<Store>, id: i64) -> Result<()> {
    lock(store).session_take_switch(id)?;
    Ok(())
}

/// What the end of session `id`'s turn, or of its agent, means for a switch, `ended_well` for
/// a turn that ended well. When it ends the first turn of a session a switch made, the session
/// whose work it carries on no longer goes on at its reset if the turn ended well or a usage
/// limit of its own refused it: `id` carries the work from then on, with a continuation or a
/// switch of its own. Any other end, such as that of a turn on an account never signed in,
/// says in that session that the switch did not take, and its continuation stands.
pub(crate) fn after_turn(store: &Mutex<Store>, live: &Live, id: i64, ended_well: bool) {
    let Ok(Some(source)) = lock(store).switch_source_taken(id) else {
        return;
    };
    let reports = lock(store).reports_since_message(id);
    let refused = reports.is_ok_and(|reports| {
        let refusal = |report: &AgentEvent| refused_until_reset(report).is_some();
        reports.iter().any(refusal)
    });
    if ended_well || refused {
        // An error only means the session is gone.
        continuation::cancel(store, live, source).ok();
        return;
    }
    let account = lock(store)
        .session_by_id(id)
        .ok()
        .and_then(|fork| fork.account);
    let failed = AgentEvent::SwitchFailed {
        to: Some(id),
        account: account.unwrap_or_else(|| MAIN_ACCOUNT.to_string()),
    };
    live.note(store, source, failed).ok();
}

impl Core {
    /// Carries the work of the first session marked to go on on another account over to one,
    /// if this is the Swarmed that keeps house, and says in which session it goes on now.
    ///
    /// With `switch_account_after_limit` turned off since, every mark is dropped and none goes.
    /// Else each marked session whose refused turn has ended is looked at in the order they
    /// were stopped. One whose limit has reset since is left to go on on its own account; one
    /// for which no other account is free says so in its conversation and waits for its reset,
    /// if it is to; the first for which one is free is forked onto it, and the fork sent
    /// [`crate::CONTINUE_MESSAGE`], and the others wait for the next look. Must be called from
    /// within a tokio runtime.
    pub fn switch_due(&self) -> Result<Option<i64>> {
        if lock(&self.house).is_none() {
            return Ok(None);
        }
        // Read before the store is held again for each session.
        let marked = self.store().switches_marked()?;
        if marked.is_empty() {
            return Ok(None);
        }
        if !self.settings()?.switch_account_after_limit {
            self.store().switches_drop_all()?;
            return Ok(None);
        }
        let now = seconds_now();
        marked
            .into_iter()
            .find_map(|(id, until)| self.switch_marked(id, until, now).transpose())
            .transpose()
    }

    /// Switches session `id`, marked until `until`, as [`Core::switch_due`] does, and says in
    /// which session its work goes on now: none for one that is gone, one whose refused turn
    /// has not ended yet, which keeps its mark, one whose mark was taken off since or whose
    /// limit has reset, and one for which no account is free.
    fn switch_marked(&self, id: i64, until: i64, now: i64) -> Result<Option<i64>> {
        let Ok(session) = self.session(id) else {
            return Ok(None);
        };
        // The turn the limit refused ends first: what is forked is all of it.
        if is_busy_status(session.status) {
            return Ok(None);
        }
        // Taken off before anything else, and only if it still stands: a switch that fails is
        // not tried again.
        if !self.store().session_take_switch(id)? || until <= now {
            return Ok(None);
        }
        self.switch_account(&session, now)
    }

    /// Forks `source` onto the first account of its agent's not known to be at a limit at
    /// `now`, sets the fork going on in its place, and says which session that is; `None`,
    /// said in the first session's conversation, when no account is free. A switch that fails
    /// says so there too ([`AgentEvent::SwitchFailed`]), and leaves its continuation standing.
    fn switch_account(&self, source: &Session, now: i64) -> Result<Option<i64>> {
        let chosen = self.free_account(source, now);
        let chosen = chosen.map_err(|error| self.switch_failed(source.id, None, "", error))?;
        let Some(name) = chosen else {
            let none = AgentEvent::AccountSwitched {
                to: None,
                account: None,
            };
            self.live.note(&self.store, source.id, none)?;
            return Ok(None);
        };
        let fork = Fork {
            from: None,
            agent: None,
            task: source.task_id,
            side: &[],
            account: Some(AccountChoice::resolved(kept_as(name.clone()))),
        };
        let title = switch_title(&source.title, source.account.as_deref(), &name);
        let forked = self.fork_to(source, &fork, title);
        let forked = forked.map_err(|error| self.switch_failed(source.id, None, &name, error))?;
        let carried = self.carry_on(source, forked.id, &name);
        carried.map_err(|error| self.switch_failed(source.id, Some(forked.id), &name, error))?;
        Ok(Some(forked.id))
    }

    /// Sets session `fork`, made from `source` on account `name`, going on in its place: both
    /// conversations say so, `source`'s continuation waits for the end of the first turn there
    /// ([`after_turn`]), `fork` takes `source`'s place under the session it worked for
    /// (`parents.rs`), which is told, and `fork` is sent [`crate::CONTINUE_MESSAGE`].
    fn carry_on(&self, source: &Session, fork: i64, name: &str) -> Result<()> {
        let account = kept_as(name.to_string());
        let came = AgentEvent::SwitchedFrom {
            from: source.id,
            account: account.clone(),
        };
        self.live.note(&self.store, fork, came)?;
        let went = AgentEvent::AccountSwitched {
            to: Some(fork),
            account,
        };
        self.live.note(&self.store, source.id, went)?;
        self.store().session_set_switched_to(source.id, fork)?;
        // Before it starts: its agent learns whom it works for as it does.
        let parent = self.parent_handed_on(source, fork)?;
        self.continue_now(fork)?;
        if let Some(parent) = parent {
            // The work goes on whether or not the parent can be told: closed, say.
            let told = told_parent(source, fork, name);
            self.peer_message(fork, parent, &told).ok();
        }
        Ok(())
    }

    /// Says in session `source` that its switch to account `name` failed, with `to` the session
    /// made for it if one was, and hands back `error`, what failed.
    fn switch_failed(&self, source: i64, to: Option<i64>, name: &str, error: Error) -> Error {
        let failed = AgentEvent::SwitchFailed {
            to,
            account: name.to_string(),
        };
        // An error only means the session is gone.
        self.live.note(&self.store, source, failed).ok();
        error
    }

    /// The first account `session`'s work may go on on at `now`, by name, the main one as
    /// [`MAIN_ACCOUNT`]: of its agent's, in name order, not its own, and not known to be at a
    /// limit by what was last heard of it.
    fn free_account(&self, session: &Session, now: i64) -> Result<Option<String>> {
        let agent = session.agent.as_str();
        let names = self.store().switch_candidates(session.id)?;
        let free = |name: String| {
            let account = (name != MAIN_ACCOUNT).then(|| name.clone());
            let limited = self.known_at_a_limit(agent, account.as_deref(), now);
            limited
                .map(|limited| (!limited).then_some(name))
                .transpose()
        };
        names.into_iter().find_map(free).transpose()
    }

    /// Whether what was last heard of `agent` on `account`, `None` for the main one, says it is
    /// at a limit at `now`: its figures, or a refusal still to reset that a session on it
    /// recorded.
    fn known_at_a_limit(&self, agent: &str, account: Option<&str>, now: i64) -> Result<bool> {
        let usage = self.live.usage.of_account(&self.store, agent, account)?;
        if at_a_limit(&usage, now) {
            return Ok(true);
        }
        self.store().refusal_to_come(agent, account, now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account_usage::{ExtraPays, UsageWindow};

    fn window(kind: &str, used: f64, status: &str, resets_at: i64) -> UsageWindow {
        UsageWindow {
            kind: kind.to_string(),
            name: kind.to_string(),
            used,
            resets_at: Some(resets_at),
            status: status.to_string(),
            heard_at: 0,
            asked: false,
        }
    }

    #[test]
    fn accounts_are_tried_in_name_order_the_main_one_among_them_and_never_the_own() {
        let named = |names: &[&str]| names.iter().map(ToString::to_string).collect();
        assert_eq!(
            candidates(None, named(&["work", "alpha"])),
            ["alpha", "work"]
        );
        assert_eq!(
            candidates(Some("work"), named(&["work", "alpha", "zeta"])),
            ["alpha", "main", "zeta"]
        );
        assert_eq!(candidates(None, vec![]), Vec::<String>::new());
        assert_eq!(kept_as("main".to_string()), None);
        assert_eq!(kept_as("work".to_string()).as_deref(), Some("work"));
    }

    #[test]
    fn an_account_is_at_a_limit_until_a_window_used_up_resets_one_models_too() {
        let now = 1_000;
        let mut usage = AccountUsage::default();
        assert!(!at_a_limit(&usage, now), "no figures: tried");
        usage.windows = vec![
            window("five_hour", 1.0, "rejected", 900),
            window("seven_day", 0.4, "allowed", 50_000),
        ];
        assert!(!at_a_limit(&usage, now), "reset already");
        // Unlike a continuation's wait, one model's weekly limit counts: two accounts at it
        // would hand the work back and forth.
        usage
            .windows
            .push(window("seven_day_opus", 1.0, "rejected", 90_000));
        assert!(at_a_limit(&usage, now));
        usage.pays = Some(ExtraPays {
            can: true,
            heard_at: 0,
            asked: false,
        });
        assert!(!at_a_limit(&usage, now), "extra usage pays past it");
    }

    #[test]
    fn the_parent_is_told_where_the_work_went_on_and_who_works_for_it_now() {
        let source: Session = crate::parents::tests::session(9, "Build the parser");
        let told = told_parent(&source, 12, MAIN_ACCOUNT);
        assert!(
            told.starts_with("This is Swarmed, not this session's agent."),
            "{told}"
        );
        assert!(
            told.contains("stopped session 9 (\"Build the parser\")"),
            "{told}"
        );
        assert!(
            told.contains("in session 12, on the main account"),
            "{told}"
        );
        assert!(told.contains("session 12 works for you now"), "{told}");
        assert!(told_parent(&source, 12, "work").contains("on account work"));
    }

    #[test]
    fn a_switch_is_titled_after_its_source_and_its_account_once() {
        let title = "Fix the login";
        assert_eq!(switch_title(title, None, "work"), "Fix the login (on work)");
        let again = switch_title("Fix the login (on work)", Some("work"), "main");
        assert_eq!(again, "Fix the login (on main)");
        // Only a switch's own suffix goes.
        let named = switch_title("Ship it (on Friday)", None, "work");
        assert_eq!(named, "Ship it (on Friday) (on work)");
        assert_eq!(switch_title("", None, "work"), "On work");
    }
}
