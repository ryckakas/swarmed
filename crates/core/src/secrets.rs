//! API keys and a repository's secrets: where they are kept, and how they reach an agent.
//!
//! A key or a secret is written once and afterwards only ever read to be placed in an agent's
//! environment. It is never returned to a front end, logged, or stored in Swarmed's own files.
//!
//! **API keys** are for a fixed list of providers (`PROVIDERS`), and are handed to agents other
//! than Claude Code (`key_env`).
//!
//! **A repository's secrets** are the user's own, such as a test key of a payment provider: any
//! name a variable can have but Swarmed's own (`SWARMED_*`). Each value is kept in the keychain
//! as `project:<repository>:<NAME>`, apart from the provider keys; which names a repository has
//! is a table (`project_secrets`), so that listing them never reads the keychain. Every agent of
//! the repository's tasks, Claude Code too, gets each as `$NAME` when it starts (`spec_for`),
//! after what the task's environment sets, so a secret wins over a variable of the same name;
//! hooks and stacks do not get them. An agent asks for one by name (`configure/secret.rs`): the
//! user types the value into the proposal, and it comes from that answer straight here, never
//! through the agent's words or the conversation. Removing the repository removes them, so that
//! one added again under its name starts with none.
//!
//! What was read is kept in memory for as long as the app runs (`Remembered`), and so is what
//! was found missing or removed: a value another process sets or replaces meanwhile, such as
//! with `swarmed key set`, is seen by a running app at its next start.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Mutex;

use rusqlite::params;
use serde::Serialize;

use crate::environments::is_variable_name;
use crate::error::{Error, Result};
use crate::store::{Project, Store, Task};
use crate::{Core, lock};

/// The providers a key can be stored for: the environment variable agents read it from, and
/// the provider's name.
const PROVIDERS: &[(&str, &str)] = &[
    ("OPENROUTER_API_KEY", "OpenRouter"),
    ("OPENAI_API_KEY", "OpenAI"),
    ("ANTHROPIC_API_KEY", "Anthropic API"),
    ("GEMINI_API_KEY", "Google Gemini"),
    ("CURSOR_API_KEY", "Cursor"),
];

/// Somewhere secrets are kept by name.
pub trait SecretStore: fmt::Debug + Send + Sync {
    /// The secret stored under `name`, if there is one.
    fn get(&self, name: &str) -> Result<Option<String>>;
    /// Stores `value` under `name`, replacing what was there.
    fn set(&self, name: &str, value: &str) -> Result<()>;
    /// Removes the secret stored under `name`. Not an error if there is none.
    fn delete(&self, name: &str) -> Result<()>;
    /// Whether a secret is stored under `name`. A store that can tell without reading the
    /// secret does so, since on macOS reading is what the user gets asked about.
    fn has(&self, name: &str) -> Result<bool> {
        Ok(self.get(name)?.is_some())
    }
}

/// A store that reads each secret from `inner` at most once for as long as the app runs.
///
/// Every read of the keychain can put a password prompt in front of the user, so what was
/// read is kept in memory, where it would end up anyway: in the environment of the agents.
/// Whoever else changes the keychain meanwhile is noticed the next time the app starts.
pub struct Remembered<S> {
    inner: S,
    read: Mutex<BTreeMap<String, Option<String>>>,
}

impl<S> Remembered<S> {
    /// Wraps `inner`, having read nothing yet.
    pub fn new(inner: S) -> Self {
        Self {
            inner,
            read: Mutex::new(BTreeMap::new()),
        }
    }
}

impl<S> fmt::Debug for Remembered<S> {
    /// Never prints the secrets.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Remembered(<redacted>)")
    }
}

impl<S: SecretStore> SecretStore for Remembered<S> {
    fn get(&self, name: &str) -> Result<Option<String>> {
        if let Some(known) = lock(&self.read).get(name) {
            return Ok(known.clone());
        }
        let value = self.inner.get(name)?;
        lock(&self.read).insert(name.to_string(), value.clone());
        Ok(value)
    }

    fn set(&self, name: &str, value: &str) -> Result<()> {
        self.inner.set(name, value)?;
        lock(&self.read).insert(name.to_string(), Some(value.to_string()));
        Ok(())
    }

    fn delete(&self, name: &str) -> Result<()> {
        self.inner.delete(name)?;
        lock(&self.read).insert(name.to_string(), None);
        Ok(())
    }

    fn has(&self, name: &str) -> Result<bool> {
        if let Some(known) = lock(&self.read).get(name) {
            return Ok(known.is_some());
        }
        self.inner.has(name)
    }
}

