//! `swarmed sites`: the sites agents may open in a task's browser, and those they may not, as
//! Settings lists them (`browser/sites.rs` in the core).
//!
//! Listed, one line each: the id, `allowed` or `refused`, the host, and where it counts:
//! `everywhere`, `repository NAME` or `task REPOSITORY/TASK`. A host is `example.com` for that
//! host alone or `*.example.com` for it and every name under it, with no scheme, path or port.
//! The lists count only while Settings asks before agents open a new site
//! (`browser_sites = "ask"`); keeping one meanwhile says so.
//!
//! Only the user changes the lists: a change is refused in an agent's shell, where an agent
//! could make it: a session's, where `SWARMED_SESSION` is set, or a chat's, which gets no
//! session variable but does get `SWARMED_BROWSER`. Listing still works there.

use std::collections::{HashMap, HashSet};

use anyhow::{Result, bail};
use clap::{Args, Subcommand};
use swarmed_core::{BrowserSite, BrowserSites, Core, SESSION_ENV};

use crate::say;

/// What `swarmed sites` is given: nothing to list, or a change of the lists.
#[derive(Debug, Args)]
pub(crate) struct SitesArgs {
    #[command(subcommand)]
    command: Option<SitesCommand>,
}

#[derive(Debug, Subcommand)]
pub(crate) enum SitesCommand {
    /// Let agents open HOST without asking: everywhere, or only in a repository or a task. A
    /// host kept already there is allowed from now on.
    Allow(SiteArgs),
    /// Hold agents back from HOST: everywhere, or only in a repository or a task. A host kept
    /// already there is refused from now on.
    Refuse(SiteArgs),
    /// Take a site off the lists, by the id `swarmed sites` shows.
    Remove { id: i64 },
}

/// A host and where it counts.
#[derive(Debug, Args)]
pub(crate) struct SiteArgs {
    /// The site: `example.com` for that host alone, `*.example.com` for it and every name
    /// under it. No scheme, path or port: it counts for all of them.
    host: String,
    /// Only in this repository, by its name.
    #[arg(long, value_name = "NAME")]
    repository: Option<String>,
    /// Only in this task of `--repository`, by its name.
    #[arg(long, value_name = "NAME", requires = "repository")]
    task: Option<String>,
}

/// The names the lines give the repositories and tasks sites are kept in, by id.
#[derive(Debug, Default)]
struct Names {
    repositories: HashMap<i64, String>,
    tasks: HashMap<i64, String>,
}

impl Names {
    /// The names of every repository, and of the tasks of those that `sites` keep sites in.
    fn of(core: &Core, sites: &[BrowserSite]) -> Result<Self> {
        let projects = core.projects()?;
        let in_tasks: HashSet<i64> = sites
            .iter()
            .filter(|site| site.task_id.is_some())
            .filter_map(|site| site.project_id)
            .collect();
        let mut tasks = HashMap::new();
        for project in projects
            .iter()
            .filter(|project| in_tasks.contains(&project.id))
        {
            let found = core.tasks(&project.name, true)?;
            tasks.extend(found.into_iter().map(|task| (task.id, task.name)));
        }
        let repositories = projects
            .into_iter()
            .map(|project| (project.id, project.name))
            .collect();
        Ok(Self {
            repositories,
            tasks,
        })
    }

    /// Repository `id`'s name, or its id if it has none here.
    fn repository(&self, id: i64) -> String {
        self.repositories
            .get(&id)
            .cloned()
            .unwrap_or_else(|| id.to_string())
    }

    /// Task `id`'s name, or its id if it has none here.
    fn task(&self, id: i64) -> String {
        self.tasks
            .get(&id)
            .cloned()
            .unwrap_or_else(|| id.to_string())
    }
}

/// One site's line: id, allowed or refused, host, and where it counts.
fn line(site: &BrowserSite, names: &Names) -> String {
    let said = if site.allowed { "allowed" } else { "refused" };
    let scope = match (site.project_id, site.task_id) {
        (_, Some(task)) => {
            let repository = site
                .project_id
                .map_or_else(|| "?".to_string(), |id| names.repository(id));
            format!("task {repository}/{}", names.task(task))
        }
        (Some(project), None) => format!("repository {}", names.repository(project)),
        (None, None) => "everywhere".to_string(),
    };
    format!("{}\t{said}\t{}\t{scope}", site.id, site.host)
}

/// Prints one line for each site on the lists.
fn list(core: &Core) -> Result<()> {
    let sites = core.browser_sites()?;
    let names = Names::of(core, &sites)?;
    for site in &sites {
        say(&line(site, &names));
    }
    Ok(())
}

/// Keeps `site` allowed or refused where it asks, says its line, and says when the lists do not
/// count yet.
fn keep(core: &Core, site: &SiteArgs, allowed: bool) -> Result<()> {
    let (project, task) = match (&site.repository, &site.task) {
        (Some(repository), Some(task)) => {
            let (project, task) = core.task(repository, task)?;
            (Some(project.id), Some(task.id))
        }
        (Some(repository), None) => (Some(core.project(repository)?.id), None),
        (None, _) => (None, None),
    };
    let kept = core.browser_site_add(&site.host, allowed, project, task)?;
    let names = Names::of(core, std::slice::from_ref(&kept))?;
    say(&line(&kept, &names));
    if core.settings()?.browser_sites == BrowserSites::Open {
        say("kept: the lists count once Settings asks before agents open a new site");
    }
    Ok(())
}

/// The address of the task's browser that every session's agent is given, a chat's too
/// (`browser/agents.rs` in the core).
const BROWSER_ENV: &str = "SWARMED_BROWSER";

