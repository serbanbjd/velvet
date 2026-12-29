//! Keeps secret values out of the data file.
//!
//! When the data file is written, every secret value (auth tokens,
//! passwords, client secrets, API keys, and environment variables marked
//! secret) is stored in the system keychain and replaced in the JSON by a
//! reference, `velvet-secret:<id>`. When the file is read, the references
//! are swapped back for their values. Backups are copies of the file, so
//! they hold references too, and velvet-cli goes through the same code.
//!
//! Without a usable keychain (e.g. Linux with no Secret Service running),
//! values stay in the file as before; [`status`] says which case applies so
//! the app can tell the user. A reference whose keychain entry is missing
//! (the file was copied to another computer) is left in place, so saving
//! doesn't lose it.
//!
//! Set `VELVET_KEYCHAIN=off` to keep secrets in the file (tests use this).

use crate::models::{
    AppData, AuthConfig, CollectionItem, EnvVariable, Environment, RequestState, Tab,
};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

/// What a secret value is replaced with in the data file, before its id.
pub const REFERENCE_PREFIX: &str = "velvet-secret:";

/// Why a request that needs a secret missing from the keychain isn't sent.
pub const MISSING_SECRET_MESSAGE: &str = "a secret this request uses isn't in this computer's keychain (it was saved elsewhere, or the keychain couldn't be read); enter it again";

/// Whether `value` (after variables are filled in) still holds a reference
/// that [`Vault::open`] couldn't resolve.
pub fn is_unresolved(value: &str) -> bool {
    value.contains(REFERENCE_PREFIX)
}

/// The keychain service name entries are stored under.
const SERVICE: &str = "Velvet";

/// Where secret values are kept.
pub trait SecretStore: Send + Sync {
    fn get(&self, id: &str) -> Result<Option<String>, String>;
    fn set(&self, id: &str, value: &str) -> Result<(), String>;
    fn delete(&self, id: &str) -> Result<(), String>;
}

/// The system keychain: macOS Keychain, Windows Credential Manager, or the
/// Secret Service (GNOME Keyring, KWallet) on Linux.
pub struct Keychain;

impl Keychain {
    fn entry(id: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(SERVICE, id).map_err(|e| e.to_string())
    }
}

impl SecretStore for Keychain {
    fn get(&self, id: &str) -> Result<Option<String>, String> {
        match Self::entry(id)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn set(&self, id: &str, value: &str) -> Result<(), String> {
        Self::entry(id)?
            .set_password(value)
            .map_err(|e| e.to_string())
    }

    fn delete(&self, id: &str) -> Result<(), String> {
        match Self::entry(id)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// An in-memory store, for tests.
#[derive(Default)]
pub struct MemoryStore(Mutex<HashMap<String, String>>);

impl MemoryStore {
    pub fn len(&self) -> usize {
        self.0.lock().map(|m| m.len()).unwrap_or_default()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl SecretStore for MemoryStore {
    fn get(&self, id: &str) -> Result<Option<String>, String> {
        Ok(self.0.lock().map_err(|e| e.to_string())?.get(id).cloned())
    }

    fn set(&self, id: &str, value: &str) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|e| e.to_string())?
            .insert(id.to_string(), value.to_string());
        Ok(())
    }

    fn delete(&self, id: &str) -> Result<(), String> {
        self.0.lock().map_err(|e| e.to_string())?.remove(id);
        Ok(())
    }
}

/// Where secrets are being kept, for showing in the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Nothing has needed the keychain yet.
    Unused,
    /// Secrets are in the keychain. `missing` references in the data file
    /// had no entry in this computer's keychain (the file came from
    /// another computer), so those values are empty.
    Keychain { missing: usize },
    /// The keychain couldn't be used, so secrets stay in the data file.
    InFile { reason: String },
    /// Turned off with `VELVET_KEYCHAIN=off`.
    Off,
}

/// Moves secret values between a data set and a [`SecretStore`].
pub struct Vault {
    store: Option<Box<dyn SecretStore>>,
    state: Mutex<VaultState>,
    /// [`Vault::status`], updated whenever `state` is unlocked. Kept apart
    /// because `state` stays locked through keychain calls, which can wait
    /// on an unlock prompt, and the settings menu reads the status while
    /// rendering.
    status: Mutex<Status>,
}

#[derive(Default)]
struct VaultState {
    /// Values this vault has read or written, by id: lets a save reuse the
    /// id of an unchanged value instead of writing it again.
    known: HashMap<String, String>,
    /// Entries written since the last [`Vault::open`]. Only these are
    /// deleted once the data stops using them: older entries may still be
    /// referenced by a backup or by another data folder's file.
    fresh: HashSet<String>,
    /// Set once the store has failed; secrets then stay in the file.
    failed: Option<String>,
    used: bool,
    /// Entries the last [`Vault::seal`] put references to in the data.
    sealed: HashSet<String>,
    /// Whether a keychain call has worked yet. Until one has, the status
    /// doesn't claim that secrets are kept there.
    reached: bool,
    /// References the last [`Vault::open`] couldn't resolve.
    missing: usize,
}

impl VaultState {
    fn status(&self) -> Status {
        match (&self.failed, self.used) {
            (Some(reason), _) => Status::InFile {
                reason: reason.clone(),
            },
            (None, true) if self.reached => Status::Keychain {
                missing: self.missing,
            },
            (None, _) => Status::Unused,
        }
    }
}

/// The locked state; publishes its status when it is unlocked.
struct StateGuard<'a> {
    state: std::sync::MutexGuard<'a, VaultState>,
    status: &'a Mutex<Status>,
}

impl std::ops::Deref for StateGuard<'_> {
    type Target = VaultState;
    fn deref(&self) -> &VaultState {
        &self.state
    }
}

