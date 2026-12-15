//! Where a repository's issues are, the issue a task records from a tracker, and how an issue
//! is named: by GitHub's number or by a tracker's key.
//!
//! - **One source per repository**, kept as JSON in its `issue_source` column: GitHub (NULL,
//!   as every repository was before), a Linear team, or a Jira site's project or saved JQL. Set
//!   by the user, or proposed by an agent through `configure` (`configure/issues.rs`): it
//!   chooses which of the user's sign-ins Swarmed reads with for that repository.
//! - **A value this Swarmed cannot read** (a source a newer one wrote) costs only what reads
//!   it: the list says why it is empty, and reading an issue by key or the source itself is
//!   refused with that reason. GitHub's issues, read by number, are not touched by it, and the
//!   source can be set again.
//! - **A task's tracker issue** is kept in `issue_tracker` and `issue_key`, beside GitHub's
//!   number in `issue`, which stays GitHub's. A tracker this Swarmed does not know reads as none.
//! - **A key is checked before anything is asked with it**: letters, digits and underscores, a
//!   dash and a number (`ENG-123`), upper-cased. A Jira site is a hostname alone
//!   (`acme.atlassian.net`), lower-cased, taken from an address pasted whole.

use std::fmt;
use std::str::FromStr;

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::store::{Project, Store};
use crate::{Core, Result};

/// The longest key, team, project or JQL a source or an issue may name.
const MAX_NAME: usize = 200;

/// The longest hostname there is.
const MAX_HOST: usize = 253;

/// The longest saved JQL a Jira source may hold.
const MAX_JQL: usize = 2000;

/// Where a repository's issues are read from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum IssueSource {
    /// GitHub's, through the user's `gh`: every repository's until one is set.
    #[default]
    Github,
    /// A Linear team's.
    Linear {
        /// The team, by its key (`ENG`), name or id.
        team: String,
    },
    /// A Jira site's project's, or those a saved JQL picks there. Exactly one of the two is
    /// given.
    Jira {
        /// The site, by its hostname (`acme.atlassian.net`), which Atlassian's tools take as
        /// its `cloudId`.
        site: String,
        /// The project's key (`TEAM`).
        #[serde(default)]
        project: Option<String>,
        /// A JQL query, without `ORDER BY`: Swarmed adds the filter's conditions and its order.
        #[serde(default)]
        jql: Option<String>,
    },
}

impl IssueSource {
    /// The tracker it reads, if not GitHub.
    #[must_use]
    pub const fn tracker(&self) -> Option<Tracker> {
        match self {
            Self::Github => None,
            Self::Linear { .. } => Some(Tracker::Linear),
            Self::Jira { .. } => Some(Tracker::Jira),
        }
    }

    /// The source as it is kept: its names without the space around them, a Jira site as its
    /// hostname alone, lower-cased, a Jira project's key upper-cased, a JQL with nothing but its
    /// text. Refused with the reason for a team, project or JQL that is empty, too long or holds
    /// a line break or a control character, for a site that is no hostname, for a Jira source
    /// with both a project and a JQL or neither, for a project key that is not one, and for a
    /// JQL with its own `ORDER BY`.
    pub fn checked(&self) -> Result<Self> {
        match self {
            Self::Github => Ok(Self::Github),
            Self::Linear { team } => {
                let team = plain(team, "a Linear team", MAX_NAME)?;
                Ok(Self::Linear { team })
            }
            Self::Jira { site, project, jql } => {
                let site = site_checked(site)?;
                let (project, jql) = jira_scope_checked(project.as_deref(), jql.as_deref())?;
                Ok(Self::Jira { site, project, jql })
            }
        }
    }

    /// The source in words, as the user reads it: `GitHub`, `Linear team ENG`, `Jira project
    /// TEAM on acme.atlassian.net`, or `Jira filter <jql> on acme.atlassian.net`.
    #[must_use]
    pub fn said(&self) -> String {
        match self {
            Self::Github => "GitHub".to_string(),
            Self::Linear { team } => format!("Linear team {team}"),
            Self::Jira {
                site,
                project: Some(project),
                ..
            } => format!("Jira project {project} on {site}"),
            Self::Jira { site, jql, .. } => {
                let jql = jql.as_deref().unwrap_or_default();
                format!("Jira filter `{jql}` on {site}")
            }
        }
    }
}

