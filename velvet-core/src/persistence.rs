//! Where Velvet keeps its data, and saving it safely.
//!
//! `app_data.json` holds the app's own state (window, theme, network
//! settings, which workspace is open) and lists the workspaces; each
//! workspace's collections, environments, history and tabs are in
//! `workspaces/<id>.json` next to it. Files written before this layout kept
//! everything in `app_data.json`; they still load, and the next save splits
//! them. The folder defaults to the platform data directory and can be moved
//! (e.g. into a synced or backed-up folder); the choice is kept in
//! `settings.json` in the config directory so it survives the data moving.
//! Each launch snapshots the data into `backups/` as one file, and a file
//! that fails to parse is set aside instead of being overwritten.

use crate::models::AppData;
use once_cell::sync::Lazy;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

pub const DATA_FILE_NAME: &str = "app_data.json";
pub const WORKSPACES_DIR_NAME: &str = "workspaces";
/// `format` in an `app_data.json` that lists its workspaces' files.
const SPLIT_FORMAT: u64 = 2;
/// The fields of [`AppData`] that belong to the open workspace, with the
/// names they have in a workspace file.
const ACTIVE_WORKSPACE_FIELDS: [(&str, &str); 8] = [
    ("active_workspace_name", "name"),
    ("collections", "collections"),
    ("environments", "environments"),
    ("globals", "globals"),
    ("history", "history"),
    ("tabs", "tabs"),
    ("active_tab_id", "active_tab_id"),
    ("next_tab_id", "next_tab_id"),
];
const BACKUP_DIR_NAME: &str = "backups";
const BACKUPS_KEPT: usize = 10;

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct Settings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    data_dir: Option<PathBuf>,
}

fn project_dirs() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("com", "velvet", "Velvet")
}

fn settings_file_path() -> Option<PathBuf> {
    project_dirs().map(|dirs| dirs.config_dir().join("settings.json"))
}

