//! Asking someone to review a task's pull request, with the user's own `gh`.
//!
//! - **Who can be asked is read when the user asks**, never on a timer: one `gh api graphql`
//!   reads GitHub's suggested reviewers for the pull request, then the people the repository
//!   can assign (the first hundred, [`ReviewerList::cut`] saying when there are more), with the
//!   user's login and the pull request's author, who are left out: nobody reviews their own
//!   pull request, and GitHub refuses to ask its author. Each person is listed once, the
//!   suggested first; those asked already are said to be ([`Reviewer::requested`]). The query
//!   names the repository and host of the pull request's own address (`reviews/repository.rs`).
//! - **Asking is `gh pr edit --add-reviewer`**, as the user, with no token of Swarmed's. A
//!   login, or a team as `org/team`, is checked before it is handed on, so that nothing given
//!   is taken for one of `gh`'s flags. The window lists people only; a team is asked for by
//!   name from the command line.
//! - **The pull request is read again after**, and taken in as every other reading
//!   (`following.rs`), so that whatever changed is said once. GitHub's refusal reaches the user
//!   in its words, without `gh`'s marks and hints (`merging.rs`).

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::merging::{gh_in, gh_words, refused};
use crate::pulls::{GhFailed, Pull, PullState, ask_gh};
use crate::reviews::GitHubRepo;
use crate::store::Task;
use crate::{Core, Result, git};

/// What is asked of GitHub about who can review pull request `$number`.
const PEOPLE_QUERY: &str = "query($owner: String!, $name: String!, $number: Int!) { \
     viewer { login } \
     repository(owner: $owner, name: $name) { \
       pullRequest(number: $number) { author { login } \
         suggestedReviewers { reviewer { login name } } \
         reviewRequests(first: 100) { nodes { requestedReviewer { ... on User { login } } } } } \
       assignableUsers(first: 100) { totalCount nodes { login name } } } }";

/// Someone who can be asked to review a pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reviewer {
    /// Their GitHub login, which asking names.
    pub login: String,
    /// The name they gave GitHub, if they gave one.
    pub name: Option<String>,
    /// Whether GitHub suggests them for this pull request, as having worked on what it changes.
    pub suggested: bool,
    /// Whether they are asked already, and have not reviewed since.
    pub requested: bool,
}

/// Who can be asked to review a pull request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ReviewerList {
    /// GitHub's suggestions first, then the people the repository can assign, each once.
    pub people: Vec<Reviewer>,
    /// Whether the repository can assign more people than were read: only the first hundred
    /// are.
    pub cut: bool,
}

#[derive(Debug, Default, Deserialize)]
struct RawAnswer {
    #[serde(default)]
    data: Option<RawData>,
}

