//! A tracker's tokens, where rmcp asks for them: in the keychain, as `tracker.<tracker>`.
//!
//! - **What is kept** is rmcp's own record of a sign-in, as JSON: the client registered for it
//!   (dynamic registration gives a public client, with no secret), the access and refresh
//!   tokens, when they came, the scopes granted and the issuer. Nothing of it is in Swarmed's
//!   files, a log or an answer to a front end, and its `Debug` names the entry alone.
//! - **Read fresh every time**, never through the memory `secrets.rs` keeps of what it read:
//!   another Swarmed on the same data directory may have renewed the tokens meanwhile, and the
//!   refresh token it used is then spent.
//! - **One refresh at a time**, across every Swarmed: rmcp takes [`CredentialStore`]'s refresh
//!   guard before it reads the tokens to renew them, and holds it until the new ones are kept.
//!   Here that guard is a lock on `run/trackers/<tracker>.lock` ([`RefreshLock`]), waited for
//!   off the async threads.
//! - **An access token** comes from [`access_token`]: none kept is signed out at once, without
//!   the network; one that runs out within half a minute is renewed first; a renewal the
//!   server refuses is signed out too.

use std::collections::HashMap;
use std::fmt;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use rmcp::transport::auth::{
    AuthError, AuthorizationManager, AuthorizationMetadata, CredentialRefreshGuard,
    CredentialStore, StoredCredentials,
};

use super::{TrackerFailed, keychain_name};
use crate::issues::Tracker;
use crate::lock;
use crate::secrets::SecretStore;

/// A tracker's sign-in in the keychain, as rmcp keeps credentials.
pub(super) struct KeychainCredentials {
    name: String,
    secrets: Arc<dyn SecretStore>,
    lock: PathBuf,
}

impl fmt::Debug for KeychainCredentials {
    /// Names the entry, never what it holds.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeychainCredentials")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl KeychainCredentials {
    /// `tracker`'s sign-in in `secrets`, its refreshes locked under `locks`.
    pub(super) fn new(tracker: Tracker, secrets: Arc<dyn SecretStore>, locks: &Path) -> Self {
        Self {
            name: keychain_name(tracker),
            secrets,
            lock: locks.join(format!("{}.lock", tracker.name())),
        }
    }

    /// What is kept, read now; `None` when nothing is, or what is cannot be read, which is as
    /// good as signed out.
    pub(super) fn read(&self) -> Result<Option<StoredCredentials>, AuthError> {
        let kept = self.secrets.get(&self.name).map_err(store_failed)?;
        Ok(kept.and_then(|json| serde_json::from_str(&json).ok()))
    }
}

fn store_failed(error: impl fmt::Display) -> AuthError {
    AuthError::CredentialStoreError(error.to_string())
}

#[async_trait]
impl CredentialStore for KeychainCredentials {
    async fn load(&self) -> Result<Option<StoredCredentials>, AuthError> {
        self.read()
    }

    async fn save(&self, credentials: StoredCredentials) -> Result<(), AuthError> {
        let json = serde_json::to_string(&credentials).map_err(store_failed)?;
        self.secrets.set(&self.name, &json).map_err(store_failed)
    }

    async fn clear(&self) -> Result<(), AuthError> {
        self.secrets.delete(&self.name).map_err(store_failed)
    }

    async fn acquire_refresh_guard(&self) -> Result<Option<CredentialRefreshGuard>, AuthError> {
        let path = self.lock.clone();
        let locked = tokio::task::spawn_blocking(move || RefreshLock::wait_for(&path))
            .await
            .map_err(store_failed)?
            .map_err(store_failed)?;
        Ok(Some(CredentialRefreshGuard::new(locked)))
    }
}

/// The right to renew a tracker's tokens, held until it is dropped.
#[derive(Debug)]
struct RefreshLock(File);

impl RefreshLock {
    /// Takes the lock on the file at `path`, waiting for as long as another holds it.
    fn wait_for(path: &Path) -> std::io::Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)?;
        file.lock()?;
        Ok(Self(file))
    }
}

impl Drop for RefreshLock {
    fn drop(&mut self) {
        // Unlocked, not only closed: a program started meanwhile holds a copy of the file
        // until it runs, and the lock would stay with that copy, keeping the next refresh.
        let _unlocked: std::io::Result<()> = self.0.unlock();
    }
}

/// What each tracker's authorization server said of itself, kept for as long as Swarmed
/// runs, so that a call does not discover it again.
#[derive(Debug, Default)]
pub(super) struct Discovered(Mutex<HashMap<Tracker, AuthorizationMetadata>>);