fn read_settings() -> Settings {
    settings_file_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// The data folder in effect, read from settings once and cached.
static DATA_DIR: Lazy<RwLock<Option<PathBuf>>> =
    Lazy::new(|| RwLock::new(read_settings().data_dir.or_else(default_data_dir)));

/// The platform data directory, e.g. `~/.local/share/velvet` on Linux.
pub fn default_data_dir() -> Option<PathBuf> {
    project_dirs().map(|dirs| dirs.data_dir().to_path_buf())
}

/// The folder Velvet currently reads and writes its data in.
pub fn data_dir() -> Option<PathBuf> {
    DATA_DIR.read().ok().and_then(|dir| dir.clone())
}

pub fn is_default_data_dir() -> bool {
    data_dir() == default_data_dir()
}

pub fn get_app_data_file_path() -> Option<PathBuf> {
    data_dir().map(|dir| {
        if !dir.exists() {
            let _ = std::fs::create_dir_all(&dir);
        }
        dir.join(DATA_FILE_NAME)
    })
}

/// Whether `dir` already holds Velvet data.
pub fn has_app_data(dir: &Path) -> bool {
    dir.join(DATA_FILE_NAME).is_file()
}

/// Reads and parses the data in `dir`.
pub fn load_app_data_from(dir: &Path) -> anyhow::Result<AppData> {
    let mut data = read_data_file(&dir.join(DATA_FILE_NAME))?;
    data.upgrade_ids();
    crate::secrets::vault().open(&mut data);
    Ok(data)
}

/// Reads `data_file` (an `app_data.json`) and the workspace files it lists,
/// as they are on disk. Fails if any of them is missing or doesn't parse.
pub fn read_data_file(data_file: &Path) -> anyhow::Result<AppData> {
    let (mut data, unsaved) = read_stored(data_file)?;
    let none = std::collections::BTreeSet::new();
    let marked = |i: usize| unsaved.get(i).unwrap_or(&none);
    crate::collection_files::load_linked(&mut data.collections, marked(0));
    for (i, other) in data.other_workspaces.iter_mut().enumerate() {
        crate::collection_files::load_linked(&mut other.collections, marked(i + 1));
    }
    Ok(data)
}

/// The data as the data file and its workspace files hold it: linked
/// collections as their stubs, without reading their folders (which would
/// count them as synced). Also returns, for the open workspace and then
/// each other one, which of its collections are marked [`UNSAVED_KEY`].
fn read_stored(
    data_file: &Path,
) -> anyhow::Result<(AppData, Vec<std::collections::BTreeSet<usize>>)> {
    let value = read_joined(data_file)?;
    let unsaved = unsaved_collections(&value);
    Ok((serde_json::from_value(value)?, unsaved))
}

/// The data file and its workspace files joined into the single-file
/// layout, as JSON, keeping the [`UNSAVED_KEY`] markers.
fn read_joined(data_file: &Path) -> anyhow::Result<serde_json::Value> {
    let text = std::fs::read_to_string(data_file)?;
    let mut value: serde_json::Value = serde_json::from_str(&text)?;
    if value.get("format").and_then(|f| f.as_u64()) == Some(SPLIT_FORMAT) {
        join_workspaces(&mut value, &workspaces_dir_to_read(data_file))?;
    }
    Ok(value)
}

/// Marks a linked collection the data file holds whole because its folder
/// couldn't take the last save (see [`crate::collection_files::Kept`]).
const UNSAVED_KEY: &str = "unsaved";

/// For the open workspace and then each other one in `value`: the
/// positions of its collections marked [`UNSAVED_KEY`]. Marked per
/// collection, since a folder linked in two workspaces is held whole in
/// at most one of them.
fn unsaved_collections(value: &serde_json::Value) -> Vec<std::collections::BTreeSet<usize>> {
    let mut lists = vec![value.get("collections")];
    if let Some(others) = value.get("other_workspaces").and_then(|o| o.as_array()) {
        lists.extend(others.iter().map(|w| w.get("collections")));
    }
    lists
        .into_iter()
        .map(|list| {
            list.and_then(|l| l.as_array())
                .into_iter()
                .flatten()
                .enumerate()
                .filter(|(_, item)| {
                    item.get("Folder").and_then(|f| f.get(UNSAVED_KEY))
                        == Some(&serde_json::Value::Bool(true))
                })
                .map(|(i, _)| i)
                .collect()
        })
        .collect()
}

/// The folder of `data_file`'s workspace files: `workspaces/` next to
/// `app_data.json`, and `<name>.workspaces/` next to any other data file,
/// so a copy of `app_data.json` (`velvet-cli --data-file scratch.json`)
/// never writes into the real workspaces.
fn workspaces_dir(data_file: &Path) -> PathBuf {
    let parent = data_file.parent().unwrap_or(Path::new("."));
    let name = data_file.file_name().and_then(|n| n.to_str());
    match name {
        None | Some(DATA_FILE_NAME) => parent.join(WORKSPACES_DIR_NAME),
        Some(name) => {
            let stem = name.strip_suffix(".json").unwrap_or(name);
            parent.join(format!("{stem}.{WORKSPACES_DIR_NAME}"))
        }
    }
}

/// Where to read `data_file`'s workspace files from. A data file other than
/// `app_data.json` that has no folder of its own yet is a copy (or was
/// written before each data file had its own folder): it reads the shared
/// `workspaces/` folder, and its first save writes its own.
fn workspaces_dir_to_read(data_file: &Path) -> PathBuf {
    let own = workspaces_dir(data_file);
    if own.is_dir() {
        return own;
    }
    let shared = data_file
        .parent()
        .unwrap_or(Path::new("."))
        .join(WORKSPACES_DIR_NAME);
    if shared.is_dir() {
        shared
    } else {
        own
    }
}

/// The file of workspace `id`, which must be a plain name: it comes from a
/// file that could have been edited by hand.
fn workspace_file(dir: &Path, id: &str) -> anyhow::Result<PathBuf> {
    let plain = !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    anyhow::ensure!(plain, "workspace id {id:?} can't be a file name");
    Ok(dir.join(format!("{id}.json")))
}

/// Turns a split `app_data.json` value back into the single-file shape
/// [`AppData`] reads, pulling in each listed workspace file.
fn join_workspaces(value: &mut serde_json::Value, dir: &Path) -> anyhow::Result<()> {
    use serde_json::Value;
    let index = value
        .as_object_mut()
        .ok_or_else(|| anyhow::anyhow!("app_data.json is not an object"))?;
    let ids: Vec<String> = match index.remove("workspaces") {
        Some(Value::Array(ids)) => ids
            .into_iter()
            .filter_map(|id| id.as_str().map(str::to_string))
            .collect(),
        _ => anyhow::bail!("app_data.json doesn't list its workspaces"),
    };
    index.remove("format");
    let active = index
        .get("active_workspace_id")
        .and_then(|id| id.as_str())
        .map(str::to_string);
    let mut others = Vec::new();
    for id in ids {
        let path = workspace_file(dir, &id)?;
        let text = std::fs::read_to_string(&path)
            .map_err(|e| anyhow::anyhow!("could not read {}: {e}", path.display()))?;
        let mut workspace: Value = serde_json::from_str(&text)
            .map_err(|e| anyhow::anyhow!("{} is not valid JSON: {e}", path.display()))?;
        let fields = workspace
            .as_object_mut()
            .ok_or_else(|| anyhow::anyhow!("{} is not an object", path.display()))?;
        fields.insert("id".into(), Value::String(id.clone()));
        if Some(&id) == active.as_ref() {
            for (top, inner) in ACTIVE_WORKSPACE_FIELDS {
                if let Some(field) = fields.remove(inner) {
                    index.insert(top.into(), field);
                }
            }
        } else {
            others.push(workspace);
        }
    }
    index.insert("other_workspaces".into(), Value::Array(others));
    // Required by the single-file shape; a missing active workspace file
    // would have failed above.
    for field in ["collections", "environments", "history"] {
        index.entry(field).or_insert_with(|| Value::Array(vec![]));
    }
    Ok(())
}

/// Splits the single-file value of `data` into the `app_data.json` value
/// and one value per workspace file, by id.
fn split_workspaces(
    mut value: serde_json::Value,
) -> (serde_json::Value, Vec<(String, serde_json::Value)>) {
    use serde_json::{Map, Value};
    let Some(index) = value.as_object_mut() else {
        return (value, vec![]);
    };
    let mut active = Map::new();
    let active_id = index
        .get("active_workspace_id")
        .cloned()
        .unwrap_or(Value::Null);
    active.insert("id".into(), active_id.clone());
    for (top, inner) in ACTIVE_WORKSPACE_FIELDS {
        if let Some(field) = index.remove(top) {
            active.insert(inner.into(), field);
        }
    }
    let mut workspaces = vec![Value::Object(active)];
    if let Some(Value::Array(others)) = index.remove("other_workspaces") {
        workspaces.extend(others);
    }
    let mut files = Vec::new();
    for mut workspace in workspaces {
        let Some(id) = workspace
            .as_object_mut()
            .and_then(|w| w.remove("id"))
            .and_then(|id| id.as_str().map(str::to_string))
        else {
            continue;
        };
        files.push((id, workspace));
    }
    index.insert("format".into(), Value::from(SPLIT_FORMAT));
    index.insert(
        "workspaces".into(),
        Value::Array(
            files
                .iter()
                .map(|(id, _)| Value::String(id.clone()))
                .collect(),
        ),
    );
    (value, files)
}

/// Writes `data` to `data_file` and its workspace files. Workspace files
/// go first and `app_data.json` last, so it never lists a file that isn't
/// written yet; unchanged files aren't rewritten, which keeps sync tools
/// and version control quiet. Workspace files are never deleted here.
pub fn write_data_file(data_file: &Path, data: &AppData) -> anyhow::Result<()> {
    let mut value = app_data_value(data)?;
    store_linked_collections(&mut value);
    let (index, workspaces) = split_workspaces(value);
    let dir = workspaces_dir(data_file);
    if !workspaces.is_empty() {
        std::fs::create_dir_all(&dir)?;
    }
    for (id, workspace) in workspaces {
        let path = workspace_file(&dir, &id)?;
        write_if_changed(&path, serde_json::to_string_pretty(&workspace)?.as_bytes())?;
    }
    write_if_changed(data_file, serde_json::to_string_pretty(&index)?.as_bytes())?;
    // Only now is no file on disk pointing at the entries it dropped.
    crate::secrets::vault().release_unused();
    Ok(())
}

/// Writes each collection kept as a folder of files (see
/// [`crate::collection_files`]) to its folder, and leaves just its stub in
/// `value`. A folder that can't be written doesn't stop the save; its
/// status says why.
fn store_linked_collections(value: &mut serde_json::Value) {
    use crate::collection_files;
    use crate::models::CollectionItem;
    let mut lists: Vec<&mut serde_json::Value> = Vec::new();
    let Some(fields) = value.as_object_mut() else {
        return;
    };
    let mut others = fields.remove("other_workspaces");
    if let Some(collections) = fields.get_mut("collections") {
        lists.push(collections);
    }
    if let Some(serde_json::Value::Array(workspaces)) = &mut others {
        for workspace in workspaces {
            if let Some(collections) = workspace.get_mut("collections") {
                lists.push(collections);
            }
        }
    }
    let mut written = collection_files::Written::default();
    for list in lists {
        let Some(items) = list.as_array_mut() else {
            continue;
        };
        for item in items {
            if item
                .pointer("/Folder/path")
                .and_then(|p| p.as_str())
                .is_none()
            {
                continue;
            }
            let Ok(collection) = serde_json::from_value::<CollectionItem>(item.clone()) else {
                continue;
            };
            match collection_files::store(&collection, &mut written) {
                collection_files::Kept::Stub(stub) => {
                    if let Ok(stub) = serde_json::to_value(stub) {
                        *item = stub;
                    }
                }
                collection_files::Kept::Whole => {
                    if let Some(folder) = item.get_mut("Folder").and_then(|f| f.as_object_mut()) {
                        folder.insert(UNSAVED_KEY.into(), serde_json::Value::Bool(true));
                    }
                }
            }
        }
    }
    if let Some(others) = others {
        fields.insert("other_workspaces".into(), others);
    }
}

fn write_if_changed(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    if std::fs::read(path).is_ok_and(|old| old == contents) {
        return Ok(());
    }
    write_atomically(path, contents)
}

/// Points Velvet at `dir` from now on. With `data = Some(..)` the current
/// data is written there first (moving it); with `None` whatever is already
/// in `dir` is used. The old folder is left untouched.
pub fn set_data_dir(dir: &Path, data: Option<&AppData>) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir)?;
    if let Some(data) = data {
        // Replacing data that is already there: keep a copy of it first.
        if has_app_data(dir) {
            snapshot(&dir.join(DATA_FILE_NAME))?;
        }
        write_data_file(&dir.join(DATA_FILE_NAME), data)?;
    }
    let settings_path = settings_file_path()
        .ok_or_else(|| anyhow::anyhow!("No config directory on this system"))?;
    if let Some(parent) = settings_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let settings = Settings {
        data_dir: (Some(dir.to_path_buf()) != default_data_dir()).then(|| dir.to_path_buf()),
    };
    write_atomically(
        &settings_path,
        serde_json::to_string_pretty(&settings)?.as_bytes(),
    )?;
    if let Ok(mut current) = DATA_DIR.write() {
        *current = Some(dir.to_path_buf());
    }
    Ok(())
}

