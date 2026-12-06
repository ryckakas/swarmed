//! `swarmed task review`: asks someone to review a task's pull request, or lists who can be
//! asked.

use anyhow::Result;
use clap::Args;
use swarmed_core::{Core, Reviewer, ReviewerList};

use crate::{aside, printable, say};

/// What `swarmed task review` is given.
#[derive(Debug, Args)]
pub(crate) struct ReviewArgs {
    project: String,
    name: String,
    /// The GitHub login of whom to ask, or a team as `org/team`. Without one, who can be
    /// asked is listed: GitHub's suggestions first, then the people the repository can assign.
    login: Option<String>,
}

/// One person who can be asked, as a line: their login, their name, and what GitHub says of
/// them. The name is theirs to write, so it does not reach the terminal as written.
fn row(person: &Reviewer) -> String {
    let mut notes: Vec<&str> = Vec::new();
    if person.suggested {
        notes.push("suggested");
    }
    if person.requested {
        notes.push("asked already");
    }
    let name = person.name.as_deref().unwrap_or("");
    printable(&format!("{}\t{name}\t{}", person.login, notes.join(", ")))
        .trim_end()
        .to_string()
}

/// Lists who can be asked, and says when there are more than were read.
fn print(list: &ReviewerList) {
    if list.people.is_empty() {
        aside("nobody else can be asked to review it here");
    }
    for person in &list.people {
        say(&row(person));
    }
    if list.cut {
        aside("only the first hundred people the repository can assign are listed");
    }
}

/// Asks the reviewer given, or lists who can be asked.
pub(crate) async fn run(core: &Core, args: &ReviewArgs) -> Result<()> {
    let (project, name) = (args.project.as_str(), args.name.as_str());
    let Some(login) = args.login.as_deref() else {
        print(&core.task_pull_reviewers(project, name).await?);
        return Ok(());
    };
    let pull = core.task_pull_ask_review(project, name, login).await?;
    let which = pull.map_or_else(String::new, |pull| format!(" #{}", pull.number));
    say(&format!("asked {login} to review{which}"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_person_is_one_line_with_what_github_says_of_them() {
        let grace = Reviewer {
            login: "grace".to_string(),
            name: Some("Grace\u{1b}[31m Hopper".to_string()),
            suggested: true,
            requested: true,
        };
        assert_eq!(
            row(&grace),
            "grace\tGrace[31m Hopper\tsuggested, asked already"
        );
        let linus = Reviewer {
            login: "linus".to_string(),
            name: None,
            suggested: false,
            requested: false,
        };
        assert_eq!(row(&linus), "linus");
    }
}
