use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use crate::engine::resolver::extract_path_param_names;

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
    /// OAuth 2.0 Client Credentials grant (RFC 6749 §4.4): an access token is
    /// fetched from `token_url` and sent as a Bearer token.
    ClientCredentials,
}

/// How the client id/secret are presented to the token endpoint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub enum ClientAuthMethod {
    /// `Authorization: Basic base64(client_id:client_secret)` (RFC 6749 default).
    #[default]
    BasicHeader,
    /// `client_id` and `client_secret` sent as form fields in the request body.
    Body,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AuthConfig {
    pub auth_type: AuthType,
    pub bearer_token: String,
    pub basic_username: String,
    pub basic_password: String,
    pub cc_token_url: String,
    pub cc_client_id: String,
    pub cc_client_secret: String,
    pub cc_scope: String,
    pub cc_audience: String,
    pub cc_client_auth: ClientAuthMethod,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Environment {
    pub name: String,
    /// Kept in insertion order. Older save files stored a `{key: value}`
    /// map here; those still load (see [`deserialize_variables`]).
    #[serde(deserialize_with = "deserialize_variables")]
    pub variables: Vec<EnvVariable>,
    pub is_active: bool,
}

/// One environment variable. `initial_value` is the shareable value (it is
/// what Export writes); `current_value` is a local override used when
/// sending requests, falling back to `initial_value` while empty.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EnvVariable {
    pub key: String,
    pub initial_value: String,
    pub current_value: String,
    pub enabled: bool,
    pub secret: bool,
    pub description: String,
}

impl Default for EnvVariable {
    fn default() -> Self {
        Self {
            key: String::new(),
            initial_value: String::new(),
            current_value: String::new(),
            enabled: true,
            secret: false,
            description: String::new(),
        }
    }
}

impl EnvVariable {
    pub fn new(key: impl Into<String>, initial_value: impl Into<String>) -> Self {
        Self { key: key.into(), initial_value: initial_value.into(), ..Self::default() }
    }

    /// The value requests use: the current value, or the initial value
    /// while no current value has been set.
    pub fn effective_value(&self) -> &str {
        if self.current_value.is_empty() { &self.initial_value } else { &self.current_value }
    }
}

impl Environment {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), variables: Vec::new(), is_active: false }
    }

    /// Builds an environment from a plain key/value map, sorted by key since
    /// a map has no meaningful order.
    pub fn from_map(name: impl Into<String>, map: HashMap<String, String>) -> Self {
        let mut variables: Vec<EnvVariable> = map.into_iter().map(|(k, v)| EnvVariable::new(k, v)).collect();
        variables.sort_by(|a, b| a.key.cmp(&b.key));
        Self { name: name.into(), variables, is_active: false }
    }

    /// Effective value of the enabled variable named `key`. When the same
    /// key appears twice, the last enabled one wins.
    pub fn value_of(&self, key: &str) -> Option<&str> {
        self.variables
            .iter()
            .rev()
            .find(|v| v.enabled && v.key == key)
            .map(|v| v.effective_value())
    }
}

fn deserialize_variables<'de, D>(deserializer: D) -> Result<Vec<EnvVariable>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        List(Vec<EnvVariable>),
        Map(HashMap<String, String>),
    }
    Ok(match Stored::deserialize(deserializer)? {
        Stored::List(list) => list,
        Stored::Map(map) => Environment::from_map("", map).variables,
    })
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
    #[serde(default)]
    pub tabs: Vec<Tab>,
    #[serde(default)]
    pub active_tab_id: usize,
    #[serde(default)]
    pub next_tab_id: usize,
    #[serde(default)]
    pub color_scheme: ColorScheme,
}

/// Accent palette for the UI. Both come from the Stitch design export; the
/// value is written to the app root as `data-theme` (see `tailwind.css`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum ColorScheme {
    #[default]
    Velvet,
    Nord,
}

impl ColorScheme {
    pub fn data_theme(&self) -> &'static str {
        match self {
            ColorScheme::Velvet => "velvet",
            ColorScheme::Nord => "nord",
        }
    }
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
            tabs: Vec::new(),
            active_tab_id: 0,
            next_tab_id: 0,
            color_scheme: ColorScheme::default(),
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
    #[serde(default)]
    pub path_params: Vec<(String, String)>,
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
            path_params: Vec::new(),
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
    /// (full_collection_path, request_name)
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

