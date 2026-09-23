use dioxus::prelude::*;
use dioxus::document::eval;
use crate::engine::models::{Workspace, AppData, HttpMethod, CollectionItem, AuthType, ClientAuthMethod, BodyType, MultipartField, update_request_at_path, update_request_name_at_path, split_url, build_url_with_params, sync_path_params};
use crate::engine::networking::send_request;
use crate::components::response_viewer::highlight_json;

pub fn detect_json_mode(headers: &[(String, String)]) -> bool {
    headers.iter().any(|(key, value)| {
        key.eq_ignore_ascii_case("content-type")
            && value.to_lowercase().contains("application/json")
    })
}

pub fn beautify_json(input: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(input)
        .ok()
        .and_then(|value| serde_json::to_string_pretty(&value).ok())
}

#[component]
pub fn Workbench() -> Element {
    let mut workspace = use_context::<Signal<Workspace>>();
    let mut app_data = use_context::<Signal<AppData>>();
    let client = use_context::<reqwest::Client>();
    let mut save_name = use_signal(|| String::new());
    let mut save_collection = use_signal(|| String::new());
    let mut active_sub_tab = use_signal(|| "Params");
    let mut is_editing_name = use_signal(|| false);
    let mut raw_format = use_signal(|| (usize::MAX, None::<bool>));
    let ws_read = workspace.read();
    let selected_tab = ws_read.tabs.iter().find(|t| t.id == ws_read.active_tab_id).cloned();

    if let Some(tab) = selected_tab {
        rsx! {
            div { class: "flex-1 flex flex-col p-4",
                // Request Name Header
                div { class: "mb-2 flex items-center group",
                    if *is_editing_name.read() {
                        input {
                            autocorrect: "off",
                            autocapitalize: "off",
                            spellcheck: false,
                            class: "bg-transparent text-slate-100 font-semibold text-lg border-b border-blue-500 focus:outline-none w-full",
                            value: "{tab.request.name}",
                            autofocus: true,
                            oninput: move |evt| {
                                let new_name = evt.value();
                                let mut ws = workspace.write();
                                let active_id = ws.active_tab_id;
                                if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                    t.request.name = new_name.clone();
                                    
                                    // Update in AppData if it's a collection request
                                    if let Some((folder_path, old_req_name)) = t.collection_ref.clone() {
                                        let mut data = app_data.write();
                                        update_request_name_at_path(&mut data.collections, &folder_path, "", &old_req_name, &new_name);
                                        t.collection_ref = Some((folder_path, new_name.clone()));
                                    }
                                }
                            },
                            onkeydown: move |evt| {
                                if evt.key() == Key::Enter {
                                    is_editing_name.set(false);
                                }
                            },
                            onblur: move |_| is_editing_name.set(false),
                        }
                    } else {
                        h2 {
                            class: "text-slate-100 font-semibold text-lg cursor-pointer hover:text-blue-400 transition-colors flex items-center gap-2",
                            onclick: move |_| is_editing_name.set(true),
                            "{tab.request.name}"
                        }
                    }
                }
                div { class: "flex space-x-2 mb-4",
                    select {
                        class: "bg-slate-800 border border-slate-700 text-slate-200 px-2 py-1.5 text-[0.7rem] rounded focus:outline-none focus:border-blue-500",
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
                        autocorrect: "off",
                        autocapitalize: "off",
                        spellcheck: false,
                        class: "flex-1 bg-slate-800 border border-slate-700 text-slate-200 px-2 py-1.5 text-[0.7rem] rounded focus:outline-none focus:border-blue-500 font-mono",
                        placeholder: "Enter URL or paste text",
                        value: "{tab.request.url}",
                        oninput: move |evt| {
                            let new_url = evt.value();
                            let (_, new_params) = split_url(&new_url);
                            let mut ws = workspace.write();
                            let active_id = ws.active_tab_id;
                            if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                t.request.path_params = sync_path_params(&new_url, &t.request.path_params);
                                t.request.url = new_url;
                                t.request.params = new_params;
                            }
                        }
                    }

                    button {
                        class: "bg-blue-600 hover:bg-blue-500 text-white px-4 py-1.5 text-[0.7rem] rounded font-bold transition-colors",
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
                                let client = client.clone();
                                spawn(async move {
                                    let active_env = app_data.read().environments.iter().find(|e| e.is_active).cloned();
                                    let req_clone = req.clone();
                                    let response = send_request(client, req, active_env).await;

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
                            rsx! {
                                button {
                                    class: "bg-green-600 hover:bg-green-500 text-white px-3 py-1.5 text-[0.7rem] rounded font-bold transition-colors",
                                    onclick: move |_| {
                                        let mut ws = workspace.write();
                                        let active_id = ws.active_tab_id;
                                        if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                            let req_to_save = t.request.clone();
                                            let mut data = app_data.write();
                                            update_request_at_path(&mut data.collections, &folder, "", &req_name, req_to_save);
                                        }
                                    },
                                    "Save"
                                }
                            }
                        }
                    } else {
                        {
                            let folder_names: Vec<String> = app_data.read().collections.iter()
                                .filter_map(|item| if let CollectionItem::Folder { name: n, .. } = item { Some(n.clone()) } else { None })
                                .collect();
                            rsx! {
                                if folder_names.is_empty() {
                                    span { class: "text-xs text-slate-500 self-center", "Create a collection first" }
                                } else {
                                    input {
                                        autocorrect: "off",
                                        autocapitalize: "off",
                                        spellcheck: false,
                                        class: "bg-slate-800 border border-slate-700 text-slate-200 px-2 py-1.5 text-[0.7rem] rounded focus:outline-none focus:border-blue-500 w-32",
                                        placeholder: "Request name...",
                                        value: "{save_name}",
                                        oninput: move |evt| save_name.set(evt.value()),
                                    }
                                    select {
                                        class: "bg-slate-800 border border-slate-700 text-slate-200 px-2 py-1.5 text-[0.7rem] rounded focus:outline-none focus:border-blue-500",
                                        onchange: move |evt| save_collection.set(evt.value()),
                                        for fname in folder_names.iter() {
                                            option { value: "{fname}", "{fname}" }
                                        }
                                    }
                                    button {
                                        class: "bg-slate-700 hover:bg-slate-600 text-slate-200 px-3 py-1.5 text-[0.7rem] rounded font-bold transition-colors border border-slate-600",
                                        onclick: move |_| {
                                            let name = save_name.read().trim().to_string();
                                            if name.is_empty() { return; }
                                            let sel = save_collection.read().clone();
                                            
                                            let mut ws = workspace.write();
                                            let active_id = ws.active_tab_id;
                                            if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                let mut req = t.request.clone();
                                                req.name = name.clone();
                                                
                                                let folder_names_now: Vec<String> = app_data.read().collections.iter()
                                                    .filter_map(|i| if let CollectionItem::Folder { name: n, .. } = i { Some(n.clone()) } else { None })
                                                    .collect();
                                                let target = if sel.is_empty() {
                                                    folder_names_now.into_iter().next().unwrap_or_default()
                                                } else { sel };
                                                
                                                if target.is_empty() { return; }
                                                
                                                let mut data = app_data.write();
                                                let new_item = CollectionItem::Request(name.clone(), req.clone());
                                                if update_request_at_path(&mut data.collections, &target, "", &name, req.clone()) {
                                                    // Already exists, updated
                                                } else {
                                                    crate::engine::models::add_item_to_path(&mut data.collections, &target, "", new_item);
                                                }
                                                t.collection_ref = Some((target.clone(), name.clone()));
                                                t.request.name = name.clone();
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
                    for sub in ["Params", "Path", "Auth", "Headers", "Body"] {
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
                        "Params" => {
                            let params = tab.request.params.clone();
                            rsx! {
                                div { class: "space-y-2",
                                    for (i, (k, v)) in params.iter().enumerate() {
                                        div {
                                            key: "param-{i}",
                                            class: "flex space-x-2",
                                            input {
                                                autocorrect: "off",
                                                autocapitalize: "off",
                                                spellcheck: false,
                                                class: "bg-slate-800 border border-slate-700 text-slate-200 px-3 py-1 rounded focus:outline-none focus:border-blue-500 font-mono w-1/3",
                                                placeholder: "Key",
                                                value: "{k}",
                                                oninput: move |evt| {
                                                    let mut ws = workspace.write();
                                                    let active_id = ws.active_tab_id;
                                                    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                        t.request.params[i].0 = evt.value();
                                                        let (base, _) = split_url(&t.request.url);
                                                        t.request.url = build_url_with_params(&base, &t.request.params);
                                                    }
                                                }
                                            }
                                            input {
                                                autocorrect: "off",
                                                autocapitalize: "off",
                                                spellcheck: false,
                                                class: "bg-slate-800 border border-slate-700 text-slate-200 px-3 py-1 rounded focus:outline-none focus:border-blue-500 font-mono flex-1",
                                                placeholder: "Value",
                                                value: "{v}",
                                                oninput: move |evt| {
                                                    let mut ws = workspace.write();
                                                    let active_id = ws.active_tab_id;
                                                    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                        t.request.params[i].1 = evt.value();
                                                        let (base, _) = split_url(&t.request.url);
                                                        t.request.url = build_url_with_params(&base, &t.request.params);
                                                    }
                                                }
                                            }
                                            button {
                                                class: "text-red-400 hover:text-red-300 px-2",
                                                onclick: move |_| {
                                                    let mut ws = workspace.write();
                                                    let active_id = ws.active_tab_id;
                                                    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                        t.request.params.remove(i);
                                                        let (base, _) = split_url(&t.request.url);
                                                        t.request.url = build_url_with_params(&base, &t.request.params);
                                                    }
                                                },
                                                "✕"
                                            }
                                        }
                                    }
                                    button {
                                        class: "text-blue-400 hover:text-blue-300 text-sm mt-2",
                                        onclick: move |_| {
                                            let mut ws = workspace.write();
                                            let active_id = ws.active_tab_id;
                                            if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                t.request.params.push((String::new(), String::new()));
                                            }
                                        },
                                        "+ Add Parameter"
                                    }
                                }
                            }
                        },
                        "Path" => {
                            let path_params = tab.request.path_params.clone();
                            rsx! {
                                div { class: "space-y-2",
                                    if path_params.is_empty() {
                                        span { class: "text-xs text-slate-500", "No path parameters — use {{name}} in the URL to add one" }
                                    } else {
                                        for (i, (k, v)) in path_params.iter().enumerate() {
                                            div {
                                                key: "path-param-{i}",
                                                class: "flex space-x-2",
                                                input {
                                                    class: "bg-slate-800 border border-slate-700 text-slate-500 px-3 py-1 rounded font-mono w-1/3 cursor-not-allowed",
                                                    value: "{k}",
                                                    readonly: true,
                                                }
                                                input {
                                                    autocorrect: "off",
                                                    autocapitalize: "off",
                                                    spellcheck: false,
                                                    class: "bg-slate-800 border border-slate-700 text-slate-200 px-3 py-1 rounded focus:outline-none focus:border-blue-500 font-mono flex-1",
                                                    placeholder: "Value",
                                                    value: "{v}",
                                                    oninput: move |evt| {
                                                        let mut ws = workspace.write();
                                                        let active_id = ws.active_tab_id;
                                                        if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                            t.request.path_params[i].1 = evt.value();
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        },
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
                                                AuthType::ClientCredentials => "ClientCredentials",
                                            },
                                            onchange: move |evt| {
                                                let mut ws = workspace.write();
                                                let active_id = ws.active_tab_id;
                                                if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                    t.request.auth.auth_type = match evt.value().as_str() {
                                                        "None" => AuthType::None,
                                                        "Bearer" => AuthType::Bearer,
                                                        "Basic" => AuthType::Basic,
                                                        "ClientCredentials" => AuthType::ClientCredentials,
                                                        _ => AuthType::None,
                                                    };
                                                }
                                            },
                                            option { value: "None", "None" }
                                            option { value: "Bearer", "Bearer Token" }
                                            option { value: "Basic", "Basic Auth" }
                                            option { value: "ClientCredentials", "Client Credentials" }
                                        }
                                    }
                                    if auth.auth_type == AuthType::Bearer {
                                        div { class: "flex items-center gap-2",
                                            span { class: "text-slate-400 whitespace-nowrap", "Token:" }
                                            input {
                                                autocorrect: "off",
                                                autocapitalize: "off",
                                                spellcheck: false,
                                                class: "flex-1 bg-slate-800 border border-slate-700 text-slate-200 px-3 py-2 rounded focus:outline-none focus:border-blue-500 font-mono",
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
                                                autocorrect: "off",
                                                autocapitalize: "off",
                                                spellcheck: false,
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
                                                autocorrect: "off",
                                                autocapitalize: "off",
                                                spellcheck: false,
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
                                    } else if auth.auth_type == AuthType::ClientCredentials {
                                        div { class: "flex flex-col space-y-2",
                                            span { "Token URL:" }
                                            input {
                                                autocorrect: "off",
                                                autocapitalize: "off",
                                                spellcheck: false,
                                                placeholder: "https://auth.example.com/oauth/token",
                                                class: "bg-slate-800 border border-slate-700 text-slate-200 px-3 py-2 rounded focus:outline-none focus:border-blue-500 font-mono",
                                                value: "{auth.cc_token_url}",
                                                oninput: move |evt| {
                                                    let mut ws = workspace.write();
                                                    let active_id = ws.active_tab_id;
                                                    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                        t.request.auth.cc_token_url = evt.value();
                                                    }
                                                }
                                            }
                                            span { "Client ID:" }
                                            input {
                                                autocorrect: "off",
                                                autocapitalize: "off",
                                                spellcheck: false,
                                                placeholder: "",
                                                class: "bg-slate-800 border border-slate-700 text-slate-200 px-3 py-2 rounded focus:outline-none focus:border-blue-500 font-mono",
                                                value: "{auth.cc_client_id}",
                                                oninput: move |evt| {
                                                    let mut ws = workspace.write();
                                                    let active_id = ws.active_tab_id;
                                                    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                        t.request.auth.cc_client_id = evt.value();
                                                    }
                                                }
                                            }
                                            span { "Client Secret:" }
                                            input {
                                                autocorrect: "off",
                                                autocapitalize: "off",
                                                spellcheck: false,
                                                r#type: "password",
                                                placeholder: "",
                                                class: "bg-slate-800 border border-slate-700 text-slate-200 px-3 py-2 rounded focus:outline-none focus:border-blue-500 font-mono",
                                                value: "{auth.cc_client_secret}",
                                                oninput: move |evt| {
                                                    let mut ws = workspace.write();
                                                    let active_id = ws.active_tab_id;
                                                    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                        t.request.auth.cc_client_secret = evt.value();
                                                    }
                                                }
                                            }
                                            span { "Scope:" }
                                            input {
                                                autocorrect: "off",
                                                autocapitalize: "off",
                                                spellcheck: false,
                                                placeholder: "Optional, space-separated",
                                                class: "bg-slate-800 border border-slate-700 text-slate-200 px-3 py-2 rounded focus:outline-none focus:border-blue-500 font-mono",
                                                value: "{auth.cc_scope}",
                                                oninput: move |evt| {
                                                    let mut ws = workspace.write();
                                                    let active_id = ws.active_tab_id;
                                                    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                        t.request.auth.cc_scope = evt.value();
                                                    }
                                                }
                                            }
                                            span { "Audience:" }
                                            input {
                                                autocorrect: "off",
                                                autocapitalize: "off",
                                                spellcheck: false,
                                                placeholder: "Optional",
                                                class: "bg-slate-800 border border-slate-700 text-slate-200 px-3 py-2 rounded focus:outline-none focus:border-blue-500 font-mono",
                                                value: "{auth.cc_audience}",
                                                oninput: move |evt| {
                                                    let mut ws = workspace.write();
                                                    let active_id = ws.active_tab_id;
                                                    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                        t.request.auth.cc_audience = evt.value();
                                                    }
                                                }
                                            }
                                            span { "Client Authentication:" }
                                            select {
                                                class: "bg-slate-800 border border-slate-700 text-slate-200 px-3 py-2 rounded focus:outline-none focus:border-blue-500",
                                                value: match auth.cc_client_auth {
                                                    ClientAuthMethod::BasicHeader => "BasicHeader",
                                                    ClientAuthMethod::Body => "Body",
                                                },
                                                onchange: move |evt| {
                                                    let mut ws = workspace.write();
                                                    let active_id = ws.active_tab_id;
                                                    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                        t.request.auth.cc_client_auth = match evt.value().as_str() {
                                                            "Body" => ClientAuthMethod::Body,
                                                            _ => ClientAuthMethod::BasicHeader,
                                                        };
                                                    }
                                                },
                                                option { value: "BasicHeader", "Send as Basic Auth header" }
                                                option { value: "Body", "Send client credentials in body" }
                                            }
                                            span { class: "text-xs text-slate-500",
                                                "An access token is fetched from the token URL and sent as a Bearer token. Tokens are cached until they expire."
                                            }
                                        }
                                    }
                                }
                            }
                        },
                        "Headers" => {
                            let headers = tab.request.headers.clone();
                            let auth_active = tab.request.auth.auth_type != AuthType::None;
                            rsx! {
                                div { class: "space-y-2",
                                    for (i, (k, v)) in headers.iter().enumerate() {
                                        {
                                            let is_managed = if auth_active {
                                                let k_lower = k.to_lowercase();
                                                k_lower == "authorization" || k_lower == "authentication"
                                            } else { false };
                                            let k_clone = k.clone();
                                            let v_clone = v.clone();
                                            
                                            rsx! {
                                                div {
                                                    key: "header-{i}",
                                                    class: "flex space-x-2 group relative",
                                                    input {
                                                        autocorrect: "off",
                                                        autocapitalize: "off",
                                                        spellcheck: false,
                                                        class: format!("bg-slate-800 border border-slate-700 text-slate-200 px-3 py-1 rounded focus:outline-none focus:border-blue-500 font-mono w-1/3 {}", if is_managed { "opacity-50 cursor-not-allowed border-blue-500/30" } else { "" }),
                                                        placeholder: "Header",
                                                        value: "{k_clone}",
                                                        readonly: is_managed,
                                                        oninput: move |evt| {
                                                            let mut ws = workspace.write();
                                                            let active_id = ws.active_tab_id;
                                                            if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                                t.request.headers[i].0 = evt.value();
                                                            }
                                                        }
                                                    }
                                                    input {
                                                        autocorrect: "off",
                                                        autocapitalize: "off",
                                                        spellcheck: false,
                                                        class: format!("bg-slate-800 border border-slate-700 text-slate-200 px-3 py-1 rounded focus:outline-none focus:border-blue-500 font-mono flex-1 {}", if is_managed { "opacity-50 cursor-not-allowed border-blue-500/30" } else { "" }),
                                                        placeholder: if is_managed { "Managed by Auth tab" } else { "Value" },
                                                        value: if is_managed { "" } else { "{v_clone}" },
                                                        readonly: is_managed,
                                                        oninput: move |evt| {
                                                            let mut ws = workspace.write();
                                                            let active_id = ws.active_tab_id;
                                                            if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                                t.request.headers[i].1 = evt.value();
                                                            }
                                                        }
                                                    }
                                                    if is_managed {
                                                        div { class: "absolute left-1/3 ml-4 -top-6 bg-blue-600 text-white text-[0.6rem] px-1.5 py-0.5 rounded opacity-0 group-hover:opacity-100 transition-opacity pointer-events-none z-10",
                                                            "Managed by Auth tab"
                                                        }
                                                    }
                                                    button {
                                                        class: "text-red-400 hover:text-red-300 px-2",
                                                        onclick: move |_| {
                                                            let mut ws = workspace.write();
                                                            let active_id = ws.active_tab_id;
                                                            if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                                t.request.headers.remove(i);
                                                            }
                                                        },
                                                        "✕"
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    button {
                                        class: "text-blue-400 hover:text-blue-300 text-sm mt-2",
                                        onclick: move |_| {
                                            let mut ws = workspace.write();
                                            let active_id = ws.active_tab_id;
                                            if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                t.request.headers.push((String::new(), String::new()));
                                            }
                                        },
                                        "+ Add Header"
                                    }
                                }
                            }
                        },
                        "Body" => {
                            let current_body_type = tab.request.body.body_type.clone();
                            rsx! {
                                div { class: "h-full flex flex-col space-y-4",
                                    // Body Type Selector
                                    div { class: "flex space-x-3 text-[0.75rem] text-slate-400 pb-2 border-b border-slate-800",
                                        for bt in [
                                            (BodyType::None, "none"),
                                            (BodyType::Multipart, "form-data"),
                                            (BodyType::UrlEncoded, "x-www-form-urlencoded"),
                                            (BodyType::Raw, "raw"),
                                            (BodyType::Binary, "binary"),
                                        ] {
                                            {
                                                let is_active = current_body_type == bt.0;
                                                let bt_type = bt.0.clone();
                                                rsx! {
                                                    label { class: "flex items-center space-x-1 cursor-pointer hover:text-slate-200",
                                                        input {
                                                            type: "radio",
                                                            name: "body_type",
                                                            checked: is_active,
                                                            onchange: move |_| {
                                                                let mut ws = workspace.write();
                                                                let active_id = ws.active_tab_id;
                                                                if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                                    t.request.body.body_type = bt_type.clone();
                                                                }
                                                            }
                                                        }
                                                        span { class: if is_active { "text-blue-400 font-medium" } else { "" }, "{bt.1}" }
                                                    }
                                                }
                                            }
                                        }
                                    }

                                    // Body Content based on type
                                    match current_body_type {
                                        BodyType::None => rsx! {
                                            div { class: "flex-1 flex items-center justify-center text-slate-600 italic",
                                                "This request does not have a body"
                                            }
                                        },
                                        BodyType::Raw => {
                                            let raw_content = tab.request.body.raw_content.clone();
                                            let tab_id = tab.id;
                                            let tab_headers = tab.request.headers.clone();

                                            let (last_tab_id, user_override) = *raw_format.read();
                                            let is_json_mode = if last_tab_id == tab_id {
                                                user_override.unwrap_or_else(|| detect_json_mode(&tab_headers))
                                            } else {
                                                detect_json_mode(&tab_headers)
                                            };
                                            let highlighted = if is_json_mode {
                                                highlight_json(&raw_content)
                                            } else {
                                                String::new()
                                            };
                                            let raw_content_for_mount = raw_content.clone();

                                            rsx! {
                                                div { class: "flex-1 flex flex-col gap-2 min-h-0",
                                                    // Sub-toolbar
                                                    div { class: "flex items-center justify-between",
                                                        div { class: "flex gap-1",
                                                            button {
                                                                class: if is_json_mode {
                                                                    "px-2 py-0.5 rounded text-xs bg-blue-600/30 text-blue-400"
                                                                } else {
                                                                    "px-2 py-0.5 rounded text-xs text-slate-400 hover:text-slate-200 hover:bg-slate-700"
                                                                },
                                                                onclick: move |_| { raw_format.set((tab_id, Some(true))); },
                                                                "JSON"
                                                            }
                                                            button {
                                                                class: if !is_json_mode {
                                                                    "px-2 py-0.5 rounded text-xs bg-blue-600/30 text-blue-400"
                                                                } else {
                                                                    "px-2 py-0.5 rounded text-xs text-slate-400 hover:text-slate-200 hover:bg-slate-700"
                                                                },
                                                                onclick: move |_| { raw_format.set((tab_id, Some(false))); },
                                                                "Text"
                                                            }
                                                        }
                                                        if is_json_mode {
                                                            button {
                                                                class: "px-2 py-0.5 rounded text-xs text-slate-400 hover:text-slate-200 hover:bg-slate-700",
                                                                onclick: move |_| {
                                                                    let current = {
                                                                        let ws = workspace.read();
                                                                        let active_id = ws.active_tab_id;
                                                                        ws.tabs.iter()
                                                                            .find(|t| t.id == active_id)
                                                                            .map(|t| t.request.body.raw_content.clone())
                                                                            .unwrap_or_default()
                                                                    };
                                                                    if let Some(pretty) = beautify_json(&current) {
                                                                        let mut ws = workspace.write();
                                                                        let active_id = ws.active_tab_id;
                                                                        if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                                            t.request.body.raw_content = pretty.clone();
                                                                        }
                                                                        let js_value = serde_json::to_string(&pretty)
                                                                            .unwrap_or_else(|_| "\"\"".to_string());
                                                                        let _ = eval(&format!(
                                                                            "const ta = document.getElementById('raw-body-textarea-{tab_id}'); if (ta) ta.value = {js_value};"
                                                                        ));
                                                                    }
                                                                },
                                                                "Beautify"
                                                            }
                                                        }
                                                    }
                                                    // Editor: overlay (JSON mode) or plain textarea (Text mode)
                                                    if is_json_mode {
                                                        div {
                                                            key: "overlay-{tab_id}",
                                                            class: "relative flex-1 min-h-0 rounded border border-slate-700 bg-slate-800",
                                                            pre {
                                                                id: "raw-body-pre-{tab_id}",
                                                                class: "absolute inset-0 px-3 py-2 font-mono text-sm overflow-hidden pointer-events-none whitespace-pre-wrap break-words text-slate-200",
                                                                dangerous_inner_html: "{highlighted}"
                                                            }
                                                            textarea {
                                                                id: "raw-body-textarea-{tab_id}",
                                                                autocorrect: "off",
                                                                autocapitalize: "off",
                                                                spellcheck: false,
                                                                class: "absolute inset-0 px-3 py-2 font-mono text-sm bg-transparent text-transparent caret-white resize-none overflow-y-auto focus:outline-none z-10",
                                                                onmounted: move |_| {
                                                                    let js_value = serde_json::to_string(&raw_content_for_mount)
                                                                        .unwrap_or_else(|_| "\"\"".to_string());
                                                                    let _ = eval(&format!(
                                                                        "const ta = document.getElementById('raw-body-textarea-{tab_id}'); if (ta) ta.value = {js_value};"
                                                                    ));
                                                                },
                                                                oninput: move |evt| {
                                                                    let raw = evt.value();
                                                                    let fixed = raw
                                                                        .replace('\u{201C}', "\"")
                                                                        .replace('\u{201D}', "\"")
                                                                        .replace('\u{2018}', "'")
                                                                        .replace('\u{2019}', "'");

                                                                    {
                                                                        let mut ws = workspace.write();
                                                                        let active_id = ws.active_tab_id;
                                                                        if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                                            t.request.body.raw_content = fixed.clone();
                                                                        }
                                                                    }

                                                                    if fixed != raw {
                                                                        let js_value = serde_json::to_string(&fixed)
                                                                            .unwrap_or_else(|_| "\"\"".to_string());
                                                                        let _ = eval(&format!(
                                                                            "const ta = document.getElementById('raw-body-textarea-{tab_id}'); if (ta) {{ const pos = ta.selectionStart; ta.value = {js_value}; ta.setSelectionRange(pos, pos); }}"
                                                                        ));
                                                                    }
                                                                },
                                                                onscroll: move |_| {
                                                                    let _ = eval(&format!(r"
                                                                        const ta = document.getElementById('raw-body-textarea-{tab_id}');
                                                                        const pre = document.getElementById('raw-body-pre-{tab_id}');
                                                                        if (ta && pre) {{
                                                                            pre.scrollTop = ta.scrollTop;
                                                                            pre.scrollLeft = ta.scrollLeft;
                                                                        }}
                                                                    "));
                                                                }
                                                            }
                                                        }
                                                    } else {
                                                        textarea {
                                                            key: "text-{tab_id}",
                                                            autocorrect: "off",
                                                            autocapitalize: "off",
                                                            spellcheck: false,
                                                            class: "flex-1 min-h-0 bg-slate-800 border border-slate-700 text-slate-200 px-3 py-2 rounded focus:outline-none focus:border-blue-500 font-mono text-sm resize-none",
                                                            placeholder: "Request body (e.g. JSON)...",
                                                            onmounted: move |_| {
                                                                let js_value = serde_json::to_string(&raw_content)
                                                                    .unwrap_or_else(|_| "\"\"".to_string());
                                                                let _ = eval(&format!(
                                                                    "const ta = document.getElementById('raw-body-textarea-text-{tab_id}'); if (ta) ta.value = {js_value};"
                                                                ));
                                                            },
                                                            id: "raw-body-textarea-text-{tab_id}",
                                                            oninput: move |evt| {
                                                                let raw = evt.value();
                                                                let fixed = raw
                                                                    .replace('\u{201C}', "\"")
                                                                    .replace('\u{201D}', "\"")
                                                                    .replace('\u{2018}', "'")
                                                                    .replace('\u{2019}', "'");
                                                                {
                                                                    let mut ws = workspace.write();
                                                                    let active_id = ws.active_tab_id;
                                                                    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                                        t.request.body.raw_content = fixed.clone();
                                                                    }
                                                                }
                                                                if fixed != raw {
                                                                    let js_value = serde_json::to_string(&fixed)
                                                                        .unwrap_or_else(|_| "\"\"".to_string());
                                                                    let _ = eval(&format!(
                                                                        "const ta = document.getElementById('raw-body-textarea-text-{tab_id}'); if (ta) {{ const pos = ta.selectionStart; ta.value = {js_value}; ta.setSelectionRange(pos, pos); }}"
                                                                    ));
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        },
                                        BodyType::Multipart => {
                                            let fields = tab.request.body.multipart_fields.clone();
                                            rsx! {
                                                div { class: "space-y-2",
                                                    for (i, field) in fields.iter().enumerate() {
                                                        div {
                                                            key: "multipart-{i}",
                                                            class: "flex space-x-2 items-center",
                                                            input {
                                                                autocorrect: "off",
                                                                autocapitalize: "off",
                                                                spellcheck: false,
                                                                class: "bg-slate-800 border border-slate-700 text-slate-200 px-2 py-1 rounded focus:outline-none focus:border-blue-500 font-mono w-1/4 text-xs",
                                                                placeholder: "Key",
                                                                value: "{field.key}",
                                                                oninput: move |evt| {
                                                                    let mut ws = workspace.write();
                                                                    let active_id = ws.active_tab_id;
                                                                    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                                        t.request.body.multipart_fields[i].key = evt.value();
                                                                    }
                                                                }
                                                            }
                                                            select {
                                                                class: "bg-slate-800 border border-slate-700 text-slate-400 px-2 py-1 rounded focus:outline-none text-xs",
                                                                value: if field.is_file { "File" } else { "Text" },
                                                                onchange: move |evt| {
                                                                    let mut ws = workspace.write();
                                                                    let active_id = ws.active_tab_id;
                                                                    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                                        t.request.body.multipart_fields[i].is_file = evt.value() == "File";
                                                                        // Clear value when switching types to avoid confusion
                                                                        t.request.body.multipart_fields[i].value = String::new();
                                                                    }
                                                                },
                                                                option { value: "Text", "Text" }
                                                                option { value: "File", "File" }
                                                            }
                                                            if field.is_file {
                                                                button {
                                                                    class: "flex-1 bg-slate-800 border border-slate-700 text-slate-300 px-3 py-1 rounded hover:bg-slate-700 transition-colors text-left text-xs truncate",
                                                                    onclick: move |_| {
                                                                        let mut ws_clone = workspace.clone();
                                                                        spawn(async move {
                                                                            if let Some(handle) = rfd::AsyncFileDialog::new().pick_file().await {
                                                                                let path = handle.path().to_string_lossy().to_string();
                                                                                let mut ws = ws_clone.write();
                                                                                let active_id = ws.active_tab_id;
                                                                                if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                                                    if let Some(f) = t.request.body.multipart_fields.get_mut(i) {
                                                                                        f.value = path;
                                                                                    }
                                                                                }
                                                                            }
                                                                        });
                                                                    },
                                                                    if field.value.is_empty() { "Select File..." } else { "{field.value}" }
                                                                }
                                                            } else {
                                                                input {
                                                                    autocorrect: "off",
                                                                    autocapitalize: "off",
                                                                    spellcheck: false,
                                                                    class: "bg-slate-800 border border-slate-700 text-slate-200 px-3 py-1 rounded focus:outline-none focus:border-blue-500 font-mono flex-1 text-xs",
                                                                    placeholder: "Value",
                                                                    value: "{field.value}",
                                                                    oninput: move |evt| {
                                                                        let mut ws = workspace.write();
                                                                        let active_id = ws.active_tab_id;
                                                                        if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                                            t.request.body.multipart_fields[i].value = evt.value();
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                            button {
                                                                class: "text-red-400 hover:text-red-300 px-2",
                                                                onclick: move |_| {
                                                                    let mut ws = workspace.write();
                                                                    let active_id = ws.active_tab_id;
                                                                    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                                        t.request.body.multipart_fields.remove(i);
                                                                    }
                                                                },
                                                                "✕"
                                                            }
                                                        }
                                                    }
                                                    button {
                                                        class: "text-blue-400 hover:text-blue-300 text-xs mt-2",
                                                        onclick: move |_| {
                                                            let mut ws = workspace.write();
                                                            let active_id = ws.active_tab_id;
                                                            if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                                t.request.body.multipart_fields.push(MultipartField {
                                                                    key: String::new(),
                                                                    value: String::new(),
                                                                    is_file: false,
                                                                });
                                                            }
                                                        },
                                                        "+ Add Field"
                                                    }
                                                }
                                            }
                                        },
                                        BodyType::UrlEncoded => {
                                            let fields = tab.request.body.url_encoded_fields.clone();
                                            rsx! {
                                                div { class: "space-y-2",
                                                    for (i, (k, v)) in fields.iter().enumerate() {
                                                        div {
                                                            key: "urlencoded-{i}",
                                                            class: "flex space-x-2",
                                                            input {
                                                                autocorrect: "off",
                                                                autocapitalize: "off",
                                                                spellcheck: false,
                                                                class: "bg-slate-800 border border-slate-700 text-slate-200 px-3 py-1 rounded focus:outline-none focus:border-blue-500 font-mono w-1/3 text-xs",
                                                                placeholder: "Key",
                                                                value: "{k}",
                                                                oninput: move |evt| {
                                                                    let mut ws = workspace.write();
                                                                    let active_id = ws.active_tab_id;
                                                                    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                                        t.request.body.url_encoded_fields[i].0 = evt.value();
                                                                    }
                                                                }
                                                            }
                                                            input {
                                                                autocorrect: "off",
                                                                autocapitalize: "off",
                                                                spellcheck: false,
                                                                class: "bg-slate-800 border border-slate-700 text-slate-200 px-3 py-1 rounded focus:outline-none focus:border-blue-500 font-mono flex-1 text-xs",
                                                                placeholder: "Value",
                                                                value: "{v}",
                                                                oninput: move |evt| {
                                                                    let mut ws = workspace.write();
                                                                    let active_id = ws.active_tab_id;
                                                                    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                                        t.request.body.url_encoded_fields[i].1 = evt.value();
                                                                    }
                                                                }
                                                            }
                                                            button {
                                                                class: "text-red-400 hover:text-red-300 px-2",
                                                                onclick: move |_| {
                                                                    let mut ws = workspace.write();
                                                                    let active_id = ws.active_tab_id;
                                                                    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                                        t.request.body.url_encoded_fields.remove(i);
                                                                    }
                                                                },
                                                                "✕"
                                                            }
                                                        }
                                                    }
                                                    button {
                                                        class: "text-blue-400 hover:text-blue-300 text-xs mt-2",
                                                        onclick: move |_| {
                                                            let mut ws = workspace.write();
                                                            let active_id = ws.active_tab_id;
                                                            if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                                t.request.body.url_encoded_fields.push((String::new(), String::new()));
                                                            }
                                                        },
                                                        "+ Add Parameter"
                                                    }
                                                }
                                            }
                                        },
                                        BodyType::Binary => rsx! {
                                            div { class: "flex flex-col space-y-2",
                                                span { class: "text-xs text-slate-500", "Select a file to send as binary data" }
                                                button {
                                                    class: "bg-slate-800 border border-slate-700 text-slate-300 px-4 py-2 rounded hover:bg-slate-700 transition-colors text-left text-sm truncate font-mono",
                                                    onclick: move |_| {
                                                        let mut ws_clone = workspace.clone();
                                                        spawn(async move {
                                                            if let Some(handle) = rfd::AsyncFileDialog::new().pick_file().await {
                                                                let path = handle.path().to_string_lossy().to_string();
                                                                let mut ws = ws_clone.write();
                                                                let active_id = ws.active_tab_id;
                                                                if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                                                    t.request.body.binary_file_path = path;
                                                                }
                                                            }
                                                        });
                                                    },
                                                    if tab.request.body.binary_file_path.is_empty() { "Select File..." } else { "{tab.request.body.binary_file_path}" }
                                                }
                                            }
                                        },
                                    }
                                }
                            }
                        },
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_json_mode_matches_application_json() {
        let headers = vec![
            ("Content-Type".to_string(), "application/json".to_string()),
        ];
        assert!(detect_json_mode(&headers));
    }

    #[test]
    fn detect_json_mode_is_case_insensitive() {
        let headers = vec![
            ("content-type".to_string(), "Application/JSON; charset=utf-8".to_string()),
        ];
        assert!(detect_json_mode(&headers));
    }

    #[test]
    fn detect_json_mode_returns_false_for_other_content_types() {
        let headers = vec![
            ("Content-Type".to_string(), "text/plain".to_string()),
            ("Accept".to_string(), "application/json".to_string()),
        ];
        assert!(!detect_json_mode(&headers));
    }

    #[test]
    fn detect_json_mode_returns_false_for_empty_headers() {
        assert!(!detect_json_mode(&[]));
    }

    #[test]
    fn beautify_json_formats_compact_json() {
        let result = beautify_json(r#"{"a":1,"b":"hello"}"#).unwrap();
        assert!(result.contains("  \"a\": 1"));
        assert!(result.contains("  \"b\": \"hello\""));
    }

    #[test]
    fn beautify_json_returns_none_for_invalid_input() {
        assert!(beautify_json("not json").is_none());
        assert!(beautify_json("").is_none());
        assert!(beautify_json("{bad: json}").is_none());
    }

    #[test]
    fn beautify_json_handles_already_pretty_json() {
        let input = "{\n  \"a\": 1\n}";
        let result = beautify_json(input).unwrap();
        assert!(result.contains("\"a\": 1"));
    }
}
