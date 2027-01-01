//! The `secret` kind of `configure`: an agent asks for a repository's secret by name, and the
//! user types its value into the proposal (`secrets.rs`).
//!
//! The value never passes through the agent's words. A call is made of a name and a why alone,
//! and one that carries anything else is refused without saying back what it carried, which may
//! be the value; so is a name or a why that cannot be one, which may be the value given in its
//! place. A name is a variable's, of at most [`NAME_MAX`] characters, and none of Swarmed's
//! own; a why is one line of at most [`WHY_MAX`]. The cap keeps out many keys given as a name,
//! not all: a short one is a variable's name as well.
//!
//! An agent can be one that is never given a variable that decides how it signs in or behaves,
//! as Claude Code is (`Capabilities::never_given`): its session is refused a secret of such a
//! name, which it would be told it has and never get.
//!
//! Listing the repository's secrets is done at once, by name. Keeping one is proposed, with the
//! variable it is kept as (`AgentEvent::ConfigProposed`'s `secret`), and kept only by
//! [`Core::config_answer_secret`], which the value comes with; removing one is proposed, and
//! made as any proposal is. Either way the agent that asked is started again before its next
//! turn (`Core::restart_with_new_environment`): a process takes its variables only when it
//! starts. The repository's other agents get the change at their next start. A chat has no
//! repository, and so no secrets.

use serde_json::Value;

use super::{Asked, Change, PROPOSED, listed, no_longer_open, refused};
use crate::error::Error;
use crate::secrets::is_secret_name;
use crate::{Core, Result, lock};

/// The arguments a call about a secret may carry.
const TAKEN: [&str; 4] = ["kind", "op", "name", "why"];

/// The most characters a secret's name may have: more than a variable's name needs, fewer than
/// most keys have, so that one given as a name is refused.
const NAME_MAX: usize = 64;

/// The most characters a secret's why may have.
const WHY_MAX: usize = 200;

/// Said to a call that carries more than a name and a why.
const ONLY_NAME_AND_WHY: &str = "a secret is asked for by `name` and `why` alone; the user \
    types its value. Nothing of this call was kept.";

/// Said to a call whose name cannot be a secret's, without saying it back.
const BAD_NAME: &str = "`name` is the variable the secret is kept as, such as STRIPE_TEST_KEY: \
    letters, digits and underscores, not starting with a digit or with SWARMED_, at most 64 of \
    them. Nothing of this call was kept.";

/// Said to a call to keep a secret without a why that can be shown, without saying it back.
const BAD_WHY: &str = "`why` is one line of at most 200 characters saying what the secret is \
    for. Nothing of this call was kept.";

/// Said to a call to remove a secret the repository does not have, without saying it back.
const NO_SUCH: &str = "this repository has no secret of that name; list them to see which it has";

/// Said to a call from a chat.
const IN_A_CHAT: &str = "a secret belongs to a repository, and a chat has none: ask from a \
    session of a repository's task";

/// Said to a call from a group's task, whose repositories each keep their own secrets.
const IN_A_GROUP: &str = "a secret belongs to one repository, and a group has none of its own: \
    ask from a session of one of its repositories' tasks";

/// Said to a call to keep a secret of a name that `agent`, by what it is called, is never given:
/// one that starts with one of `starts`. The name is not said back.
fn never_given(agent: &str, starts: &[&str]) -> String {
    let starts = starts.join(" or ");
    format!(
        "{agent} is not given variables whose names start with {starts}, which decide how it signs \
         in and behaves: ask for the secret under another name. Nothing of this call was kept."
    )
}

/// Whether an argument carries anything: one left empty, false or null, as some agents send
/// every argument they know of, carries nothing.
fn carries(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => false,
        Value::String(text) => !text.trim().is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(entries) => !entries.is_empty(),
        Value::Bool(true) | Value::Number(_) => true,
    }
}

/// Whether a call carries an argument a secret is not asked for by.
fn carries_more(asked: &Asked<'_>) -> bool {
    let Some(given) = asked.0.as_object() else {
        return false;
    };
    let other = |(key, value): (&String, &Value)| !TAKEN.contains(&key.as_str()) && carries(value);
    given.iter().any(other)
}