impl std::ops::DerefMut for StateGuard<'_> {
    fn deref_mut(&mut self) -> &mut VaultState {
        &mut self.state
    }
}

impl Drop for StateGuard<'_> {
    fn drop(&mut self) {
        *self.status.lock().unwrap_or_else(|e| e.into_inner()) = self.state.status();
    }
}

impl Vault {
    pub fn new(store: Box<dyn SecretStore>) -> Self {
        Self {
            store: Some(store),
            state: Mutex::default(),
            status: Mutex::new(Status::Unused),
        }
    }

    /// A vault that leaves secrets in the file.
    pub fn disabled() -> Self {
        Self {
            store: None,
            state: Mutex::default(),
            status: Mutex::new(Status::Off),
        }
    }

    /// Never waits on a save or load that is talking to the keychain.
    pub fn status(&self) -> Status {
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn lock(&self) -> StateGuard<'_> {
        StateGuard {
            state: self.state.lock().unwrap_or_else(|e| e.into_inner()),
            status: &self.status,
        }
    }

    /// The data as it should be written: a copy of `data` with each secret
    /// value replaced by a reference to its keychain entry. Nothing is
    /// deleted here: once the sealed data is on disk, call
    /// [`Vault::release_unused`].
    pub fn seal(&self, data: &AppData) -> AppData {
        let mut sealed = data.clone();
        let Some(store) = &self.store else {
            return sealed;
        };
        let mut state = self.lock();
        if state.failed.is_some() {
            return sealed;
        }
        let mut by_value: HashMap<String, String> = state
            .known
            .iter()
            .map(|(id, value)| (value.clone(), id.clone()))
            .collect();
        let mut used: HashSet<String> = HashSet::new();
        let mut unresolved = 0;
        let mut fresh = Vec::new();
        let mut reached = false;
        let mut failure = None;
        for_each_secret(&mut sealed, &mut |value: &mut String| {
            if failure.is_some() || !worth_storing(value) {
                if let Some(id) = value.strip_prefix(REFERENCE_PREFIX) {
                    // A reference still in the data is one `open` could not
                    // resolve; re-entering the value replaces it.
                    unresolved += usize::from(!by_value.values().any(|known| known == id));
                    used.insert(id.to_string());
                }
                return;
            }
            let id = match by_value.get(value.as_str()) {
                Some(id) => id.clone(),
                None => {
                    let id = crate::collections::new_id();
                    if let Err(e) = store.set(&id, value) {
                        failure = Some(e);
                        return;
                    }
                    reached = true;
                    fresh.push(id.clone());
                    by_value.insert(value.clone(), id.clone());
                    id
                }
            };
            used.insert(id.clone());
            *value = format!("{REFERENCE_PREFIX}{id}");
        });
        state.fresh.extend(fresh);
        state.reached |= reached;
        if let Some(reason) = failure {
            // Keep every value in the file rather than some here, some there.
            state.failed = Some(reason);
            return data.clone();
        }
        state.used = true;
        state.missing = unresolved;
        state.known = by_value
            .into_iter()
            .map(|(value, id)| (id, value))
            .collect();
        state.sealed = used;
        sealed
    }

