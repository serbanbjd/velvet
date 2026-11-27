//! Where Velvet keeps its data, and saving it safely.
//!
//! Everything lives in one `app_data.json`. Its folder defaults to the
//! platform data directory and can be moved (e.g. into a synced or backed-up
//! folder); the choice is kept in `settings.json` in the config directory so
//! it survives the data moving. Each launch snapshots the file into
//! `backups/`, and a file that fails to parse is set aside instead of being
//! overwritten.

use crate::engine::models::AppData;
use once_cell::sync::Lazy;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

pub const DATA_FILE_NAME: &str = "app_data.json";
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

/// Reads and parses the data file in `dir`.
pub fn load_app_data_from(dir: &Path) -> anyhow::Result<AppData> {
    let text = std::fs::read_to_string(dir.join(DATA_FILE_NAME))?;
    Ok(serde_json::from_str(&text)?)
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
        write_atomically(
            &dir.join(DATA_FILE_NAME),
            serde_json::to_string_pretty(data)?.as_bytes(),
        )?;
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

/// Copies the data file into `backups/app_data-<unix time>.json` and prunes
/// all but the newest [`BACKUPS_KEPT`].
fn snapshot(data_file: &Path) -> std::io::Result<()> {
    let Some(dir) = data_file.parent() else {
        return Ok(());
    };
    let backups = dir.join(BACKUP_DIR_NAME);
    std::fs::create_dir_all(&backups)?;
    std::fs::copy(
        data_file,
        backups.join(format!("app_data-{:012}.json", unix_seconds())),
    )?;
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
    let Ok(text) = std::fs::read_to_string(&path) else {
        return AppData::default();
    };
    match serde_json::from_str(&text) {
        Ok(app_data) => {
            STARTUP_BACKUP.call_once(|| {
                let _ = snapshot(&path);
            });
            app_data
        }
        Err(_) => {
            set_aside(&path);
            AppData::default()
        }
    }
}

/// Saves to a path captured earlier, so a save queued before the data
/// folder changed doesn't land in the new folder.
pub fn save_app_data_to(path: &Path, data: &AppData) {
    if let Ok(json) = serde_json::to_string_pretty(data) {
        let _ = write_atomically(path, json.as_bytes());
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
}