/// Opens `dir` in Finder / Explorer / the desktop's file manager.
pub fn reveal_in_file_manager(dir: &Path) -> anyhow::Result<()> {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program).arg(dir).spawn()?;
    Ok(())
}

fn unix_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// Saves the data as one file, `backups/app_data-<unix time>.json` (the
/// single-file layout, which loads like any `app_data.json`), and prunes
/// all but the newest [`BACKUPS_KEPT`]. Data that can't be read is copied
/// as it is.
fn snapshot(data_file: &Path) -> std::io::Result<()> {
    let Some(dir) = data_file.parent() else {
        return Ok(());
    };
    let backups = dir.join(BACKUP_DIR_NAME);
    std::fs::create_dir_all(&backups)?;
    let backup = backups.join(format!("app_data-{:012}.json", unix_seconds()));
    // Linked collections stay stubs here: their folders hold them, and
    // reading the folders would count them as synced. Those held whole keep
    // their [`UNSAVED_KEY`] marker, so restoring the backup keeps them.
    match read_joined(data_file)
        .ok()
        .filter(|value| serde_json::from_value::<AppData>(value.clone()).is_ok())
        .and_then(|value| serde_json::to_string_pretty(&value).ok())
    {
        Some(whole) => std::fs::write(&backup, whole)?,
        None => {
            std::fs::copy(data_file, &backup)?;
        }
    }
    prune_backups(&backups, BACKUPS_KEPT)
}