    /// Deletes the entries this vault wrote since the last [`Vault::open`]
    /// that the last sealed data no longer uses. Call it only after that
    /// data is written, so the file on disk never points at a deleted entry.
    pub fn release_unused(&self) {
        let Some(store) = &self.store else {
            return;
        };
        let mut state = self.lock();
        let stale: Vec<String> = state
            .fresh
            .iter()
            .filter(|id| !state.sealed.contains(*id))
            .cloned()
            .collect();
        for id in stale {
            if store.delete(&id).is_ok() {
                state.known.remove(&id);
                state.fresh.remove(&id);
            }
        }
    }

    /// Replaces references in data read from the file with their values.
    /// Returns how many references couldn't be resolved; those are left as
    /// they are.
    pub fn open(&self, data: &mut AppData) -> usize {
        self.resolve(data, true)
    }

    /// Like [`Vault::open`], for part of the data already open, such as a
    /// collection read again from its folder. The status catches up on the
    /// next save.
    pub fn open_part(&self, data: &mut AppData) -> usize {
        self.resolve(data, false)
    }

    fn resolve(&self, data: &mut AppData, whole: bool) -> usize {
        let mut missing = 0;
        let Some(store) = &self.store else {
            for_each_secret(data, &mut |value: &mut String| {
                missing += usize::from(value.starts_with(REFERENCE_PREFIX));
            });
            return missing;
        };
        let mut state = self.lock();
        if whole {
            // Entries written for the data loaded before are in its file now.
            state.fresh.clear();
        }
        let mut reached = false;
        let mut failure = None;
        for_each_secret(data, &mut |value: &mut String| {
            let Some(id) = value.strip_prefix(REFERENCE_PREFIX).map(str::to_string) else {
                return;
            };
            let found = match state.known.get(&id) {
                Some(known) => Some(known.clone()),
                None if failure.is_some() => None,
                None => match store.get(&id) {
                    Ok(found) => {
                        reached = true;
                        found
                    }
                    Err(e) => {
                        failure = Some(e);
                        None
                    }
                },
            };
            match found {
                Some(found) => {
                    state.known.insert(id, found.clone());
                    *value = found;
                }
                None => missing += 1,
            }
        });
        state.reached |= reached;
        state.used = true;
        if whole {
            state.missing = missing;
        }
        if let Some(reason) = failure {
            state.failed = Some(reason);
        }
        missing
    }
}

/// Whether `value` should go to the keychain: not empty, not already a
/// reference, and not just a `{{variable}}`, which is no secret itself.
fn worth_storing(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty()
        && !value.starts_with(REFERENCE_PREFIX)
        && !(trimmed.starts_with("{{")
            && trimmed.ends_with("}}")
            && trimmed.matches("{{").count() == 1)
}

/// Calls `f` on every secret value in `data`, in every workspace.
pub fn for_each_secret(data: &mut AppData, f: &mut dyn FnMut(&mut String)) {
    workspace_secrets(
        &mut data.collections,
        &mut data.environments,
        &mut data.globals,
        &mut data.history,
        &mut data.tabs,
        f,
    );
    for other in &mut data.other_workspaces {
        workspace_secrets(
            &mut other.collections,
            &mut other.environments,
            &mut other.globals,
            &mut other.history,
            &mut other.tabs,
            f,
        );
    }
}