/// The name a call gives, if it can be a secret's.
fn name_asked<'a>(asked: &'a Asked<'_>) -> Result<&'a str> {
    let name = asked.word("name");
    if name.chars().count() > NAME_MAX || !is_secret_name(name) {
        return Err(refused(BAD_NAME));
    }
    Ok(name)
}

/// The why a call gives, if it is one line short enough to show.
fn why_asked(asked: &Asked<'_>) -> Result<String> {
    let why = asked.word("why");
    let one_line = !why.contains(['\n', '\r']);
    if why.is_empty() || !one_line || why.chars().count() > WHY_MAX {
        return Err(refused(BAD_WHY));
    }
    Ok(why.to_string())
}

/// The repository's secrets as an agent lists them: their names alone.
fn secrets_listed(names: &[String]) -> String {
    let lines: Vec<String> = names.iter().map(|name| format!("- {name}")).collect();
    let none = "This repository has no secrets. Ask for one with op save, a `name` and a `why`; \
        the user types its value.";
    if lines.is_empty() {
        return none.to_string();
    }
    format!(
        "This repository's secrets, by name; each is in its variable for the agents of its \
         tasks, and its value is never told:\n{}",
        listed(&lines, none)
    )
}

impl Core {
    /// Lists session `from`'s repository's secrets at once, or proposes keeping or removing
    /// one, as a `configure` call asks.
    pub(super) fn configure_secret(
        &self,
        from: i64,
        op: &str,
        asked: &Asked<'_>,
    ) -> Result<String> {
        // First: whatever else the call carried may be the value.
        if carries_more(asked) {
            return Err(refused(ONLY_NAME_AND_WHY));
        }
        let project = self.project_of_session(from)?;
        if project.chats {
            return Err(refused(IN_A_CHAT));
        }
        if project.group {
            return Err(refused(IN_A_GROUP));
        }
        let kept = self.project_secrets(&project.name)?;
        if op == "list" {
            return Ok(secrets_listed(&kept));
        }
        let name = name_asked(asked)?.to_string();
        let known = kept.contains(&name);
        match (op, known) {
            ("remove", false) => Err(refused(NO_SUCH)),
            ("remove", true) => self.propose_secret_remove(from, project.name, name),
            _ => self.propose_secret_save(from, project.name, name, known, asked),
        }
    }

    /// Proposes taking repository `project`'s secret `name` away; what the agent is told.
    fn propose_secret_remove(&self, from: i64, project: String, name: String) -> Result<String> {
        let reply = format!(
            "{PROPOSED} Once they accept, the agents of this repository's tasks no longer get \
             `${name}` from their next start, and you are started again before your next turn."
        );
        self.propose(from, Change::SecretRemove { project, name })?;
        Ok(reply)
    }

    /// Proposes keeping repository `project`'s secret `name`, which it has already if `known`,
    /// for the why the call gives; what the agent is told. Refused under a name that the
    /// agent is never given.
    fn propose_secret_save(
        &self,
        from: i64,
        project: String,
        name: String,
        known: bool,
        asked: &Asked<'_>,
    ) -> Result<String> {
        self.refuse_never_given(from, &name)?;
        let reply = format!(
            "{PROPOSED} The user types its value into the proposal; you never see it. Once they \
             keep it, it is in `${name}` for the agents of this repository's tasks from their \
             next start, and you are started again before your next turn. Never print it or \
             write it into a file."
        );
        let change = Change::SecretSave {
            project,
            name,
            why: why_asked(asked)?,
            replaces: known,
        };
        self.propose(from, change)?;
        Ok(reply)
    }

    /// Refuses a secret called `name` for session `from` if its agent is never given a variable of
    /// that name.
    fn refuse_never_given(&self, from: i64, name: &str) -> Result<()> {
        let agent = self.session(from)?.agent;
        let agents = self.agents_now();
        let can = agents.capabilities(&agent);
        if !can.never_gets(name) {
            return Ok(());
        }
        let called = agents.name(&agent).unwrap_or(agent);
        Err(refused(never_given(&called, can.never_given)))
    }