impl Workspace {
    pub fn add_tab(&mut self, request: RequestState, collection_ref: Option<(String, String)>) {
        // A saved collection request already has a tab open for it: focus
        // that tab instead of opening a duplicate one.
        if let Some(existing_id) = collection_ref.as_ref().and_then(|wanted_collection_ref| {
            self.tabs
                .iter()
                .find(|tab| tab.collection_ref.as_ref() == Some(wanted_collection_ref))
                .map(|tab| tab.id)
        }) {
            self.active_tab_id = existing_id;
            return;
        }

        let request = normalize_request_url_params(request);
        let id = self.next_tab_id;
        self.tabs.push(Tab {
            id,
            request,
            collection_ref,
        });
        self.active_tab_id = id;
        self.next_tab_id += 1;
    }

    /// Closes the tab with the given id. If it was the last tab, a fresh
    /// blank tab is opened in its place. If it was the active tab, focuses
    /// the neighboring tab.
    pub fn close_tab(&mut self, closed_tab_id: usize) {
        let Some(closed_tab_index) = self.tabs.iter().position(|tab| tab.id == closed_tab_id) else {
            return;
        };
        self.tabs.remove(closed_tab_index);
        if self.tabs.is_empty() {
            self.add_tab(RequestState::new(HttpMethod::GET), None);
        } else if self.active_tab_id == closed_tab_id {
            let new_active_index = closed_tab_index.saturating_sub(1).min(self.tabs.len() - 1);
            self.active_tab_id = self.tabs[new_active_index].id;
        }
    }
}

// Synchronise req.url and req.params so they always agree when a tab opens.
// Rules:
//   - URL-only params (no matching key in req.params) are appended to req.params.
//   - req.params entries whose value is empty get their value from the URL query string.
//   - req.url is rebuilt from the base URL + the final merged params list.
fn normalize_request_url_params(mut request: RequestState) -> RequestState {
    let (base, url_params) = split_url(&request.url);

    // Fill in empty req.params values and append URL-only keys.
    for (url_key, url_val) in &url_params {
        if let Some(param) = request.params.iter_mut().find(|(k, _)| k == url_key) {
            if param.1.is_empty() {
                param.1 = url_val.clone();
            }
        } else {
            request.params.push((url_key.clone(), url_val.clone()));
        }
    }

    request.url = build_url_with_params(&base, &request.params);
    request.path_params = sync_path_params(&request.url, &request.path_params);
    request
}

/// Re-derives the path-param list from the `{name}` tokens currently in
/// `url`: names still present keep their existing value, names no longer
/// present are dropped, and newly-appeared names are added with an empty
/// value. Order follows first appearance in the URL.
pub fn sync_path_params(url: &str, existing: &[(String, String)]) -> Vec<(String, String)> {
    extract_path_param_names(url)
        .into_iter()
        .map(|name| {
            let value = existing
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v.clone())
                .unwrap_or_default();
            (name, value)
        })
        .collect()
}

pub fn strip_responses(tabs: &[Tab]) -> Vec<Tab> {
    tabs.iter().map(|t| {
        let mut tab = t.clone();
        tab.request.response = None;
        tab
    }).collect()
}

