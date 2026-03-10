use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct RequestState {
    method: HttpMethod,
    url: String,
    headers: Vec<(String, String)>,
    body: Option<String>,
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
            response: None,
            is_loading: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Tab {
    id: usize,
    request: RequestState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
enum CollectionItem {
    Folder(String, Vec<CollectionItem>),
    Request(String, RequestState),
}

#[derive(Debug, Clone, PartialEq)]
struct Workspace {
    tabs: Vec<Tab>,
    active_tab_id: usize,
    next_tab_id: usize,
}



fn resolve_variables(text: &str) -> String {
    static RE: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r"\{\{([^}]+)}}").unwrap());
    RE.replace_all(text, |caps: &regex::Captures| {
        // In a real app, we'd look up the env variable.
        // For now, we mock some standard variables.
        match &caps[1] {
            "base_url" => "https://httpbin.org",
            "host" => "httpbin.org",
            _ => "unknown_var",
        }
        .to_string()
    })
    .to_string()
}

async fn send_request(req: RequestState) -> ResponseData {
    let resolved_url = resolve_variables(&req.url);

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
        let resolved_k = resolve_variables(k);
        let resolved_v = resolve_variables(v);
        request_builder = request_builder.header(resolved_k, resolved_v);
    }

    if let Some(body) = &req.body {
        request_builder = request_builder.body(resolve_variables(body));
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

fn get_collections_file_path() -> Option<std::path::PathBuf> {
    directories::ProjectDirs::from("com", "jules", "dioxus-post")
        .map(|dirs| {
            let data_dir = dirs.data_dir();
            if !data_dir.exists() {
                let _ = std::fs::create_dir_all(data_dir);
            }
            data_dir.join("collections.json")
        })
}

fn load_collections() -> Vec<CollectionItem> {
    if let Some(path) = get_collections_file_path() {
        if let Ok(data) = std::fs::read_to_string(path) {
            if let Ok(collections) = serde_json::from_str(&data) {
                return collections;
            }
        }
    }
    vec![]
}

fn save_collections(items: &Vec<CollectionItem>) {
    if let Some(path) = get_collections_file_path() {
        if let Ok(data) = serde_json::to_string_pretty(items) {
            let _ = std::fs::write(path, data);
        }
    }
}

fn main() {
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    let mut workspace = use_signal(|| Workspace {
        tabs: vec![Tab { id: 1, request: RequestState::new(HttpMethod::GET) }],
        active_tab_id: 1,
        next_tab_id: 2,
    });
    use_context_provider(|| workspace);

    let collections = use_signal(|| load_collections());
    use_context_provider(|| collections);

    use_effect(move || {
        let cols = collections.read().clone();
        spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            save_collections(&cols);
        });
    });

    rsx! {
        Stylesheet { href: asset!("/assets/tailwind.css") }
        div { class: "h-screen w-screen flex bg-slate-900 text-slate-100 font-sans",
            Sidebar {}
            div { class: "flex-1 flex flex-col min-w-0",
                TabList {
                    on_new_tab: move |_| {
                        let mut ws = workspace.write();
                        let next = ws.next_tab_id;
                        ws.tabs.push(Tab { id: next, request: RequestState::new(HttpMethod::GET) });
                        ws.active_tab_id = next;
                        ws.next_tab_id += 1;
                    }
                }
                Workbench {}
                ResponseViewer {}
            }
        }
    }
}