fn prune_backups(backups: &Path, keep: usize) -> std::io::Result<()> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(backups)?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("app_data-") && n.ends_with(".json"))
        })
        .collect();
    // Zero-padded timestamps sort chronologically by name.
    files.sort();
    let excess = files.len().saturating_sub(keep);
    for old in &files[..excess] {
        std::fs::remove_file(old)?;
    }
    Ok(())
}

/// Moves an unreadable data file aside as `app_data.unreadable-<time>.json`
/// so the next save doesn't overwrite what might still be recoverable.
fn set_aside(data_file: &Path) {
    let aside = data_file.with_file_name(format!("app_data.unreadable-{}.json", unix_seconds()));
    let _ = std::fs::rename(data_file, aside);
}

static STARTUP_BACKUP: std::sync::Once = std::sync::Once::new();

pub fn load_app_data() -> AppData {
    let Some(path) = get_app_data_file_path() else {
        return AppData::default();
    };
    if !path.exists() {
        return AppData::default();
    }
    match read_data_file(&path) {
        Ok(mut app_data) => {
            STARTUP_BACKUP.call_once(|| {
                let _ = snapshot(&path);
            });
            app_data.upgrade_ids();
            crate::secrets::vault().open(&mut app_data);
            app_data
        }
        Err(e) => {
            crate::diagnostics::record(
                "The data file couldn't be read and was set aside",
                &format!("{e:#}"),
            );
            set_aside(&path);
            AppData::default()
        }
    }
}

