//! Loading and saving the app's data file. The CLI reads and writes the same
//! `AppData` JSON the desktop app does, so anything recorded here shows up in
//! Velvet and vice versa.
//!
//! When Velvet is open on the same data file, the store works through the
//! app instead (see `engine::control`): it reads the app's in-memory data and
//! sends changes back, so they show up right away and the app doesn't later
//! overwrite them.

use crate::engine::control::{self, ControlRequest, Library};
use crate::engine::models::{AppData, CollectionItem, EnvVariable, Environment, RequestState};
use crate::engine::persistence;
use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub struct Store {
    pub path: PathBuf,
    pub data: AppData,
    /// The app's revision of `data` while working through a running Velvet.
    live_revision: Option<String>,
    /// Held while working on the file directly, so CLI commands running at
    /// the same time take turns instead of overwriting each other.
    file_lock: Option<std::fs::File>,
}

/// The app changed its data between this command's read and its write.
/// Nothing was applied; running the command again is safe.
#[derive(Debug)]
pub struct Conflict;

impl std::fmt::Display for Conflict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Velvet changed its data while this command ran; nothing was saved, try again"
        )
    }
}

impl std::error::Error for Conflict {}

/// The collections, environments and history of one workspace, whether it
/// is the active one or one of `other_workspaces`.
pub struct WorkspaceData<'a> {
    pub collections: &'a mut Vec<CollectionItem>,
    pub environments: &'a mut Vec<Environment>,
    pub globals: &'a mut Vec<EnvVariable>,
    pub history: &'a mut Vec<RequestState>,
}

impl Store {
    /// Opens the data file at `path_override`, or the app's default location.
    /// Unlike the app's `load_app_data`, a file that exists but does not parse
    /// is an error: falling back to empty data here would wipe it on save.
    pub fn open(path_override: Option<PathBuf>) -> Result<Self> {
        let path = match path_override {
            Some(path) => path,
            None => persistence::get_app_data_file_path()
                .context("could not determine Velvet's data directory")?,
        };
        Self::open_at(path, None)
    }

    fn open_at(path: PathBuf, file_lock: Option<std::fs::File>) -> Result<Self> {
        if let Some((data, revision)) = fetch_live(&path)? {
            return Ok(Self {
                path,
                data,
                live_revision: Some(revision),
                file_lock: None,
            });
        }
        let file_lock = match file_lock {
            Some(lock) => lock,
            None => lock_data_file(&path)?,
        };
        let data = if path.exists() {
            persistence::read_data_file(&path).with_context(|| {
                format!(
                    "{} is not a valid Velvet data file; refusing to touch it",
                    path.display()
                )
            })?
        } else {
            AppData::default()
        };
        let mut data: AppData = data;
        data.upgrade_ids();
        let missing = crate::engine::secrets::vault().open(&mut data);
        // Once per run: a command can open the store more than once.
        static WARNED: std::sync::Once = std::sync::Once::new();
        if missing > 0 {
            WARNED.call_once(|| {
                let why = match crate::engine::secrets::status() {
                    crate::engine::secrets::Status::InFile { reason } => reason,
                    crate::engine::secrets::Status::Off => {
                        "the keychain is turned off with VELVET_KEYCHAIN=off".to_string()
                    }
                    _ => "they were saved on another computer".to_string(),
                };
                eprintln!(
                    "warning: {missing} secret value(s) could not be read from the keychain ({why}); requests that use them will fail"
                );
            });
        }
        Ok(Self {
            path,
            data,
            live_revision: None,
            file_lock: Some(file_lock),
        })
    }

    /// Whether changes go through a running Velvet rather than the file.
    pub fn is_live(&self) -> bool {
        self.live_revision.is_some()
    }

    /// Reloads the data, picking up anything changed since `open`. Call it
    /// after a slow step (a network request) and before changing the data.
    pub fn refresh(&mut self) -> Result<()> {
        *self = Self::open_at(self.path.clone(), self.file_lock.take())?;
        Ok(())
    }