/// Secrets held in memory until the process ends: for tests, and for platforms without a
/// keychain Swarmed knows.
#[derive(Default)]
pub struct MemorySecrets(Mutex<BTreeMap<String, String>>);

impl fmt::Debug for MemorySecrets {
    /// Never prints the secrets.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("MemorySecrets(<redacted>)")
    }
}

impl SecretStore for MemorySecrets {
    fn get(&self, name: &str) -> Result<Option<String>> {
        Ok(lock(&self.0).get(name).cloned())
    }

    fn set(&self, name: &str, value: &str) -> Result<()> {
        lock(&self.0).insert(name.to_string(), value.to_string());
        Ok(())
    }

    fn delete(&self, name: &str) -> Result<()> {
        lock(&self.0).remove(name);
        Ok(())
    }
}

/// The user's login keychain on macOS.
#[cfg(target_os = "macos")]
#[derive(Debug, Default, Clone, Copy)]
pub struct Keychain;

#[cfg(target_os = "macos")]
mod keychain {
    use security_framework::base::Error as KeychainError;
    use security_framework::item::{ItemClass, ItemSearchOptions};
    use security_framework::passwords::{
        delete_generic_password, get_generic_password, set_generic_password,
    };

    use super::{Error, Keychain, Result, SecretStore};

    /// The name every entry is filed under in Keychain Access.
    const SERVICE: &str = "Swarmed";
    /// `errSecItemNotFound`: there is no such entry.
    const NOT_FOUND: i32 = -25300;

    fn failed(error: KeychainError) -> Error {
        Error::Secrets(error.to_string())
    }

    /// Turns "no such entry" into `None` and passes every other failure on.
    fn found<T>(result: std::result::Result<T, KeychainError>) -> Result<Option<T>> {
        match result {
            Ok(value) => Ok(Some(value)),
            Err(error) if error.code() == NOT_FOUND => Ok(None),
            Err(error) => Err(failed(error)),
        }
    }

    impl SecretStore for Keychain {
        fn get(&self, name: &str) -> Result<Option<String>> {
            let bytes = found(get_generic_password(SERVICE, name))?;
            Ok(bytes.map(|bytes| String::from_utf8_lossy(&bytes).into_owned()))
        }

        fn set(&self, name: &str, value: &str) -> Result<()> {
            set_generic_password(SERVICE, name, value.as_bytes()).map_err(failed)
        }

        fn delete(&self, name: &str) -> Result<()> {
            found(delete_generic_password(SERVICE, name)).map(drop)
        }

        /// Looks the entry up by its attributes alone. The secret is not read, so macOS has
        /// nothing to ask the user about.
        fn has(&self, name: &str) -> Result<bool> {
            let mut search = ItemSearchOptions::new();
            search
                .class(ItemClass::generic_password())
                .service(SERVICE)
                .account(name)
                .load_attributes(true);
            Ok(found(search.search())?.is_some_and(|entries| !entries.is_empty()))
        }
    }
}

/// The keychain itself, read anew each time, where there is one Swarmed knows: for what
/// another process may change meanwhile, such as a tracker's tokens (`trackers/tokens.rs`).
#[must_use]
pub fn keychain() -> Option<std::sync::Arc<dyn SecretStore>> {
    #[cfg(target_os = "macos")]
    return Some(std::sync::Arc::new(Keychain));
    #[cfg(not(target_os = "macos"))]
    return None;
}

/// Where API keys are kept on this platform.
#[must_use]
pub fn platform_store() -> Box<dyn SecretStore> {
    #[cfg(target_os = "macos")]
    return Box::new(Remembered::new(Keychain));
    #[cfg(not(target_os = "macos"))]
    return Box::new(MemorySecrets::default());
}

/// One provider a key can be stored for, and whether one is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApiKeyInfo {
    /// The environment variable agents read the key from; also the key's name in the store.
    pub name: String,
    /// The provider's name.
    pub provider: String,
    /// Whether a key is stored.
    pub stored: bool,
}

/// Environment variables holding secrets, for one agent process.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct SecretEnv(pub Vec<(String, String)>);

impl fmt::Debug for SecretEnv {
    /// Prints the names and never the values.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names = self.0.iter().map(|(name, _)| name);
        f.debug_list().entries(names).finish()
    }
}

fn known(name: &str) -> Result<&'static str> {
    let provider = PROVIDERS.iter().find(|(known, _)| *known == name);
    provider
        .map(|(known, _)| *known)
        .ok_or_else(|| Error::UnknownApiKey(name.to_string()))
}

/// What the names of Swarmed's own variables start with, which no secret may take the place of.
const SWARMED_PREFIX: &str = "SWARMED_";

