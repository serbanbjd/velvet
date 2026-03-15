use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum HttpMethod {
    GET,
    POST,
    PUT,
    DELETE,
    PATCH,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResponseData {
    pub status: u16,
    pub status_text: String,
    pub body: String,
    pub time_ms: u64,
    pub size_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub enum AuthType {
    #[default]
    None,
    Bearer,
    Basic,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct AuthConfig {
    pub auth_type: AuthType,
    pub bearer_token: String,
    pub basic_username: String,
    pub basic_password: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Environment {
    pub name: String,
    pub variables: HashMap<String, String>,
    pub is_active: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    pub width: f64,
    pub height: f64,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct AppData {
    pub collections: Vec<CollectionItem>,
    pub environments: Vec<Environment>,
    pub history: Vec<RequestState>,
    pub window_state: Option<WindowState>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RequestState {
    pub name: String,
    pub method: HttpMethod,
    pub url: String,
    #[serde(default)]
    pub params: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
    pub auth: AuthConfig,
    pub response: Option<ResponseData>,
    #[serde(skip)]
    pub is_loading: bool,
}

impl RequestState {
    pub fn new(method: HttpMethod) -> Self {
        Self {
            name: "Untitled Request".to_string(),
            method,
            url: String::new(),
            params: Vec::new(),
            headers: Vec::new(),
            body: None,
            auth: AuthConfig::default(),
            response: None,
            is_loading: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tab {
    pub id: usize,
    pub request: RequestState,
    /// (collection_folder_name, request_name)
    pub collection_ref: Option<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CollectionItem {
    Folder {
        name: String,
        items: Vec<CollectionItem>,
        source_url: Option<String>,
    },
    Request(String, RequestState),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum AppView {
    #[default]
    Collections,
    Environments,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Workspace {
    pub tabs: Vec<Tab>,
    pub active_tab_id: usize,
    pub next_tab_id: usize,
    pub active_view: AppView,
    pub selected_env_index: Option<usize>,
    pub sidebar_width: f64,
    pub response_height: f64,
}
