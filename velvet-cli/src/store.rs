//! Loading and saving the app's data file. The CLI reads and writes the same
//! `AppData` JSON the desktop app does, so anything recorded here shows up in
//! Velvet and vice versa.

use crate::engine::models::{AppData, CollectionItem, Environment, RequestState};
use crate::engine::persistence;
use anyhow::{bail, Context, Result};
use std::path::PathBuf;

pub struct Store {
    pub path: PathBuf,
    pub data: AppData,
}

/// The collections, environments and history of one workspace, whether it
/// is the active one or one of `other_workspaces`.
pub struct WorkspaceData<'a> {
    pub collections: &'a mut Vec<CollectionItem>,
    pub environments: &'a mut Vec<Environment>,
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
        let data = if path.exists() {
            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("could not read {}", path.display()))?;
            serde_json::from_str(&text).with_context(|| {
                format!("{} is not a valid Velvet data file; refusing to touch it", path.display())
            })?
        } else {
            AppData::default()
        };
        Ok(Self { path, data })
    }

    pub fn save(&self) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("could not create {}", parent.display()))?;
        }
        let json = serde_json::to_string_pretty(&self.data)?;
        persistence::write_atomically(&self.path, json.as_bytes())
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
                        history: &mut w.history,
                    }),
                    None => bail!("no workspace named '{}' (workspaces: {})", name, known.join(", ")),
                }
            }
        }
    }
}

fn active(data: &mut AppData) -> WorkspaceData<'_> {
    WorkspaceData {
        collections: &mut data.collections,
        environments: &mut data.environments,
        history: &mut data.history,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("velvet-cli-store-{}-{}", name, std::process::id()));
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
        store.workspace(None).unwrap().environments.push(Environment::new("Dev"));
        store.save().unwrap();
        let reloaded = Store::open(Some(path)).unwrap();
        assert_eq!(reloaded.data.environments[0].name, "Dev");
    }

    #[test]
    fn unknown_workspace_is_an_error() {
        let mut store = Store::open(Some(temp_file("workspace"))).unwrap();
        assert!(store.workspace(Some("Nope")).is_err());
    }
}