/// A Jira site as it is kept: its hostname alone, lower-cased, from the hostname or a whole
/// address (`https://acme.atlassian.net/jira`). Refused for one that is no hostname.
fn site_checked(site: &str) -> Result<String> {
    let site = plain(site, "a Jira site", MAX_NAME)?.to_lowercase();
    let host = site
        .strip_prefix("https://")
        .or_else(|| site.strip_prefix("http://"))
        .unwrap_or(&site);
    let host = host.split('/').next().unwrap_or_default();
    let label_fits = |label: &str| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    };
    if host.len() <= MAX_HOST && host.contains('.') && host.split('.').all(label_fits) {
        Ok(host.to_string())
    } else {
        Err(refused(format!(
            "`{site}` is not a Jira site's hostname, such as acme.atlassian.net"
        )))
    }
}

/// A Jira source's project or JQL checked, as [`IssueSource::checked`] says.
fn jira_scope_checked(
    project: Option<&str>,
    jql: Option<&str>,
) -> Result<(Option<String>, Option<String>)> {
    match (given(project), given(jql)) {
        (Some(project), None) => {
            let project = plain(project, "a Jira project", MAX_NAME)?.to_uppercase();
            if !is_project_key(&project) {
                return Err(refused(format!(
                    "`{project}` is not a Jira project's key, such as TEAM: letters, digits and \
                     underscores, starting with a letter"
                )));
            }
            Ok((Some(project), None))
        }
        (None, Some(jql)) => {
            let jql = plain(jql, "a Jira filter", MAX_JQL)?;
            if has_order_by(&jql) {
                return Err(refused(
                    "a Jira filter is given without `ORDER BY`: Swarmed lists the latest changed \
                     first",
                ));
            }
            Ok((None, Some(jql)))
        }
        _ => Err(refused(
            "a Jira source names a project or a JQL filter, one of the two",
        )),
    }
}

/// `text` if it is given and not blank.
fn given(text: Option<&str>) -> Option<&str> {
    text.filter(|text| !text.trim().is_empty())
}

/// `text` without the space around it, refused when it is empty, longer than `most`, or holds
/// a line break or another control character. `what` names it in the refusal.
fn plain(text: &str, what: &str, most: usize) -> Result<String> {
    let text = text.trim();
    if text.is_empty() {
        return Err(refused(format!("{what} is not named")));
    }
    if text.len() > most {
        return Err(refused(format!("{what} is named in at most {most} bytes")));
    }
    if text.chars().any(char::is_control) {
        return Err(refused(format!("{what} is named on one line")));
    }
    Ok(text.to_string())
}

/// Whether `text` is a Jira project's key: a letter, then letters, digits and underscores.
fn is_project_key(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A JQL query with what its quoted strings hold made spaces, so that only its own words are
/// left: a quote opens and closes a string, and a backslash in one escapes what follows.
fn unquoted(jql: &str) -> String {
    let mut out = String::with_capacity(jql.len());
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for c in jql.chars() {
        match quote {
            Some(_) if escaped => escaped = false,
            Some(_) if c == '\\' => escaped = true,
            Some(open) if c == open => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None => {
                out.push(c);
                continue;
            }
        }
        out.push(' ');
    }
    out
}

/// Whether a JQL query has an `ORDER BY` clause of its own: the two words, whatever their case,
/// outside its quoted strings, however they are spaced or bracketed (`)ORDER BY`).
fn has_order_by(jql: &str) -> bool {
    let unquoted = unquoted(jql);
    let words: Vec<String> = unquoted
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    words
        .windows(2)
        .any(|pair| pair[0] == "order" && pair[1] == "by")
}

/// An issue tracker other than GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tracker {
    /// Linear.
    Linear,
    /// Jira, on one of Atlassian's sites.
    Jira,
}

