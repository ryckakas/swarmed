//! The repository a pull request is in, named exactly.
//!
//! `gh pr list` and `gh pr view` pick the repository `gh`'s own way (its default repository),
//! while the `{owner}` and `{repo}` of `gh api` may name another remote's: in a clone whose
//! `origin` is the user's fork and `upstream` the repository itself, a review could go to
//! another pull request of the same number. So every `gh api` call names the repository the
//! pull request's own address names, and its host when that is not github.com; and a task on a
//! pull request fetches from the git remote whose address is that repository, or `origin` when
//! none is. A list of issues is counted in the repository its first issue's address names, as
//! `gh issue list` picked it (`issues/counts.rs`).

/// A repository on a GitHub host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GitHubRepo {
    /// The host, such as `github.com` or a GitHub Enterprise server.
    pub(crate) host: String,
    pub(crate) owner: String,
    pub(crate) name: String,
}

/// The host and the path of an address: `https://host/path`, `ssh://user@host:22/path`, or
/// git's `user@host:path`.
fn host_and_path(address: &str) -> Option<(&str, &str)> {
    let address = address.trim();
    let (authority, path) = match address.split_once("://") {
        Some((_, rest)) => rest.split_once('/')?,
        // Git's short form for ssh, `git@github.com:owner/name.git`.
        None => address.split_once(':')?,
    };
    let host = authority.rsplit('@').next()?;
    // A port, after the host.
    let host = host.split(':').next()?;
    (!host.is_empty() && !path.starts_with('/')).then_some((host, path))
}

/// Whether `owner` and `name` can be a GitHub repository's: letters, digits, `-`, `_` and `.`,
/// and neither `.` nor `..`, so that they name nothing else in a REST path.
fn named(owner: &str, name: &str) -> bool {
    let fits = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    fits(owner) && fits(name)
}

impl GitHubRepo {
    /// The repository of a pull request's address,
    /// `https://<host>/<owner>/<name>/pull/<number>`.
    pub(crate) fn of_pull_url(url: &str) -> Option<Self> {
        Self::of_item_url(url, "pull")
    }

    /// The repository of an issue's address, `https://<host>/<owner>/<name>/issues/<number>`.
    pub(crate) fn of_issue_url(url: &str) -> Option<Self> {
        Self::of_item_url(url, "issues")
    }

    /// The repository of the address of one of its pull requests or issues, `kind` naming
    /// which, as the path between the name and the number does.
    fn of_item_url(url: &str, kind: &str) -> Option<Self> {
        let (host, path) = host_and_path(url)?;
        let parts: Vec<&str> = path.trim_end_matches('/').split('/').collect();
        let [owner, name, said, number] = parts.as_slice() else {
            return None;
        };
        let plain = *said == kind && named(owner, name) && number.parse::<u64>().is_ok();
        plain.then(|| Self {
            host: host.to_string(),
            owner: (*owner).to_string(),
            name: (*name).to_string(),
        })
    }

    /// The repository a git remote's address names, in its https and ssh forms; `None` for a
    /// folder or anything with more or less than an owner and a name.
    pub(crate) fn of_remote(address: &str) -> Option<Self> {
        let (host, path) = host_and_path(address)?;
        let path = path.trim_end_matches('/').trim_end_matches(".git");
        let (owner, name) = path.split_once('/')?;
        named(owner, name).then(|| Self {
            host: host.to_string(),
            owner: owner.to_string(),
            name: name.to_string(),
        })
    }

    /// Whether a remote's address names this repository. GitHub's names ignore case, and the
    /// host is not compared: an ssh alias such as `github-work:` stands for a real host.
    pub(crate) fn is_at(&self, address: &str) -> bool {
        Self::of_remote(address).is_some_and(|remote| {
            remote.owner.eq_ignore_ascii_case(&self.owner)
                && remote.name.eq_ignore_ascii_case(&self.name)
        })
    }

    /// What `gh api` is told of the host, which it would take as github.com otherwise.
    pub(crate) fn hostname_args(&self) -> Vec<String> {
        if self.host.eq_ignore_ascii_case("github.com") {
            Vec::new()
        } else {
            vec!["--hostname".to_string(), self.host.clone()]
        }
    }

