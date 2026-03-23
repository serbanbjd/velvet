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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppData {
    pub collections: Vec<CollectionItem>,
    pub environments: Vec<Environment>,
    pub history: Vec<RequestState>,
    pub window_state: Option<WindowState>,
    #[serde(default = "default_workspace_name")]
    pub active_workspace_name: String,
    #[serde(default = "new_workspace_id")]
    pub active_workspace_id: String,
    #[serde(default)]
    pub other_workspaces: Vec<WorkspaceEntry>,
}

fn default_workspace_name() -> String {
    "Default".to_string()
}

pub fn new_workspace_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros()
        .to_string()
}

impl Default for AppData {
    fn default() -> Self {
        Self {
            collections: Vec::new(),
            environments: Vec::new(),
            history: Vec::new(),
            window_state: None,
            active_workspace_name: default_workspace_name(),
            active_workspace_id: new_workspace_id(),
            other_workspaces: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub enum BodyType {
    #[default]
    None,
    Multipart,
    UrlEncoded,
    Raw,
    Binary,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MultipartField {
    pub key: String,
    pub value: String,
    pub is_file: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RequestBody {
    pub body_type: BodyType,
    pub raw_content: String,
    pub multipart_fields: Vec<MultipartField>,
    pub url_encoded_fields: Vec<(String, String)>,
    pub binary_file_path: String,
}

impl Default for RequestBody {
    fn default() -> Self {
        Self {
            body_type: BodyType::None,
            raw_content: String::new(),
            multipart_fields: Vec::new(),
            url_encoded_fields: Vec::new(),
            binary_file_path: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RequestState {
    pub name: String,
    pub method: HttpMethod,
    pub url: String,
    #[serde(default)]
    pub params: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
    #[serde(default)]
    pub body: RequestBody,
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
            body: RequestBody::default(),
            auth: AuthConfig::default(),
            response: None,
            is_loading: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tab {
    pub id: usize,
    pub request: RequestState,
    /// (collection_folder_name, request_name)
    pub collection_ref: Option<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceEntry {
    pub id: String,
    pub name: String,
    pub collections: Vec<CollectionItem>,
    pub environments: Vec<Environment>,
    pub history: Vec<RequestState>,
    pub tabs: Vec<Tab>,
    pub active_tab_id: usize,
    pub next_tab_id: usize,
    pub selected_env_index: Option<usize>,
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

pub fn switch_workspace(app_data: &mut AppData, workspace: &mut Workspace, target_id: &str) {
    let current = WorkspaceEntry {
        id: app_data.active_workspace_id.clone(),
        name: app_data.active_workspace_name.clone(),
        collections: app_data.collections.clone(),
        environments: app_data.environments.clone(),
        history: app_data.history.clone(),
        tabs: workspace.tabs.clone(),
        active_tab_id: workspace.active_tab_id,
        next_tab_id: workspace.next_tab_id,
        selected_env_index: workspace.selected_env_index,
    };
    if let Some(pos) = app_data.other_workspaces.iter().position(|w| w.id == current.id) {
        app_data.other_workspaces[pos] = current;
    } else {
        app_data.other_workspaces.push(current);
    }
    if let Some(pos) = app_data.other_workspaces.iter().position(|w| w.id == target_id) {
        let target = app_data.other_workspaces.remove(pos);
        app_data.active_workspace_id = target.id;
        app_data.active_workspace_name = target.name;
        app_data.collections = target.collections;
        app_data.environments = target.environments;
        app_data.history = target.history;
        workspace.tabs = if target.tabs.is_empty() {
            vec![Tab { id: 1, request: RequestState::new(HttpMethod::GET), collection_ref: None }]
        } else {
            target.tabs
        };
        workspace.active_tab_id = target.active_tab_id;
        workspace.next_tab_id = target.next_tab_id;
        workspace.selected_env_index = target.selected_env_index;
        workspace.active_view = AppView::Collections;
    }
}

pub fn create_workspace(app_data: &mut AppData, workspace: &mut Workspace, name: String) {
    let current = WorkspaceEntry {
        id: app_data.active_workspace_id.clone(),
        name: app_data.active_workspace_name.clone(),
        collections: app_data.collections.clone(),
        environments: app_data.environments.clone(),
        history: app_data.history.clone(),
        tabs: workspace.tabs.clone(),
        active_tab_id: workspace.active_tab_id,
        next_tab_id: workspace.next_tab_id,
        selected_env_index: workspace.selected_env_index,
    };
    if let Some(pos) = app_data.other_workspaces.iter().position(|w| w.id == current.id) {
        app_data.other_workspaces[pos] = current;
    } else {
        app_data.other_workspaces.push(current);
    }
    app_data.active_workspace_id = new_workspace_id();
    app_data.active_workspace_name = name;
    app_data.collections = vec![];
    app_data.environments = vec![];
    app_data.history = vec![];
    workspace.tabs = vec![Tab { id: 1, request: RequestState::new(HttpMethod::GET), collection_ref: None }];
    workspace.active_tab_id = 1;
    workspace.next_tab_id = 2;
    workspace.selected_env_index = None;
    workspace.active_view = AppView::Collections;
}
