//! Signing Swarmed in to a tracker: OAuth 2.1 in the user's browser, with PKCE and a client
//! registered for the sign-in, as the MCP specification has it.
//!
//! - **Start** ([`Core::tracker_sign_in_start`]) binds a listener on a free port of
//!   `127.0.0.1`, discovers the server's metadata, asks only read scopes ([`scopes`]; renewal
//!   too, where the server offers it), registers a client named Swarmed with the listener's
//!   address to come back to, and returns the consent page's address for the front end to
//!   open. What a server offers is what its resource's metadata lists and its authorization
//!   server's: Atlassian lists its scopes only in the first, so reading the second alone would
//!   ask too few, and every tool but Jira's own would answer that the scope is insufficient.
//!   What waits is kept in memory, one per tracker; one left for longer than [`WAIT`] is
//!   dropped by the next start.
//! - **Finish** ([`Core::tracker_sign_in_finish`]) waits, at most [`WAIT`] from the start, for
//!   the browser to come back to the callback with the state the consent page's address sent
//!   (`callback.rs`: anything else is "not found", and the wait goes on), trades the code for
//!   tokens (rmcp checks that state again), keeps them in the keychain (`tokens.rs`), and
//!   answers the tab with a plain page. It then asks the server who signed in ([`who`]: Linear
//!   `whoami`, or `get_user` for `me`; Atlassian `atlassianUserInfo`) and keeps the name in
//!   `tracker_sign_ins`; a name it cannot read is kept empty, the sign-in good all the same.
//!   Atlassian's answer holds no name, only an account id.
//! - **Without the macOS keychain** there is nowhere to keep a sign-in, and starting one says so.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rmcp::transport::auth::{AuthError, AuthorizationManager, AuthorizationRequest, OAuthState};
use serde_json::{Value, json};
use tokio::net::TcpListener;

use super::callback::{self, Came};
use super::tokens::KeychainCredentials;
use super::{SignInStart, TrackerSignIn, mcp, refused};
use crate::issues::{Tracker, person_name};
use crate::{Core, Result, lock};

/// How long a sign-in waits for the browser to come back, from its start.
const WAIT: Duration = Duration::from_mins(5);

/// Said when there is no keychain to keep a sign-in in.
const NO_KEYCHAIN: &str = "signing in to an issue tracker needs the macOS keychain, where \
     Swarmed keeps the sign-in: there is none here";

/// The scopes always asked of Linear: reading, and nothing else.
const LINEAR_SCOPES: [&str; 1] = ["read"];

/// The scopes always asked of Atlassian: reading and searching Jira's issues.
const ATLASSIAN_SCOPES: [&str; 2] = ["read:jira:agent-interface", "search:jira:agent-interface"];

/// Atlassian's scopes asked too where its server offers them: who the user is, and which sites
/// the sign-in reaches.
const ATLASSIAN_IF_OFFERED: [&str; 2] = ["read:me", "read:account"];

/// Asked of every tracker whose server offers it: renewal, so that the sign-in outlasts its
/// first token. rmcp adds it only where the authorization server's metadata lists it, and
/// Atlassian lists it only in its resource's.
const RENEWAL: &str = "offline_access";

/// A sign-in waiting for the browser.
pub(super) struct Pending {
    tracker: Tracker,
    listener: TcpListener,
    state: OAuthState,
    /// The state the consent page's address sends, which the browser brings back.
    sent: String,
    started: Instant,
}

impl fmt::Debug for Pending {
    /// Names its tracker, never its state.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pending")
            .field("tracker", &self.tracker)
            .finish_non_exhaustive()
    }
}

/// The scopes `tracker` is asked for: its own, then those asked where its server offers them
/// (`supported`, as its resource and its authorization server list them), renewal last.
fn scopes(tracker: Tracker, supported: &[String]) -> Vec<String> {
    let offered = |scope: &&str| supported.iter().any(|one| one == scope);
    let scopes: Vec<&str> = match tracker {
        Tracker::Linear => LINEAR_SCOPES.into(),
        Tracker::Jira => ATLASSIAN_SCOPES
            .into_iter()
            .chain(ATLASSIAN_IF_OFFERED.into_iter().filter(offered))
            .collect(),
    };
    let renewal = [RENEWAL].into_iter().filter(offered);
    scopes
        .into_iter()
        .chain(renewal)
        .map(String::from)
        .collect()
}

/// A new sign-in's id: its tracker, the time and a count, unique within the process.
fn new_id(tracker: Tracker) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let count = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("{}-{nanos:x}-{count}", tracker.name())
}

/// What an OAuth failure while signing in to `tracker` is said as.
fn oauth_refused(tracker: Tracker) -> impl Fn(AuthError) -> crate::Error {
    move |error| refused(format!("signing in to {} failed: {error}", tracker.said()))
}

/// The tools that say who is signed in to `tracker`, tried in turn.
fn who_tools(tracker: Tracker) -> Vec<(&'static str, Value)> {
    match tracker {
        Tracker::Linear => vec![("whoami", json!({})), ("get_user", json!({"query": "me"}))],
        Tracker::Jira => vec![("atlassianUserInfo", json!({}))],
    }
}