    /// What `gh` is asked to call GitHub's API with `args` on this repository's host: `api`,
    /// the host when it is not github.com, then `args`.
    pub(crate) fn api_args(&self, args: &[&str]) -> Vec<String> {
        let mut all = vec!["api".to_string()];
        all.extend(self.hostname_args());
        all.extend(args.iter().map(ToString::to_string));
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(host: &str, owner: &str, name: &str) -> GitHubRepo {
        GitHubRepo {
            host: host.to_string(),
            owner: owner.to_string(),
            name: name.to_string(),
        }
    }

    #[test]
    fn a_pull_requests_address_names_its_repository() {
        assert_eq!(
            GitHubRepo::of_pull_url("https://github.com/acme/shop/pull/12"),
            Some(repo("github.com", "acme", "shop"))
        );
        assert_eq!(
            GitHubRepo::of_pull_url("https://ghe.corp.example/team/api/pull/7/"),
            Some(repo("ghe.corp.example", "team", "api"))
        );
        for not_one in [
            "https://github.com/acme/shop/issues/12",
            "https://github.com/acme/shop/pull/twelve",
            "https://github.com/acme/pull/12",
            "https://github.com/../shop/pull/12",
            "https://github.com/acme/sh%2Fop/pull/12",
            "",
        ] {
            assert_eq!(GitHubRepo::of_pull_url(not_one), None, "{not_one}");
        }
    }

    #[test]
    fn a_remotes_address_names_its_repository_in_every_form() {
        let shop = Some(repo("github.com", "acme", "shop"));
        for address in [
            "https://github.com/acme/shop.git",
            "https://github.com/acme/shop",
            "https://token@github.com/acme/shop.git\n",
            "git@github.com:acme/shop.git",
            "ssh://git@github.com/acme/shop",
            "ssh://git@github.com:22/acme/shop.git",
        ] {
            assert_eq!(GitHubRepo::of_remote(address), shop, "{address}");
        }
        assert_eq!(
            GitHubRepo::of_remote("git@ghe.corp.example:team/api.git"),
            Some(repo("ghe.corp.example", "team", "api"))
        );
        for not_one in [
            "/Users/me/code/shop",
            "https://github.com/acme",
            "https://github.com/acme/shop/extra",
        ] {
            assert_eq!(GitHubRepo::of_remote(not_one), None, "{not_one}");
        }
    }

    #[test]
    fn a_remote_is_matched_by_owner_and_name_and_the_host_is_told_when_not_github() {
        let shop = GitHubRepo::of_pull_url("https://github.com/Acme/Shop/pull/1").expect("one");
        assert!(shop.is_at("git@github.com:acme/shop.git"));
        assert!(shop.is_at("git@github-work:acme/shop.git"), "an ssh alias");
        assert!(!shop.is_at("git@github.com:me/shop.git"), "a fork of it");
        assert!(!shop.is_at("/Users/me/shop"));
        assert_eq!(shop.hostname_args(), Vec::<String>::new());
        assert_eq!(
            shop.api_args(&["graphql", "-f", "q"]),
            ["api", "graphql", "-f", "q"]
        );
        let enterprise = GitHubRepo::of_pull_url("https://ghe.corp/team/api/pull/1").expect("one");
        assert_eq!(enterprise.hostname_args(), ["--hostname", "ghe.corp"]);
        assert_eq!(
            enterprise.api_args(&["graphql"]),
            ["api", "--hostname", "ghe.corp", "graphql"]
        );
    }

    #[test]
    fn an_issues_address_names_its_repository() {
        assert_eq!(
            GitHubRepo::of_issue_url("https://github.com/acme/shop/issues/12"),
            Some(repo("github.com", "acme", "shop"))
        );
        assert_eq!(
            GitHubRepo::of_issue_url("https://ghe.corp.example/team/api/issues/7/"),
            Some(repo("ghe.corp.example", "team", "api"))
        );
        for not_one in [
            "https://github.com/acme/shop/pull/12",
            "https://github.com/acme/shop/issues/twelve",
            "https://github.com/../shop/issues/12",
            "u12",
        ] {
            assert_eq!(GitHubRepo::of_issue_url(not_one), None, "{not_one}");
        }
    }
}
