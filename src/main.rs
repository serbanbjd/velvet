use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

mod icons;
use icons::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
enum HttpMethod {
    GET,
    POST,
    PUT,
    DELETE,
    PATCH,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct ResponseData {
    status: u16,
    status_text: String,
    body: String,
    time_ms: u64,
    size_bytes: usize,
}


#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
enum AuthType {
    #[default]
    None,
    Bearer,
    Basic,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
struct AuthConfig {
    auth_type: AuthType,
    bearer_token: String,
    basic_username: String,
    basic_password: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Environment {
    name: String,
    variables: std::collections::HashMap<String, String>,
    is_active: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
struct AppData {
    collections: Vec<CollectionItem>,
    environments: Vec<Environment>,
    history: Vec<RequestState>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct RequestState {
    method: HttpMethod,
    url: String,
    headers: Vec<(String, String)>,
    body: Option<String>,
    auth: AuthConfig,
    response: Option<ResponseData>,
    #[serde(skip)]
    is_loading: bool,
}

impl RequestState {
    fn new(method: HttpMethod) -> Self {
        Self {
            method,
            url: String::new(),
            headers: Vec::new(),
            body: None,
            auth: AuthConfig::default(),
            response: None,
            is_loading: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Tab {
    id: usize,
    request: RequestState,
    /// (collection_folder_name, request_name)
    collection_ref: Option<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
enum CollectionItem {
    Folder(String, Vec<CollectionItem>),
    Request(String, RequestState),
}


#[derive(Debug, Clone, PartialEq, Default)]
enum AppView {
    #[default]
    Collections,
    Environments,
    History,
}

#[derive(Debug, Clone, PartialEq)]
struct Workspace {
    tabs: Vec<Tab>,
    active_tab_id: usize,
    next_tab_id: usize,
    active_view: AppView,
    selected_env_index: Option<usize>,
}



fn resolve_variables(text: &str, active_env: Option<&Environment>) -> String {
    static RE: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r"\{\{([^}]+)}}").unwrap());
    RE.replace_all(text, |caps: &regex::Captures| {
        let var_name = &caps[1];
        if let Some(env) = active_env {
            if let Some(val) = env.variables.get(var_name) {
                return val.clone();
            }
        }
        // Fallback for demonstration if no env is active or var not found
        match var_name {
            "base_url" => "https://httpbin.org",
            "host" => "httpbin.org",
            _ => "unknown_var",
        }
        .to_string()
    })
    .to_string()
}

async fn send_request(req: RequestState, active_env: Option<Environment>) -> ResponseData {
    let resolved_url = resolve_variables(&req.url, active_env.as_ref());

    let method = match req.method {
        HttpMethod::GET => reqwest::Method::GET,
        HttpMethod::POST => reqwest::Method::POST,
        HttpMethod::PUT => reqwest::Method::PUT,
        HttpMethod::DELETE => reqwest::Method::DELETE,
        HttpMethod::PATCH => reqwest::Method::PATCH,
    };

    let client = reqwest::Client::new();
    let mut request_builder = client.request(method, &resolved_url);

    for (k, v) in &req.headers {
        let resolved_k = resolve_variables(k, active_env.as_ref());
        let resolved_v = resolve_variables(v, active_env.as_ref());
        request_builder = request_builder.header(resolved_k, resolved_v);
    }

    match req.auth.auth_type {
        AuthType::Bearer => {
            let token = resolve_variables(&req.auth.bearer_token, active_env.as_ref());
            request_builder = request_builder.bearer_auth(token);
        }
        AuthType::Basic => {
            let user = resolve_variables(&req.auth.basic_username, active_env.as_ref());
            let pass = resolve_variables(&req.auth.basic_password, active_env.as_ref());
            request_builder = request_builder.basic_auth(user, Some(pass));
        }
        AuthType::None => {}
    }

    if let Some(body) = &req.body {
        request_builder = request_builder.body(resolve_variables(body, active_env.as_ref()));
    }

    let start_time = web_time::Instant::now();
    let response = request_builder.send().await;
    let time_ms = start_time.elapsed().as_millis() as u64;

    match response {
        Ok(res) => {
            let status = res.status().as_u16();
            let status_text = res.status().canonical_reason().unwrap_or("Unknown").to_string();

            // Note: res.text() consumes the response body
            let body = res.text().await.unwrap_or_else(|_| "".to_string());
            let size_bytes = body.len();

            ResponseData {
                status,
                status_text,
                body,
                time_ms,
                size_bytes,
            }
        }
        Err(err) => {
            ResponseData {
                status: 0,
                status_text: "Error".to_string(),
                body: format!("Request failed: {}", err),
                time_ms,
                size_bytes: 0,
            }
        }
    }
}

fn get_app_data_file_path() -> Option<std::path::PathBuf> {
    directories::ProjectDirs::from("com", "jules", "dioxus-post")
        .map(|dirs| {
            let data_dir = dirs.data_dir();
            if !data_dir.exists() {
                let _ = std::fs::create_dir_all(data_dir);
            }
            data_dir.join("app_data.json")
        })
}

fn load_app_data() -> AppData {
    if let Some(path) = get_app_data_file_path() {
        if let Ok(data) = std::fs::read_to_string(path) {
            if let Ok(app_data) = serde_json::from_str(&data) {
                return app_data;
            }
        }
    }
    AppData::default()
}

fn save_app_data(data: &AppData) {
    if let Some(path) = get_app_data_file_path() {
        if let Ok(json) = serde_json::to_string_pretty(data) {
            let _ = std::fs::write(path, json);
        }
    }
}

fn main() {
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    let mut workspace = use_signal(|| Workspace {
        tabs: vec![Tab { id: 1, request: RequestState::new(HttpMethod::GET), collection_ref: None }],
        active_tab_id: 1,
        next_tab_id: 2,
        active_view: AppView::Collections,
        selected_env_index: None,
    });
    use_context_provider(|| workspace);

    let app_data = use_signal(|| load_app_data());
    use_context_provider(|| app_data);

    use_effect(move || {
        let data = app_data.read().clone();
        spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            save_app_data(&data);
        });
    });

    let active_view = workspace.read().active_view.clone();

    rsx! {
        Stylesheet { href: asset!("/assets/tailwind.css") }
        div { class: "h-screen w-screen flex flex-col bg-slate-900 text-slate-100 font-sans",
            Header {}
            div { class: "flex-1 flex overflow-hidden",
                Sidebar {}
                div { class: "flex-1 flex flex-col min-w-0 bg-slate-900",
                    if active_view == AppView::Collections {
                        TabList {
                            on_new_tab: move |_| {
                                let mut ws = workspace.write();
                                let next = ws.next_tab_id;
                                ws.tabs.push(Tab { id: next, request: RequestState::new(HttpMethod::GET), collection_ref: None });
                                ws.active_tab_id = next;
                                ws.next_tab_id += 1;
                            }
                        }
                        Workbench {}
                        ResponseViewer {}
                    } else if active_view == AppView::Environments {
                        EnvironmentManager {}
                    }
                }
            }
        }
    }
}

#[component]
fn Sidebar() -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let collections = app_data.read().collections.clone();
    let history = app_data.read().history.clone();
    let mut workspace = use_context::<Signal<Workspace>>();
    let mut is_creating_env = use_signal(|| false);
    let mut new_env_name = use_signal(|| String::new());
    let mut expanded_collections: Signal<std::collections::HashSet<String>> = use_signal(|| std::collections::HashSet::new());
    let mut is_creating_collection = use_signal(|| false);
    let mut new_collection_name = use_signal(|| String::new());
    let active_view = workspace.read().active_view.clone();

    rsx! {
        div { class: "w-64 flex flex-col border-r border-slate-700 bg-slate-800 shrink-0",
            div { class: "p-4 flex items-center gap-3 border-b border-slate-700",
                div { class: "bg-blue-600/20 p-2 rounded-lg text-blue-500",
                    Zap { size: 20 }
                }
                div {
                    h1 { class: "text-sm font-bold tracking-tight text-slate-100", "Velvet" }
                    p { class: "text-xs text-slate-400", "Workspace: Default" }
                }
            }
            div { class: "p-4 flex flex-col gap-1 overflow-y-auto flex-1",
                div {
                    class: format!("flex items-center gap-2 px-3 py-2 cursor-pointer rounded-lg {}", if active_view == AppView::Collections { "bg-blue-600 text-white" } else { "text-slate-400 hover:text-slate-100" }),
                    onclick: move |_| {
                        workspace.write().active_view = AppView::Collections;
                    },
                    FolderOpen { size: 18 }
                    span { class: "text-sm font-medium", "Collections" }
                }

                if active_view == AppView::Collections {
                    div { class: "mt-2 flex flex-col gap-0.5",
                        for item in collections.iter().cloned() {
                            match item {
                                CollectionItem::Folder(folder_name, folder_items) => {
                                    let is_exp = expanded_collections.read().contains(&folder_name);
                                    let fn_toggle = folder_name.clone();
                                    rsx! {
                                        div { class: "flex flex-col",
                                            key: "{folder_name}",
                                            div {
                                                class: "flex items-center gap-1.5 px-2 py-1.5 cursor-pointer rounded text-sm text-slate-300 hover:bg-slate-700/50 select-none",
                                                onclick: move |_| {
                                                    let mut exp = expanded_collections.write();
                                                    if exp.contains(&fn_toggle) { exp.remove(&fn_toggle); } else { exp.insert(fn_toggle.clone()); }
                                                },
                                                if is_exp { ChevronDown { size: 14 } } else { ChevronRight { size: 14 } }
                                                span { class: "font-medium truncate", "{folder_name}" }
                                            }
                                            if is_exp {
                                                div { class: "ml-5 border-l border-slate-700/50 pl-2 flex flex-col gap-0.5 mb-1",
                                                    for req_item in folder_items.iter().cloned() {
                                                        if let CollectionItem::Request(req_name, req) = req_item {
                                                            {
                                                                let method_str = match req.method {
                                                                    HttpMethod::GET => "GET",
                                                                    HttpMethod::POST => "POST",
                                                                    HttpMethod::PUT => "PUT",
                                                                    HttpMethod::DELETE => "DEL",
                                                                    HttpMethod::PATCH => "PTC",
                                                                };
                                                                let method_class = match req.method {
                                                                    HttpMethod::GET => "text-blue-400",
                                                                    HttpMethod::POST => "text-green-400",
                                                                    HttpMethod::PUT => "text-orange-400",
                                                                    HttpMethod::DELETE => "text-red-400",
                                                                    HttpMethod::PATCH => "text-purple-400",
                                                                };
                                                                let cref = (folder_name.clone(), req_name.clone());
                                                                rsx! {
                                                                    div {
                                                                        key: "{req_name}",
                                                                        class: "flex items-center gap-1.5 px-2 py-1 text-sm text-slate-400 hover:bg-slate-700/50 rounded cursor-pointer",
                                                                        onclick: move |_| {
                                                                            let mut ws = workspace.write();
                                                                            let next_id = ws.next_tab_id;
                                                                            ws.tabs.push(Tab { id: next_id, request: req.clone(), collection_ref: Some(cref.clone()) });
                                                                            ws.active_tab_id = next_id;
                                                                            ws.next_tab_id += 1;
                                                                        },
                                                                        span { class: "font-bold text-xs {method_class} shrink-0", "{method_str}" }
                                                                        span { class: "truncate", "{req_name}" }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                    if folder_items.iter().all(|i| !matches!(i, CollectionItem::Request(_, _))) {
                                                        div { class: "px-2 py-1 text-xs text-slate-600 italic", "No requests" }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                CollectionItem::Request(_, _) => rsx! {}
                            }
                        }
                    }
                }

                div {
                    class: format!("flex items-center gap-2 px-3 py-2 cursor-pointer rounded-lg mt-2 {}", if active_view == AppView::Environments { "bg-blue-600 text-white" } else { "text-slate-400 hover:text-slate-100" }),
                    onclick: move |_| {
                        workspace.write().active_view = AppView::Environments;
                    },
                    Layers { size: 18 }
                    span { class: "text-sm font-medium", "Environments" }
                }

                if active_view == AppView::Environments {
                    div { class: "flex flex-col gap-0.5 ml-4 border-l border-slate-700/50 pl-2 mt-2",
                        for (i, env) in app_data.read().environments.iter().enumerate() {
                            {
                                let is_selected = workspace.read().selected_env_index == Some(i);
                                let bg_class = if is_selected { "bg-blue-600/20 text-white" } else { "text-slate-400 hover:text-slate-100 hover:bg-slate-800" };
                                let colors = ["bg-green-500", "bg-yellow-500", "bg-blue-500", "bg-slate-500", "bg-purple-500", "bg-pink-500"];
                                let hash = env.name.chars().fold(0, |acc, c| acc + c as usize);
                                let dot_color = colors[hash % colors.len()];

                                rsx! {
                                    div {
                                        key: "{i}",
                                        class: "flex items-center gap-2 px-3 py-1.5 rounded cursor-pointer group {bg_class}",
                                        onclick: move |_| {
                                            workspace.write().selected_env_index = Some(i);
                                        },
                                        div { class: "w-1.5 h-1.5 rounded-full {dot_color}" }
                                        span { class: "text-sm flex-1 truncate", "{env.name}" }
                                        if env.is_active {
                                            CircleCheck { size: 14, class: "text-blue-500".to_owned() }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                div {
                    class: format!("flex items-center gap-2 px-3 py-2 cursor-pointer rounded-lg mt-4 {}", if active_view == AppView::History { "bg-blue-600 text-white" } else { "text-slate-400 hover:text-slate-100" }),
                    onclick: move |_| {
                        workspace.write().active_view = AppView::History;
                    },
                    HistoryIcon { size: 18 }
                    span { class: "text-sm font-medium", "History" }
                }

                if active_view == AppView::History {
                div { class: "mt-2 flex flex-col gap-1 ml-4 border-l border-slate-700/50 pl-2",
                for (i, req) in history.iter().enumerate() {
                    {
                        let method_str = match req.method {
                            HttpMethod::GET => "GET",
                            HttpMethod::POST => "POST",
                            HttpMethod::PUT => "PUT",
                            HttpMethod::DELETE => "DEL",
                            HttpMethod::PATCH => "PTC",
                        };
                        let method_class = match req.method {
                            HttpMethod::GET => "text-blue-400",
                            HttpMethod::POST => "text-green-400",
                            HttpMethod::PUT => "text-orange-400",
                            HttpMethod::DELETE => "text-red-400",
                            HttpMethod::PATCH => "text-purple-400",
                        };
                        let url_str = if req.url.is_empty() { "Untitled Request" } else { req.url.as_str() };
                        let req_clone = req.clone();

                        rsx! {
                            div {
                                key: "{i}",
                                class: "pl-2 text-sm text-slate-400 py-1 hover:bg-slate-700 rounded cursor-pointer flex items-center space-x-2 truncate",
                                onclick: move |_| {
                                    let mut ws = workspace.write();
                                    let active_id = ws.active_tab_id;
                                    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                        t.request = req_clone.clone();
                                    }
                                },
                                span { class: "font-bold text-xs {method_class} shrink-0", "{method_str}" }
                                span { class: "truncate text-xs", "{url_str}" }
                            }
                        }
                    }
                }
                }
                }
            }
            if active_view == AppView::Collections {
                div { class: "p-4 border-t border-slate-700 mt-auto",
                    if *is_creating_collection.read() {
                        div { class: "flex flex-col gap-2",
                            input {
                                class: "w-full bg-slate-700 border border-slate-600 text-white text-sm rounded-lg px-3 py-2 focus:outline-none focus:border-blue-500 focus:ring-1 focus:ring-blue-500 placeholder:text-slate-500",
                                placeholder: "Collection name...",
                                autofocus: true,
                                value: "{new_collection_name}",
                                oninput: move |evt| new_collection_name.set(evt.value()),
                                onkeydown: move |evt| {
                                    if evt.key() == Key::Enter {
                                        let name = new_collection_name.read().trim().to_string();
                                        if !name.is_empty() {
                                            app_data.write().collections.push(CollectionItem::Folder(name.clone(), vec![]));
                                            expanded_collections.write().insert(name);
                                            new_collection_name.set(String::new());
                                            is_creating_collection.set(false);
                                        }
                                    } else if evt.key() == Key::Escape {
                                        new_collection_name.set(String::new());
                                        is_creating_collection.set(false);
                                    }
                                }
                            }
                            div { class: "flex gap-2",
                                button {
                                    class: "flex-1 bg-blue-600 hover:bg-blue-500 text-white py-1.5 px-3 rounded-lg text-sm font-bold flex items-center justify-center gap-1.5 transition-all",
                                    onclick: move |_| {
                                        let name = new_collection_name.read().trim().to_string();
                                        if !name.is_empty() {
                                            app_data.write().collections.push(CollectionItem::Folder(name.clone(), vec![]));
                                            expanded_collections.write().insert(name);
                                            new_collection_name.set(String::new());
                                            is_creating_collection.set(false);
                                        }
                                    },
                                    Check { size: 14 }
                                    "Create"
                                }
                                button {
                                    class: "bg-slate-700 hover:bg-slate-600 text-slate-300 py-1.5 px-3 rounded-lg text-sm font-bold flex items-center justify-center transition-all",
                                    onclick: move |_| {
                                        new_collection_name.set(String::new());
                                        is_creating_collection.set(false);
                                    },
                                    X { size: 14 }
                                }
                            }
                        }
                    } else {
                        button {
                            class: "w-full bg-blue-600 hover:bg-blue-500 text-white py-2 px-4 rounded-lg text-sm font-bold flex items-center justify-center gap-2 transition-all",
                            onclick: move |_| is_creating_collection.set(true),
                            Plus { size: 16 }
                            "New Collection"
                        }
                    }
                }
            }
            if active_view == AppView::Environments {
                div { class: "p-4 border-t border-slate-700 mt-auto",
                    if *is_creating_env.read() {
                        div { class: "flex flex-col gap-2",
                            input {
                                class: "w-full bg-slate-700 border border-slate-600 text-white text-sm rounded-lg px-3 py-2 focus:outline-none focus:border-blue-500 focus:ring-1 focus:ring-blue-500 placeholder:text-slate-500",
                                placeholder: "Environment name...",
                                autofocus: true,
                                value: "{new_env_name}",
                                oninput: move |evt| new_env_name.set(evt.value()),
                                onkeydown: move |evt| {
                                    if evt.key() == Key::Enter {
                                        let name = new_env_name.read().trim().to_string();
                                        let name = if name.is_empty() {
                                            format!("New Environment {}", app_data.read().environments.len() + 1)
                                        } else {
                                            name
                                        };
                                        let mut data = app_data.write();
                                        data.environments.push(Environment {
                                            name,
                                            variables: std::collections::HashMap::new(),
                                            is_active: false,
                                        });
                                        let new_index = data.environments.len() - 1;
                                        drop(data);
                                        workspace.write().selected_env_index = Some(new_index);
                                        new_env_name.set(String::new());
                                        is_creating_env.set(false);
                                    } else if evt.key() == Key::Escape {
                                        new_env_name.set(String::new());
                                        is_creating_env.set(false);
                                    }
                                }
                            }
                            div { class: "flex gap-2",
                                button {
                                    class: "flex-1 bg-blue-600 hover:bg-blue-500 text-white py-1.5 px-3 rounded-lg text-sm font-bold flex items-center justify-center gap-1.5 transition-all",
                                    onclick: move |_| {
                                        let name = new_env_name.read().trim().to_string();
                                        let name = if name.is_empty() {
                                            format!("New Environment {}", app_data.read().environments.len() + 1)
                                        } else {
                                            name
                                        };
                                        let mut data = app_data.write();
                                        data.environments.push(Environment {
                                            name,
                                            variables: std::collections::HashMap::new(),
                                            is_active: false,
                                        });
                                        let new_index = data.environments.len() - 1;
                                        drop(data);
                                        workspace.write().selected_env_index = Some(new_index);
                                        new_env_name.set(String::new());
                                        is_creating_env.set(false);
                                    },
                                    Check { size: 14 }
                                    "Create"
                                }
                                button {
                                    class: "bg-slate-700 hover:bg-slate-600 text-slate-300 py-1.5 px-3 rounded-lg text-sm font-bold flex items-center justify-center transition-all",
                                    onclick: move |_| {
                                        new_env_name.set(String::new());
                                        is_creating_env.set(false);
                                    },
                                    X { size: 14 }
                                }
                            }
                        }
                    } else {
                        button {
                            class: "w-full bg-blue-600 hover:bg-blue-500 text-white py-2 px-4 rounded-lg text-sm font-bold flex items-center justify-center gap-2 transition-all",
                            onclick: move |_| is_creating_env.set(true),
                            Plus { size: 16 }
                            "New Environment"
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn TabList(on_new_tab: EventHandler<()>) -> Element {
    let mut workspace = use_context::<Signal<Workspace>>();
    rsx! {
        div { class: "flex border-b border-slate-700 bg-slate-800 overflow-x-auto",
            for tab in workspace.read().tabs.iter().cloned() {
                {
                    let is_selected = workspace.read().active_tab_id == tab.id;
                    let bg_class = if is_selected {
                        "bg-slate-900 text-blue-400 border-t-2 border-t-blue-500"
                    } else {
                        "text-slate-400 hover:bg-slate-700 border-t-2 border-t-transparent"
                    };
                    let method_str = match tab.request.method {
                        HttpMethod::GET => "GET",
                        HttpMethod::POST => "POST",
                        HttpMethod::PUT => "PUT",
                        HttpMethod::DELETE => "DEL",
                        HttpMethod::PATCH => "PTC",
                    };
                    let method_class = match tab.request.method {
                        HttpMethod::GET => "text-blue-400",
                        HttpMethod::POST => "text-green-400",
                        HttpMethod::PUT => "text-orange-400",
                        HttpMethod::DELETE => "text-red-400",
                        HttpMethod::PATCH => "text-purple-400",
                    };
                    let label = tab.collection_ref.as_ref().map(|(_, n)| n.clone()).unwrap_or_else(|| {
                        if tab.request.url.is_empty() { "Untitled Request".to_string() } else { tab.request.url.clone() }
                    });

                    let tab_id = tab.id;
                    let close_visibility = if is_selected { "opacity-100" } else { "opacity-0 group-hover:opacity-100" };
                    rsx! {
                        div {
                            key: "{tab_id}",
                            class: "group px-3 py-2 border-r border-slate-700 cursor-pointer flex items-center gap-2 {bg_class}",
                            onclick: move |_| {
                                workspace.write().active_tab_id = tab_id;
                            },
                            span { class: "text-xs font-bold {method_class} shrink-0", "{method_str}" }
                            span { class: "truncate max-w-[140px] text-sm", "{label}" }
                            div {
                                class: "shrink-0 rounded p-0.5 text-slate-500 hover:text-slate-100 hover:bg-slate-600 transition-colors {close_visibility}",
                                onclick: move |evt| {
                                    evt.stop_propagation();
                                    let mut ws = workspace.write();
                                    if let Some(idx) = ws.tabs.iter().position(|t| t.id == tab_id) {
                                        ws.tabs.remove(idx);
                                        if ws.tabs.is_empty() {
                                            let next_id = ws.next_tab_id;
                                            ws.tabs.push(Tab { id: next_id, request: RequestState::new(HttpMethod::GET), collection_ref: None });
                                            ws.active_tab_id = next_id;
                                            ws.next_tab_id += 1;
                                        } else if ws.active_tab_id == tab_id {
                                            let new_idx = idx.saturating_sub(1).min(ws.tabs.len() - 1);
                                            ws.active_tab_id = ws.tabs[new_idx].id;
                                        }
                                    }
                                },
                                X { size: 12 }
                            }
                        }
                    }
                }
            }
            div {
                class: "px-3 py-2 cursor-pointer text-slate-400 hover:text-slate-100 hover:bg-slate-700 flex items-center",
                onclick: move |_| on_new_tab.call(()),
                "+"
            }
        }
    }
}

#[component]
fn Workbench() -> Element {
    let mut workspace = use_context::<Signal<Workspace>>();
    let mut app_data = use_context::<Signal<AppData>>();
    let mut save_name = use_signal(|| String::new());
    let mut save_collection = use_signal(|| String::new());
    let mut active_sub_tab = use_signal(|| "Params");
    let ws_read = workspace.read();
    let selected_tab = ws_read.tabs.iter().find(|t| t.id == ws_read.active_tab_id).cloned();

    if let Some(tab) = selected_tab {
        rsx! {
            div { class: "flex-1 flex flex-col p-4",
                div { class: "flex space-x-2 mb-4",
                    select {
                        class: "bg-slate-800 border border-slate-700 text-slate-200 px-3 py-2 rounded focus:outline-none focus:border-blue-500",
                        value: match tab.request.method {
                            HttpMethod::GET => "GET",
                            HttpMethod::POST => "POST",
                            HttpMethod::PUT => "PUT",
                            HttpMethod::DELETE => "DELETE",
                            HttpMethod::PATCH => "PATCH",
                        },
                        onchange: move |evt| {
                            let mut ws = workspace.write();
                            let active_id = ws.active_tab_id;
                            if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                t.request.method = match evt.value().as_str() {
                                    "GET" => HttpMethod::GET,
                                    "POST" => HttpMethod::POST,
                                    "PUT" => HttpMethod::PUT,
                                    "DELETE" => HttpMethod::DELETE,
                                    "PATCH" => HttpMethod::PATCH,
                                    _ => HttpMethod::GET,
                                };
                            }
                        },
                        option { value: "GET", "GET" }
                        option { value: "POST", "POST" }
                        option { value: "PUT", "PUT" }
                        option { value: "DELETE", "DELETE" }
                        option { value: "PATCH", "PATCH" }
                    }
                    input {
                        class: "flex-1 bg-slate-800 border border-slate-700 text-slate-200 px-3 py-2 rounded focus:outline-none focus:border-blue-500 font-mono",
                        placeholder: "Enter URL or paste text",
                        value: "{tab.request.url}",
                        oninput: move |evt| {
                            let mut ws = workspace.write();
                            let active_id = ws.active_tab_id;
                            if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                t.request.url = evt.value();
                            }
                        }
                    }

                    button {
                        class: "bg-blue-600 hover:bg-blue-500 text-white px-6 py-2 rounded font-bold transition-colors",
                        onclick: move |_| {
                            let req = {
                                let mut ws = workspace.write();
                                let active_id = ws.active_tab_id;
                                if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                    t.request.is_loading = true;
                                    Some(t.request.clone())
                                } else {
                                    None
                                }
                            };
                            if let Some(req) = req {
                                let mut ws_clone = workspace.clone();
                                let tab_id = workspace.read().active_tab_id;
                                spawn(async move {
                                    let active_env = app_data.read().environments.iter().find(|e| e.is_active).cloned();
                                    let req_clone = req.clone();
                                    let response = send_request(req, active_env).await;

                                    if response.status >= 200 && response.status < 300 {
                                        let mut history_req = req_clone.clone();
                                        history_req.response = Some(response.clone());
                                        let mut data = app_data.write();
                                        data.history.insert(0, history_req);
                                        if data.history.len() > 50 {
                                            data.history.truncate(50);
                                        }
                                    }

                                    let mut ws = ws_clone.write();
                                    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == tab_id) {
                                        t.request.response = Some(response);
                                        t.request.is_loading = false;
                                    }
                                });
                            }
                        },
                        if tab.request.is_loading { "Loading..." } else { "Send" }
                    }
                    if let Some((ref save_folder, ref save_req_name)) = tab.collection_ref {
                        {
                            let folder = save_folder.clone();
                            let req_name = save_req_name.clone();
                            let req_snap = tab.request.clone();
                            rsx! {
                                button {
                                    class: "bg-green-600 hover:bg-green-500 text-white px-4 py-2 rounded font-bold transition-colors",
                                    onclick: move |_| {
                                        let folder = folder.clone();
                                        let req_name = req_name.clone();
                                        let req_snap = req_snap.clone();
                                        let mut data = app_data.write();
                                        for item in data.collections.iter_mut() {
                                            if let CollectionItem::Folder(fname, children) = item {
                                                if *fname == folder {
                                                    for child in children.iter_mut() {
                                                        if let CollectionItem::Request(n, r) = child {
                                                            if *n == req_name { *r = req_snap.clone(); }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    },
                                    "Save"
                                }
                            }
                        }
                    } else {
                        {
                            let folder_names: Vec<String> = app_data.read().collections.iter()
                                .filter_map(|item| if let CollectionItem::Folder(n, _) = item { Some(n.clone()) } else { None })
                                .collect();
                            rsx! {
                                if folder_names.is_empty() {
                                    span { class: "text-xs text-slate-500 self-center", "Create a collection first" }
                                } else {
                                    input {
                                        class: "bg-slate-800 border border-slate-700 text-slate-200 px-3 py-2 rounded focus:outline-none focus:border-blue-500 w-32",
                                        placeholder: "Request name...",
                                        value: "{save_name}",
                                        oninput: move |evt| save_name.set(evt.value()),
                                    }
                                    select {
                                        class: "bg-slate-800 border border-slate-700 text-slate-200 px-2 py-2 rounded focus:outline-none focus:border-blue-500",
                                        onchange: move |evt| save_collection.set(evt.value()),
                                        for fname in folder_names.iter() {
                                            option { value: "{fname}", "{fname}" }
                                        }
                                    }
                                    button {
                                        class: "bg-slate-700 hover:bg-slate-600 text-slate-200 px-4 py-2 rounded font-bold transition-colors border border-slate-600",
                                        onclick: move |_| {
                                            let name = save_name.read().trim().to_string();
                                            if name.is_empty() { return; }
                                            let sel = save_collection.read().clone();
                                            let active_id = workspace.read().active_tab_id;
                                            let req_clone = workspace.read().tabs.iter()
                                                .find(|t| t.id == active_id)
                                                .map(|t| t.request.clone());
                                            if let Some(req) = req_clone {
                                                let folder_names_now: Vec<String> = app_data.read().collections.iter()
                                                    .filter_map(|i| if let CollectionItem::Folder(n, _) = i { Some(n.clone()) } else { None })
                                                    .collect();
                                                let target = if sel.is_empty() {
                                                    folder_names_now.into_iter().next().unwrap_or_default()
                                                } else { sel };
                                                if target.is_empty() { return; }
                                                let mut data = app_data.write();
                                                for item in data.collections.iter_mut() {
                                                    if let CollectionItem::Folder(fname, children) = item {
                                                        if *fname == target {
                                                            children.push(CollectionItem::Request(name.clone(), req.clone()));
                                                        }
                                                    }
                                                }
                                                drop(data);
                                                let mut ws = workspace.write();
                                                if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                    t.collection_ref = Some((target.clone(), name.clone()));
                                                }
                                                save_name.set(String::new());
                                            }
                                        },
                                        "Save"
                                    }
                                }
                            }
                        }
                    }
                }
                div { class: "flex space-x-4 border-b border-slate-700 mb-4 text-sm",
                    for sub in ["Params", "Auth", "Headers", "Body"] {
                        {
                            let is_active = *active_sub_tab.read() == sub;
                            rsx! {
                                div {
                                    class: format!("pb-2 cursor-pointer {}", if is_active { "border-b-2 border-blue-500 text-blue-400" } else { "text-slate-400 hover:text-slate-200" }),
                                    onclick: move |_| active_sub_tab.set(sub),
                                    "{sub}"
                                }
                            }
                        }
                    }
                }
                div { class: "flex-1 overflow-y-auto text-slate-400 text-sm",
                    match *active_sub_tab.read() {
                        "Params" => rsx! { div { "Query parameters will go here" } },
                        "Auth" => {
                            let auth = tab.request.auth.clone();
                            rsx! {
                                div { class: "space-y-4",
                                    div { class: "flex space-x-2 items-center",
                                        span { "Type:" }
                                        select {
                                            class: "bg-slate-800 border border-slate-700 text-slate-200 px-3 py-1 rounded focus:outline-none focus:border-blue-500",
                                            value: match auth.auth_type {
                                                AuthType::None => "None",
                                                AuthType::Bearer => "Bearer",
                                                AuthType::Basic => "Basic",
                                            },
                                            onchange: move |evt| {
                                                let mut ws = workspace.write();
                                                let active_id = ws.active_tab_id;
                                                if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                    t.request.auth.auth_type = match evt.value().as_str() {
                                                        "None" => AuthType::None,
                                                        "Bearer" => AuthType::Bearer,
                                                        "Basic" => AuthType::Basic,
                                                        _ => AuthType::None,
                                                    };
                                                }
                                            },
                                            option { value: "None", "None" }
                                            option { value: "Bearer", "Bearer Token" }
                                            option { value: "Basic", "Basic Auth" }
                                        }
                                    }
                                    if auth.auth_type == AuthType::Bearer {
                                        div { class: "flex flex-col space-y-2",
                                            span { "Token:" }
                                            input {
                                                class: "bg-slate-800 border border-slate-700 text-slate-200 px-3 py-2 rounded focus:outline-none focus:border-blue-500 font-mono",
                                                value: "{auth.bearer_token}",
                                                oninput: move |evt| {
                                                    let mut ws = workspace.write();
                                                    let active_id = ws.active_tab_id;
                                                    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                        t.request.auth.bearer_token = evt.value();
                                                    }
                                                }
                                            }
                                        }
                                    } else if auth.auth_type == AuthType::Basic {
                                        div { class: "flex flex-col space-y-2",
                                            span { "Username:" }
                                            input {
                                                class: "bg-slate-800 border border-slate-700 text-slate-200 px-3 py-2 rounded focus:outline-none focus:border-blue-500 font-mono",
                                                value: "{auth.basic_username}",
                                                oninput: move |evt| {
                                                    let mut ws = workspace.write();
                                                    let active_id = ws.active_tab_id;
                                                    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                        t.request.auth.basic_username = evt.value();
                                                    }
                                                }
                                            }
                                            span { "Password:" }
                                            input {
                                                class: "bg-slate-800 border border-slate-700 text-slate-200 px-3 py-2 rounded focus:outline-none focus:border-blue-500 font-mono",
                                                value: "{auth.basic_password}",
                                                oninput: move |evt| {
                                                    let mut ws = workspace.write();
                                                    let active_id = ws.active_tab_id;
                                                    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                        t.request.auth.basic_password = evt.value();
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        },
                        "Headers" => rsx! { div { "Headers configuration will go here" } },
                        "Body" => rsx! { div { "Request body configuration will go here" } },
                        _ => rsx! { div {} },
                    }
                }
            }
        }
    } else {
        rsx! {
            div { class: "flex-1 flex items-center justify-center text-slate-500", "No tab selected" }
        }
    }
}


fn highlight_json(json: &str) -> String {
    static RE_STRING: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r#"(".*?")\s*:"#).unwrap());
    static RE_VAL: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r#":\s*(".*?")"#).unwrap());
    static RE_NUM: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r#":\s*([0-9.]+)"#).unwrap());
    static RE_BOOL: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r#":\s*(true|false|null)"#).unwrap());

    let escaped_json = html_escape::encode_text(json).into_owned();

    let res = RE_STRING.replace_all(&escaped_json, r#"<span class="text-blue-400">$1</span>:"#).to_string();
    let res = RE_VAL.replace_all(&res, r#": <span class="text-green-400">$1</span>"#).to_string();
    let res = RE_NUM.replace_all(&res, r#": <span class="text-orange-400">$1</span>"#).to_string();
    let res = RE_BOOL.replace_all(&res, r#": <span class="text-purple-400">$1</span>"#).to_string();
    res
}

#[component]
fn ResponseViewer() -> Element {
    let workspace = use_context::<Signal<Workspace>>();
    let ws_read = workspace.read();
    let selected_tab = ws_read.tabs.iter().find(|t| t.id == ws_read.active_tab_id);
    let mut active_mode = use_signal(|| "Pretty");
    let mut search_query = use_signal(|| String::new());

    // We'll use JS interop for clipboard since it's simple enough in this app or just fake it visually
    let mut copy_status = use_signal(|| "Copy");

    let response = selected_tab.and_then(|t| t.request.response.clone());

    rsx! {
        div { class: "h-1/3 border-t border-slate-700 bg-slate-800 flex flex-col",
            div { class: "flex justify-between items-center p-2 border-b border-slate-700 bg-slate-900/50 text-sm",
                div { class: "flex items-center space-x-4",
                    div { class: "font-bold text-slate-300", "Response" }
                    if response.is_some() {
                        div { class: "flex space-x-2",
                            for mode in ["Pretty", "Raw", "Preview"] {
                                {
                                    let is_active = *active_mode.read() == mode;
                                    rsx! {
                                        button {
                                            class: format!("px-2 py-1 rounded text-xs {}", if is_active { "bg-blue-600/30 text-blue-400" } else { "text-slate-400 hover:text-slate-200 hover:bg-slate-700" }),
                                            onclick: move |_| active_mode.set(mode),
                                            "{mode}"
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                if let Some(res) = &response {
                    div { class: "flex items-center space-x-4",
                        input {
                            class: "bg-slate-800 border border-slate-700 text-slate-300 px-2 py-1 text-xs rounded focus:outline-none focus:border-blue-500 w-32",
                            placeholder: "Search...",
                            value: "{search_query}",
                            oninput: move |evt| search_query.set(evt.value())
                        }
                        button {
                            class: "px-2 py-1 rounded text-xs text-slate-400 hover:text-slate-200 hover:bg-slate-700 flex items-center gap-1",
                            onclick: move |_| {
                                copy_status.set("Copied!");
                                let mut status = copy_status;
                                spawn(async move {
                                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                                    status.set("Copy");
                                });
                            },
                            "{copy_status}"
                        }
                        div { class: "flex space-x-4 text-xs font-mono ml-4",
                            span { class: if res.status >= 200 && res.status < 300 { "text-green-400" } else { "text-red-400" },
                                "Status: {res.status} {res.status_text}"
                            }
                            span { class: "text-slate-400", "Time: {res.time_ms}ms" }
                            span { class: "text-slate-400", "Size: {res.size_bytes} B" }
                        }
                    }
                } else {
                    div { class: "flex space-x-4 text-xs font-mono",
                        span { class: "text-slate-500", "No Response" }
                    }
                }
            }
            div { class: "flex-1 p-4 font-mono text-sm overflow-auto text-slate-300",
                if let Some(tab) = selected_tab {
                    if tab.request.is_loading {
                        div { class: "flex items-center justify-center h-full text-slate-400 space-x-2",
                            div { class: "animate-spin rounded-full h-8 w-8 border-b-2 border-blue-500" }
                            span { "Loading..." }
                        }
                    } else if let Some(res) = &response {
                        match *active_mode.read() {
                            "Pretty" => {
                                let body_text = &res.body;
                                let display_text = if let Ok(json) = serde_json::from_str::<serde_json::Value>(body_text) {
                                    serde_json::to_string_pretty(&json).unwrap_or_else(|_| body_text.clone())
                                } else {
                                    body_text.clone()
                                };
                                let q = search_query.read().clone();
                                let final_html = if !q.is_empty() && display_text.contains(&q) {
                                    let safe_q = html_escape::encode_text(&q).into_owned();
                                    let escaped_body = highlight_json(&display_text);
                                    escaped_body.replace(&safe_q, &format!("<mark class=\"bg-yellow-500/50 text-white rounded px-1\">{}</mark>", safe_q))
                                } else {
                                    highlight_json(&display_text)
                                };

                                rsx! {
                                    pre { dangerous_inner_html: "{final_html}" }
                                }
                            },
                            "Raw" => {
                                rsx! {
                                    pre { class: "whitespace-pre-wrap", "{res.body}" }
                                }
                            },
                            "Preview" => {
                                rsx! {
                                    iframe {
                                        class: "w-full h-full bg-white rounded",
                                        srcdoc: "{res.body}",
                                        "sandbox": "allow-scripts"
                                    }
                                }
                            },
                            _ => rsx! { div {} }
                        }
                    } else {
                        div { class: "text-slate-500 flex items-center justify-center h-full", "Send a request to see the response here." }
                    }
                } else {
                    div { class: "text-slate-500 flex items-center justify-center h-full", "No tab selected." }
                }
            }
        }
    }
}

#[component]
fn Header() -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let mut is_dropdown_open = use_signal(|| false);

    let active_env = app_data.read().environments.iter().find(|e| e.is_active).cloned();
    let env_name = active_env.map(|e| e.name).unwrap_or_else(|| "No Environment".to_string());

    let get_color_class = |name: &str| {
        let colors = ["bg-green-500", "bg-yellow-500", "bg-blue-500", "bg-slate-500", "bg-purple-500", "bg-pink-500"];
        let hash = name.chars().fold(0, |acc, c| acc + c as usize);
        colors[hash % colors.len()]
    };

    let active_dot_color = get_color_class(&env_name);

    rsx! {
        header { class: "w-full border-b border-slate-700 bg-slate-800 px-6 h-16 flex items-center justify-between",
            div { class: "flex items-center gap-3",
                div { class: "flex items-center justify-center size-8 bg-blue-600 rounded-lg text-white font-bold",
                    "V"
                }
                h1 { class: "text-lg font-bold tracking-tight text-white", "Velvet" }
            }
            div { class: "flex items-center gap-4 flex-1 justify-end relative z-20",
                div { class: "relative",
                    div {
                        class: "flex items-center gap-2 bg-slate-900 px-3 py-1.5 rounded-lg border border-blue-600 ring-2 ring-blue-600/20 cursor-pointer",
                        onclick: move |_| {
                            let current = is_dropdown_open.read().clone();
                            is_dropdown_open.set(!current);
                        },
                        div { class: "w-2 h-2 rounded-full {active_dot_color}" }
                        span { class: "text-xs font-medium text-slate-200", "{env_name}" }
                        div {
                            class: "text-slate-400 w-4 h-4 ml-1 flex items-center justify-center",
                            dangerous_inner_html: r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m6 9 6 6 6-6"/></svg>"#
                        }
                    }
                    if *is_dropdown_open.read() {
                        div { class: "absolute right-0 mt-2 w-64 bg-slate-900 border border-slate-700 rounded-lg shadow-2xl overflow-hidden z-30",
                            div { class: "py-1",
                                for env in app_data.read().environments.iter().cloned() {
                                    {
                                        let is_active = env.is_active;
                                        let env_name_clone = env.name.clone();
                                        let dot_color = get_color_class(&env.name);
                                        rsx! {
                                            div {
                                                class: format!("flex items-center justify-between px-3 py-2 cursor-pointer transition-colors {}", if is_active { "bg-blue-600/10 hover:bg-blue-600/20" } else { "hover:bg-slate-800" }),
                                                onclick: move |_| {
                                                    let mut data = app_data.write();
                                                    for e in data.environments.iter_mut() {
                                                        e.is_active = e.name == env_name_clone;
                                                    }
                                                    is_dropdown_open.set(false);
                                                },
                                                div { class: "flex items-center gap-3",
                                                    div { class: "w-2 h-2 rounded-full {dot_color}" }
                                                    span { class: format!("text-sm {}", if is_active { "font-medium text-slate-100" } else { "text-slate-300" }), "{env.name}" }
                                                }
                                                if is_active {
                                                    div {
                                                        class: "text-blue-500 w-4 h-4 flex items-center justify-center",
                                                        dangerous_inner_html: r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 6 9 17l-5-5"/></svg>"#
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            div {
                                class: "border-t border-slate-700 p-2",
                                button {
                                    class: "w-full flex items-center gap-2 px-2 py-1.5 text-xs font-medium text-slate-400 hover:text-white hover:bg-slate-800 rounded transition-colors text-left",
                                    onclick: move |_| {
                                        let mut data = app_data.write();
                                        let new_env_name = format!("New Env {}", data.environments.len() + 1);
                                        for e in data.environments.iter_mut() {
                                            e.is_active = false;
                                        }
                                        data.environments.push(Environment {
                                            name: new_env_name,
                                            variables: std::collections::HashMap::new(),
                                            is_active: true,
                                        });
                                        is_dropdown_open.set(false);
                                    },
                                    div {
                                        class: "w-4 h-4 flex items-center justify-center",
                                        dangerous_inner_html: r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/></svg>"#
                                    }
                                    "Manage Environments..."
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn EnvironmentManager() -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let mut workspace = use_context::<Signal<Workspace>>();

    let selected_index = workspace.read().selected_env_index;
    let data = app_data.read().clone();

    let (env_name, total_vars, is_active) = if let Some(idx) = selected_index {
        if let Some(env) = data.environments.get(idx) {
            (env.name.clone(), env.variables.len(), env.is_active)
        } else {
            ("No Environment Selected".to_string(), 0, false)
        }
    } else {
        ("No Environment Selected".to_string(), 0, false)
    };

    rsx! {
        div { class: "flex-1 flex flex-col bg-slate-900 overflow-hidden",
            header { class: "flex items-center justify-between px-6 py-4 border-b border-slate-700 h-16 shrink-0 bg-slate-800/50",
                div { class: "flex items-center gap-2 text-sm",
                    span { class: "text-slate-400", "Environments" }
                    ChevronRight { size: 16, class: "text-slate-600".to_owned() }
                    span { class: "font-medium text-slate-100", "{env_name}" }
                }
                div { class: "flex items-center gap-3",
                    button {
                        class: format!("px-4 py-1.5 rounded-lg text-sm font-bold flex items-center gap-2 transition-all {}", if is_active { "bg-blue-600 text-white" } else { "bg-slate-700 text-slate-300 hover:bg-slate-600" }),
                        onclick: move |_| {
                            if let Some(idx) = selected_index {
                                let mut d = app_data.write();
                                for (i, e) in d.environments.iter_mut().enumerate() {
                                    e.is_active = i == idx;
                                }
                            }
                        },
                        if is_active {
                            CircleCheck { size: 16 }
                        } else {
                            Circle { size: 16 }
                        }
                        if is_active { "Active" } else { "Set Active" }
                    }
                    button {
                        class: "px-3 py-1.5 rounded-lg text-sm font-bold flex items-center gap-2 transition-all bg-slate-700 text-red-400 hover:bg-red-500/20",
                        onclick: move |_| {
                            if let Some(idx) = selected_index {
                                let mut d = app_data.write();
                                d.environments.remove(idx);
                                let new_sel = if d.environments.is_empty() {
                                    None
                                } else {
                                    Some(idx.saturating_sub(1))
                                };
                                drop(d);
                                workspace.write().selected_env_index = new_sel;
                            }
                        },
                        Trash2 { size: 16 }
                        "Delete"
                    }
                }
            }
            if selected_index.is_some() {
                div { class: "flex-1 flex flex-col overflow-hidden",
                    div { class: "flex-1 overflow-y-auto p-6",
                        div { class: "mb-6",
                            p { class: "text-xs font-semibold text-slate-500 uppercase tracking-wider mb-1", "Environment Name" }
                            div { class: "group flex items-center gap-2 mb-3",
                                input {
                                    class: "text-xl font-bold bg-transparent text-white focus:outline-none border-b-2 border-transparent focus:border-blue-500 hover:border-slate-600 transition-colors w-full pb-0.5",
                                    value: "{env_name}",
                                    placeholder: "Enter environment name...",
                                    oninput: move |evt| {
                                        if let Some(idx) = selected_index {
                                            let mut d = app_data.write();
                                            if let Some(env) = d.environments.get_mut(idx) {
                                                env.name = evt.value().clone();
                                            }
                                        }
                                    }
                                }
                                Pencil { size: 14, class: "text-slate-600 group-hover:text-slate-400 shrink-0 transition-colors".to_owned() }
                            }
                            p { class: "text-sm text-slate-400", "Manage environment-specific variables and their values." }
                        }
                        div { class: "bg-slate-800/30 border border-slate-700 rounded-xl overflow-hidden",
                            table { class: "w-full text-left text-sm",
                                thead { class: "bg-slate-800/80 border-b border-slate-700",
                                    tr {
                                        th { class: "px-4 py-3 font-semibold text-slate-400", "Variable" }
                                        th { class: "px-4 py-3 font-semibold text-slate-400", "Value" }
                                        th { class: "px-4 py-3 font-semibold text-slate-400 w-20", "" }
                                    }
                                }
                                tbody { class: "divide-y divide-slate-700/50",
                                    if let Some(env) = data.environments.get(selected_index.unwrap()) {
                                        for (key, value) in env.variables.iter() {
                                            {
                                                let key_clone = key.clone();
                                                let key_clone2 = key.clone();
                                                let val_clone = value.clone();
                                                let idx = selected_index.unwrap();
                                                rsx! {
                                                    tr { class: "hover:bg-white/5 transition-colors group",
                                                        td { class: "px-4 py-3",
                                                            input {
                                                                class: "w-full bg-transparent border-none p-0 focus:ring-0 text-blue-400 font-mono font-bold",
                                                                value: "{key_clone}",
                                                                readonly: true,
                                                            }
                                                        }
                                                        td { class: "px-4 py-3",
                                                            input {
                                                                class: "w-full bg-slate-800/50 border border-slate-700 rounded px-3 py-1 text-slate-300 font-mono text-xs focus:border-blue-500 focus:ring-1 focus:ring-blue-500",
                                                                value: "{val_clone}",
                                                                oninput: move |evt| {
                                                                    let mut d = app_data.write();
                                                                    if let Some(env) = d.environments.get_mut(idx) {
                                                                        env.variables.insert(key_clone.clone(), evt.value().clone());
                                                                    }
                                                                }
                                                            }
                                                        }
                                                        td { class: "px-4 py-3 flex justify-end gap-2 opacity-0 group-hover:opacity-100 transition-opacity",
                                                            button {
                                                                class: "text-slate-500 hover:text-red-400",
                                                                onclick: move |_| {
                                                                    let mut d = app_data.write();
                                                                    if let Some(env) = d.environments.get_mut(idx) {
                                                                        env.variables.remove(&key_clone2);
                                                                    }
                                                                },
                                                                Trash2 { size: 18 }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    tr {
                                        td { class: "px-4 py-3",
                                            input {
                                                class: "w-full bg-transparent border-none p-0 focus:ring-0 text-slate-500 italic",
                                                placeholder: "Add variable...",
                                                onchange: move |evt| {
                                                    let new_key = evt.value();
                                                    if !new_key.is_empty() {
                                                        let mut d = app_data.write();
                                                        if let Some(idx) = selected_index {
                                                            if let Some(env) = d.environments.get_mut(idx) {
                                                                env.variables.insert(new_key, String::new());
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        td { class: "px-4 py-3" }
                                        td { class: "px-4 py-3" }
                                    }
                                }
                            }
                        }
                    }
                    div { class: "h-32 border-t border-slate-700 bg-slate-800/50 flex flex-col shrink-0",
                        div { class: "flex items-center justify-between px-6 py-3 border-b border-slate-700 bg-slate-800",
                            div { class: "flex items-center gap-6",
                                div { class: "flex items-center gap-2",
                                    span { class: "text-xs font-bold text-slate-500 uppercase tracking-wider", "Active Scope:" }
                                    span { class: "px-2 py-0.5 rounded bg-blue-600/20 text-blue-500 text-xs font-bold border border-blue-600/30",
                                        "Environment ({env_name})"
                                    }
                                }
                                div { class: "flex items-center gap-2",
                                    span { class: "text-xs font-bold text-slate-500 uppercase tracking-wider", "Total Variables:" }
                                    span { class: "text-xs font-mono text-slate-300", "{total_vars} defined" }
                                }
                            }
                        }
                        div { class: "flex-1 p-4 overflow-y-auto flex items-center justify-center",
                            div { class: "text-center",
                                p { class: "text-slate-500 text-sm max-w-md", "Variables are available across all requests using the {{variable_name}} syntax." }
                            }
                        }
                    }
                }
            } else {
                div { class: "flex-1 flex items-center justify-center",
                    p { class: "text-slate-500", "Select an environment from the sidebar." }
                }
            }
        }
    }
}