fn workspace_secrets(
    collections: &mut [CollectionItem],
    environments: &mut [Environment],
    globals: &mut [EnvVariable],
    history: &mut [RequestState],
    tabs: &mut [Tab],
    f: &mut dyn FnMut(&mut String),
) {
    collection_secrets(collections, f);
    let variables = environments
        .iter_mut()
        .flat_map(|env| env.variables.iter_mut())
        .chain(globals.iter_mut());
    for var in variables.filter(|v| v.secret) {
        f(&mut var.initial_value);
        f(&mut var.current_value);
    }
    for request in history {
        auth_secrets(&mut request.auth, f);
    }
    for tab in tabs {
        auth_secrets(&mut tab.request.auth, f);
        if let Some(baseline) = &mut tab.baseline {
            auth_secrets(&mut baseline.auth, f);
        }
    }
}

/// Whether `collection` still holds a secret value itself, rather than a
/// keychain reference or a `{{variable}}`: what a save leaves when there is
/// no keychain to put it in.
pub fn holds_secret_values(collection: &CollectionItem) -> bool {
    let mut copy = [collection.clone()];
    // Current values stay in the data file and never reach the folder.
    clear_current_values(&mut copy);
    let mut found = false;
    collection_secrets(&mut copy, &mut |value: &mut String| {
        found |= worth_storing(value);
    });
    found
}

fn clear_current_values(items: &mut [CollectionItem]) {
    for item in items {
        if let CollectionItem::Folder {
            items, variables, ..
        } = item
        {
            for var in variables.iter_mut() {
                var.current_value.clear();
            }
            clear_current_values(items);
        }
    }
}

fn collection_secrets(items: &mut [CollectionItem], f: &mut dyn FnMut(&mut String)) {
    for item in items {
        match item {
            CollectionItem::Folder {
                items,
                auth,
                variables,
                ..
            } => {
                auth_secrets(auth, f);
                for var in variables.iter_mut().filter(|v| v.secret) {
                    f(&mut var.initial_value);
                    f(&mut var.current_value);
                }
                collection_secrets(items, f);
            }
            CollectionItem::Request(_, request) => auth_secrets(&mut request.auth, f),
        }
    }
}

fn auth_secrets(auth: &mut AuthConfig, f: &mut dyn FnMut(&mut String)) {
    f(&mut auth.bearer_token);
    f(&mut auth.basic_password);
    f(&mut auth.cc_client_secret);
    f(&mut auth.api_key_value);
}

static VAULT: OnceLock<Vault> = OnceLock::new();

/// The vault the app and velvet-cli use: the system keychain, unless
/// `VELVET_KEYCHAIN=off`. Unit tests use an in-memory store.
pub fn vault() -> &'static Vault {
    VAULT.get_or_init(|| {
        if cfg!(test) {
            Vault::new(Box::<MemoryStore>::default())
        } else if std::env::var("VELVET_KEYCHAIN").is_ok_and(|v| v.eq_ignore_ascii_case("off")) {
            Vault::disabled()
        } else {
            Vault::new(Box::new(Keychain))
        }
    })
}

/// Uses `vault` instead of the default, if no vault has been used yet.
/// Returns whether it was set. For velvet-cli's tests.
pub fn init(vault: Vault) -> bool {
    VAULT.set(vault).is_ok()
}