/// Whether `name` can be a repository's secret's: a variable's name, and none of Swarmed's own
/// in any case.
pub(crate) fn is_secret_name(name: &str) -> bool {
    let swarmed = name
        .get(..SWARMED_PREFIX.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(SWARMED_PREFIX));
    is_variable_name(name) && !swarmed
}

/// `name` if it can be a repository's secret's. The refusal says the name: only the user's
/// own front ends give one here, and `configure` checks it first without saying it.
fn secret_name_checked(name: &str) -> Result<&str> {
    if !is_variable_name(name) {
        return Err(Error::InvalidVariable(name.to_string()));
    }
    if !is_secret_name(name) {
        return Err(Error::ReservedSecretName(name.to_string()));
    }
    Ok(name)
}

/// Where repository `project`'s secret `name` is kept in the keychain, apart from the provider
/// keys. A repository's name is unique and never changes.
fn project_account(project: &str, name: &str) -> String {
    format!("project:{project}:{name}")
}

impl Store {
    /// The names of repository `project`'s secrets, in order.
    fn project_secret_names(&self, project: i64) -> Result<Vec<String>> {
        let mut statement = self
            .conn
            .prepare("SELECT name FROM project_secrets WHERE project_id = ?1 ORDER BY name")?;
        let names = statement.query_map(params![project], |row| row.get(0))?;
        Ok(names.collect::<rusqlite::Result<_>>()?)
    }

    /// Lists `name` among repository `project`'s secrets, if it is not yet.
    fn project_secret_add(&self, project: i64, name: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO project_secrets (project_id, name) VALUES (?1, ?2)",
            params![project, name],
        )?;
        Ok(())
    }

    /// Takes `name` off repository `project`'s secrets.
    fn project_secret_delete(&self, project: i64, name: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM project_secrets WHERE project_id = ?1 AND name = ?2",
            params![project, name],
        )?;
        Ok(())
    }
}

impl Core {
    /// The providers a key can be stored for, and which have one. Never the keys themselves.
    pub fn api_keys(&self) -> Result<Vec<ApiKeyInfo>> {
        let info = |(name, provider): &(&str, &str)| {
            Ok(ApiKeyInfo {
                name: (*name).to_string(),
                provider: (*provider).to_string(),
                stored: self.secrets.has(name)?,
            })
        };
        PROVIDERS.iter().map(info).collect()
    }

    /// Stores a provider's key. Sessions started from now on get it.
    pub fn set_api_key(&self, name: &str, key: &str) -> Result<()> {
        let name = known(name)?;
        let key = key.trim();
        if key.is_empty() {
            return Err(Error::EmptyApiKey);
        }
        self.secrets.set(name, key)
    }

    /// Removes a provider's key.
    pub fn delete_api_key(&self, name: &str) -> Result<()> {
        self.secrets.delete(known(name)?)
    }

    /// Every stored key, as the environment an agent is started with, but for one that signs in by
    /// itself alone (`Capabilities::own_sign_in`).
    pub(crate) fn key_env(&self) -> Result<SecretEnv> {
        let mut env = vec![];
        for (name, _) in PROVIDERS {
            let key = self.secrets.get(name)?;
            env.extend(key.map(|key| ((*name).to_string(), key)));
        }
        Ok(SecretEnv(env))
    }

    /// The names of repository `project`'s secrets, in order. Never their values: the keychain
    /// is not read. The chats have none.
    pub fn project_secrets(&self, project: &str) -> Result<Vec<String>> {
        let project = self.project(project)?;
        self.store().project_secret_names(project.id)
    }

    /// Keeps `value` as repository `project`'s secret `name`, in place of the one it had. Every
    /// agent of the repository's tasks gets it as `$name` from its next start. Refused for a
    /// name no variable can have ([`Error::InvalidVariable`]) or one of Swarmed's own
    /// ([`Error::ReservedSecretName`]), for an empty value ([`Error::EmptySecret`]) and for the
    /// chats ([`Error::NoRepository`]). No error says the value.
    pub fn set_project_secret(&self, project: &str, name: &str, value: &str) -> Result<()> {
        let project = self.project(project)?;
        project.repo()?;
        let name = secret_name_checked(name.trim())?;
        let value = value.trim();
        if value.is_empty() {
            return Err(Error::EmptySecret);
        }
        // The value first, so that no name is listed without its value having been kept. Where
        // the store keeps nothing past the process (`MemorySecrets`, without a keychain), a later
        // process finds the name without it, and passes it over (`project_secret_env`).
        self.secrets
            .set(&project_account(&project.name, name), value)?;
        self.store().project_secret_add(project.id, name)
    }