#[derive(Debug, Default, Deserialize)]
struct RawData {
    #[serde(default)]
    viewer: Option<RawLogin>,
    #[serde(default)]
    repository: Option<RawRepository>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRepository {
    #[serde(default)]
    pull_request: Option<RawPull>,
    #[serde(default)]
    assignable_users: Option<RawUsers>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPull {
    #[serde(default)]
    author: Option<RawLogin>,
    #[serde(default)]
    suggested_reviewers: Option<Vec<Option<RawSuggestion>>>,
    #[serde(default)]
    review_requests: Option<RawRequests>,
}

#[derive(Debug, Default, Deserialize)]
struct RawSuggestion {
    #[serde(default)]
    reviewer: Option<RawPerson>,
}

#[derive(Debug, Default, Deserialize)]
struct RawRequests {
    #[serde(default)]
    nodes: Option<Vec<Option<RawRequest>>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRequest {
    /// A team asked for has no login here, and counts as no one.
    #[serde(default)]
    requested_reviewer: Option<RawLogin>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawUsers {
    #[serde(default)]
    total_count: usize,
    #[serde(default)]
    nodes: Option<Vec<Option<RawPerson>>>,
}

#[derive(Debug, Default, Deserialize)]
struct RawPerson {
    #[serde(default)]
    login: String,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawLogin {
    #[serde(default)]
    login: String,
}

/// The logins of `people` that GitHub gave, leaving out what it gave as nothing.
fn present<T>(people: Option<Vec<Option<T>>>) -> impl Iterator<Item = T> {
    people.into_iter().flatten().flatten()
}

/// Whether two logins are the same person's: GitHub's logins are the same whatever their case.
fn same(one: &str, other: &str) -> bool {
    !one.is_empty() && one.eq_ignore_ascii_case(other)
}

/// Who can review pull request `number`, from what `gh api graphql` printed for
/// [`PEOPLE_QUERY`]: GitHub's suggestions first, then the assignable, each once, without the
/// user and the pull request's author.
fn reviewers(json: &str, number: u64) -> Result<ReviewerList> {
    let answer: RawAnswer = serde_json::from_str(json)?;
    let data = answer.data.unwrap_or_default();
    let repository = data.repository.unwrap_or_default();
    let pull = repository
        .pull_request
        .ok_or_else(|| refused(format!("GitHub found no pull request #{number}")))?;
    let me = data.viewer.unwrap_or_default().login;
    let author = pull.author.unwrap_or_default().login;
    let requested: Vec<String> = present(pull.review_requests.unwrap_or_default().nodes)
        .filter_map(|request| request.requested_reviewer)
        .map(|reviewer| reviewer.login)
        .collect();
    let users = repository.assignable_users.unwrap_or_default();
    let assignable: Vec<RawPerson> = present(users.nodes).collect();
    let cut = users.total_count > assignable.len();
    let suggested = present(pull.suggested_reviewers).filter_map(|found| found.reviewer);
    let everyone = suggested
        .map(|person| (person, true))
        .chain(assignable.into_iter().map(|person| (person, false)));
    let mut people: Vec<Reviewer> = Vec::new();
    for (person, suggested) in everyone {
        let login = person.login;
        let left_out = login.is_empty()
            || same(&login, &me)
            || same(&login, &author)
            || people.iter().any(|known| same(&known.login, &login));
        if left_out {
            continue;
        }
        people.push(Reviewer {
            requested: requested.iter().any(|asked| same(asked, &login)),
            name: person.name.filter(|name| !name.trim().is_empty()),
            login,
            suggested,
        });
    }
    Ok(ReviewerList { people, cut })
}

/// Whether `part` can be one part of a login or team: a letter or digit first, then letters,
/// digits, `-`, `_` (an enterprise's managed users have one) or `.`.
fn named_part(part: &str) -> bool {
    part.chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric())
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Whether `who` can name a reviewer: a login, `octocat`, or a team, `org/team`. Never one
/// that starts with `-`, which `gh` would take for a flag.
fn askable(who: &str) -> bool {
    who.len() <= 100
        && match who.split_once('/') {
            Some((org, team)) => named_part(org) && named_part(team),
            None => named_part(who),
        }
}

impl Core {
    /// Who can be asked to review the pull request of the branch a task's worktree is on:
    /// GitHub's suggestions for it first, then the people its repository can assign, each
    /// once, without the user and its author. Read now through the user's own `gh`, only when
    /// asked; refused in `gh`'s words when it cannot be.
    pub async fn task_pull_reviewers(&self, project: &str, name: &str) -> Result<ReviewerList> {
        let (_, task) = self.repo_task(project, name)?;
        let gh = gh_in(&self.tool_dirs)?;
        let pull = self.pull_known(&gh, &task).await?;
        let repo = GitHubRepo::of_pull_url(&pull.url).ok_or_else(|| {
            refused(format!(
                "`gh` named no repository for #{}, only the address `{}`",
                pull.number, pull.url
            ))
        })?;
        let owner = format!("owner={}", repo.owner);
        let repo_name = format!("name={}", repo.name);
        let number = format!("number={}", pull.number);
        let query = format!("query={PEOPLE_QUERY}");
        let graphql = [
            "graphql", "-f", &owner, "-f", &repo_name, "-F", &number, "-f", &query,
        ];
        let args = repo.api_args(&graphql);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let printed = ask_gh(&gh, &task.worktree_path, &args).await;
        let printed = printed.map_err(|GhFailed(said)| refused(gh_words(&said)))?;
        reviewers(&printed, pull.number)
    }

    /// Asks `login`, or a team as `org/team`, to review the pull request of the branch a
    /// task's worktree is on, through the user's own `gh`, as them. Refused with the reason for
    /// a name that is no login or team, and for a pull request that is merged or closed;
    /// GitHub's refusals are given in its words. The pull request is read again after, and
    /// taken in as every other reading: what was read is given, if `gh` answered.
    pub async fn task_pull_ask_review(
        &self,
        project: &str,
        name: &str,
        login: &str,
    ) -> Result<Option<Pull>> {
        if !askable(login) {
            return Err(refused(
                "a reviewer is named by their GitHub login, such as `octocat`, or a team as \
                 `org/team`",
            ));
        }
        let (_, task) = self.repo_task(project, name)?;
        let gh = gh_in(&self.tool_dirs)?;
        let pull = self.pull_now(&gh, &task).await?;
        let number = pull.number;
        match pull.state {
            PullState::Merged => return Err(refused(format!("#{number} is merged already"))),
            PullState::Closed => return Err(refused(format!("#{number} is closed"))),
            PullState::Open => {}
        }
        let shown = number.to_string();
        let args = ["pr", "edit", &shown, "--add-reviewer", login];
        if let Err(GhFailed(said)) = ask_gh(&gh, &task.worktree_path, &args).await {
            let said = gh_words(&said);
            return Err(refused(format!(
                "{login} was not asked to review #{number}: {said}"
            )));
        }
        Ok(self.pull_again(&gh, &task, number).await)
    }

    /// The pull request of the branch a task's worktree is on: as last read, if that was of
    /// this branch, else read now. Also what a failed check reported is read of
    /// (`check_summaries.rs`).
    pub(crate) async fn pull_known(&self, gh: &Path, task: &Task) -> Result<Pull> {
        let branch = git::current_branch(&task.worktree_path).await?;
        let kept = self
            .pull_kept(task.id)?
            .filter(|seen| branch.as_deref() == Some(seen.branch.as_str()));
        match kept {
            Some(seen) => Ok(seen.pull),
            None => self.pull_now(gh, task).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggested_come_first_each_person_once_without_the_user_and_the_author() {
        let printed = r#"{"data": {"viewer": {"login": "Me"}, "repository": {
            "pullRequest": {"author": {"login": "writer"},
              "suggestedReviewers": [{"reviewer": {"login": "grace", "name": "Grace Hopper"}},
                {"reviewer": {"login": "WRITER", "name": "The Author"}}, null],
              "reviewRequests": {"nodes": [{"requestedReviewer": {"login": "Linus"}},
                {"requestedReviewer": {}}]}},
            "assignableUsers": {"totalCount": 5, "nodes": [
              {"login": "ada", "name": "Ada Lovelace"}, {"login": "Grace", "name": "Grace"},
              {"login": "me", "name": "Me"}, {"login": "linus", "name": " "}, null]}}}}"#;
        let list = reviewers(printed, 142).expect("parses");
        let person = |login: &str, name: Option<&str>, suggested, requested| Reviewer {
            login: login.to_string(),
            name: name.map(str::to_string),
            suggested,
            requested,
        };
        assert_eq!(
            list.people,
            [
                person("grace", Some("Grace Hopper"), true, false),
                person("ada", Some("Ada Lovelace"), false, false),
                person("linus", None, false, true),
            ]
        );
        // Four were read of five: one is not listed.
        assert!(list.cut);
    }

    #[test]
    fn nothing_listed_is_no_error_and_no_pull_request_is() {
        let printed = r#"{"data": {"viewer": {"login": "me"}, "repository": {
            "pullRequest": {"author": {"login": "me"}, "suggestedReviewers": [],
              "reviewRequests": {"nodes": []}},
            "assignableUsers": {"totalCount": 1, "nodes": [{"login": "me", "name": "Me"}]}}}}"#;
        assert_eq!(
            reviewers(printed, 7).expect("parses"),
            ReviewerList::default()
        );
        let gone = r#"{"data": {"viewer": {"login": "me"}, "repository": {"pullRequest": null}}}"#;
        let refused = reviewers(gone, 7).expect_err("no pull request");
        assert_eq!(refused.to_string(), "GitHub found no pull request #7");
        assert!(reviewers("HTTP 502", 7).is_err());
    }

    #[test]
    fn only_a_login_or_a_team_is_handed_on() {
        for fine in [
            "octocat",
            "ada-l",
            "ada_acme",
            "Grace99",
            "acme/reviewers",
            "a.b",
        ] {
            assert!(askable(fine), "{fine}");
        }
        let long = "a".repeat(101);
        for not_one in [
            "",
            "-R",
            "--repo=x/y",
            "ada l",
            "/team",
            "acme/",
            "a/b/c",
            "acme/-x",
            "ada\n",
            "@ada",
            long.as_str(),
        ] {
            assert!(!askable(not_one), "{not_one:?}");
        }
    }
}
