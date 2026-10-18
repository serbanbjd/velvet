use crate::engine::models::AppData;
use std::path::{Path, PathBuf};

pub fn get_app_data_file_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("com", "velvet", "Velvet")
        .map(|dirs| {
            let data_dir = dirs.data_dir();
            if !data_dir.exists() {
                let _ = std::fs::create_dir_all(data_dir);
            }
            data_dir.join("app_data.json")
        })
}

pub fn load_app_data() -> AppData {
    if let Some(path) = get_app_data_file_path() {
        if let Ok(data) = std::fs::read_to_string(path) {
            if let Ok(app_data) = serde_json::from_str(&data) {
                return app_data;
            }
        }
    }
    AppData::default()
}

pub fn save_app_data(data: &AppData) {
    if let Some(path) = get_app_data_file_path() {
        if let Ok(json) = serde_json::to_string_pretty(data) {
            let _ = write_atomically(&path, json.as_bytes());
        }
    }
}

/// Writes `contents` to a sibling temp file, flushes it, then renames it over
/// `path`, so a crash mid-save leaves the previous file intact instead of a
/// truncated one.
pub fn write_atomically(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(".tmp");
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
        assert!(!dir.join("app_data.json.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