/// A token `tracker`'s server takes now, from its sign-in in `credentials`, renewed first
/// when it is about to run out. Signed out when nothing is kept, or the server will not renew
/// it.
pub(super) async fn access_token(
    tracker: Tracker,
    url: &str,
    credentials: KeychainCredentials,
    discovered: &Discovered,
) -> Result<String, TrackerFailed> {
    // Nothing kept is signed out, without asking the network anything.
    let kept = credentials.read().map_err(failed)?;
    if kept.is_none_or(|kept| kept.token_response.is_none()) {
        return Err(TrackerFailed::SignedOut);
    }
    let mut manager = AuthorizationManager::new(url).await.map_err(failed)?;
    let known = lock(&discovered.0).get(&tracker).cloned();
    let metadata = if let Some(metadata) = known {
        metadata
    } else {
        let metadata = manager.resolve_metadata().await.map_err(failed)?.metadata;
        lock(&discovered.0).insert(tracker, metadata.clone());
        metadata
    };
    manager.set_metadata(metadata);
    manager.set_credential_store(credentials);
    if !manager.initialize_from_store().await.map_err(failed)? {
        return Err(TrackerFailed::SignedOut);
    }
    manager.get_access_token().await.map_err(failed)
}

/// What an OAuth failure means for a call: signed out when a sign-in is needed again, the
/// failure in words otherwise.
pub(super) fn failed(error: AuthError) -> TrackerFailed {
    match error {
        AuthError::AuthorizationRequired | AuthError::TokenRefreshRejected(_) => {
            TrackerFailed::SignedOut
        }
        error => TrackerFailed::Failed(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::MemorySecrets;

    #[tokio::test]
    async fn a_sign_in_is_kept_whole_under_its_name_and_read_fresh() {
        let dir = tempfile::tempdir().expect("dir");
        let secrets: Arc<dyn SecretStore> = Arc::new(MemorySecrets::default());
        let store = KeychainCredentials::new(Tracker::Linear, Arc::clone(&secrets), dir.path());
        assert!(store.load().await.expect("loads").is_none());
        let credentials = StoredCredentials::new("client-1".to_string(), None, vec![], Some(5));
        store.save(credentials).await.expect("saves");
        let kept = secrets.get("tracker.linear").expect("reads").expect("kept");
        assert!(kept.contains("client-1"), "{kept}");
        // Another Swarmed's renewal, written meanwhile, is what is read next.
        let renewed = StoredCredentials::new("client-2".to_string(), None, vec![], Some(9));
        let json = serde_json::to_string(&renewed).expect("writes");
        secrets.set("tracker.linear", &json).expect("sets");
        let loaded = store.load().await.expect("loads").expect("there");
        assert_eq!(loaded.client_id, "client-2");
        // What cannot be read is as good as nothing.
        secrets.set("tracker.linear", "{not json").expect("sets");
        assert!(store.load().await.expect("loads").is_none());
        store.clear().await.expect("clears");
        assert_eq!(secrets.get("tracker.linear").expect("reads"), None);
        // Its `Debug` names the entry, never what it holds.
        assert_eq!(
            format!("{store:?}"),
            "KeychainCredentials { name: \"tracker.linear\", .. }"
        );
    }

    #[tokio::test]
    async fn a_refresh_holds_the_trackers_lock_until_its_guard_goes() {
        let dir = tempfile::tempdir().expect("dir");
        let secrets: Arc<dyn SecretStore> = Arc::new(MemorySecrets::default());
        let store = KeychainCredentials::new(Tracker::Jira, secrets, &dir.path().join("trackers"));
        let guard = store.acquire_refresh_guard().await.expect("locks");
        let path = dir.path().join("trackers").join("jira.lock");
        let other = File::open(&path).expect("there");
        assert!(other.try_lock().is_err(), "held while the guard is");
        drop(guard);
        assert!(other.try_lock().is_ok(), "free once it goes");
    }

    #[test]
    fn a_refresh_lock_goes_though_a_copy_of_its_file_is_still_open() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("jira.lock");
        let held = RefreshLock::wait_for(&path).expect("locks");
        // What a program being started has of it until it runs.
        let copy = held.0.try_clone().expect("copies");
        let other = File::open(&path).expect("there");
        assert!(other.try_lock().is_err(), "held while it is kept");
        drop(held);
        assert!(other.try_lock().is_ok(), "free though the copy is open");
        drop(copy);
    }

    #[tokio::test]
    async fn without_a_kept_sign_in_a_token_is_signed_out_without_the_network() {
        let dir = tempfile::tempdir().expect("dir");
        let secrets: Arc<dyn SecretStore> = Arc::new(MemorySecrets::default());
        let store = KeychainCredentials::new(Tracker::Linear, secrets, dir.path());
        // An address nothing answers at: reaching for it would fail otherwise.
        let token = access_token(
            Tracker::Linear,
            "http://127.0.0.1:9/mcp",
            store,
            &Discovered::default(),
        )
        .await;
        assert_eq!(token, Err(TrackerFailed::SignedOut));
        assert_eq!(
            failed(AuthError::TokenRefreshRejected("invalid_grant".to_string())),
            TrackerFailed::SignedOut
        );
        assert!(matches!(
            failed(AuthError::TokenRefreshFailed("timed out".to_string())),
            TrackerFailed::Failed(_)
        ));
    }
}