impl Core {
    /// Begins signing Swarmed in to `tracker`: the consent page to open in the user's browser,
    /// and the id to finish it by. Refused without the macOS keychain, and when the tracker's
    /// server cannot be reached or registers no client.
    pub async fn tracker_sign_in_start(&self, tracker: Tracker) -> Result<SignInStart> {
        let secrets = self.trackers.secrets.clone();
        let secrets = secrets.ok_or_else(|| refused(NO_KEYCHAIN))?;
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let port = listener.local_addr()?.port();
        let redirect = format!("http://127.0.0.1:{port}/callback");
        let failed = oauth_refused(tracker);
        let mut manager = AuthorizationManager::new(mcp::server_url(tracker))
            .await
            .map_err(&failed)?;
        let resolved = manager.resolve_metadata().await.map_err(&failed)?;
        // rmcp hands the resource's scopes (RFC 9728) back only through `select_initial_scopes`.
        let mut supported = manager.select_initial_scopes(&[]).await;
        supported.extend(resolved.metadata.scopes_supported.unwrap_or_default());
        let scopes = scopes(tracker, &supported);
        let credentials =
            KeychainCredentials::new(tracker, Arc::clone(&secrets), &self.trackers.locks);
        manager.set_credential_store(credentials);
        let mut state = OAuthState::Unauthorized(manager);
        let request = AuthorizationRequest::new(redirect)
            .with_client_name("Swarmed")
            .with_scopes(scopes);
        state.start_authorization(request).await.map_err(&failed)?;
        let url = state.get_authorization_url().await.map_err(&failed)?;
        let sent = callback::state_of(&url).ok_or_else(|| {
            refused(format!(
                "signing in to {} failed: its consent page's address sends no state",
                tracker.said()
            ))
        })?;
        let id = new_id(tracker);
        let mut pending = lock(&self.trackers.pending);
        // One sign-in waits per tracker, and none for longer than it may.
        pending.retain(|_, waiting| waiting.tracker != tracker && waiting.started.elapsed() < WAIT);
        let waiting = Pending {
            tracker,
            listener,
            state,
            sent,
            started: Instant::now(),
        };
        pending.insert(id.clone(), waiting);
        Ok(SignInStart { id, url })
    }

    /// Finishes sign-in `id`: waits for the browser to come back from the consent page, at most
    /// five minutes from the start, keeps the tokens in the keychain and the user's name in
    /// Swarmed's table, and says who is signed in. Refused when the sign-in is not waiting, the
    /// browser does not come back in time, or the user or the tracker refused.
    pub async fn tracker_sign_in_finish(&self, id: &str) -> Result<TrackerSignIn> {
        let waiting = lock(&self.trackers.pending).remove(id);
        let waiting =
            waiting.ok_or_else(|| refused("that sign-in is no longer waiting: start it again"))?;
        let Pending {
            tracker,
            listener,
            mut state,
            sent,
            started,
        } = waiting;
        let left = WAIT.saturating_sub(started.elapsed());
        let next = callback::next_callback(&listener, &sent, callback::HEAD_WAIT);
        let back = tokio::time::timeout(left, next).await;
        let (mut stream, came) = back
            .map_err(|_| {
                refused(format!(
                    "the browser did not come back from {} within five minutes: sign in again",
                    tracker.said()
                ))
            })?
            .map_err(|error| refused(format!("the browser could not come back: {error}")))?;
        let traded = match came {
            Came::Refused(why) => Err(format!("{} refused the sign-in: {why}", tracker.said())),
            Came::Allowed { code, issuer } => state
                .handle_callback_with_issuer(&code, &sent, issuer.as_deref())
                .await
                .map_err(|error| format!("signing in to {} failed: {error}", tracker.said())),
        };
        let said = match &traded {
            Ok(()) => format!("Swarmed is signed in to {}.", tracker.said()),
            Err(why) => format!("{why}."),
        };
        let page = callback::page(&format!("{said} You can close this tab."));
        callback::answer(&mut stream, "200 OK", &page).await;
        traded.map_err(refused)?;
        let who = self.who(tracker).await;
        self.store().tracker_signed_in(tracker, &who)?;
        Ok(TrackerSignIn {
            tracker,
            who: Some(who),
        })
    }

    /// The name of who is signed in to `tracker`, as its server says it; empty when none of
    /// the tools that say it answers with one.
    async fn who(&self, tracker: Tracker) -> String {
        let mut tools = who_tools(tracker).into_iter();
        let mut name = None;
        while name.is_none()
            && let Some((tool, arguments)) = tools.next()
        {
            let answer = self.tracker_call(tracker, tool, arguments).await;
            name = answer.ok().as_ref().and_then(person_name);
        }
        name.unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_read_scopes_are_asked_and_atlassians_others_where_offered() {
        assert_eq!(scopes(Tracker::Linear, &[]), ["read"]);
        let linear = ["read", "write", "openid", "email"].map(String::from);
        assert_eq!(scopes(Tracker::Linear, &linear), ["read"]);
        // As Atlassian's resource lists them: renewal among them, never a write scope asked.
        let offered = ["read:me", "write:jira-work", "offline_access"].map(String::from);
        assert_eq!(
            scopes(Tracker::Jira, &offered),
            [
                "read:jira:agent-interface",
                "search:jira:agent-interface",
                "read:me",
                "offline_access"
            ]
        );
        assert_eq!(
            scopes(Tracker::Jira, &[]),
            ["read:jira:agent-interface", "search:jira:agent-interface"]
        );
    }

    #[test]
    fn each_sign_in_has_an_id_of_its_own() {
        let first = new_id(Tracker::Linear);
        assert!(first.starts_with("linear-"), "{first}");
        assert_ne!(first, new_id(Tracker::Linear));
    }
}