/// Where the app's secrets are kept, for the settings menu.
pub fn status() -> Status {
    vault().status()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AuthType, EnvVariable, HttpMethod};
    use std::sync::Arc;

    /// Shares one [`MemoryStore`] between a vault and the test.
    struct Shared(Arc<MemoryStore>);

    impl SecretStore for Shared {
        fn get(&self, id: &str) -> Result<Option<String>, String> {
            self.0.get(id)
        }
        fn set(&self, id: &str, value: &str) -> Result<(), String> {
            self.0.set(id, value)
        }
        fn delete(&self, id: &str) -> Result<(), String> {
            self.0.delete(id)
        }
    }

    struct Broken;

    impl SecretStore for Broken {
        fn get(&self, _: &str) -> Result<Option<String>, String> {
            Err("no keychain".into())
        }
        fn set(&self, _: &str, _: &str) -> Result<(), String> {
            Err("no keychain".into())
        }
        fn delete(&self, _: &str) -> Result<(), String> {
            Err("no keychain".into())
        }
    }

    #[test]
    fn only_values_written_to_a_folder_count_as_held() {
        let variable = |initial: &str, current: &str| EnvVariable {
            key: "token".into(),
            initial_value: initial.into(),
            current_value: current.into(),
            secret: true,
            ..Default::default()
        };
        let collection = |variable| CollectionItem::Folder {
            name: "API".into(),
            items: vec![],
            source_url: None,
            variables: vec![variable],
            auth: AuthConfig::default(),
            path: None,
            scripts: Default::default(),
            headers: Vec::new(),
            description: String::new(),
        };
        // A current value is local-only: it never reaches the folder.
        assert!(!holds_secret_values(&collection(variable(
            "",
            "local-secret"
        ))));
        assert!(holds_secret_values(&collection(variable(
            "shared-secret",
            ""
        ))));
    }

    fn data() -> AppData {
        let mut request = RequestState::new(HttpMethod::GET);
        request.auth = AuthConfig {
            auth_type: AuthType::Bearer,
            bearer_token: "tok-123".into(),
            ..AuthConfig::default()
        };
        let mut env = Environment::new("Prod");
        let mut secret = EnvVariable::new("password", "hunter2");
        secret.secret = true;
        env.variables = vec![EnvVariable::new("baseUrl", "https://x"), secret];
        let mut global = EnvVariable::new("apiToken", "g-secret");
        global.secret = true;
        AppData {
            collections: vec![CollectionItem::Folder {
                name: "C".into(),
                items: vec![CollectionItem::Request("R".into(), request.clone())],
                source_url: None,
                variables: vec![],
                auth: AuthConfig {
                    auth_type: AuthType::Bearer,
                    bearer_token: "{{token}}".into(),
                    ..AuthConfig::default()
                },
                path: None,
                scripts: Default::default(),
                headers: Vec::new(),
                description: String::new(),
            }],
            environments: vec![env],
            globals: vec![global],
            tabs: vec![Tab::new(1, request, None)],
            ..AppData::default()
        }
    }

    #[test]
    fn secrets_leave_the_file_and_come_back() {
        let store = Arc::new(MemoryStore::default());
        let vault = Vault::new(Box::new(Shared(store.clone())));
        let original = data();
        let sealed = vault.seal(&original);
        let json = serde_json::to_string(&sealed).unwrap();
        assert!(!json.contains("tok-123"));
        assert!(!json.contains("hunter2"));
        assert!(!json.contains("g-secret"));
        // Not secret, or only a variable: left as they are.
        assert!(json.contains("https://x"));
        assert!(json.contains("{{token}}"));
        // The same token in the request and its tab is stored once.
        assert_eq!(store.len(), 3);
        assert_eq!(vault.status(), Status::Keychain { missing: 0 });

        // A fresh vault (next launch) reads the values back.
        let mut loaded: AppData = serde_json::from_str(&json).unwrap();
        let next = Vault::new(Box::new(Shared(store.clone())));
        assert_eq!(next.open(&mut loaded), 0);
        assert_eq!(loaded, original);
    }

    #[test]
    fn a_tab_opened_from_a_saved_request_round_trips_like_the_request() {
        let mut original = data();
        let CollectionItem::Folder { items, .. } = &original.collections[0] else {
            unreachable!()
        };
        let CollectionItem::Request(_, saved) = &items[0] else {
            unreachable!()
        };
        let saved = saved.clone();
        original.tabs[0].baseline = Some(crate::collections::baseline_of(&saved));
        // An inactive workspace is written to its own file.
        original
            .other_workspaces
            .push(crate::models::WorkspaceEntry {
                id: "w2".into(),
                name: "Other".into(),
                collections: vec![],
                environments: vec![],
                globals: vec![],
                history: vec![],
                tabs: original.tabs.clone(),
                active_tab_id: 1,
                next_tab_id: 2,
                selected_env_index: None,
            });

        let store = Arc::new(MemoryStore::default());
        let sealed = Vault::new(Box::new(Shared(store.clone()))).seal(&original);
        assert!(!serde_json::to_string(&sealed).unwrap().contains("tok-123"));
        for tab in [&sealed.tabs[0], &sealed.other_workspaces[0].tabs[0]] {
            let baseline = tab.baseline.as_ref().unwrap();
            assert_eq!(baseline.auth.bearer_token, tab.request.auth.bearer_token);
        }

        let mut loaded = sealed;
        assert_eq!(Vault::new(Box::new(Shared(store))).open(&mut loaded), 0);
        assert_eq!(loaded, original);
    }

    #[test]
    fn unchanged_values_keep_their_entry_and_old_ones_are_deleted() {
        let store = Arc::new(MemoryStore::default());
        let vault = Vault::new(Box::new(Shared(store.clone())));
        let mut data = data();
        let first = serde_json::to_string(&vault.seal(&data)).unwrap();
        assert_eq!(first, serde_json::to_string(&vault.seal(&data)).unwrap());

        data.environments[0].variables[1].initial_value = "changed".into();
        vault.seal(&data);
        // The old entry stays until the data that dropped it is written.
        assert_eq!(store.len(), 4);
        vault.release_unused();
        assert_eq!(store.len(), 3);
        assert!(!store.0.lock().unwrap().values().any(|v| v == "hunter2"));
    }

    #[test]
    fn without_a_keychain_secrets_stay_in_the_file() {
        let vault = Vault::new(Box::new(Broken));
        let original = data();
        assert_eq!(vault.seal(&original), original);
        assert!(matches!(vault.status(), Status::InFile { .. }));
        assert_eq!(Vault::disabled().seal(&original), original);
    }

    #[test]
    fn missing_entries_are_kept_as_references() {
        let vault = Vault::new(Box::new(MemoryStore::default()));
        let mut data = data();
        data.tabs[0].request.auth.bearer_token = format!("{REFERENCE_PREFIX}gone");
        assert_eq!(vault.open(&mut data), 1);
        assert_eq!(vault.status(), Status::Keychain { missing: 1 });
        assert_eq!(
            data.tabs[0].request.auth.bearer_token,
            format!("{REFERENCE_PREFIX}gone")
        );
        // Saving keeps the reference rather than storing it as a value.
        let sealed = vault.seal(&data);
        assert_eq!(
            sealed.tabs[0].request.auth.bearer_token,
            format!("{REFERENCE_PREFIX}gone")
        );
        assert_eq!(vault.status(), Status::Keychain { missing: 1 });

        // Re-entering the value clears the warning.
        data.tabs[0].request.auth.bearer_token = "fresh".into();
        vault.seal(&data);
        assert_eq!(vault.status(), Status::Keychain { missing: 0 });
    }

    #[test]
    fn opening_other_data_keeps_the_entries_the_first_file_uses() {
        let store = Arc::new(MemoryStore::default());
        let vault = Vault::new(Box::new(Shared(store.clone())));
        // Folder A, saved earlier and opened at launch.
        let original = data();
        let a = serde_json::to_string(&vault.seal(&original)).unwrap();
        let mut a_loaded: AppData = serde_json::from_str(&a).unwrap();
        vault.open(&mut a_loaded);
        // The user switches to folder B, which has other data, and it saves.
        let mut b = AppData::default();
        vault.open(&mut b);
        vault.seal(&b);
        // Folder A's file still resolves.
        let mut again: AppData = serde_json::from_str(&a).unwrap();
        assert_eq!(Vault::new(Box::new(Shared(store))).open(&mut again), 0);
        assert_eq!(again, original);
    }

    #[test]
    fn status_does_not_wait_for_a_busy_vault() {
        let vault = Vault::new(Box::new(MemoryStore::default()));
        vault.seal(&data());
        // A save stuck on a keychain prompt holds the state lock.
        let _busy = vault.state.lock().unwrap();
        assert_eq!(vault.status(), Status::Keychain { missing: 0 });
    }

    #[test]
    fn the_keychain_is_not_claimed_before_it_has_been_used() {
        let vault = Vault::new(Box::new(Broken));
        let mut empty = AppData::default();
        vault.open(&mut empty);
        vault.seal(&empty);
        assert_eq!(vault.status(), Status::Unused);
    }
}