/// What the lists of sites are, as a refusal to change them says it.
const SITES: &str = "which sites agents may open";

/// Refuses to change `what`, which only the user chooses, in an agent's shell, by the variables
/// Swarmed gives one.
pub(crate) fn changed_by_user_here(what: &str) -> Result<()> {
    let variable = |name| std::env::var(name).ok();
    changed_by_user(
        what,
        variable(SESSION_ENV).as_deref(),
        variable(BROWSER_ENV).as_deref(),
    )
}

/// Refuses to change `what` in an agent's shell: that of session `session`, or one given the
/// task's browser at `browser`, as a chat's agent is with no session variable.
fn changed_by_user(what: &str, session: Option<&str>, browser: Option<&str>) -> Result<()> {
    let shell = match (set(session), set(browser)) {
        (Some(session), _) => format!("session {session}'s shell ({SESSION_ENV} is set)"),
        (None, Some(_)) => format!("an agent's shell ({BROWSER_ENV} is set)"),
        (None, None) => return Ok(()),
    };
    bail!(
        "only the user changes {what}, and this runs in {shell}: do it in Settings, or in a \
         terminal of your own"
    )
}

/// `value`, unless it is missing or blank.
fn set(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

pub(crate) fn run(core: &Core, args: SitesArgs) -> Result<()> {
    if args.command.is_some() {
        changed_by_user_here(SITES)?;
    }
    match args.command {
        None => list(core),
        Some(SitesCommand::Allow(site)) => keep(core, &site, true),
        Some(SitesCommand::Refuse(site)) => keep(core, &site, false),
        Some(SitesCommand::Remove { id }) => {
            core.browser_site_remove(id)?;
            say("removed");
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;

    #[derive(Debug, Parser)]
    struct Cli {
        #[command(flatten)]
        args: SitesArgs,
    }

    /// `swarmed sites` with `words` after it, as read, or clap's refusal.
    fn parsed(words: &[&str]) -> Result<SitesArgs, clap::Error> {
        let words = ["sites"].iter().chain(words);
        Cli::try_parse_from(words).map(|cli| cli.args)
    }

    #[test]
    fn a_site_is_kept_everywhere_in_a_repository_or_in_one_of_its_tasks() {
        let command = |words: &[&str]| parsed(words).expect("parses").command;
        assert!(command(&[]).is_none());
        let allowed = |words: &[&str]| match command(words) {
            Some(SitesCommand::Allow(site)) => (site.host, site.repository, site.task),
            other => panic!("not allowed: {other:?}"),
        };
        assert_eq!(
            allowed(&["allow", "docs.rs"]),
            ("docs.rs".into(), None, None)
        );
        assert_eq!(
            allowed(&[
                "allow",
                "*.example.com",
                "--repository",
                "demo",
                "--task",
                "fix"
            ]),
            (
                "*.example.com".into(),
                Some("demo".into()),
                Some("fix".into())
            )
        );
        assert!(matches!(
            command(&["refuse", "evil.example", "--repository", "demo"]),
            Some(SitesCommand::Refuse(_))
        ));
        assert!(matches!(
            command(&["remove", "7"]),
            Some(SitesCommand::Remove { id: 7 })
        ));
        // A task is named within its repository.
        assert!(parsed(&["allow", "docs.rs", "--task", "fix"]).is_err());
        assert!(parsed(&["allow"]).is_err());
        assert!(parsed(&["remove", "seven"]).is_err());
    }

    #[test]
    fn a_change_is_refused_in_a_sessions_shell() {
        assert!(changed_by_user(SITES, None, None).is_ok());
        assert!(changed_by_user(SITES, Some(" "), Some("")).is_ok());
        let said = changed_by_user(SITES, Some("42"), Some("http://127.0.0.1:9"))
            .expect_err("a session's shell")
            .to_string();
        assert!(
            said.starts_with("only the user changes which sites"),
            "{said}"
        );
        assert!(
            said.contains("session 42's shell (SWARMED_SESSION is set)"),
            "{said}"
        );
    }

    #[test]
    fn a_change_is_refused_in_a_chats_shell_which_names_no_session() {
        let said = changed_by_user(SITES, None, Some("http://127.0.0.1:9"))
            .expect_err("a chat's shell")
            .to_string();
        assert!(
            said.starts_with("only the user changes which sites"),
            "{said}"
        );
        assert!(
            said.contains("an agent's shell (SWARMED_BROWSER is set)"),
            "{said}"
        );
    }

    #[test]
    fn a_line_says_the_id_the_verdict_the_host_and_where_it_counts() {
        let site = |host: &str, allowed, project_id, task_id| BrowserSite {
            id: 3,
            host: host.to_string(),
            allowed,
            project_id,
            task_id,
        };
        let names = Names {
            repositories: HashMap::from([(1, "demo".to_string())]),
            tasks: HashMap::from([(10, "fix".to_string())]),
        };
        let said = |site: &BrowserSite| line(site, &names);
        assert_eq!(
            said(&site("docs.rs", true, None, None)),
            "3\tallowed\tdocs.rs\teverywhere"
        );
        assert_eq!(
            said(&site("*.evil.example", false, Some(1), None)),
            "3\trefused\t*.evil.example\trepository demo"
        );
        assert_eq!(
            said(&site("a.example", true, Some(1), Some(10))),
            "3\tallowed\ta.example\ttask demo/fix"
        );
        assert_eq!(
            said(&site("a.example", true, Some(2), Some(20))),
            "3\tallowed\ta.example\ttask 2/20"
        );
    }
}