    /// The user's answer to a repository's secret an agent asked for, with `value`, which they
    /// typed into the proposal: it is kept in the keychain ([`Core::set_project_secret`]), the
    /// proposal is closed as accepted, and the agent that asked is started again before its
    /// next turn, with the secret among its variables. Declining it is
    /// [`Core::config_answer`]'s. Refused for a proposal of anything else and for an empty
    /// value ([`Error::EmptySecret`]), and the proposal stays open then. No error says the
    /// value.
    pub fn config_answer_secret(&self, request_id: &str, value: &str) -> Result<()> {
        let waiting = lock(&self.proposals.open).get(request_id).cloned();
        let (from, change) = waiting.ok_or_else(no_longer_open)?;
        let Change::SecretSave { project, name, .. } = &change else {
            return Err(refused(
                "that proposal asks for no secret: accept or decline it",
            ));
        };
        if value.trim().is_empty() {
            return Err(Error::EmptySecret);
        }
        self.set_project_secret(project, name, value)?;
        self.config_answered(request_id, from, &change, true)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_call_carries_only_what_it_does_not_leave_empty() {
        let call = json!({ "kind": "secret", "op": "save", "name": "KEY", "why": "Tests.",
            "text": "", "variables": {}, "items": [], "everywhere": false, "id": null });
        assert!(!carries_more(&Asked(&call)));
        for (key, value) in [
            ("value", json!("made up")),
            ("text", json!("made up")),
            ("variables", json!({ "KEY": "made up" })),
            ("items", json!(["made up"])),
            ("id", json!(7)),
        ] {
            let mut call = call.clone();
            call[key] = value;
            assert!(carries_more(&Asked(&call)), "{key}");
        }
    }

    #[test]
    fn a_name_or_why_that_cannot_be_one_is_refused_without_being_said_back() {
        let long = "K".repeat(NAME_MAX + 1);
        for name in [
            "",
            "made-up value",
            "SWARMED_SESSION",
            "9KEY",
            long.as_str(),
        ] {
            let call = json!({ "name": name });
            let refusal = name_asked(&Asked(&call)).expect_err("refused").to_string();
            assert_eq!(refusal, BAD_NAME);
        }
        let call = json!({ "name": "STRIPE_TEST_KEY" });
        assert_eq!(name_asked(&Asked(&call)).expect("taken"), "STRIPE_TEST_KEY");

        let long = "w".repeat(WHY_MAX + 1);
        for why in ["", "two\nlines", "made\rup", long.as_str()] {
            let call = json!({ "why": why });
            let refusal = why_asked(&Asked(&call)).expect_err("refused").to_string();
            assert_eq!(refusal, BAD_WHY);
        }
        let call = json!({ "why": "  The payment tests call the test API.  " });
        assert_eq!(
            why_asked(&Asked(&call)).expect("taken"),
            "The payment tests call the test API."
        );
        // No refusal says anything of a call.
        let never = never_given("Claude Code", &["ANTHROPIC_", "CLAUDE"]);
        for said in [
            ONLY_NAME_AND_WHY,
            BAD_NAME,
            BAD_WHY,
            NO_SUCH,
            IN_A_CHAT,
            &never,
        ] {
            assert!(!said.contains("made"), "{said}");
        }
    }

    #[test]
    fn a_secret_s_proposal_names_its_variable_and_never_holds_a_value() {
        let save = |replaces| Change::SecretSave {
            project: "demo".into(),
            name: "STRIPE_TEST_KEY".into(),
            why: "The payment tests call the test API.".into(),
            replaces,
        };
        assert_eq!(
            save(false).title(),
            "Keep the secret `STRIPE_TEST_KEY` for demo?"
        );
        assert_eq!(
            save(true).title(),
            "Keep a new value for the secret `STRIPE_TEST_KEY` of demo?"
        );
        assert_eq!(save(false).detail(), "The payment tests call the test API.");
        assert_eq!(save(false).secret(), Some("STRIPE_TEST_KEY"));
        assert_eq!(save(false).kind(), "secret");
        let remove = Change::SecretRemove {
            project: "demo".into(),
            name: "STRIPE_TEST_KEY".into(),
        };
        assert_eq!(
            remove.title(),
            "Remove the secret `STRIPE_TEST_KEY` of demo?"
        );
        assert_eq!(
            remove.detail(),
            "The agents of demo's tasks no longer get `$STRIPE_TEST_KEY` from their next start."
        );
        assert_eq!(remove.secret(), None);
        assert!(save(false).restarts_asker() && remove.restarts_asker());
        assert!(!Change::RuleAdd("x".into()).restarts_asker());
    }
}
