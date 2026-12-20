//! Which sites agents may open in a task's browser, and which they may not (#712).
//!
//! - **A setting, off by default** (`browser_sites`). Open, nothing is held and the lists are
//!   kept but not used. Asking, a top-level navigation the session's tools make to a site on no
//!   list is held until the user answers a card in the session's conversation
//!   ([`AgentEvent::SiteAsked`], [`AgentEvent::SiteAnswered`]): Allow once, For this task,
//!   Always (this repository, or everywhere), Refuse. The hold itself is `hold.rs`'s.
//! - **Lists by host**, in the store's `browser_sites`: allowed or refused, everywhere, in a
//!   repository or in a task. `example.com` is that host alone; `*.example.com` is it and every
//!   name under it. Scheme and port count for nothing. One row per scope and host: keeping a
//!   host again in the same scope changes whether it is allowed. A repository's rows go with
//!   it; a task's go with its removal ([`Core::browser_sites_forgotten`]). A change publishes
//!   [`AgentEvent::ConfigChanged`] of kind [`SITES_CHANGED`] on session id 0, and one made by
//!   another Swarmed is noticed by its rows (`elsewhere.rs`).
//! - **The verdict on an address** ([`Core::browser_site_verdict`]), first that applies: the
//!   setting open allows it; an address that is not `http` or `https` is allowed (`about:`,
//!   `data:` and the like are the page's own); the task's own addresses are allowed: this
//!   machine (`localhost`, `*.localhost`, `127.0.0.0/8`, `::1`, and the addresses meaning every
//!   interface, which `reach.rs` opens as `localhost`) and the host of the task's `open_url`;
//!   then the lists, the task's, its repository's, then everywhere's, where the first scope
//!   with a match decides and in it a refusal beats an allowance; then the local network
//!   (private and link-local addresses, `*.local`, `*.lan`, `*.internal`, `*.home.arpa` and
//!   names of one label), allowed or asked about by `browser_local_network`; anything else is
//!   asked about. A stack's printed addresses are always this machine's (`reach::local`), so
//!   they need no look at the stack, which would knock on its ports at every navigation.
//! - **By name only.** No host is looked up: a name that resolves to the local network counts
//!   as any other site, and an address typed as a number counts by its number.
//! - **What cannot be read asks.** Settings that cannot be read ask rather than allow, and a
//!   list that cannot be read matches nothing. An `http` or `https` address whose host cannot
//!   be read is refused: no list could ever name it.
//! - **Hosts as written.** A host kept on a list is in lower case, with an IP address in its
//!   shortest form (an IPv6 one in brackets, as an address has it). A name in another script
//!   is refused, with a word to write it as Chrome sends it, in punycode (`xn--`): Chrome's
//!   addresses would never match it, and Swarmed converts nothing.
//! - **Not reachable through `configure`**, not even as a proposal (`configure.rs`).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use rusqlite::{Row, params};
use serde::{Deserialize, Serialize};

use crate::Core;
use crate::account_usage::seconds_now;
use crate::agent::AgentEvent;
use crate::error::{Error, Result};
use crate::settings::{BrowserSites, LocalNetwork};
use crate::store::{Store, Task};

/// What [`AgentEvent::ConfigChanged`] names a change of the lists of sites.
pub(crate) const SITES_CHANGED: &str = "browser_sites";

/// The domains whose names are on the local network.
const LOCAL_DOMAINS: [&str; 4] = ["local", "lan", "internal", "home.arpa"];

/// What a wildcard host starts with.
const ANY_UNDER: &str = "*.";

/// A site on the lists of a task's browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BrowserSite {
    /// The row's id.
    pub id: i64,
    /// The host, in lower case: `example.com` for that host alone, `*.example.com` for it and
    /// every name under it.
    pub host: String,
    /// Whether agents may open it; refused otherwise.
    pub allowed: bool,
    /// The repository it is kept for; `None`, with no task, for everywhere.
    pub project_id: Option<i64>,
    /// The task it is kept for, in the repository `project_id` names; `None` for the
    /// repository, or everywhere.
    pub task_id: Option<i64>,
}

/// What the user chose for a site the task's browser held a navigation to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SiteChoice {
    /// Allowed this time only: nothing is kept.
    Once,
    /// Allowed for the rest of the task.
    Task,
    /// Allowed in the task's repository from now on.
    Repository,
    /// Allowed everywhere from now on.
    Everywhere,
    /// Refused this time: nothing is kept.
    Refuse,
}