    pub fn save(&mut self) -> Result<()> {
        // Requests this command added get their ids here.
        self.data.upgrade_ids();
        if let Some(revision) = &self.live_revision {
            let request = ControlRequest::Put {
                revision: revision.clone(),
                library: Library::of(&self.data),
            };
            let response = send(&request)?.ok_or_else(|| {
                anyhow!("Velvet closed while this command ran; nothing was saved, run it again")
            })?;
            self.live_revision = Some(revision_from(&response)?);
            return Ok(());
        }
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("could not create {}", parent.display()))?;
        }
        persistence::write_data_file(&self.path, &self.data)
            .with_context(|| format!("could not write {}", self.path.display()))
    }

    /// The workspace called `name`, or the active one when `name` is `None`.
    pub fn workspace(&mut self, name: Option<&str>) -> Result<WorkspaceData<'_>> {
        let data = &mut self.data;
        match name {
            None => Ok(active(data)),
            Some(name) if name == data.active_workspace_name => Ok(active(data)),
            Some(name) => {
                let known: Vec<String> = std::iter::once(data.active_workspace_name.clone())
                    .chain(data.other_workspaces.iter().map(|w| w.name.clone()))
                    .collect();
                match data.other_workspaces.iter_mut().find(|w| w.name == name) {
                    Some(w) => Ok(WorkspaceData {
                        collections: &mut w.collections,
                        environments: &mut w.environments,
                        globals: &mut w.globals,
                        history: &mut w.history,
                    }),
                    None => bail!(
                        "no workspace named '{}' (workspaces: {})",
                        name,
                        known.join(", ")
                    ),
                }
            }
        }
    }
}

/// Takes an exclusive lock on `<data file>.lock`, waiting for other
/// velvet-cli commands to finish. It is released when the process exits.
fn lock_data_file(path: &Path) -> Result<std::fs::File> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("could not create {}", parent.display()))?;
    }
    let mut lock_name = path.file_name().unwrap_or_default().to_os_string();
    lock_name.push(".lock");
    let lock_path = path.with_file_name(lock_name);
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .with_context(|| format!("could not open {}", lock_path.display()))?;
    file.lock()
        .with_context(|| format!("could not lock {}", lock_path.display()))?;
    Ok(file)
}

/// Reads the data from a running Velvet that uses `path`, with its revision.
/// `None` when Velvet is closed or uses a different data file.
fn fetch_live(path: &Path) -> Result<Option<(AppData, String)>> {
    let Some(response) = send(&ControlRequest::Get)? else {
        return Ok(None);
    };
    let revision = revision_from(&response)?;
    let app_file = response
        .get("data_file")
        .and_then(Value::as_str)
        .map(PathBuf::from);
    if app_file.as_deref().map(same_file) != Some(same_file(path)) {
        return Ok(None);
    }
    let data = serde_json::from_value(response["data"].clone())
        .context("Velvet sent data this velvet-cli can't read; update velvet-cli")?;
    Ok(Some((data, revision)))
}

fn same_file(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(any(unix, windows))]
fn send(request: &ControlRequest) -> Result<Option<Value>> {
    control::send(request).context("could not talk to the running Velvet app")
}

#[cfg(not(any(unix, windows)))]
fn send(_request: &ControlRequest) -> Result<Option<Value>> {
    Ok(None)
}

/// The revision in a successful response, or the error it reports.
fn revision_from(response: &Value) -> Result<String> {
    if response["ok"] != true {
        if response["error"] == control::CONFLICT_ERROR {
            return Err(Conflict.into());
        }
        bail!(
            "Velvet refused the change: {}",
            response["error"].as_str().unwrap_or("unknown error")
        );
    }
    response["revision"]
        .as_str()
        .map(String::from)
        .ok_or_else(|| anyhow!("Velvet sent no revision"))
}

fn active(data: &mut AppData) -> WorkspaceData<'_> {
    WorkspaceData {
        collections: &mut data.collections,
        environments: &mut data.environments,
        globals: &mut data.globals,
        history: &mut data.history,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        // Keep tests out of the developer's real keychain.
        crate::engine::secrets::init(crate::engine::secrets::Vault::disabled());
        let dir =
            std::env::temp_dir().join(format!("velvet-cli-store-{}-{}", name, std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("app_data.json")
    }

    #[test]
    fn refuses_a_data_file_that_does_not_parse() {
        let path = temp_file("corrupt");
        std::fs::write(&path, "{not json").unwrap();
        assert!(Store::open(Some(path.clone())).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{not json");
    }

    #[test]
    fn saves_and_reloads_through_the_app_format() {
        let path = temp_file("roundtrip");
        let _ = std::fs::remove_file(&path);
        let mut store = Store::open(Some(path.clone())).unwrap();
        store
            .workspace(None)
            .unwrap()
            .environments
            .push(Environment::new("Dev"));
        store.save().unwrap();
        drop(store); // releases the data file lock
        let reloaded = Store::open(Some(path)).unwrap();
        assert_eq!(reloaded.data.environments[0].name, "Dev");
    }

    #[test]
    fn unknown_workspace_is_an_error() {
        let mut store = Store::open(Some(temp_file("workspace"))).unwrap();
        assert!(store.workspace(Some("Nope")).is_err());
    }
}