/// History responses longer than this are cut when saved, so a few large
/// responses don't make every save of the data file slow.
pub const HISTORY_BODY_SAVE_LIMIT: usize = 64 * 1024;

const TRUNCATED_NOTE: &str = "\n\n[Velvet saved only the first 64 KB of this response]";

/// Cuts `body` to [`HISTORY_BODY_SAVE_LIMIT`] bytes (at a character
/// boundary) and notes that it was cut. Returns whether it changed.
fn truncate_history_body(body: &mut String) -> bool {
    if body.len() <= HISTORY_BODY_SAVE_LIMIT {
        return false;
    }
    let mut end = HISTORY_BODY_SAVE_LIMIT;
    while !body.is_char_boundary(end) {
        end -= 1;
    }
    body.truncate(end);
    body.push_str(TRUNCATED_NOTE);
    true
}

/// The data file's contents for `data`: pretty JSON, with secrets moved to
/// the keychain (see [`crate::secrets`]) and long history responses cut (see [`HISTORY_BODY_SAVE_LIMIT`]). The data in memory keeps
/// the full responses until the app quits.
pub fn app_data_json(data: &AppData) -> serde_json::Result<String> {
    serde_json::to_string_pretty(&app_data_value(data)?)
}

fn app_data_value(data: &AppData) -> serde_json::Result<serde_json::Value> {
    // Secret values go to the keychain; the files get references.
    let sealed = crate::secrets::vault().seal(data);
    let mut value = serde_json::to_value(&sealed)?;
    trim_history(value.get_mut("history"));
    // Other workspaces are stored whole, each with its own history.
    if let Some(others) = value
        .get_mut("other_workspaces")
        .and_then(|w| w.as_array_mut())
    {
        for workspace in others {
            trim_history(workspace.get_mut("history"));
        }
    }
    Ok(value)
}

fn trim_history(history: Option<&mut serde_json::Value>) {
    let Some(entries) = history.and_then(|h| h.as_array_mut()) else {
        return;
    };
    for entry in entries {
        let Some(body) = entry.get_mut("response").and_then(|r| r.get_mut("body")) else {
            continue;
        };
        if let Some(text) = body.as_str() {
            let mut text = text.to_string();
            if truncate_history_body(&mut text) {
                *body = serde_json::Value::String(text);
            }
        }
    }
}

/// Saves to a path captured earlier, so a save queued before the data
/// folder changed doesn't land in the new folder.
pub fn save_app_data_to(path: &Path, data: &AppData) {
    if let Err(e) = write_data_file(path, data) {
        crate::diagnostics::record("Saving failed", &format!("{e:#}"));
    }
}