/// What becomes of a navigation in a task's browser ([`Core::browser_site_verdict`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    /// It goes on.
    Allow,
    /// It fails at once.
    Refuse,
    /// It waits for the user's answer; `local` when the site is on the local network.
    Ask {
        /// Whether the site is on the local network.
        local: bool,
    },
}

/// An `http` or `https` address, as far as the lists and the card need it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Address {
    /// `http` or `https`, in lower case.
    pub(crate) scheme: String,
    /// The host, in lower case and without a trailing dot; an IPv6 address in brackets.
    pub(crate) host: String,
    /// The port, if the address names one.
    pub(crate) port: Option<String>,
    /// The path, without a query or a fragment.
    pub(crate) path: String,
}

impl Address {
    /// Reads `url` as an `http` or `https` address; `None` for any other, or for one whose host
    /// cannot be read.
    pub(crate) fn of(url: &str) -> Option<Self> {
        let (scheme, rest) = url.trim().split_once("://")?;
        let scheme = scheme.to_ascii_lowercase();
        if !is_web(&scheme) {
            return None;
        }
        let end = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
        let (authority, after) = rest.split_at(end);
        // Whoever signs in is no part of the site, and never shown.
        let authority = authority.rsplit_once('@').map_or(authority, |(_, at)| at);
        let (host, port) = host_and_port(authority)?;
        let path = after.find(['?', '#']).map_or(after, |at| &after[..at]);
        Some(Self {
            scheme,
            host,
            port,
            path: path.to_string(),
        })
    }

    /// The address as the card shows it: scheme, host, port and path, never a query or a
    /// fragment, which may hold a token, nor who signs in.
    pub(crate) fn shown(&self) -> String {
        let port = self
            .port
            .as_deref()
            .map_or_else(String::new, |port| format!(":{port}"));
        format!("{}://{}{port}{}", self.scheme, self.host, self.path)
    }
}

/// Whether `scheme`, in lower case, is one whose navigations are judged.
fn is_web(scheme: &str) -> bool {
    matches!(scheme, "http" | "https")
}

/// The host, in lower case without a trailing dot, and the port of an address's authority.
fn host_and_port(authority: &str) -> Option<(String, Option<String>)> {
    let (host, port) = if let Some(inside) = authority.strip_prefix('[') {
        let (address, after) = inside.split_once(']')?;
        let port = match after {
            "" => None,
            after => Some(after.strip_prefix(':')?),
        };
        (format!("[{address}]"), port)
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) => (host.to_string(), Some(port)),
            None => (authority.to_string(), None),
        }
    };
    let port = port.filter(|port| !port.is_empty());
    if port.is_some_and(|port| !port.bytes().all(|byte| byte.is_ascii_digit())) {
        return None;
    }
    let host = host.to_lowercase();
    let host = host.strip_suffix('.').unwrap_or(&host);
    // An empty host has one empty label.
    if host.split('.').any(str::is_empty) {
        return None;
    }
    Some((host.to_string(), port.map(str::to_string)))
}

/// The IP address `host` is, as an address writes it: an IPv6 one in brackets.
fn ip_of(host: &str) -> Option<IpAddr> {
    match host
        .strip_prefix('[')
        .and_then(|inside| inside.strip_suffix(']'))
    {
        Some(inside) => inside.parse::<Ipv6Addr>().ok().map(IpAddr::V6),
        None => host.parse::<Ipv4Addr>().ok().map(IpAddr::V4),
    }
}

/// Whether `host` is `domain` or a name under it.
fn under(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|before| before.ends_with('.'))
}

/// Whether `pattern`, a host as the lists keep it, names `host`, as an address has it.
fn names(pattern: &str, host: &str) -> bool {
    match pattern.strip_prefix(ANY_UNDER) {
        Some(domain) => under(host, domain),
        None => pattern == host,
    }
}

/// Whether `host` is this machine: `localhost` and the names under it, a loopback address, or
/// one that means every interface, which `reach.rs` opens as `localhost`.
fn is_this_machine(host: &str) -> bool {
    if under(host, "localhost") {
        return true;
    }
    match ip_of(host) {
        Some(IpAddr::V4(v4)) => v4.is_loopback() || v4.is_unspecified(),
        Some(IpAddr::V6(v6)) => {
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback())
        }
        None => false,
    }
}