    /// Removes repository `project`'s secret `name`, from the keychain and then from the list.
    /// Its agents no longer get it from their next start. Not an error if it has none of that
    /// name.
    pub fn delete_project_secret(&self, project: &str, name: &str) -> Result<()> {
        let project = self.project(project)?;
        let name = name.trim();
        self.secrets.delete(&project_account(&project.name, name))?;
        self.store().project_secret_delete(project.id, name)
    }

    /// The secrets of the repository `task` is in, as the variables its agents are started
    /// with: none for a chat. One whose value is no longer in the keychain is passed over.
    pub(crate) fn project_secret_env(&self, task: &Task) -> Result<Vec<(String, String)>> {
        let Some(project) = self.store().project_by_id(task.project_id)? else {
            return Ok(vec![]);
        };
        if project.chats {
            return Ok(vec![]);
        }
        // Read before the keychain is, which may take a while: the store is not held meanwhile.
        let names = self.store().project_secret_names(project.id)?;
        let mut env = vec![];
        for name in names {
            let value = self.secrets.get(&project_account(&project.name, &name))?;
            env.extend(value.map(|value| (name, value)));
        }
        Ok(env)
    }

    /// Takes repository `project`'s secrets out of the keychain as it is removed, so that one
    /// added later under its name does not find them. Their names go with its row.
    pub(crate) fn forget_project_secrets(&self, project: &Project) -> Result<()> {
        let names = self.store().project_secret_names(project.id)?;
        for name in names {
            self.secrets
                .delete(&project_account(&project.name, &name))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Counts how often it is read, and holds one secret.
    #[derive(Debug, Default)]
    struct Counting {
        reads: Mutex<u32>,
        held: MemorySecrets,
    }

    impl SecretStore for Counting {
        fn get(&self, name: &str) -> Result<Option<String>> {
            *lock(&self.reads) += 1;
            self.held.get(name)
        }

        fn set(&self, name: &str, value: &str) -> Result<()> {
            self.held.set(name, value)
        }

        fn delete(&self, name: &str) -> Result<()> {
            self.held.delete(name)
        }

        /// Told without reading, as the keychain can.
        fn has(&self, name: &str) -> Result<bool> {
            Ok(lock(&self.held.0).contains_key(name))
        }
    }

    #[test]
    fn a_secret_is_read_from_the_store_once_and_never_to_see_whether_it_is_there() {
        let inner = Counting::default();
        inner.set("a", "sk-one").expect("stores");
        let store = Remembered::new(inner);
        let reads = |store: &Remembered<Counting>| *lock(&store.inner.reads);

        // Asking whether it is there reads nothing.
        assert!(store.has("a").expect("looks"));
        assert!(!store.has("b").expect("looks"));
        assert_eq!(reads(&store), 0);
        // Reading it, and reading that another is missing, happens once each.
        for _ in 0..3 {
            assert_eq!(store.get("a").expect("reads").as_deref(), Some("sk-one"));
            assert_eq!(store.get("b").expect("reads"), None);
        }
        assert_eq!(reads(&store), 2);
        // What is written or removed through it is known without reading again.
        store.set("b", "sk-two").expect("stores");
        store.delete("a").expect("deletes");
        assert_eq!(store.get("b").expect("reads").as_deref(), Some("sk-two"));
        assert_eq!(store.get("a").expect("reads"), None);
        assert!(!store.has("a").expect("looks"));
        assert_eq!(reads(&store), 2);
        assert!(!format!("{store:?}").contains("sk-"));
    }

    /// Touches the real keychain, so it is run by hand: `cargo test -- --ignored keychain`.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "writes to the login keychain of whoever runs it"]
    fn the_keychain_says_whether_an_entry_is_there_without_reading_it() {
        let name = "swarmed-test-entry";
        Keychain.delete(name).expect("deletes");
        assert!(!Keychain.has(name).expect("looks"));
        Keychain.set(name, "nothing secret").expect("stores");
        assert!(Keychain.has(name).expect("looks"));
        Keychain.delete(name).expect("deletes");
        assert!(!Keychain.has(name).expect("looks"));
    }

    #[test]
    fn secret_environments_print_names_only() {
        let env = SecretEnv(vec![("OPENROUTER_API_KEY".into(), "sk-or-123".into())]);
        assert_eq!(format!("{env:?}"), r#"["OPENROUTER_API_KEY"]"#);
        let store = MemorySecrets::default();
        store.set("a", "sk-secret").expect("stores");
        assert!(!format!("{store:?}").contains("sk-secret"));
    }

    #[test]
    fn a_secret_is_named_as_a_variable_and_never_as_one_of_swarmed_s_own() {
        assert!(is_secret_name("STRIPE_TEST_KEY") && is_secret_name("_token1"));
        assert!(is_secret_name("SWARMED") && is_secret_name("SWARM_KEY"));
        for name in [
            "SWARMED_SESSION",
            "swarmed_browser",
            "Swarmed_X",
            "1KEY",
            "A-B",
            "",
        ] {
            assert!(!is_secret_name(name), "{name}");
        }
        assert!(matches!(
            secret_name_checked("SWARMED_TASK"),
            Err(Error::ReservedSecretName(_))
        ));
        assert!(matches!(
            secret_name_checked("A B"),
            Err(Error::InvalidVariable(_))
        ));
        assert_eq!(
            project_account("demo", "STRIPE_TEST_KEY"),
            "project:demo:STRIPE_TEST_KEY"
        );
    }

    /// A core on a data directory of its own, with the repository `demo` and the chats, which
    /// need no repository on disk here.
    fn core_with_repository() -> (tempfile::TempDir, Core, Project) {
        let dir = tempfile::tempdir().expect("temp dir");
        let at = dir.path();
        let paths = crate::Paths {
            data_dir: at.join("data"),
            worktrees_root: at.join("worktrees"),
            claude_config: at.join("claude.json"),
            codex_config: at.join("codex.toml"),
            opencode_config_dir: at.join("opencode"),
            grok_config: at.join("grok/config.toml"),
            cursor_mcp: at.join("cursor/mcp.json"),
            chrome_caches: None,
        };
        let backend = std::sync::Arc::new(crate::agent::FakeBackend::default());
        let core = Core::with_backend(paths, backend).expect("opens");
        let project = core
            .store()
            .project_insert("demo", &at.join("demo"))
            .expect("adds");
        core.store()
            .project_insert(crate::CHATS, &at.join("chats"))
            .expect("adds");
        (dir, core, project)
    }

    #[test]
    fn a_repository_s_secret_is_listed_by_name_and_its_value_kept_only_in_the_store() {
        let (_dir, core, project) = core_with_repository();
        let held = |name: &str| {
            core.secrets
                .get(&project_account("demo", name))
                .expect("reads")
        };
        core.set_project_secret("demo", " STRIPE_TEST_KEY ", "  made up  ")
            .expect("keeps");
        core.set_project_secret("demo", "A_TOKEN", "also made up")
            .expect("keeps");
        core.set_project_secret("demo", "STRIPE_TEST_KEY", "made up again")
            .expect("replaces");
        let names = core.project_secrets("demo").expect("lists");
        assert_eq!(names, ["A_TOKEN", "STRIPE_TEST_KEY"]);
        assert_eq!(held("STRIPE_TEST_KEY").as_deref(), Some("made up again"));

        // Refused, with the name said and never the value, and nothing kept.
        for (name, value) in [
            ("SWARMED_TASK", "made up"),
            ("A-B", "made up"),
            ("EMPTY", " "),
        ] {
            let refused = core.set_project_secret("demo", name, value);
            let said = refused.expect_err("refused").to_string();
            assert!(!said.contains("made up"), "{said}");
            assert_eq!(held(name), None);
        }
        let chats = core.set_project_secret(crate::CHATS, "KEY", "made up");
        assert!(matches!(chats, Err(Error::NoRepository)), "{chats:?}");
        assert_eq!(core.project_secrets(crate::CHATS).expect("lists"), [""; 0]);

        // Removed, from the store and the list; removing it again is no error.
        core.delete_project_secret("demo", "A_TOKEN")
            .expect("removes");
        core.delete_project_secret("demo", "A_TOKEN")
            .expect("removes nothing");
        assert_eq!(held("A_TOKEN"), None);
        let names = core.project_secrets("demo").expect("lists");
        assert_eq!(names, ["STRIPE_TEST_KEY"]);

        // The repository going takes the rest out of the store.
        core.forget_project_secrets(&project).expect("forgets");
        assert_eq!(held("STRIPE_TEST_KEY"), None);
    }

    #[test]
    fn memory_secrets_set_replace_and_delete() {
        let store = MemorySecrets::default();
        assert_eq!(store.get("k").expect("reads"), None);
        store.set("k", "one").expect("stores");
        store.set("k", "two").expect("stores");
        assert_eq!(store.get("k").expect("reads").as_deref(), Some("two"));
        store.delete("k").expect("deletes");
        store.delete("k").expect("deleting nothing is fine");
        assert_eq!(store.get("k").expect("reads"), None);
    }
}
