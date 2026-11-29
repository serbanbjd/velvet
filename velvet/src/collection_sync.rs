//! Keeps collections stored as folders of files (see
//! `velvet_core::collection_files`) in step with their folders: changes made
//! on disk, such as a `git pull`, show up in the app within a few seconds.

use crate::engine::collection_files::{self, LinkStatus};
use crate::engine::collections::ensure_ids;
use crate::engine::models::{AppData, CollectionItem, Workspace};
use dioxus::prelude::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The newest change queued for saving, and the newest one written. While
/// they differ, the app has changes the folders don't have yet, so the
/// folders aren't read again.
pub static SAVE_QUEUED: AtomicU64 = AtomicU64::new(0);
pub static SAVE_WRITTEN: AtomicU64 = AtomicU64::new(0);

/// How each linked collection's folder stands, by folder.
#[derive(Clone, Copy)]
pub struct LinkStatuses(pub Signal<HashMap<PathBuf, LinkStatus>>);

impl LinkStatuses {
    pub fn get(&self, dir: &Path) -> LinkStatus {
        self.0.read().get(dir).cloned().unwrap_or_default()
    }

    /// Reads the statuses again, after a save or a choice in the sidebar.
    pub fn update(&mut self, collections: &[CollectionItem]) {
        let statuses: HashMap<PathBuf, LinkStatus> = collection_files::linked_dirs(collections)
            .into_iter()
            .map(|dir| {
                let status = collection_files::status(&dir);
                (dir, status)
            })
            .collect();
        if *self.0.peek() != statuses {
            self.0.set(statuses);
        }
    }
}

const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_secs(2);

/// Polls the linked collections' folders and takes in what changed there.
pub fn use_collection_sync(mut app_data: Signal<AppData>, mut workspace: Signal<Workspace>) {
    let mut statuses = use_context_provider(|| LinkStatuses(Signal::new(HashMap::new())));
    use_future(move || async move {
        loop {
            tokio::time::sleep(POLL_INTERVAL).await;
            let dirs = collection_files::linked_dirs(&app_data.peek().collections);
            if dirs.is_empty() {
                continue;
            }
            let queued = SAVE_QUEUED.load(Ordering::SeqCst);
            if queued != SAVE_WRITTEN.load(Ordering::SeqCst) {
                continue;
            }
            let Ok(changed) =
                tokio::task::spawn_blocking(move || collection_files::read_changed(&dirs)).await
            else {
                continue;
            };
            // A change made while the folders were read, even one already
            // saved, wins over them. Dropped rereads aren't counted as
            // synced, so that save found the folders changed and didn't
            // overwrite them: the next poll reads them again, or the
            // collection shows the conflict.
            let unchanged = SAVE_QUEUED.load(Ordering::SeqCst) == queued
                && SAVE_WRITTEN.load(Ordering::SeqCst) == queued;
            if !changed.is_empty() && unchanged {
                let mut data = app_data.write();
                let mut ws = workspace.write();
                for reread in changed {
                    collection_files::apply_changed(&mut data.collections, &mut ws.tabs, reread);
                }
            }
            statuses.update(&app_data.peek().collections);
        }
    });
}

/// Asks for a folder and adds the collection in it, kept in sync with it.
pub async fn open_collection_folder(mut app_data: Signal<AppData>) -> Result<(), String> {
    let Some(handle) = rfd::AsyncFileDialog::new()
        .set_title("Open Collection Folder")
        .pick_folder()
        .await
    else {
        return Ok(());
    };
    let dir = handle.path().to_path_buf();
    let already = collection_files::linked_dirs(&app_data.peek().collections)
        .iter()
        .any(|linked| linked == &dir);
    if already {
        return Err(format!("{} is already open", dir.display()));
    }
    let opened = {
        let dir = dir.clone();
        tokio::task::spawn_blocking(move || collection_files::open(&dir))
            .await
            .map_err(|e| e.to_string())?
    };
    let collection = opened.map_err(|e| format!("Could not open {}: {e}", dir.display()))?;
    let mut data = app_data.write();
    let name = crate::engine::collections::item_name(&collection).to_string();
    if data
        .collections
        .iter()
        .any(|c| crate::engine::collections::item_name(c) == name)
    {
        return Err(format!(
            "A collection named '{name}' is already in this workspace; rename it first to open {}",
            dir.display()
        ));
    }
    data.collections.push(collection);
    ensure_ids(&mut data.collections);
    Ok(())
}

/// Asks where to keep the collection at `index`, then keeps it there as a
/// folder of files from now on.
pub async fn save_collection_as_folder(
    mut app_data: Signal<AppData>,
    index: usize,
) -> Result<(), String> {
    let Some(CollectionItem::Folder { name, .. }) = app_data.peek().collections.get(index).cloned()
    else {
        return Ok(());
    };
    let Some(handle) = rfd::AsyncFileDialog::new()
        .set_title("Save Collection as Folder")
        .pick_folder()
        .await
    else {
        return Ok(());
    };
    let dir = collection_files::folder_for(handle.path(), &name);
    {
        let target = dir.clone();
        let name = name.clone();
        tokio::task::spawn_blocking(move || collection_files::link(&target, &name))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("Could not save to {}: {e}", dir.display()))?;
    }
    // The list may have changed while the dialog was open: link the same
    // collection, found again by name, and never one already linked.
    let mut data = app_data.write();
    let is_it = |c: &CollectionItem| matches!(c, CollectionItem::Folder { name: n, path: None, .. } if *n == name);
    let found = if data.collections.get(index).is_some_and(is_it) {
        Some(index)
    } else {
        data.collections.iter().position(is_it)
    };
    match found.and_then(|i| data.collections.get_mut(i)) {
        Some(CollectionItem::Folder { path, .. }) => {
            *path = Some(dir.to_string_lossy().into_owned());
        }
        _ => {
            return Err(format!(
                "'{name}' changed while the folder was picked; {} was started but isn't synced",
                dir.display()
            ))
        }
    }
    Ok(())
}