/// Whether `host` is on the local network, by its name or number alone: a private or
/// link-local address, a name under one of [`LOCAL_DOMAINS`], or a name of one label.
fn on_local_network(host: &str) -> bool {
    let private = |v4: Ipv4Addr| v4.is_private() || v4.is_link_local();
    match ip_of(host) {
        Some(IpAddr::V4(v4)) => private(v4),
        Some(IpAddr::V6(v6)) => v6.to_ipv4_mapped().map_or_else(
            || v6.is_unique_local() || v6.is_unicast_link_local(),
            private,
        ),
        None => !host.contains('.') || LOCAL_DOMAINS.iter().any(|domain| under(host, domain)),
    }
}

/// What the lists say of `host` for task `task` of repository `project`: the task's rows
/// first, then the repository's, then everywhere's. The first scope with a match decides, and
/// in it a refusal beats an allowance. `None` when no list names it.
fn on_the_lists(sites: &[BrowserSite], project: i64, task: i64, host: &str) -> Option<Verdict> {
    let scopes = [
        (Some(project), Some(task)),
        (Some(project), None),
        (None, None),
    ];
    scopes.into_iter().find_map(|(project, task)| {
        let matched = sites.iter().filter(|site| {
            site.project_id == project && site.task_id == task && names(&site.host, host)
        });
        matched.fold(None, |verdict, site| match (verdict, site.allowed) {
            (Some(Verdict::Refuse), _) | (_, false) => Some(Verdict::Refuse),
            (_, true) => Some(Verdict::Allow),
        })
    })
}

/// `typed` as the lists keep a host, or why it cannot be one: in lower case, trimmed, `*.`
/// at its start at most once, with no scheme, path, port, spaces, empty labels or letters
/// beyond ASCII. An IP address is kept in its shortest form, an IPv6 one in brackets.
fn host_kept(typed: &str) -> std::result::Result<String, String> {
    let host = typed.trim().to_lowercase();
    if host.is_empty() {
        return Err("write a site, such as example.com or *.example.com".to_string());
    }
    if host.contains("://") {
        return Err(format!(
            "`{typed}` is an address: write its site alone, without http:// or https://, \
             such as example.com"
        ));
    }
    if host.chars().any(char::is_whitespace) {
        return Err(format!("`{typed}` holds a space: a site has none"));
    }
    if host.contains(['/', '?', '#', '\\']) {
        return Err(format!(
            "`{typed}` has a path: write its site alone, such as example.com"
        ));
    }
    if let Some(ip) = ip_kept(&host) {
        return Ok(ip);
    }
    let (any_under, name) = match host.strip_prefix(ANY_UNDER) {
        Some(name) => (true, name),
        None => (false, host.as_str()),
    };
    name_checked(typed, name)?;
    Ok(if any_under {
        format!("{ANY_UNDER}{name}")
    } else {
        name.to_string()
    })
}

/// `host` as the lists keep an IP address, if it is one: an IPv6 one with or without its
/// brackets.
fn ip_kept(host: &str) -> Option<String> {
    let inside = host
        .strip_prefix('[')
        .and_then(|inside| inside.strip_suffix(']'))
        .unwrap_or(host);
    if let Ok(v6) = inside.parse::<Ipv6Addr>() {
        return Some(format!("[{v6}]"));
    }
    host.parse::<Ipv4Addr>().ok().map(|v4| v4.to_string())
}

/// Refuses a host's name, without its `*.`, that is no name: one with a port, a `*` left in
/// it, an empty label, or a character no name has. A name in another script is refused too:
/// Chrome sends it in punycode, which it would never match.
fn name_checked(typed: &str, name: &str) -> std::result::Result<(), String> {
    if !name.is_ascii() {
        return Err(format!(
            "`{typed}` has letters Chrome sends otherwise: write the site as Chrome sends it, \
             in punycode, such as xn--bcher-kva.example for bücher.example"
        ));
    }
    if name.contains(':') {
        return Err(format!(
            "`{typed}` has a port: write its site alone, such as example.com, which counts \
             for every port"
        ));
    }
    if name.contains('*') {
        return Err(format!(
            "`{typed}` has a `*` that is not at its start: write *.example.com for \
             example.com and every name under it"
        ));
    }
    if name.split('.').any(str::is_empty) {
        return Err(format!(
            "`{typed}` has an empty part between its dots: write it as example.com"
        ));
    }
    let named = |letter: char| letter.is_ascii_alphanumeric() || matches!(letter, '-' | '_' | '.');
    if let Some(letter) = name.chars().find(|letter| !named(*letter)) {
        return Err(format!(
            "`{typed}` holds `{letter}`, which no site's name has"
        ));
    }
    Ok(())
}