/// Writes `contents` to a sibling temp file, flushes it, then renames it over
/// `path`, so a crash mid-save leaves the previous file intact instead of a
/// truncated one.
pub fn write_atomically(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    // Unique per process and thread, so two writers never share a temp file.
    let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(
        format!(
            ".{}-{:?}.tmp",
            std::process::id(),
            std::thread::current().id()
        )
        .replace(['(', ')'], ""),
    );
    let tmp_path = path.with_file_name(tmp_name);
    {
        let mut file = std::fs::File::create(&tmp_path)?;
        file.write_all(contents)?;
        file.sync_all()?;
    }
    std::fs::rename(&tmp_path, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_atomically_replaces_existing_file_and_leaves_no_temp() {
        let dir = std::env::temp_dir().join(format!("velvet-persist-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("app_data.json");
        std::fs::write(&path, "old").unwrap();

        write_atomically(&path, b"new").unwrap();

        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        let leftovers = std::fs::read_dir(&dir)
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .ends_with(".tmp")
            })
            .count();
        assert_eq!(leftovers, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prune_backups_keeps_the_newest() {
        let dir = std::env::temp_dir().join(format!("velvet-backups-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for t in 1..=5 {
            std::fs::write(dir.join(format!("app_data-{:012}.json", t)), "{}").unwrap();
        }
        std::fs::write(dir.join("notes.txt"), "keep me").unwrap();

        prune_backups(&dir, 2).unwrap();

        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(
            left,
            vec![
                "app_data-000000000004.json",
                "app_data-000000000005.json",
                "notes.txt"
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn app_data_json_cuts_long_history_bodies_only() {
        use crate::models::{HttpMethod, RequestState, ResponseData, WorkspaceEntry};
        let entry = |body: String| {
            let mut req = RequestState::new(HttpMethod::GET);
            req.response = Some(ResponseData {
                status: 200,
                status_text: "OK".to_string(),
                body,
                time_ms: 1,
                ..ResponseData::default()
            });
            req
        };
        // 'é' is two bytes, so the limit falls inside a character.
        let long = format!("a{}", "é".repeat(HISTORY_BODY_SAVE_LIMIT));
        let data = AppData {
            history: vec![entry(long.clone()), entry("short".to_string())],
            other_workspaces: vec![WorkspaceEntry {
                id: "w2".to_string(),
                name: "Other".to_string(),
                collections: vec![],
                environments: vec![],
                history: vec![entry(long)],
                tabs: vec![],
                active_tab_id: 0,
                next_tab_id: 1,
                selected_env_index: None,
                globals: Vec::new(),
            }],
            ..AppData::default()
        };

        let saved: AppData = serde_json::from_str(&app_data_json(&data).unwrap()).unwrap();
        let body = |r: &RequestState| r.response.as_ref().unwrap().body.clone();
        let cut = body(&saved.history[0]);
        assert!(cut.ends_with(TRUNCATED_NOTE));
        assert!(cut.len() <= HISTORY_BODY_SAVE_LIMIT + TRUNCATED_NOTE.len());
        assert_eq!(body(&saved.history[1]), "short");
        assert!(body(&saved.other_workspaces[0].history[0]).ends_with(TRUNCATED_NOTE));
        // The data in memory is untouched.
        assert!(body(&data.history[0]).len() > HISTORY_BODY_SAVE_LIMIT);
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "velvet-split-{name}-{}-{}",
            std::process::id(),
            crate::collections::new_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn two_workspaces() -> AppData {
        use crate::models::{Environment, WorkspaceEntry};
        AppData {
            active_workspace_id: "w1".into(),
            active_workspace_name: "Work".into(),
            environments: vec![Environment::new("Dev")],
            next_tab_id: 3,
            other_workspaces: vec![WorkspaceEntry {
                id: "w2".into(),
                name: "Home".into(),
                collections: vec![],
                environments: vec![Environment::new("Prod")],
                history: vec![],
                tabs: vec![],
                active_tab_id: 0,
                next_tab_id: 1,
                selected_env_index: Some(0),
                globals: Vec::new(),
            }],
            ..AppData::default()
        }
    }

    #[test]
    fn each_workspace_gets_its_own_file() {
        let dir = temp_dir("roundtrip");
        let file = dir.join(DATA_FILE_NAME);
        let data = two_workspaces();
        write_data_file(&file, &data).unwrap();

        let index: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(index["format"], 2);
        assert_eq!(index["workspaces"], serde_json::json!(["w1", "w2"]));
        assert!(index.get("environments").is_none());
        let w2 = std::fs::read_to_string(dir.join("workspaces/w2.json")).unwrap();
        assert!(w2.contains("Prod") && !w2.contains("\"id\""));

        assert_eq!(read_data_file(&file).unwrap(), data);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_copy_of_the_data_file_never_writes_the_real_workspaces() {
        let dir = temp_dir("copy");
        let real = dir.join(DATA_FILE_NAME);
        let data = two_workspaces();
        write_data_file(&real, &data).unwrap();

        // A copy reads the real workspaces until it has its own...
        let scratch = dir.join("scratch.json");
        std::fs::copy(&real, &scratch).unwrap();
        let mut copy = read_data_file(&scratch).unwrap();
        assert_eq!(copy, data);

        // ...and saves into a folder of its own.
        copy.other_workspaces.clear();
        copy.environments.clear();
        write_data_file(&scratch, &copy).unwrap();
        assert!(dir.join("scratch.workspaces").is_dir());
        assert_eq!(read_data_file(&real).unwrap(), data);
        assert_eq!(read_data_file(&scratch).unwrap(), copy);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn linked_collections_live_in_their_folders() {
        use crate::models::{CollectionItem, HttpMethod, RequestState};
        let dir = temp_dir("linked");
        let file = dir.join(DATA_FILE_NAME);
        let folder = dir.join("repo").join("My API");
        let mut request = RequestState::new(HttpMethod::GET);
        request.id = "r1".into();
        request.name = "Ping".into();
        let collection = CollectionItem::Folder {
            name: "My API".into(),
            items: vec![CollectionItem::Request("Ping".into(), request)],
            source_url: None,
            variables: vec![],
            auth: Default::default(),
            path: Some(folder.to_string_lossy().into_owned()),
            scripts: Default::default(),
            headers: Vec::new(),
            description: String::new(),
        };
        crate::collection_files::link(&folder, "My API").unwrap();
        let mut data = two_workspaces();
        data.collections = vec![collection.clone()];
        data.other_workspaces[0].collections = vec![collection];
        write_data_file(&file, &data).unwrap();

        let w1 = std::fs::read_to_string(dir.join("workspaces/w1.json")).unwrap();
        let w2 = std::fs::read_to_string(dir.join("workspaces/w2.json")).unwrap();
        assert!(w1.contains("My API") && !w1.contains("Ping"), "{w1}");
        assert!(!w2.contains("Ping"), "{w2}");
        assert!(folder.join("Ping.yaml").is_file());
        assert_eq!(read_data_file(&file).unwrap(), data);

        // The open workspace's edit wins over the other workspace's copy
        // of the same folder.
        let rename = |data: &mut AppData, name: &str| {
            if let CollectionItem::Folder { items, .. } = &mut data.collections[0] {
                if let CollectionItem::Request(n, r) = &mut items[0] {
                    *n = name.into();
                    r.name = name.into();
                }
            }
        };
        rename(&mut data, "Pong");
        write_data_file(&file, &data).unwrap();
        assert!(folder.join("Pong.yaml").is_file());
        assert!(!folder.join("Ping.yaml").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn edits_the_folder_cannot_take_stay_in_the_data_file() {
        use crate::collection_files::{status, LinkStatus};
        use crate::models::{CollectionItem, HttpMethod, RequestState};
        let dir = temp_dir("unsaved");
        let file = dir.join(DATA_FILE_NAME);
        let folder = dir.join("My API");
        let mut request = RequestState::new(HttpMethod::GET);
        request.id = "r1".into();
        request.name = "Ping".into();
        let mut data = two_workspaces();
        data.collections = vec![CollectionItem::Folder {
            name: "My API".into(),
            items: vec![CollectionItem::Request("Ping".into(), request)],
            source_url: None,
            variables: vec![],
            auth: Default::default(),
            path: Some(folder.to_string_lossy().into_owned()),
            scripts: Default::default(),
            headers: Vec::new(),
            description: String::new(),
        }];
        // The other workspace has the same folder open too.
        data.other_workspaces[0].collections = data.collections.clone();
        crate::collection_files::link(&folder, "My API").unwrap();
        write_data_file(&file, &data).unwrap();

        // A pull changes the folder, and the app has an edit of its own.
        std::fs::write(folder.join("Pulled.yaml"), "method: GET\n").unwrap();
        data.collections[0] = match data.collections[0].clone() {
            CollectionItem::Folder {
                mut items,
                name,
                path,
                ..
            } => {
                items.clear();
                CollectionItem::Folder {
                    name,
                    items,
                    source_url: None,
                    variables: vec![],
                    auth: Default::default(),
                    path,
                    scripts: Default::default(),
                    headers: Vec::new(),
                    description: String::new(),
                }
            }
            other => other,
        };
        write_data_file(&file, &data).unwrap();
        assert_eq!(status(&folder), LinkStatus::Conflict);
        assert!(folder.join("Pulled.yaml").is_file());

        // After a restart the app still has its version, still in conflict,
        // and saving doesn't touch the folder until the user picks one. The
        // other workspace's copy, stored as a stub, takes the folder's.
        let folder_items = |data: &AppData| match &data.other_workspaces[0].collections[0] {
            CollectionItem::Folder { items, .. } => items.len(),
            _ => 0,
        };
        let read = read_data_file(&file).unwrap();
        assert_eq!(read.collections, data.collections);
        assert_eq!(folder_items(&read), 2);
        assert_eq!(status(&folder), LinkStatus::Conflict);

        // A backup keeps the app's version too, if it's ever restored.
        snapshot(&file).unwrap();
        let backup = std::fs::read_dir(dir.join(BACKUP_DIR_NAME))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert_eq!(
            read_data_file(&backup).unwrap().collections,
            data.collections
        );
        write_data_file(&file, &read).unwrap();
        assert!(folder.join("Pulled.yaml").is_file());
        assert!(folder.join("Ping.yaml").is_file());
        let read = read_data_file(&file).unwrap();
        assert_eq!(read.collections, data.collections);
        assert_eq!(folder_items(&read), 2);

        // A save while the folder is away doesn't end the conflict either.
        let yaml = folder.join("collection.yaml");
        let away = dir.join("collection.yaml.away");
        std::fs::rename(&yaml, &away).unwrap();
        write_data_file(&file, &read).unwrap();
        assert_eq!(status(&folder), LinkStatus::Missing);
        std::fs::rename(&away, &yaml).unwrap();
        write_data_file(&file, &read).unwrap();
        assert_eq!(status(&folder), LinkStatus::Conflict);
        assert!(folder.join("Pulled.yaml").is_file());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_copy_in_another_workspace_keeps_its_edits_while_the_folder_is_away() {
        use crate::models::{CollectionItem, HttpMethod, RequestState};
        let dir = temp_dir("away");
        let file = dir.join(DATA_FILE_NAME);
        let folder = dir.join("My API");
        let mut data = two_workspaces();
        data.collections = vec![CollectionItem::Folder {
            name: "My API".into(),
            items: vec![],
            source_url: None,
            variables: vec![],
            auth: Default::default(),
            path: Some(folder.to_string_lossy().into_owned()),
            scripts: Default::default(),
            headers: Vec::new(),
            description: String::new(),
        }];
        data.other_workspaces[0].collections = data.collections.clone();
        crate::collection_files::link(&folder, "My API").unwrap();
        write_data_file(&file, &data).unwrap();

        // The folder goes away, and the other workspace's copy has an edit.
        let away = dir.join("away");
        std::fs::rename(&folder, &away).unwrap();
        let mut request = RequestState::new(HttpMethod::GET);
        request.id = "r1".into();
        request.name = "Edited".into();
        if let CollectionItem::Folder { items, .. } = &mut data.other_workspaces[0].collections[0] {
            items.push(CollectionItem::Request("Edited".into(), request));
        }
        write_data_file(&file, &data).unwrap();
        let w2 = std::fs::read_to_string(dir.join("workspaces/w2.json")).unwrap();
        assert!(w2.contains("Edited") && w2.contains(UNSAVED_KEY), "{w2}");

        // Back again: the open workspace's copy matches the folder, which
        // still doesn't hold the other copy's edit.
        std::fs::rename(&away, &folder).unwrap();
        write_data_file(&file, &data).unwrap();
        let w2 = std::fs::read_to_string(dir.join("workspaces/w2.json")).unwrap();
        assert!(w2.contains("Edited") && w2.contains(UNSAVED_KEY), "{w2}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn single_file_data_still_loads_and_is_split_on_save() {
        let dir = temp_dir("legacy");
        let file = dir.join(DATA_FILE_NAME);
        let data = two_workspaces();
        std::fs::write(&file, serde_json::to_string(&data).unwrap()).unwrap();
        assert_eq!(read_data_file(&file).unwrap(), data);

        write_data_file(&file, &data).unwrap();
        assert!(dir.join("workspaces/w1.json").is_file());
        assert_eq!(read_data_file(&file).unwrap(), data);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unchanged_workspace_files_are_left_alone() {
        let dir = temp_dir("unchanged");
        let file = dir.join(DATA_FILE_NAME);
        let mut data = two_workspaces();
        write_data_file(&file, &data).unwrap();
        let w2 = dir.join("workspaces/w2.json");
        let before = std::fs::metadata(&w2).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        data.environments
            .push(crate::models::Environment::new("Staging"));
        write_data_file(&file, &data).unwrap();
        assert_eq!(std::fs::metadata(&w2).unwrap().modified().unwrap(), before);
        assert_eq!(read_data_file(&file).unwrap(), data);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_missing_workspace_file_or_a_bad_id_is_an_error() {
        let dir = temp_dir("missing");
        let file = dir.join(DATA_FILE_NAME);
        write_data_file(&file, &two_workspaces()).unwrap();
        std::fs::remove_file(dir.join("workspaces/w2.json")).unwrap();
        let err = read_data_file(&file).unwrap_err().to_string();
        assert!(err.contains("w2.json"), "{err}");

        std::fs::write(&file, r#"{"format":2,"workspaces":["../../etc/x"],"active_workspace_id":"x","window_state":null}"#).unwrap();
        assert!(read_data_file(&file).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn backups_hold_all_workspaces_in_one_file() {
        let dir = temp_dir("backup");
        let file = dir.join(DATA_FILE_NAME);
        let data = two_workspaces();
        write_data_file(&file, &data).unwrap();
        snapshot(&file).unwrap();
        let backup = std::fs::read_dir(dir.join(BACKUP_DIR_NAME))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let restored: AppData =
            serde_json::from_str(&std::fs::read_to_string(backup).unwrap()).unwrap();
        assert_eq!(restored, data);
        let _ = std::fs::remove_dir_all(dir);
    }
}
