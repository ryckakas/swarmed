//! The `issues` kind of `configure`: where the session's repository's issues are read from
//! (`issues/source.rs`).
//!
//! Listing it is done at once. Setting it, `save` with a `source`, or back to GitHub with
//! `remove`, is proposed: it chooses which of the user's sign-ins (their own `gh`, or the one
//! Swarmed keeps for Linear or for Atlassian) Swarmed reads with for that repository, which is
//! for the user to agree to. The proposal shows the source the repository has and the one it
//! would have. Signing in is never reachable here, as no sign-in is. A chat has no repository,
//! and so no issues.

use serde_json::Value;

use super::{Asked, Change, refused};
use crate::issues::IssueSource;
use crate::{Core, Result};

/// What an agent is told a source is given as.
const SOURCE_HELP: &str = "give `source`: {\"kind\": \"github\"}, {\"kind\": \"linear\", \"team\": \
     \"ENG\"}, or {\"kind\": \"jira\", \"site\": \"acme.atlassian.net\", \"project\": \"TEAM\"} or \
     with \"jql\": \"<JQL without ORDER BY>\" in place of the project";

/// The sign-in `source` is read with, in words.
const fn read_with(source: &IssueSource) -> &'static str {
    match source {
        IssueSource::Github => "the user's own `gh`",
        IssueSource::Linear { .. } => "the user's sign-in to Linear in Swarmed",
        IssueSource::Jira { .. } => "the user's sign-in to Atlassian in Swarmed",
    }
}

impl Change {
    /// What the user is shown of a change of where `project`'s issues are read from.
    pub(super) fn issue_source_detail(was: &IssueSource, source: &IssueSource) -> String {
        format!(
            "Now: {}\nThen: {}, read with {}, for the issue list and New task. Tasks already \
             made keep the issue they record.",
            was.said(),
            source.said(),
            read_with(source)
        )
    }
}

impl Core {
    /// Lists where the issues of session `from`'s repository are read from, or proposes
    /// another source for them.
    pub(super) fn configure_issues(
        &self,
        from: i64,
        op: &str,
        asked: &Asked<'_>,
    ) -> Result<String> {
        let project = self.project_of_session(from)?;
        let was = self.issue_source(&project.name)?;
        let source = match op {
            "list" => {
                return Ok(format!(
                    "This repository's issues are read from {}, with {}. {SOURCE_HELP} to \
                     propose another.",
                    was.said(),
                    read_with(&was)
                ));
            }
            "save" => source_asked(asked)?.checked()?,
            _ => IssueSource::Github,
        };
        if source == was {
            return Ok(format!(
                "This repository's issues are read from {} already.",
                was.said()
            ));
        }
        let project = project.name;
        self.propose(
            from,
            Change::IssueSourceSet {
                project,
                was,
                source,
            },
        )
    }
}

/// The source a `configure` call gives, not checked yet.
fn source_asked(asked: &Asked<'_>) -> Result<IssueSource> {
    let given = asked.0.get("source").filter(|given| !given.is_null());
    let given = given.ok_or_else(|| refused(SOURCE_HELP))?;
    serde_json::from_value::<IssueSource>(Value::clone(given))
        .map_err(|error| refused(format!("`source`: {error}; {SOURCE_HELP}")))
}