impl Store {
    /// Every site on the lists, in the order they were first kept.
    fn browser_sites(&self) -> Result<Vec<BrowserSite>> {
        let sql = "SELECT id, host, allowed, project_id, task_id FROM browser_sites ORDER BY id";
        let mut statement = self.conn.prepare(sql)?;
        let rows = statement.query_map([], site_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The sites that count for task `task` of repository `project`: its own, its
    /// repository's, and everywhere's.
    fn browser_sites_for(&self, project: i64, task: i64) -> Result<Vec<BrowserSite>> {
        let sql = "SELECT id, host, allowed, project_id, task_id FROM browser_sites \
                   WHERE task_id = ?2 OR (task_id IS NULL AND project_id = ?1) \
                   OR (task_id IS NULL AND project_id IS NULL) ORDER BY id";
        let mut statement = self.conn.prepare(sql)?;
        let rows = statement.query_map(params![project, task], site_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Keeps `host` in its scope, allowed or not: a new row, or the one there already, which
    /// keeps its id and changes whether it is allowed.
    fn browser_site_put(
        &self,
        host: &str,
        allowed: bool,
        project: Option<i64>,
        task: Option<i64>,
    ) -> Result<BrowserSite> {
        let sql = "INSERT INTO browser_sites (host, allowed, project_id, task_id, created_at) \
                   VALUES (?1, ?2, ?3, ?4, ?5) \
                   ON CONFLICT DO UPDATE SET allowed = excluded.allowed \
                   RETURNING id, host, allowed, project_id, task_id";
        let kept = self.conn.query_row(
            sql,
            params![host, allowed, project, task, seconds_now()],
            site_from_row,
        )?;
        Ok(kept)
    }

    /// Deletes site `id`; says whether it was there.
    fn browser_site_delete(&self, id: i64) -> Result<bool> {
        let sql = "DELETE FROM browser_sites WHERE id = ?1";
        Ok(self.conn.execute(sql, params![id])? > 0)
    }

    /// Deletes task `task`'s sites; says how many there were.
    fn browser_sites_delete_of_task(&self, task: i64) -> Result<usize> {
        let sql = "DELETE FROM browser_sites WHERE task_id = ?1";
        Ok(self.conn.execute(sql, params![task])?)
    }
}

fn site_from_row(row: &Row<'_>) -> rusqlite::Result<BrowserSite> {
    Ok(BrowserSite {
        id: row.get(0)?,
        host: row.get(1)?,
        allowed: row.get(2)?,
        project_id: row.get(3)?,
        task_id: row.get(4)?,
    })
}

impl Core {
    /// What becomes of a navigation of task `task`'s browser to `url`, in the order the
    /// module's doc comment gives. Settings that cannot be read ask, and lists that cannot be
    /// read match nothing.
    pub(crate) fn browser_site_verdict(&self, task: &Task, url: &str) -> Verdict {
        let settings = self.settings().ok();
        if settings
            .as_ref()
            .is_some_and(|settings| settings.browser_sites == BrowserSites::Open)
        {
            return Verdict::Allow;
        }
        let Some((scheme, _)) = url.trim().split_once(':') else {
            return Verdict::Allow;
        };
        if !is_web(&scheme.to_ascii_lowercase()) {
            return Verdict::Allow;
        }
        let Some(address) = Address::of(url) else {
            return Verdict::Refuse;
        };
        let host = address.host.as_str();
        if is_this_machine(host) || self.task_own_host(task).as_deref() == Some(host) {
            return Verdict::Allow;
        }
        let sites = self.store().browser_sites_for(task.project_id, task.id);
        let listed = sites
            .ok()
            .and_then(|sites| on_the_lists(&sites, task.project_id, task.id, host));
        if let Some(verdict) = listed {
            return verdict;
        }
        if !on_local_network(host) {
            return Verdict::Ask { local: false };
        }
        let allows_local =
            settings.is_some_and(|settings| settings.browser_local_network == LocalNetwork::Allow);
        if allows_local {
            Verdict::Allow
        } else {
            Verdict::Ask { local: true }
        }
    }

    /// The host of task `task`'s `open_url`, if its repository names one. A chat and a group's
    /// task have no stack of their own.
    fn task_own_host(&self, task: &Task) -> Option<String> {
        let project = self.store().project_by_id(task.project_id).ok()??;
        if !project.has_repository() {
            return None;
        }
        let config = self
            .config_in(&project.name, task.environment.as_deref())
            .ok()?;
        let url = self.url_of(&project, &config, task).ok()??;
        Address::of(&url).map(|address| address.host)
    }

    /// Keeps what the user chose for `host`, which task `task`'s browser held a navigation to:
    /// allowed for the task, its repository or everywhere. Allowing once and refusing keep
    /// nothing: the hold has them.
    ///
    /// # Errors
    ///
    /// `Error::SiteInvalid` for a host the lists cannot keep, and the store's errors.
    pub fn browser_site_keep(&self, task: &Task, host: &str, choice: SiteChoice) -> Result<()> {
        let scope = match choice {
            SiteChoice::Once | SiteChoice::Refuse => return Ok(()),
            SiteChoice::Task => (Some(task.project_id), Some(task.id)),
            SiteChoice::Repository => (Some(task.project_id), None),
            SiteChoice::Everywhere => (None, None),
        };
        self.browser_site_add(host, true, scope.0, scope.1)?;
        Ok(())
    }

    /// Every site on the lists of the tasks' browsers, in the order they were first kept.
    ///
    /// # Errors
    ///
    /// The store's errors.
    pub fn browser_sites(&self) -> Result<Vec<BrowserSite>> {
        self.store().browser_sites()
    }

    /// Keeps `host` allowed or refused: everywhere with neither id, in repository
    /// `project_id`, or in task `task_id`, whose repository is taken for it when not given.
    /// A host kept already in that scope keeps its row, which changes whether it is allowed.
    ///
    /// # Errors
    ///
    /// `Error::SiteInvalid` for a host the lists cannot keep (it says why), a repository or
    /// task that is not there, or a task outside the repository given; and the store's errors.
    pub fn browser_site_add(
        &self,
        host: &str,
        allowed: bool,
        project_id: Option<i64>,
        task_id: Option<i64>,
    ) -> Result<BrowserSite> {
        let host = host_kept(host).map_err(Error::SiteInvalid)?;
        let project_id = self.site_scope(project_id, task_id)?;
        let site = self
            .store()
            .browser_site_put(&host, allowed, project_id, task_id)?;
        self.browser_sites_changed();
        Ok(site)
    }

    /// The repository a site is kept in, for repository `project` and task `task` as asked:
    /// the task's own when it names one. Refuses a repository or a task that is not there, and
    /// a task outside the repository named.
    fn site_scope(&self, project: Option<i64>, task: Option<i64>) -> Result<Option<i64>> {
        let Some(task) = task else {
            return project
                .map(|project| self.site_repository(project))
                .transpose();
        };
        let found = self
            .store()
            .task_by_id(task)?
            .filter(|found| !found.archived);
        let found = found.ok_or_else(|| Error::SiteInvalid(format!("there is no task {task}")))?;
        if project.is_some_and(|project| project != found.project_id) {
            return Err(Error::SiteInvalid(format!(
                "task {task} is not in that repository"
            )));
        }
        Ok(Some(found.project_id))
    }

    /// Repository `project`, refused if it is not there.
    fn site_repository(&self, project: i64) -> Result<i64> {
        match self.store().project_by_id(project)? {
            Some(_) => Ok(project),
            None => Err(Error::SiteInvalid(format!(
                "there is no repository {project}"
            ))),
        }
    }

    /// Takes site `id` off the lists.
    ///
    /// # Errors
    ///
    /// `Error::SiteNotFound` if no site has that id, and the store's errors.
    pub fn browser_site_remove(&self, id: i64) -> Result<()> {
        if !self.store().browser_site_delete(id)? {
            return Err(Error::SiteNotFound(id));
        }
        self.browser_sites_changed();
        Ok(())
    }

    /// Deletes removed task `task`'s sites: removing a task only archives its row, which keeps
    /// them by their key.
    pub(crate) fn browser_sites_forgotten(&self, task: i64) -> Result<()> {
        if self.store().browser_sites_delete_of_task(task)? > 0 {
            self.browser_sites_changed();
        }
        Ok(())
    }

    /// Tells every front end that the lists of sites are no longer what they read.
    pub(crate) fn browser_sites_changed(&self) {
        let kind = SITES_CHANGED.to_string();
        self.live.publish_apart(AgentEvent::ConfigChanged { kind });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(host: &str, allowed: bool, project: Option<i64>, task: Option<i64>) -> BrowserSite {
        BrowserSite {
            id: 0,
            host: host.to_string(),
            allowed,
            project_id: project,
            task_id: task,
        }
    }

    #[test]
    fn a_host_is_kept_in_lower_case_and_anything_but_a_host_is_refused_with_why() {
        let kept = |typed: &str| host_kept(typed);
        assert_eq!(kept("  Example.COM "), Ok("example.com".to_string()));
        assert_eq!(kept("*.Example.com"), Ok("*.example.com".to_string()));
        assert_eq!(kept("intranet"), Ok("intranet".to_string()));
        assert_eq!(
            kept("my_host-1.example"),
            Ok("my_host-1.example".to_string())
        );
        assert_eq!(kept("XN--Bcher-kva.de"), Ok("xn--bcher-kva.de".to_string()));
        assert_eq!(kept("192.168.1.5"), Ok("192.168.1.5".to_string()));
        assert_eq!(kept("[FE80:0::1]"), Ok("[fe80::1]".to_string()));
        assert_eq!(kept("2001:db8:0:0::1"), Ok("[2001:db8::1]".to_string()));
        let refused = [
            ("", "write a site"),
            ("https://example.com", "without http://"),
            ("example.com/docs", "has a path"),
            ("example.com?x=1", "has a path"),
            ("exa mple.com", "space"),
            ("example.com:8080", "has a port"),
            ("*.*.example.com", "not at its start"),
            ("ex*ample.com", "not at its start"),
            ("example..com", "empty part"),
            (".example.com", "empty part"),
            ("example.com.", "empty part"),
            ("*.", "empty part"),
            ("user@example.com", "holds `@`"),
            ("bücher.de", "in punycode, such as xn--"),
            ("*.例え.jp", "in punycode"),
        ];
        for (typed, why) in refused {
            let said = kept(typed).expect_err(typed);
            assert!(said.contains(why), "{typed}: {said}");
        }
    }

    #[test]
    fn an_address_is_read_for_its_host_and_shown_without_query_fragment_or_who_signs_in() {
        let address =
            Address::of("HTTPS://me:secret@Docs.Example.com.:8443/a/b?token=1#top").expect("reads");
        assert_eq!(address.host, "docs.example.com");
        assert_eq!(address.port.as_deref(), Some("8443"));
        assert_eq!(address.shown(), "https://docs.example.com:8443/a/b");
        let six = Address::of("http://[FE80::1]:3000/").expect("reads");
        assert_eq!(six.host, "[fe80::1]");
        assert_eq!(six.shown(), "http://[fe80::1]:3000/");
        assert_eq!(Address::of("http://example.com").expect("reads").path, "");
        for unread in [
            "about:blank",
            "data:text/html,hi",
            "ftp://example.com/",
            "http://",
            "http://example.com:80x/",
            "http://[::1/",
            "http://a..b/",
        ] {
            assert_eq!(Address::of(unread), None, "{unread}");
        }
    }

    #[test]
    fn a_host_names_itself_and_a_wildcard_names_its_domain_and_every_name_under_it() {
        assert!(names("example.com", "example.com"));
        assert!(!names("example.com", "www.example.com"));
        assert!(names("*.example.com", "example.com"));
        assert!(names("*.example.com", "a.b.example.com"));
        assert!(!names("*.example.com", "badexample.com"));
        assert!(!names("*.example.com", "example.com.evil.net"));
        assert!(names("[::1]", "[::1]"));
    }

    #[test]
    fn this_machine_and_the_local_network_are_told_by_name_or_number() {
        for own in [
            "localhost",
            "app.localhost",
            "127.0.0.1",
            "127.4.5.6",
            "0.0.0.0",
            "[::1]",
            "[::]",
            "[::ffff:127.0.0.1]",
        ] {
            assert!(is_this_machine(own), "{own}");
        }
        for elsewhere in ["localhost.example.com", "128.0.0.1", "[::2]", "example.com"] {
            assert!(!is_this_machine(elsewhere), "{elsewhere}");
        }
        for local in [
            "10.1.2.3",
            "172.16.0.9",
            "192.168.1.1",
            "169.254.3.4",
            "[fd12::1]",
            "[fe80::1]",
            "[::ffff:192.168.0.1]",
            "printer.local",
            "nas.lan",
            "db.internal",
            "router.home.arpa",
            "home.arpa",
            "intranet",
        ] {
            assert!(on_local_network(local), "{local}");
        }
        for public in [
            "8.8.8.8",
            "172.32.0.1",
            "[2001:db8::1]",
            "example.com",
            "local.example.com",
            "notlocal",
        ] {
            assert_eq!(on_local_network(public), public == "notlocal", "{public}");
        }
    }

    #[test]
    fn the_first_scope_with_a_match_decides_and_in_it_a_refusal_beats_an_allowance() {
        let (project, task) = (1, 10);
        let sites = [
            site("*.example.com", true, None, None),
            site("evil.example.com", false, Some(project), None),
            site("evil.example.com", true, Some(project), Some(task)),
            site("*.both.net", true, None, None),
            site("both.net", false, None, None),
            site("other.org", true, Some(2), None),
            site("other.org", false, Some(2), Some(20)),
        ];
        let verdict = |task: i64, host: &str| on_the_lists(&sites, project, task, host);
        assert_eq!(verdict(task, "www.example.com"), Some(Verdict::Allow));
        // The task's own list names it first; another task of the repository has its
        // repository's refusal.
        assert_eq!(verdict(task, "evil.example.com"), Some(Verdict::Allow));
        assert_eq!(verdict(11, "evil.example.com"), Some(Verdict::Refuse));
        assert_eq!(verdict(task, "both.net"), Some(Verdict::Refuse));
        assert_eq!(verdict(task, "www.both.net"), Some(Verdict::Allow));
        // Another repository's and another task's lists count for nothing here.
        assert_eq!(verdict(task, "other.org"), None);
    }

    /// A core in `dir` with repository `p`, whose `open_url` is on `preview.example.dev`, and
    /// its task `t`.
    fn core_with_task(dir: &std::path::Path) -> (Core, Task) {
        let paths = crate::Paths {
            data_dir: dir.join("data"),
            worktrees_root: dir.join("worktrees"),
            claude_config: dir.join("claude.json"),
            codex_config: dir.join("codex.toml"),
            opencode_config_dir: dir.join("opencode"),
            grok_config: dir.join("grok/config.toml"),
            cursor_mcp: dir.join("cursor/mcp.json"),
            chrome_caches: None,
        };
        let config = paths.project_config("p");
        std::fs::create_dir_all(config.parent().expect("has one")).expect("makes");
        std::fs::write(
            &config,
            "open_url = \"https://Preview.example.dev:8443/\"\n",
        )
        .expect("writes");
        let backend = std::sync::Arc::new(crate::agent::FakeBackend::default());
        let core = Core::with_backend(paths, backend).expect("opens");
        let task = {
            let store = core.store();
            let project = store.project_insert("p", dir).expect("inserts");
            store
                .task_insert(&crate::store::NewTask {
                    project_id: project.id,
                    name: "t",
                    branch: "b",
                    base_ref: "main",
                    worktree_path: dir,
                    slot: 1,
                    environment: None,
                    branch_made: true,
                    issue: None,
                    tracker_issue: None,
                    fetched_head: None,
                    account: None,
                    group_task: None,
                })
                .expect("inserts")
        };
        (core, task)
    }

    fn sites_set(core: &Core, sites: BrowserSites, local: LocalNetwork) {
        let mut settings = core.settings().expect("reads");
        settings.browser_sites = sites;
        settings.browser_local_network = local;
        core.set_settings(&settings).expect("saves");
    }

    #[test]
    fn a_navigation_is_judged_by_the_setting_the_tasks_own_addresses_the_lists_then_the_local_network()
     {
        let dir = tempfile::tempdir().expect("temp dir");
        let (core, task) = core_with_task(dir.path());
        let verdict = |url: &str| core.browser_site_verdict(&task, url);
        // Open, the default: nothing is held, whatever the lists say.
        core.browser_site_add("example.com", false, None, None)
            .expect("adds");
        assert_eq!(verdict("https://example.com/"), Verdict::Allow);

        sites_set(&core, BrowserSites::Ask, LocalNetwork::Ask);
        assert_eq!(verdict("https://example.com/"), Verdict::Refuse);
        for allowed in [
            "about:blank",
            "data:text/html,hi",
            "chrome-error://chromewebdata/",
            "http://localhost:5173/",
            "http://api.localhost/",
            "http://127.0.0.1:3000/x",
            "http://[::1]:8080/",
            "http://0.0.0.0:4000/",
            "https://preview.example.dev/any/path",
        ] {
            assert_eq!(verdict(allowed), Verdict::Allow, "{allowed}");
        }
        assert_eq!(verdict("https://docs.rs/"), Verdict::Ask { local: false });
        assert_eq!(
            verdict("http://192.168.1.10/"),
            Verdict::Ask { local: true }
        );
        assert_eq!(
            verdict("http://printer.local/"),
            Verdict::Ask { local: true }
        );
        assert_eq!(verdict("http:///nothing"), Verdict::Refuse);

        // The task's own allowance comes before everywhere's refusal; the local network on a
        // list is judged by the list.
        let kept = core.browser_site_add("example.com", true, None, Some(task.id));
        assert_eq!(kept.expect("adds").project_id, Some(task.project_id));
        core.browser_site_add("192.168.1.10", false, Some(task.project_id), None)
            .expect("adds");
        assert_eq!(verdict("https://example.com/"), Verdict::Allow);
        assert_eq!(verdict("http://192.168.1.10/"), Verdict::Refuse);

        sites_set(&core, BrowserSites::Ask, LocalNetwork::Allow);
        assert_eq!(verdict("http://192.168.1.10/"), Verdict::Refuse);
        assert_eq!(verdict("http://nas.lan/"), Verdict::Allow);
        assert_eq!(verdict("https://docs.rs/"), Verdict::Ask { local: false });
    }

    #[test]
    fn a_choice_is_kept_in_its_scope_and_once_or_refused_keeps_nothing() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (core, task) = core_with_task(dir.path());
        let mut heard = core.subscribe();
        for choice in [SiteChoice::Once, SiteChoice::Refuse] {
            core.browser_site_keep(&task, "a.example", choice)
                .expect("keeps");
        }
        assert_eq!(core.browser_sites().expect("lists"), Vec::new());
        assert!(heard.try_recv().is_err(), "nothing changed");
        core.browser_site_keep(&task, "a.example", SiteChoice::Task)
            .expect("keeps");
        core.browser_site_keep(&task, "b.example", SiteChoice::Repository)
            .expect("keeps");
        core.browser_site_keep(&task, "c.example", SiteChoice::Everywhere)
            .expect("keeps");
        let scopes: Vec<_> = core
            .browser_sites()
            .expect("lists")
            .into_iter()
            .map(|site| (site.host, site.allowed, site.project_id, site.task_id))
            .collect();
        let (project, id) = (Some(task.project_id), Some(task.id));
        assert_eq!(
            scopes,
            [
                ("a.example".to_string(), true, project, id),
                ("b.example".to_string(), true, project, None),
                ("c.example".to_string(), true, None, None),
            ]
        );
        let published = heard.try_recv().expect("published");
        assert_eq!(published.session_id, 0);
        assert!(matches!(
            published.event,
            AgentEvent::ConfigChanged { kind } if kind == SITES_CHANGED
        ));
    }

    #[test]
    fn a_host_kept_again_in_its_scope_keeps_its_row_and_a_removed_task_takes_its_rows_along() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (core, task) = core_with_task(dir.path());
        let first = core
            .browser_site_add("*.Example.com", true, None, None)
            .expect("adds");
        let again = core
            .browser_site_add("*.example.com", false, None, None)
            .expect("adds");
        assert_eq!((again.id, again.allowed), (first.id, false));
        let in_task = core
            .browser_site_add("*.example.com", true, Some(task.project_id), Some(task.id))
            .expect("adds");
        assert_ne!(in_task.id, first.id);
        assert_eq!(core.browser_sites().expect("lists").len(), 2);

        let refused = |result: Result<BrowserSite>| match result {
            Err(Error::SiteInvalid(why)) => why,
            other => panic!("not refused: {other:?}"),
        };
        assert!(refused(core.browser_site_add("a b", true, None, None)).contains("space"));
        assert!(refused(core.browser_site_add("x.dev", true, Some(99), None)).contains("99"));
        assert!(refused(core.browser_site_add("x.dev", true, None, Some(99))).contains("99"));
        let elsewhere =
            core.browser_site_add("x.dev", true, Some(task.project_id + 1), Some(task.id));
        assert!(refused(elsewhere).contains("not in that repository"));
        assert!(matches!(
            core.browser_site_remove(12345),
            Err(Error::SiteNotFound(12345))
        ));

        core.task_archived(task.id).expect("archives");
        let left = core.browser_sites().expect("lists");
        assert_eq!(
            left.iter().map(|site| site.id).collect::<Vec<_>>(),
            [first.id]
        );
        core.browser_site_remove(first.id).expect("removes");
        assert_eq!(core.browser_sites().expect("lists"), Vec::new());
    }
}
