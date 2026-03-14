use crate::engine::models::AppData;
use std::path::PathBuf;

pub fn get_app_data_file_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("com", "jules", "dioxus-post")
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
            let _ = std::fs::write(path, json);
        }
    }
}