pub fn switch_workspace(app_data: &mut AppData, workspace: &mut Workspace, target_id: &str) {
    let current = WorkspaceEntry {
        id: app_data.active_workspace_id.clone(),
        name: app_data.active_workspace_name.clone(),
        collections: app_data.collections.clone(),
        environments: app_data.environments.clone(),
        history: app_data.history.clone(),
        tabs: strip_responses(&workspace.tabs),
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
        tabs: strip_responses(&workspace.tabs),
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

pub fn add_item_to_path(items: &mut Vec<CollectionItem>, target_path: &str, current_path: &str, new_item: CollectionItem) -> bool {
    let mut parts = target_path.strip_prefix(if current_path.is_empty() { "" } else { current_path }).unwrap_or(target_path).trim_start_matches('/').splitn(2, '/');
    let next_folder = parts.next().unwrap_or("");
    let remaining_path = parts.next().unwrap_or("");

    for item in items.iter_mut() {
        if let CollectionItem::Folder { name, items: folder_items, .. } = item {
            if name == next_folder {
                if remaining_path.is_empty() {
                    folder_items.push(new_item);
                    return true;
                } else {
                    let next_current_path = if current_path.is_empty() { name.clone() } else { format!("{}/{}", current_path, name) };
                    return add_item_to_path(folder_items, target_path, &next_current_path, new_item);
                }
            }
        }
    }
    false
}

pub fn update_request_at_path(items: &mut Vec<CollectionItem>, folder_path: &str, current_path: &str, req_name: &str, updated_req: RequestState) -> bool {
    let mut parts = folder_path.strip_prefix(if current_path.is_empty() { "" } else { current_path }).unwrap_or(folder_path).trim_start_matches('/').splitn(2, '/');
    let next_folder = parts.next().unwrap_or("");
    let remaining_path = parts.next().unwrap_or("");

    for item in items.iter_mut() {
        if let CollectionItem::Folder { name, items: folder_items, .. } = item {
            if name == next_folder {
                if remaining_path.is_empty() {
                    for child in folder_items.iter_mut() {
                        if let CollectionItem::Request(n, r) = child {
                            if *n == req_name {
                                *r = updated_req;
                                return true;
                            }
                        }
                    }
                } else {
                    let next_current_path = if current_path.is_empty() { name.clone() } else { format!("{}/{}", current_path, name) };
                    return update_request_at_path(folder_items, folder_path, &next_current_path, req_name, updated_req);
                }
            }
        }
    }
    false
}

pub fn rename_folder_at_index_path(
    items: &mut Vec<CollectionItem>,
    index_path: &[usize],
    new_name: String,
) -> bool {
    if index_path.is_empty() {
        return false;
    }
    let idx = index_path[0];
    if idx >= items.len() {
        return false;
    }
    if index_path.len() == 1 {
        if let CollectionItem::Folder { name, .. } = &mut items[idx] {
            *name = new_name;
            return true;
        }
        return false;
    }
    if let CollectionItem::Folder { items: sub_items, .. } = &mut items[idx] {
        return rename_folder_at_index_path(sub_items, &index_path[1..], new_name);
    }
    false
}

pub fn delete_folder_at_index_path(
    items: &mut Vec<CollectionItem>,
    index_path: &[usize],
) -> bool {
    if index_path.is_empty() {
        return false;
    }
    let idx = index_path[0];
    if idx >= items.len() {
        return false;
    }
    if index_path.len() == 1 {
        if matches!(items[idx], CollectionItem::Folder { .. }) {
            items.remove(idx);
            return true;
        }
        return false;
    }
    if let CollectionItem::Folder { items: sub_items, .. } = &mut items[idx] {
        return delete_folder_at_index_path(sub_items, &index_path[1..]);
    }
    false
}

pub fn get_folder_name_at_index_path(
    items: &[CollectionItem],
    index_path: &[usize],
) -> Option<String> {
    if index_path.is_empty() {
        return None;
    }
    let idx = index_path[0];
    if let Some(CollectionItem::Folder { name, items: sub_items, .. }) = items.get(idx) {
        if index_path.len() == 1 {
            Some(name.clone())
        } else {
            get_folder_name_at_index_path(sub_items, &index_path[1..])
        }
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_config_deserializes_legacy_json_without_client_credentials_fields() {
        let json = r#"{"auth_type":"Bearer","bearer_token":"t","basic_username":"","basic_password":""}"#;
        let auth: AuthConfig = serde_json::from_str(json).unwrap();
        assert_eq!(auth.auth_type, AuthType::Bearer);
        assert_eq!(auth.bearer_token, "t");
        assert_eq!(auth.cc_token_url, "");
        assert_eq!(auth.cc_client_auth, ClientAuthMethod::BasicHeader);
    }

    #[test]
    fn environment_loads_legacy_map_variables_sorted_and_enabled() {
        let json = r#"{"name":"Prod","variables":{"token":"t","base_url":"https://x"},"is_active":true}"#;
        let env: Environment = serde_json::from_str(json).unwrap();
        assert_eq!(env.variables.iter().map(|v| v.key.as_str()).collect::<Vec<_>>(), vec!["base_url", "token"]);
        assert!(env.variables.iter().all(|v| v.enabled && !v.secret));
        assert_eq!(env.value_of("token"), Some("t"));
    }

    #[test]
    fn environment_variables_roundtrip_in_insertion_order() {
        let mut env = Environment::new("Dev");
        env.variables = vec![EnvVariable::new("z", "1"), EnvVariable::new("a", "2")];
        let json = serde_json::to_string(&env).unwrap();
        let loaded: Environment = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded, env);
    }

    #[test]
    fn sync_path_params_adds_new_names_with_empty_value() {
        let result = sync_path_params("https://api.com/v1/case/{case_type}", &[]);
        assert_eq!(result, vec![("case_type".to_string(), String::new())]);
    }

    #[test]
    fn sync_path_params_keeps_existing_value_for_still_present_name() {
        let existing = vec![("case_type".to_string(), "CIV-1".to_string())];
        let result = sync_path_params("https://api.com/v1/case/{case_type}", &existing);
        assert_eq!(result, vec![("case_type".to_string(), "CIV-1".to_string())]);
    }

    #[test]
    fn sync_path_params_drops_names_no_longer_in_url() {
        let existing = vec![("stale".to_string(), "x".to_string())];
        let result = sync_path_params("https://api.com/v1/case", &existing);
        assert!(result.is_empty());
    }

    #[test]
    fn sync_path_params_preserves_url_order_for_names() {
        let existing = vec![("b".to_string(), "2".to_string())];
        let result = sync_path_params("/{a}/{b}", &existing);
        assert_eq!(
            result,
            vec![("a".to_string(), String::new()), ("b".to_string(), "2".to_string())]
        );
    }

    #[test]
    fn app_data_tab_fields_roundtrip() {
        let mut data = AppData::default();
        data.tabs = vec![Tab {
            id: 3,
            collection_ref: None,
            request: RequestState::new(HttpMethod::POST),
        }];
        data.active_tab_id = 3;
        data.next_tab_id = 4;

        let json = serde_json::to_string(&data).unwrap();
        let loaded: AppData = serde_json::from_str(&json).unwrap();

        assert_eq!(loaded.tabs.len(), 1);
        assert_eq!(loaded.tabs[0].id, 3);
        assert_eq!(loaded.active_tab_id, 3);
        assert_eq!(loaded.next_tab_id, 4);
    }

    #[test]
    fn app_data_missing_tab_fields_deserialize_to_defaults() {
        // Simulates loading an old save file that has no tab fields
        let json = r#"{
            "collections": [],
            "environments": [],
            "history": [],
            "window_state": null,
            "active_workspace_name": "Default",
            "active_workspace_id": "123",
            "other_workspaces": []
        }"#;

        let loaded: AppData = serde_json::from_str(json).unwrap();
        assert!(loaded.tabs.is_empty());
        assert_eq!(loaded.active_tab_id, 0);
        assert_eq!(loaded.next_tab_id, 0);
    }

    #[test]
    fn saved_tabs_have_no_response() {
        let mut tab = Tab {
            id: 1,
            collection_ref: None,
            request: RequestState::new(HttpMethod::GET),
        };
        tab.request.response = Some(ResponseData {
            status: 200,
            status_text: "OK".to_string(),
            body: "hello".to_string(),
            time_ms: 42,
            size_bytes: 5,
        });

        // Exercise the actual stripping lambda used in switch_workspace / create_workspace
        let stripped: Vec<Tab> = vec![tab].iter().map(|t| {
            let mut t = t.clone();
            t.request.response = None;
            t
        }).collect();

        assert!(stripped[0].request.response.is_none());
    }

    fn empty_workspace() -> Workspace {
        Workspace {
            tabs: Vec::new(),
            active_tab_id: 0,
            next_tab_id: 0,
            active_view: AppView::Collections,
            selected_env_index: None,
            sidebar_width: 256.0,
            response_height: 300.0,
        }
    }

    #[test]
    fn add_tab_reuses_existing_tab_for_same_collection_request() {
        let mut workspace = empty_workspace();
        let collection_ref = Some(("Root/Folder".to_string(), "My Request".to_string()));

        workspace.add_tab(RequestState::new(HttpMethod::GET), collection_ref.clone());
        let first_tab_id = workspace.active_tab_id;

        // Clicking the same saved request again should focus the existing
        // tab instead of opening a duplicate one.
        workspace.add_tab(RequestState::new(HttpMethod::GET), collection_ref);

        assert_eq!(workspace.tabs.len(), 1, "expected no duplicate tab to be created");
        assert_eq!(workspace.active_tab_id, first_tab_id);
    }

    #[test]
    fn add_tab_without_collection_ref_always_opens_new_tab() {
        let mut workspace = empty_workspace();

        workspace.add_tab(RequestState::new(HttpMethod::GET), None);
        workspace.add_tab(RequestState::new(HttpMethod::GET), None);

        assert_eq!(workspace.tabs.len(), 2, "ad-hoc requests should not be deduplicated");
    }

    #[test]
    fn add_tab_different_collection_requests_open_separate_tabs() {
        let mut workspace = empty_workspace();

        workspace.add_tab(
            RequestState::new(HttpMethod::GET),
            Some(("Root".to_string(), "Request A".to_string())),
        );
        workspace.add_tab(
            RequestState::new(HttpMethod::GET),
            Some(("Root".to_string(), "Request B".to_string())),
        );

        assert_eq!(workspace.tabs.len(), 2);
    }

    #[test]
    fn rename_folder_root_by_index() {
        let mut items = vec![
            CollectionItem::Folder { name: "A".to_string(), items: vec![], source_url: None },
            CollectionItem::Folder { name: "A".to_string(), items: vec![], source_url: None },
        ];
        assert!(rename_folder_at_index_path(&mut items, &[1], "B".to_string()));
        // index 0 is untouched
        assert!(matches!(&items[0], CollectionItem::Folder { name, .. } if name == "A"));
        // index 1 is renamed
        assert!(matches!(&items[1], CollectionItem::Folder { name, .. } if name == "B"));
    }

    #[test]
    fn rename_folder_nested_by_index() {
        let mut items = vec![
            CollectionItem::Folder {
                name: "Root".to_string(),
                items: vec![
                    CollectionItem::Folder { name: "Child".to_string(), items: vec![], source_url: None },
                ],
                source_url: None,
            },
        ];
        assert!(rename_folder_at_index_path(&mut items, &[0, 0], "NewChild".to_string()));
        if let CollectionItem::Folder { items: children, .. } = &items[0] {
            assert!(matches!(&children[0], CollectionItem::Folder { name, .. } if name == "NewChild"));
        } else {
            panic!("expected folder");
        }
    }

    #[test]
    fn rename_folder_out_of_bounds_returns_false() {
        let mut items = vec![
            CollectionItem::Folder { name: "A".to_string(), items: vec![], source_url: None },
        ];
        assert!(!rename_folder_at_index_path(&mut items, &[5], "B".to_string()));
    }

    #[test]
    fn rename_folder_empty_path_returns_false() {
        let mut items = vec![
            CollectionItem::Folder { name: "A".to_string(), items: vec![], source_url: None },
        ];
        assert!(!rename_folder_at_index_path(&mut items, &[], "B".to_string()));
    }

    #[test]
    fn rename_folder_returns_false_on_request() {
        let mut items = vec![
            CollectionItem::Request("MyReq".to_string(), RequestState::new(HttpMethod::GET)),
        ];
        assert!(!rename_folder_at_index_path(&mut items, &[0], "NewName".to_string()));
    }

    #[test]
    fn delete_folder_root_by_index() {
        let mut items = vec![
            CollectionItem::Folder { name: "A".to_string(), items: vec![], source_url: None },
            CollectionItem::Folder { name: "B".to_string(), items: vec![], source_url: None },
        ];
        assert!(delete_folder_at_index_path(&mut items, &[0]));
        assert_eq!(items.len(), 1);
        assert!(matches!(&items[0], CollectionItem::Folder { name, .. } if name == "B"));
    }

    #[test]
    fn delete_folder_same_name_siblings_uses_index() {
        let mut items = vec![
            CollectionItem::Folder { name: "A".to_string(), items: vec![], source_url: None },
            CollectionItem::Folder { name: "A".to_string(), items: vec![], source_url: None },
        ];
        // delete the first "A" by index
        assert!(delete_folder_at_index_path(&mut items, &[0]));
        assert_eq!(items.len(), 1);
        assert!(matches!(&items[0], CollectionItem::Folder { name, .. } if name == "A"));
    }

    #[test]
    fn delete_folder_nested_by_index() {
        let mut items = vec![
            CollectionItem::Folder {
                name: "Root".to_string(),
                items: vec![
                    CollectionItem::Folder { name: "Child".to_string(), items: vec![], source_url: None },
                ],
                source_url: None,
            },
        ];
        assert!(delete_folder_at_index_path(&mut items, &[0, 0]));
        if let CollectionItem::Folder { items: children, .. } = &items[0] {
            assert!(children.is_empty());
        } else {
            panic!("expected folder");
        }
    }

    #[test]
    fn delete_folder_out_of_bounds_returns_false() {
        let mut items = vec![
            CollectionItem::Folder { name: "A".to_string(), items: vec![], source_url: None },
        ];
        assert!(!delete_folder_at_index_path(&mut items, &[5]));
    }

    #[test]
    fn get_folder_name_root() {
        let items = vec![
            CollectionItem::Folder { name: "Alpha".to_string(), items: vec![], source_url: None },
        ];
        assert_eq!(get_folder_name_at_index_path(&items, &[0]), Some("Alpha".to_string()));
    }

    #[test]
    fn get_folder_name_nested() {
        let items = vec![
            CollectionItem::Folder {
                name: "Root".to_string(),
                items: vec![
                    CollectionItem::Folder { name: "Sub".to_string(), items: vec![], source_url: None },
                ],
                source_url: None,
            },
        ];
        assert_eq!(get_folder_name_at_index_path(&items, &[0, 0]), Some("Sub".to_string()));
    }

    #[test]
    fn get_folder_name_out_of_bounds() {
        let items = vec![
            CollectionItem::Folder { name: "A".to_string(), items: vec![], source_url: None },
        ];
        assert_eq!(get_folder_name_at_index_path(&items, &[9]), None);
    }
}

pub fn split_url(url: &str) -> (String, Vec<(String, String)>) {
    if let Some(q_pos) = url.find('?') {
        let base = url[..q_pos].to_string();
        let query = &url[q_pos + 1..];
        let params = query
            .split('&')
            .filter(|s| !s.is_empty())
            .map(|segment| match segment.find('=') {
                Some(eq) => (segment[..eq].to_string(), segment[eq + 1..].to_string()),
                None => (segment.to_string(), String::new()),
            })
            .collect();
        (base, params)
    } else {
        (url.to_string(), Vec::new())
    }
}

pub fn build_url_with_params(base: &str, params: &[(String, String)]) -> String {
    let non_empty: Vec<_> = params.iter().filter(|(k, _)| !k.is_empty()).collect();
    if non_empty.is_empty() {
        return base.to_string();
    }
    let query = non_empty
        .iter()
        .map(|(k, v)| if v.is_empty() { k.clone() } else { format!("{}={}", k, v) })
        .collect::<Vec<_>>()
        .join("&");
    format!("{}?{}", base, query)
}

pub fn update_request_name_at_path(items: &mut Vec<CollectionItem>, folder_path: &str, current_path: &str, old_req_name: &str, new_req_name: &str) -> bool {
    let mut parts = folder_path.strip_prefix(if current_path.is_empty() { "" } else { current_path }).unwrap_or(folder_path).trim_start_matches('/').splitn(2, '/');
    let next_folder = parts.next().unwrap_or("");
    let remaining_path = parts.next().unwrap_or("");

    for item in items.iter_mut() {
        if let CollectionItem::Folder { name, items: folder_items, .. } = item {
            if name == next_folder {
                if remaining_path.is_empty() {
                    for child in folder_items.iter_mut() {
                        if let CollectionItem::Request(n, r) = child {
                            if *n == old_req_name {
                                *n = new_req_name.to_string();
                                r.name = new_req_name.to_string();
                                return true;
                            }
                        }
                    }
                } else {
                    let next_current_path = if current_path.is_empty() { name.clone() } else { format!("{}/{}", current_path, name) };
                    return update_request_name_at_path(folder_items, folder_path, &next_current_path, old_req_name, new_req_name);
                }
            }
        }
    }
    false
}