impl Tracker {
    /// Its name as it is kept and sent: `linear` or `jira`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Jira => "jira",
        }
    }

    /// The tracker kept as `name`, if this Swarmed knows it.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "linear" => Some(Self::Linear),
            "jira" => Some(Self::Jira),
            _ => None,
        }
    }

    /// Its name as the user reads it: `Linear` or `Jira`.
    #[must_use]
    pub const fn said(self) -> &'static str {
        match self {
            Self::Linear => "Linear",
            Self::Jira => "Jira",
        }
    }
}

/// The issue of a tracker a task is for, by its key.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TrackerIssue {
    /// The tracker it is in.
    pub tracker: Tracker,
    /// Its key, such as `ENG-123`.
    pub key: String,
}

impl TrackerIssue {
    /// The issue `key` of `tracker`, its key checked and upper-cased; refused with the reason
    /// for one that is not a key ([`IssueRef`]).
    pub fn new(tracker: Tracker, key: &str) -> Result<Self> {
        Ok(Self {
            tracker,
            key: key_checked(key)?,
        })
    }

    /// The same issue, its key checked and upper-cased, as [`TrackerIssue::new`] makes one.
    pub fn checked(&self) -> Result<Self> {
        Self::new(self.tracker, &self.key)
    }
}

/// An issue as a front end names it: GitHub's by its number, a tracker's by its key.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum IssueRef {
    /// A GitHub issue's number, such as `12`.
    Number(u64),
    /// A tracker's key, such as `ENG-123`.
    Key(String),
}

impl FromStr for IssueRef {
    type Err = Error;

    /// `12` or `#12` for GitHub's issue 12; a key such as `ENG-123`, upper-cased, for a
    /// tracker's. Refused with the reason for anything else.
    fn from_str(text: &str) -> Result<Self> {
        let text = text.trim();
        let digits = text.strip_prefix('#').unwrap_or(text);
        if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
            let number = digits
                .parse()
                .map_err(|_| refused(format!("`{text}` is not an issue's number")))?;
            return Ok(Self::Number(number));
        }
        key_checked(text).map(Self::Key)
    }
}

impl fmt::Display for IssueRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(number) => write!(f, "#{number}"),
            Self::Key(key) => f.write_str(key),
        }
    }
}

/// `key` as a tracker's key is kept: without the space around it and upper-cased. Refused
/// unless it is a letter, then letters, digits and underscores, a dash, and digits.
pub(crate) fn key_checked(key: &str) -> Result<String> {
    let key = key.trim().to_uppercase();
    let fits = key.len() <= MAX_NAME
        && key.split_once('-').is_some_and(|(prefix, number)| {
            is_project_key(prefix)
                && !number.is_empty()
                && number.len() <= 18
                && number.chars().all(|c| c.is_ascii_digit())
        });
    if fits {
        Ok(key)
    } else {
        Err(refused(format!(
            "`{key}` is neither an issue's number nor a key such as ENG-123"
        )))
    }
}

/// The number a key ends with: `123` for `ENG-123`; 0 for a key that has none.
pub(crate) fn key_number(key: &str) -> u64 {
    key.rsplit_once('-')
        .and_then(|(_, number)| number.parse().ok())
        .unwrap_or_default()
}

fn refused(why: impl Into<String>) -> Error {
    Error::Issue(why.into())
}

/// Said for a source kept in a shape this Swarmed cannot read.
const UNREADABLE_SOURCE: &str = "this repository's issues were set, by a newer Swarmed, to come \
     from a source this one cannot read: update Swarmed, or set the source again";

impl Store {
    /// Where project `id`'s issues are read from, or why that cannot be read: GitHub when none
    /// is kept.
    pub(crate) fn project_issue_source(
        &self,
        id: i64,
    ) -> Result<std::result::Result<IssueSource, String>> {
        let sql = "SELECT issue_source FROM projects WHERE id = ?1";
        let kept: Option<Option<String>> = self
            .conn
            .query_row(sql, params![id], |row| row.get(0))
            .optional()?;
        let Some(json) = kept.flatten() else {
            return Ok(Ok(IssueSource::Github));
        };
        let read = serde_json::from_str::<IssueSource>(&json).ok();
        Ok(read.ok_or_else(|| UNREADABLE_SOURCE.to_string()))
    }

