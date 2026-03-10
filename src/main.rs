use dioxus::prelude::*;

#[derive(Debug, Clone, PartialEq)]
enum HttpMethod {
    GET,
    POST,
    PUT,
    DELETE,
    PATCH,
}

#[derive(Debug, Clone, PartialEq)]
struct ResponseData {
    status: u16,
    status_text: String,
    body: String,
    time_ms: u64,
    size_bytes: usize,
}

#[derive(Debug, Clone, PartialEq)]
struct RequestState {
    method: HttpMethod,
    url: String,
    headers: Vec<(String, String)>,
    body: Option<String>,
    response: Option<ResponseData>,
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

fn main() {
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    let mut tabs = use_signal(|| vec![
        Tab { id: 1, request: RequestState::new(HttpMethod::GET) }
    ]);
    let mut selected_tab_id = use_signal(|| 1usize);
    let mut next_id = use_signal(|| 2usize);

    rsx! {
        Stylesheet { href: asset!("/assets/tailwind.css") }
        div { class: "h-screen w-screen flex bg-slate-900 text-slate-100 font-sans",
            Sidebar {}
            div { class: "flex-1 flex flex-col min-w-0",
                TabList {
                    tabs: tabs,
                    selected_tab_id: selected_tab_id,
                    on_new_tab: move |_| {
                        let next = *next_id.read();
                        tabs.write().push(Tab { id: next, request: RequestState::new(HttpMethod::GET) });
                        selected_tab_id.set(next);
                        next_id.set(next + 1);
                    }
                }
                Workbench {
                    tabs: tabs,
                    selected_tab_id: selected_tab_id
                }
                ResponseViewer { tabs, selected_tab_id }
            }
        }
    }
}

#[component]
fn Sidebar() -> Element {
    rsx! {
        div { class: "w-64 border-r border-slate-700 bg-slate-800 flex flex-col",
            div { class: "p-4 border-b border-slate-700 font-bold text-lg", "Dioxus-Post" }
            div { class: "flex-1 overflow-y-auto p-2",
                div { class: "text-slate-400 text-xs uppercase font-bold mb-2 tracking-wider mt-4", "Collections" }
                // Placeholder for recursive tree
                div { class: "pl-2 text-sm text-slate-300 py-1 hover:bg-slate-700 rounded cursor-pointer", "Folder 1" }
                div { class: "pl-6 text-sm text-slate-400 py-1 hover:bg-slate-700 rounded cursor-pointer", "GET /users" }
                div { class: "mt-4 text-slate-400 text-xs uppercase font-bold mb-2 tracking-wider", "History" }
            }
        }
    }
}

#[component]
fn TabList(tabs: Signal<Vec<Tab>>, selected_tab_id: Signal<usize>, on_new_tab: EventHandler<()>) -> Element {
    rsx! {
        div { class: "flex border-b border-slate-700 bg-slate-800 overflow-x-auto",
            for tab in tabs.read().iter().cloned() {
                {
                    let is_selected = selected_tab_id() == tab.id;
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
                    let url_str = if tab.request.url.is_empty() { "Untitled Request" } else { tab.request.url.as_str() };

                    rsx! {
                        div {
                            key: "{tab.id}",
                            class: "px-4 py-2 border-r border-slate-700 cursor-pointer flex items-center space-x-2 {bg_class}",
                            onclick: move |_| selected_tab_id.set(tab.id),
                            span { class: "text-xs font-bold", "{method_str}" }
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
fn Workbench(tabs: Signal<Vec<Tab>>, selected_tab_id: Signal<usize>) -> Element {
    let tabs_read = tabs.read();
    let selected_tab = tabs_read.iter().find(|t| t.id == selected_tab_id()).cloned();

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
                            let mut tabs_write = tabs.write();
                            if let Some(t) = tabs_write.iter_mut().find(|t| t.id == selected_tab_id()) {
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
                            let mut tabs_write = tabs.write();
                            if let Some(t) = tabs_write.iter_mut().find(|t| t.id == selected_tab_id()) {
                                t.request.url = evt.value();
                            }
                        }
                    }

                    button {
                        class: "bg-blue-600 hover:bg-blue-500 text-white px-6 py-2 rounded font-bold transition-colors",
                        onclick: move |_| {
                            let req = {
                                let mut tabs_write = tabs.write();
                                if let Some(t) = tabs_write.iter_mut().find(|t| t.id == selected_tab_id()) {
                                    t.request.is_loading = true;
                                    Some(t.request.clone())
                                } else {
                                    None
                                }
                            };
                            if let Some(req) = req {
                                let mut tabs_clone = tabs.clone();
                                let tab_id = selected_tab_id();
                                spawn(async move {
                                    let response = send_request(req).await;
                                    let mut tabs_write = tabs_clone.write();
                                    if let Some(t) = tabs_write.iter_mut().find(|t| t.id == tab_id) {
                                        t.request.response = Some(response);
                                        t.request.is_loading = false;
                                    }
                                });
                            }
                        },
                        if tab.request.is_loading { "Loading..." } else { "Send" }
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
fn ResponseViewer(tabs: Signal<Vec<Tab>>, selected_tab_id: Signal<usize>) -> Element {
    let tabs_read = tabs.read();
    let selected_tab = tabs_read.iter().find(|t| t.id == selected_tab_id());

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
                if let Some(res) = &response {
                    pre {
                        dangerous_inner_html: highlight_json(&res.body)
                    }
                } else {
                    div { class: "text-slate-500 flex items-center justify-center h-full", "Send a request to see the response here." }
                }
            }
        }
    }
}