#[component]
fn Sidebar() -> Element {
    let collections = use_context::<Signal<Vec<CollectionItem>>>();
    let mut workspace = use_context::<Signal<Workspace>>();

    rsx! {
        div { class: "w-64 border-r border-slate-700 bg-slate-800 flex flex-col",
            div { class: "p-4 border-b border-slate-700 font-bold text-lg", "Velvet" }
            div { class: "flex-1 overflow-y-auto p-2",
                div { class: "text-slate-400 text-xs uppercase font-bold mb-2 tracking-wider mt-4", "Collections" }
                for item in collections.read().iter().cloned() {
                    match item {
                        CollectionItem::Folder(name, _items) => {
                            rsx! {
                                div { class: "pl-2 text-sm text-slate-300 py-1 hover:bg-slate-700 rounded cursor-pointer", "{name}" }
                            }
                        },
                        CollectionItem::Request(name, req) => {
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

                            rsx! {
                                div {
                                    class: "pl-2 text-sm text-slate-400 py-1 hover:bg-slate-700 rounded cursor-pointer flex items-center space-x-2",
                                    onclick: move |_| {
                                        let mut ws = workspace.write();
                                        let next_id = ws.next_tab_id;
                                        ws.tabs.push(Tab { id: next_id, request: req.clone() });
                                        ws.active_tab_id = next_id;
                                        ws.next_tab_id += 1;
                                    },
                                    span { class: "font-bold text-xs {method_class}", "{method_str}" }
                                    span { "{name}" }
                                }
                            }
                        }
                    }
                }
                div { class: "mt-4 text-slate-400 text-xs uppercase font-bold mb-2 tracking-wider", "History" }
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
                    let url_str = if tab.request.url.is_empty() { "Untitled Request" } else { tab.request.url.as_str() };

                    rsx! {
                        div {
                            key: "{tab.id}",
                            class: "px-4 py-2 border-r border-slate-700 cursor-pointer flex items-center space-x-2 {bg_class}",
                            onclick: move |_| {
                                let mut ws = workspace.write();
                                ws.active_tab_id = tab.id;
                            },
                            span { class: "text-xs font-bold {method_class}", "{method_str}" }
                            span { class: "truncate max-w-xs", "{url_str}" }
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
    let mut collections = use_context::<Signal<Vec<CollectionItem>>>();
    let mut save_name = use_signal(|| String::new());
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
                                    let response = send_request(req).await;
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
                    input {
                        class: "bg-slate-800 border border-slate-700 text-slate-200 px-3 py-2 rounded focus:outline-none focus:border-blue-500 w-32",
                        placeholder: "Save as...",
                        value: "{save_name}",
                        oninput: move |evt| {
                            save_name.set(evt.value());
                        }
                    }
                    button {
                        class: "bg-slate-700 hover:bg-slate-600 text-slate-200 px-4 py-2 rounded font-bold transition-colors border border-slate-600",
                        onclick: move |_| {
                            let name = save_name.read().clone();
                            if !name.is_empty() {
                                let ws_read = workspace.read();
                                if let Some(t) = ws_read.tabs.iter().find(|t| t.id == ws_read.active_tab_id) {
                                    let req_clone = t.request.clone();
                                    let mut cols = collections.write();
                                    cols.push(CollectionItem::Request(name.clone(), req_clone));
                                    save_name.set(String::new());
                                }
                            }
                        },
                        "Save"
                    }
                }
                div { class: "flex space-x-4 border-b border-slate-700 mb-4 text-sm",
                    div { class: "pb-2 border-b-2 border-blue-500 text-blue-400 cursor-pointer", "Params" }
                    div { class: "pb-2 text-slate-400 hover:text-slate-200 cursor-pointer", "Auth" }
                    div { class: "pb-2 text-slate-400 hover:text-slate-200 cursor-pointer", "Headers" }
                    div { class: "pb-2 text-slate-400 hover:text-slate-200 cursor-pointer", "Body" }
                }
                div { class: "flex-1 overflow-y-auto text-slate-400 text-sm",
                    "Query parameters will go here"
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

    let response = selected_tab.and_then(|t| t.request.response.clone());

    rsx! {
        div { class: "h-1/3 border-t border-slate-700 bg-slate-800 flex flex-col",
            div { class: "flex justify-between items-center p-2 border-b border-slate-700 bg-slate-900/50 text-sm",
                div { class: "font-bold text-slate-300", "Response" }
                if let Some(res) = &response {
                    div { class: "flex space-x-4 text-xs font-mono",
                        span { class: if res.status >= 200 && res.status < 300 { "text-green-400" } else { "text-red-400" },
                            "Status: {res.status} {res.status_text}"
                        }
                        span { class: "text-slate-400", "Time: {res.time_ms}ms" }
                        span { class: "text-slate-400", "Size: {res.size_bytes} B" }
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
                        pre {
                            dangerous_inner_html: highlight_json(&res.body)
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