    /// Keeps `source` as where project `id`'s issues are read from; GitHub is kept as none.
    fn project_set_issue_source(&self, id: i64, source: &IssueSource) -> Result<()> {
        let json = match source {
            IssueSource::Github => None,
            source => Some(serde_json::to_string(source)?),
        };
        self.conn.execute(
            "UPDATE projects SET issue_source = ?2 WHERE id = ?1",
            params![id, json],
        )?;
        Ok(())
    }
}

impl Core {
    /// Where `project`'s issues are read from: GitHub unless another source was set. Refused
    /// for the chats, which have no repository, and with the reason for a source a newer
    /// Swarmed set that this one cannot read.
    pub fn issue_source(&self, project: &str) -> Result<IssueSource> {
        let project = self.project(project)?;
        self.issue_source_of(&project)?.map_err(refused)
    }

    /// Makes `source` where `project`'s issues are read from, and returns it as it is kept
    /// ([`IssueSource::checked`]). Tasks already made keep the issue they record. Refused for
    /// the chats, and with the reason for a source that cannot be kept.
    pub fn issue_source_set(&self, project: &str, source: &IssueSource) -> Result<IssueSource> {
        let project = self.project(project)?;
        project.repo()?;
        let source = source.checked()?;
        self.store().project_set_issue_source(project.id, &source)?;
        Ok(source)
    }

    /// Where `project`'s issues are read from, or why that cannot be read. Refused for the
    /// chats.
    pub(crate) fn issue_source_of(
        &self,
        project: &Project,
    ) -> Result<std::result::Result<IssueSource, String>> {
        project.repo()?;
        self.store().project_issue_source(project.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jira(site: &str, project: Option<&str>, jql: Option<&str>) -> IssueSource {
        IssueSource::Jira {
            site: site.to_string(),
            project: project.map(String::from),
            jql: jql.map(String::from),
        }
    }

    #[test]
    fn a_source_is_sent_as_the_contract_says() {
        let sent = |source: &IssueSource| serde_json::to_string(source).expect("writes");
        assert_eq!(sent(&IssueSource::Github), r#"{"kind":"github"}"#);
        let linear = IssueSource::Linear {
            team: "ENG".to_string(),
        };
        assert_eq!(sent(&linear), r#"{"kind":"linear","team":"ENG"}"#);
        let project = jira("acme.atlassian.net", Some("TEAM"), None);
        assert_eq!(
            sent(&project),
            r#"{"kind":"jira","site":"acme.atlassian.net","project":"TEAM","jql":null}"#
        );
        for source in [IssueSource::Github, linear, project] {
            let read: IssueSource = serde_json::from_str(&sent(&source)).expect("reads");
            assert_eq!(read, source);
        }
        // A front end may leave out what it does not give, but never the site.
        let read: IssueSource =
            serde_json::from_str(r#"{"kind":"jira","site":"a.example","jql":"labels = ui"}"#)
                .expect("reads");
        assert_eq!(read, jira("a.example", None, Some("labels = ui")));
        assert!(serde_json::from_str::<IssueSource>(r#"{"kind":"jira","project":"T"}"#).is_err());
        // One this Swarmed does not know is no source it reads.
        assert!(serde_json::from_str::<IssueSource>(r#"{"kind":"gitlab"}"#).is_err());
    }

    #[test]
    fn a_jql_orders_only_by_words_of_its_own() {
        assert!(has_order_by("project = A ORDER BY rank"));
        assert!(has_order_by("(project = A)ORDER BY rank"));
        assert!(has_order_by("project = A order\tby created"));
        assert!(!has_order_by(r#"summary ~ "order by" AND project = A"#));
        assert!(!has_order_by(r"summary ~ 'sort \' order by' AND x = 1"));
        assert!(!has_order_by(r#"summary ~ "a \" order by""#));
        assert!(!has_order_by("labels = border AND status = bypassed"));
        assert!(has_order_by(r#"summary ~ "x" ORDER BY updated"#));
    }

    #[test]
    fn a_source_is_checked_before_it_is_kept() {
        let site = "acme.atlassian.net";
        assert_eq!(
            jira(" Acme.Atlassian.NET ", Some(" team_2 "), Some("  "))
                .checked()
                .expect("fine"),
            jira(site, Some("TEAM_2"), None)
        );
        assert_eq!(
            jira(
                "https://acme.atlassian.net/jira/your-work",
                None,
                Some(" project = A ")
            )
            .checked()
            .expect("fine"),
            jira(site, None, Some("project = A"))
        );
        for wrong in [
            jira(site, Some("TEAM"), Some("project = A")),
            jira(site, None, None),
            jira(site, Some("2TEAM"), None),
            jira(site, Some("TE-AM"), None),
            jira(site, None, Some("project = A order  BY created")),
            jira(site, None, Some("project = A\nOR 1 = 1")),
            jira("", Some("TEAM"), None),
            jira("localhost", Some("TEAM"), None),
            jira("acme .atlassian.net", Some("TEAM"), None),
            jira("-acme.atlassian.net", Some("TEAM"), None),
            jira("acme..net", Some("TEAM"), None),
        ] {
            assert!(wrong.checked().is_err(), "{wrong:?}");
        }
        let team = |team: &str| IssueSource::Linear {
            team: team.to_string(),
        };
        // Kept as typed, a key, a name or an id, but for the space around it.
        assert_eq!(team(" ENG ").checked().expect("fine"), team("ENG"));
        assert_eq!(team("eng").checked().expect("fine"), team("eng"));
        assert_eq!(
            team("Mobile Apps").checked().expect("fine"),
            team("Mobile Apps")
        );
        assert!(team("  ").checked().is_err());
        assert!(team(&"x".repeat(MAX_NAME + 1)).checked().is_err());
        assert_eq!(
            IssueSource::Github.checked().expect("fine"),
            IssueSource::Github
        );
        assert_eq!(
            jira(site, Some("TEAM"), None).said(),
            "Jira project TEAM on acme.atlassian.net"
        );
        assert_eq!(
            jira(site, None, Some("labels = ui")).said(),
            "Jira filter `labels = ui` on acme.atlassian.net"
        );
    }

    #[test]
    fn an_issue_is_named_by_number_or_by_key() {
        let parsed = |text: &str| text.parse::<IssueRef>();
        assert_eq!(parsed("12").expect("reads"), IssueRef::Number(12));
        assert_eq!(parsed(" #12 ").expect("reads"), IssueRef::Number(12));
        assert_eq!(
            parsed("eng-123").expect("reads"),
            IssueRef::Key("ENG-123".to_string())
        );
        assert_eq!(
            parsed("A_2-7").expect("reads"),
            IssueRef::Key("A_2-7".to_string())
        );
        for wrong in [
            "",
            "#",
            "ENG",
            "ENG-",
            "-ENG-1",
            "--team=x-1",
            "ENG-1a",
            "2ENG-1",
            "E G-1",
        ] {
            assert!(parsed(wrong).is_err(), "{wrong}");
        }
        assert_eq!(IssueRef::Number(12).to_string(), "#12");
        assert_eq!(IssueRef::Key("ENG-1".to_string()).to_string(), "ENG-1");
        assert_eq!(key_number("ENG-123"), 123);
        assert_eq!(key_number("ENG"), 0);
        // Sent as a number or a text.
        let read: IssueRef = serde_json::from_str("12").expect("reads");
        assert_eq!(read, IssueRef::Number(12));
        let read: IssueRef = serde_json::from_str(r#""ENG-123""#).expect("reads");
        assert_eq!(read, IssueRef::Key("ENG-123".to_string()));
    }

    #[test]
    fn a_tracker_issue_is_sent_with_its_tracker() {
        let issue = TrackerIssue::new(Tracker::Jira, " team-9 ").expect("a key");
        assert_eq!(issue.key, "TEAM-9");
        assert_eq!(
            serde_json::to_string(&issue).expect("writes"),
            r#"{"tracker":"jira","key":"TEAM-9"}"#
        );
        assert!(TrackerIssue::new(Tracker::Linear, "nine").is_err());
        assert_eq!(
            Tracker::parse(Tracker::Linear.name()),
            Some(Tracker::Linear)
        );
        assert_eq!(Tracker::parse("asana"), None);
    }
}
