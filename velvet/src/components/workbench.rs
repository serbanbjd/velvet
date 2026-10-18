use dioxus::prelude::*;
use dioxus::document::eval;
use crate::engine::models::{Workspace, AppData, Tab, HttpMethod, CollectionItem, AuthType, ClientAuthMethod, BodyType, MultipartField, split_url, build_url_with_params, sync_path_params};
use crate::engine::networking::send_request;
use crate::engine::variables::{lookup, request_scope};
use crate::components::variable_popover::{go_to_variable, VarHover, VariablePopover};
use crate::theme::VarState;
use crate::engine::collections::{find_folder_by_name_path, folder_items, replace_request};
use crate::components::save_request_modal::SaveRequestModal;
use crate::components::response_viewer::highlight_json;
use crate::components::kv_table::{KvTable, KvField};
use crate::icons::*;
use crate::theme;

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

/// Applies `f` to the active tab, if there is one.
fn update_active(mut workspace: Signal<Workspace>, f: impl FnOnce(&mut Tab)) {
    let mut ws = workspace.write();
    let active_id = ws.active_tab_id;
    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
        f(t);
    }
}

/// Replaces smart quotes that macOS text substitution inserts while typing.
fn straighten_quotes(raw: &str) -> String {
    raw.replace('\u{201C}', "\"")
        .replace('\u{201D}', "\"")
        .replace('\u{2018}', "'")
        .replace('\u{2019}', "'")
}

/// Keeps the highlighted overlay behind the URL input scrolled with it.
fn sync_url_overlay(tab_id: usize) {
    let _ = eval(&format!(
        "const i = document.getElementById('url-input-{tab_id}'); const o = document.getElementById('url-overlay-{tab_id}'); if (i && o) o.scrollLeft = i.scrollLeft;"
    ));
}

/// Reports which `{{variable}}` in a URL input (`id="url-input-…"`) the
/// mouse is over, and Ctrl/Cmd+clicks on one, via `dioxus.send`. Replaces
/// the handlers of a previous Workbench mount so they never pile up.
const VARIABLE_HOVER_JS: &str = r#"
const ctx = document.createElement('canvas').getContext('2d');
let last = null;
function hit(e) {
    const input = e.target;
    if (!input || !input.id || !input.id.startsWith('url-input-')) return null;
    const cs = getComputedStyle(input);
    ctx.font = `${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
    const rect = input.getBoundingClientRect();
    const pad = parseFloat(cs.paddingLeft);
    const x = e.clientX - rect.left - pad + input.scrollLeft;
    const re = /\{\{([^{}]*)\}\}/g;
    let m, n = 0;
    while ((m = re.exec(input.value))) {
        const start = ctx.measureText(input.value.slice(0, m.index)).width;
        const end = ctx.measureText(input.value.slice(0, m.index + m[0].length)).width;
        if (x >= start && x <= end) {
            return { name: m[1].trim(), occurrence: n, left: rect.left + pad + start - input.scrollLeft, top: rect.bottom };
        }
        n++;
    }
    return null;
}
if (window.__velvetVarHover) {
    document.removeEventListener('mousemove', window.__velvetVarHover.move);
    document.removeEventListener('mousedown', window.__velvetVarHover.down, true);
}
const move = (e) => {
    const h = hit(e);
    const key = h ? h.name + ':' + h.occurrence + ':' + Math.round(h.left) : null;
    if (key !== last) { last = key; dioxus.send({ kind: 'hover', hit: h }); }
};
const down = (e) => {
    if (!(e.metaKey || e.ctrlKey)) return;
    const h = hit(e);
    if (h) { e.preventDefault(); last = null; dioxus.send({ kind: 'jump', hit: h }); }
};
window.__velvetVarHover = { move, down };
document.addEventListener('mousemove', move);
document.addEventListener('mousedown', down, true);
"#;

const SUB_TABS: [&str; 5] = ["Params", "Path", "Auth", "Headers", "Body"];

const SELECT: &str = "w-full appearance-none bg-canvas border border-edge text-slate-200 rounded-md pl-3 pr-9 py-2 text-sm outline-none transition-colors focus:border-accent focus:ring-2 focus:ring-accent/20 cursor-pointer";

const SEGMENT_ON: &str = "px-3 py-1.5 rounded-md text-xs font-semibold bg-accent text-white shadow";
const SEGMENT_OFF: &str = "px-3 py-1.5 rounded-md text-xs font-medium text-slate-400 hover:text-slate-100 transition-colors";

#[component]
pub fn Workbench() -> Element {
    let mut workspace = use_context::<Signal<Workspace>>();
    let mut app_data = use_context::<Signal<AppData>>();
    let client = use_context::<reqwest::Client>();
    let mut is_save_open = use_signal(|| false);
    let mut just_saved = use_signal(|| false);
    let mut active_sub_tab = use_signal(|| "Params");
    let mut raw_format = use_signal(|| (usize::MAX, None::<bool>));
    let ws_read = workspace.read();
    let selected_tab = ws_read.tabs.iter().find(|t| t.id == ws_read.active_tab_id).cloned();
    drop(ws_read);

    let send = use_callback(move |_: ()| {
        let req = {
            let mut ws = workspace.write();
            let active_id = ws.active_tab_id;
            match ws.tabs.iter_mut().find(|t| t.id == active_id) {
                Some(t) if !t.request.is_loading => {
                    t.request.is_loading = true;
                    Some((t.request.clone(), t.collection_ref.clone()))
                }
                _ => None,
            }
        };
        if let Some((req, collection_ref)) = req {
            let tab_id = workspace.read().active_tab_id;
            let client = client.clone();
            spawn(async move {
                let active_env = request_scope(&app_data.read(), collection_ref.as_ref());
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

                let mut ws = workspace.write();
                if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == tab_id) {
                    t.request.response = Some(response);
                    t.request.is_loading = false;
                }
            });
        }
    });

    // Saves the active tab back to its collection entry, or opens the "Save
    // to collection" dialog for a draft. Also triggered by Ctrl/Cmd+S.
    let save = use_callback(move |_: ()| {
        let saved = {
            let ws = workspace.read();
            ws.tabs.iter().find(|t| t.id == ws.active_tab_id).map(|t| (t.collection_ref.clone(), t.request.clone()))
        };
        match saved {
            Some((Some((folder, name)), request)) => {
                let mut data = app_data.write();
                let saved_path = find_folder_by_name_path(&data.collections, &folder).and_then(|folder_path| {
                    let index = folder_items(&data.collections, &folder_path)?
                        .iter()
                        .position(|item| matches!(item, CollectionItem::Request(n, _) if *n == name))?;
                    let mut path = folder_path;
                    path.push(index);
                    Some(path)
                });
                match saved_path {
                    Some(path) => {
                        if replace_request(&mut data.collections, &path, request) {
                            just_saved.set(true);
                            spawn(async move {
                                tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                                just_saved.set(false);
                            });
                        }
                    }
                    // The saved entry is gone (deleted elsewhere): save it anew.
                    None => is_save_open.set(true),
                }
            }
            Some((None, _)) => is_save_open.set(true),
            None => {}
        }
    });
    let mut handled_save_requests = use_signal(|| workspace.peek().save_requests);
    use_effect(move || {
        let requested = workspace.read().save_requests;
        if requested != *handled_save_requests.peek() {
            handled_save_requests.set(requested);
            save.call(());
        }
    });

    // `{{variable}}` hover in the URL bar. The input sits on top of the
    // highlighted overlay, so a document-level listener works out which
    // variable the mouse is over from the text metrics and reports it here.
    let mut var_hover = use_signal(|| None::<VarHover>);
    let popover_hovered = use_signal(|| false);
    let mut hide_generation = use_signal(|| 0u64);
    use_hook(move || {
        spawn(async move {
            let mut listener = dioxus::document::eval(VARIABLE_HOVER_JS);
            while let Ok(message) = listener.recv::<serde_json::Value>().await {
                let hit: Option<VarHover> = serde_json::from_value(message["hit"].clone()).ok();
                match (message["kind"].as_str(), hit) {
                    (Some("jump"), Some(hit)) => {
                        var_hover.set(None);
                        let collection_ref = {
                            let ws = workspace.read();
                            ws.tabs.iter().find(|t| t.id == ws.active_tab_id).and_then(|t| t.collection_ref.clone())
                        };
                        go_to_variable(app_data, workspace, collection_ref, &hit.name);
                    }
                    (_, Some(hit)) => {
                        *hide_generation.write() += 1;
                        var_hover.set(Some(hit));
                    }
                    (_, None) => {
                        // Give the mouse a moment to reach the popover.
                        let generation = *hide_generation.peek() + 1;
                        hide_generation.set(generation);
                        spawn(async move {
                            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                            if *hide_generation.peek() == generation && !*popover_hovered.peek() {
                                var_hover.set(None);
                            }
                        });
                    }
                }
            }
        });
    });

    let Some(tab) = selected_tab else {
        return rsx! {
            div { class: "flex-1 flex items-center justify-center text-slate-500", "No tab selected" }
        };
    };

    let tab_id = tab.id;
    let method = tab.request.method.clone();
    let method_value = theme::method_label(&method);
    let method_text = theme::method_text_class(&method);
    let method_bg = theme::method_bg_class(&method);
    let hovered = var_hover.read().clone();
    let url_html = {
        let data = app_data.read();
        theme::highlight_variables(
            &tab.request.url,
            |name| match lookup(&data, tab.collection_ref.as_ref(), name) {
                Some(info) if info.value.is_empty() => VarState::Empty,
                Some(_) => VarState::Defined,
                None => VarState::Missing,
            },
            hovered.as_ref().map(|h| h.occurrence),
        )
    };
    let popover_collection_ref = tab.collection_ref.clone();
    let is_loading = tab.request.is_loading;

    let param_count = tab.request.params.len();
    let path_count = tab.request.path_params.len();
    let header_count = tab.request.headers.len();
    let has_auth = tab.request.auth.auth_type != AuthType::None;
    let has_body = tab.request.body.body_type != BodyType::None;

    let is_saved = tab.collection_ref.is_some();

    rsx! {
        div { class: "flex-1 flex flex-col min-h-0",
            // Request bar: method + URL, Send, Save
            div { class: "flex items-stretch gap-2 px-5 pt-4 pb-3",
                div { class: "flex-1 flex items-stretch h-10 min-w-0 rounded-lg border border-edge bg-raised transition-colors focus-within:border-accent focus-within:ring-2 focus-within:ring-accent/20",
                    div { class: "relative shrink-0 border-r border-edge rounded-l-lg {method_bg}",
                        select {
                            class: "h-full appearance-none bg-transparent pl-3 pr-8 font-mono text-sm font-bold outline-none cursor-pointer {method_text}",
                            value: method_value,
                            onchange: move |evt| {
                                update_active(workspace, |t| {
                                    t.request.method = match evt.value().as_str() {
                                        "GET" => HttpMethod::GET,
                                        "POST" => HttpMethod::POST,
                                        "PUT" => HttpMethod::PUT,
                                        "DELETE" => HttpMethod::DELETE,
                                        "PATCH" => HttpMethod::PATCH,
                                        _ => HttpMethod::GET,
                                    };
                                });
                            },
                            for m in ["GET", "POST", "PUT", "PATCH", "DELETE"] {
                                option { key: "{m}", value: "{m}", class: "bg-raised text-slate-200", "{m}" }
                            }
                        }
                        ChevronDown { size: 14, class: "absolute right-2.5 top-1/2 -translate-y-1/2 pointer-events-none {method_text}" }
                    }
                    div { class: "relative flex-1 min-w-0",
                        div {
                            id: "url-overlay-{tab_id}",
                            class: "absolute inset-0 flex items-center px-3 font-mono text-sm text-slate-200 whitespace-pre overflow-hidden pointer-events-none",
                            dangerous_inner_html: "{url_html} "
                        }
                        input {
                            id: "url-input-{tab_id}",
                            autocorrect: "off",
                            autocapitalize: "off",
                            spellcheck: false,
                            class: "absolute inset-0 w-full h-full bg-transparent px-3 font-mono text-sm text-transparent caret-slate-100 placeholder:text-slate-500 outline-none",
                            placeholder: "Enter a URL, e.g. {{{{base_url}}}}/users",
                            value: "{tab.request.url}",
                            oninput: move |evt| {
                                let new_url = evt.value();
                                let (_, new_params) = split_url(&new_url);
                                update_active(workspace, |t| {
                                    t.request.path_params = sync_path_params(&new_url, &t.request.path_params);
                                    t.request.url = new_url;
                                    t.request.params = new_params;
                                });
                                sync_url_overlay(tab_id);
                            },
                            onkeydown: move |evt| {
                                if evt.key() == Key::Enter {
                                    send.call(());
                                }
                            },
                            onkeyup: move |_| sync_url_overlay(tab_id),
                            onscroll: move |_| sync_url_overlay(tab_id),
                            onclick: move |_| sync_url_overlay(tab_id),
                        }
                    }
                }

                button {
                    class: "{theme::BUTTON_PRIMARY} h-10 px-5 min-w-[104px]",
                    disabled: is_loading,
                    onclick: move |_| send.call(()),
                    if is_loading {
                        span { class: "size-4 rounded-full border-2 border-white/30 border-t-white animate-spin" }
                        "Sending"
                    } else {
                        "Send"
                        SendIcon { size: 16 }
                    }
                }

                button {
                    class: "{theme::BUTTON_SECONDARY} h-10",
                    title: if is_saved { "Save changes to the collection (Ctrl/Cmd+S)" } else { "Save to a collection (Ctrl/Cmd+S)" },
                    onclick: move |_| save.call(()),
                    if *just_saved.read() {
                        "Saved"
                        Check { size: 16, class: "text-emerald-400" }
                    } else {
                        "Save"
                        SaveIcon { size: 16 }
                    }
                }
            }

            if *is_save_open.read() {
                SaveRequestModal { on_close: move |_| is_save_open.set(false) }
            }

            if let Some(hover) = hovered {
                VariablePopover {
                    key: "{hover.name}-{hover.occurrence}",
                    hover,
                    collection_ref: popover_collection_ref,
                    popover_hovered,
                    on_close: move |_| var_hover.set(None),
                }
            }

            // Request section tabs
            div { class: "flex items-end gap-1 px-5 border-b border-edge",
                for sub in SUB_TABS {
                    {
                        let is_active = *active_sub_tab.read() == sub;
                        let tab_class = if is_active {
                            "border-accent text-slate-100"
                        } else {
                            "border-transparent text-slate-400 hover:text-slate-200"
                        };
                        let count = match sub {
                            "Params" => param_count,
                            "Path" => path_count,
                            "Headers" => header_count,
                            _ => 0,
                        };
                        let dot = match sub {
                            "Auth" => has_auth,
                            "Body" => has_body,
                            _ => false,
                        };
                        rsx! {
                            button {
                                key: "{sub}",
                                class: "flex items-center gap-2 px-3 pb-2.5 pt-1 -mb-px border-b-2 text-sm font-medium transition-colors {tab_class}",
                                onclick: move |_| active_sub_tab.set(sub),
                                "{sub}"
                                if count > 0 {
                                    span { class: if is_active { "px-1.5 min-w-5 text-center rounded-full bg-accent/20 text-accent-ink text-[11px] font-semibold tabular-nums" } else { "px-1.5 min-w-5 text-center rounded-full bg-raised text-slate-400 text-[11px] font-semibold tabular-nums" },
                                        "{count}"
                                    }
                                }
                                if dot {
                                    span { class: "size-1.5 rounded-full bg-accent" }
                                }
                            }
                        }
                    }
                }
            }

            div { class: "flex-1 min-h-0 overflow-y-auto px-5 py-4 text-sm text-slate-400",
                match *active_sub_tab.read() {
                    "Params" => {
                        let params = tab.request.params.clone();
                        rsx! {
                            div { class: "flex flex-col gap-3",
                                div { class: theme::SECTION_LABEL, "Query parameters" }
                                KvTable {
                                    rows: params,
                                    add_label: "Add parameter",
                                    on_edit: move |(i, field, value): (usize, KvField, String)| {
                                        update_active(workspace, |t| {
                                            match field {
                                                KvField::Key => t.request.params[i].0 = value,
                                                KvField::Value => t.request.params[i].1 = value,
                                            }
                                            let (base, _) = split_url(&t.request.url);
                                            t.request.url = build_url_with_params(&base, &t.request.params);
                                        });
                                    },
                                    on_remove: move |i: usize| {
                                        update_active(workspace, |t| {
                                            t.request.params.remove(i);
                                            let (base, _) = split_url(&t.request.url);
                                            t.request.url = build_url_with_params(&base, &t.request.params);
                                        });
                                    },
                                    on_add: move |_| {
                                        update_active(workspace, |t| t.request.params.push((String::new(), String::new())));
                                    },
                                }
                            }
                        }
                    },
                    "Path" => {
                        let path_params = tab.request.path_params.clone();
                        rsx! {
                            div { class: "flex flex-col gap-3",
                                div { class: theme::SECTION_LABEL, "Path variables" }
                                KvTable {
                                    rows: path_params,
                                    readonly_keys: true,
                                    empty_note: "No path variables. Use {{{{name}}}} in the URL path to add one.",
                                    on_edit: move |(i, field, value): (usize, KvField, String)| {
                                        if field == KvField::Value {
                                            update_active(workspace, |t| t.request.path_params[i].1 = value);
                                        }
                                    },
                                }
                            }
                        }
                    },
                    "Auth" => {
                        let auth = tab.request.auth.clone();
                        rsx! {
                            div { class: "grid grid-cols-[180px_minmax(0,1fr)] gap-x-6 gap-y-4 items-center max-w-3xl",
                                span { class: "text-slate-300 font-medium", "Type" }
                                div { class: "relative max-w-xs",
                                    select {
                                        class: SELECT,
                                        value: match auth.auth_type {
                                            AuthType::None => "None",
                                            AuthType::Bearer => "Bearer",
                                            AuthType::Basic => "Basic",
                                            AuthType::ClientCredentials => "ClientCredentials",
                                        },
                                        onchange: move |evt| {
                                            update_active(workspace, |t| {
                                                t.request.auth.auth_type = match evt.value().as_str() {
                                                    "Bearer" => AuthType::Bearer,
                                                    "Basic" => AuthType::Basic,
                                                    "ClientCredentials" => AuthType::ClientCredentials,
                                                    _ => AuthType::None,
                                                };
                                            });
                                        },
                                        option { value: "None", "No Auth" }
                                        option { value: "Bearer", "Bearer Token" }
                                        option { value: "Basic", "Basic Auth" }
                                        option { value: "ClientCredentials", "OAuth 2.0 Client Credentials" }
                                    }
                                    ChevronDown { size: 14, class: "absolute right-3 top-1/2 -translate-y-1/2 pointer-events-none text-slate-400" }
                                }
                                match auth.auth_type {
                                    AuthType::None => rsx! {
                                        span {}
                                        p { class: "text-slate-500", "This request does not use any authorization." }
                                    },
                                    AuthType::Bearer => rsx! {
                                        span { class: "text-slate-300 font-medium", "Token" }
                                        input {
                                            autocorrect: "off",
                                            autocapitalize: "off",
                                            spellcheck: false,
                                            class: theme::INPUT_MONO,
                                            placeholder: "{{{{token}}}}",
                                            value: "{auth.bearer_token}",
                                            oninput: move |evt| update_active(workspace, |t| t.request.auth.bearer_token = evt.value()),
                                        }
                                    },
                                    AuthType::Basic => rsx! {
                                        span { class: "text-slate-300 font-medium", "Username" }
                                        input {
                                            autocorrect: "off",
                                            autocapitalize: "off",
                                            spellcheck: false,
                                            class: theme::INPUT_MONO,
                                            value: "{auth.basic_username}",
                                            oninput: move |evt| update_active(workspace, |t| t.request.auth.basic_username = evt.value()),
                                        }
                                        span { class: "text-slate-300 font-medium", "Password" }
                                        input {
                                            autocorrect: "off",
                                            autocapitalize: "off",
                                            spellcheck: false,
                                            r#type: "password",
                                            class: theme::INPUT_MONO,
                                            value: "{auth.basic_password}",
                                            oninput: move |evt| update_active(workspace, |t| t.request.auth.basic_password = evt.value()),
                                        }
                                    },
                                    AuthType::ClientCredentials => rsx! {
                                        span { class: "text-slate-300 font-medium", "Token URL" }
                                        input {
                                            autocorrect: "off",
                                            autocapitalize: "off",
                                            spellcheck: false,
                                            placeholder: "https://auth.example.com/oauth/token",
                                            class: theme::INPUT_MONO,
                                            value: "{auth.cc_token_url}",
                                            oninput: move |evt| update_active(workspace, |t| t.request.auth.cc_token_url = evt.value()),
                                        }
                                        span { class: "text-slate-300 font-medium", "Client ID" }
                                        input {
                                            autocorrect: "off",
                                            autocapitalize: "off",
                                            spellcheck: false,
                                            class: theme::INPUT_MONO,
                                            value: "{auth.cc_client_id}",
                                            oninput: move |evt| update_active(workspace, |t| t.request.auth.cc_client_id = evt.value()),
                                        }
                                        span { class: "text-slate-300 font-medium", "Client Secret" }
                                        input {
                                            autocorrect: "off",
                                            autocapitalize: "off",
                                            spellcheck: false,
                                            r#type: "password",
                                            class: theme::INPUT_MONO,
                                            value: "{auth.cc_client_secret}",
                                            oninput: move |evt| update_active(workspace, |t| t.request.auth.cc_client_secret = evt.value()),
                                        }
                                        span { class: "text-slate-300 font-medium", "Scope" }
                                        input {
                                            autocorrect: "off",
                                            autocapitalize: "off",
                                            spellcheck: false,
                                            placeholder: "Optional, space-separated",
                                            class: theme::INPUT_MONO,
                                            value: "{auth.cc_scope}",
                                            oninput: move |evt| update_active(workspace, |t| t.request.auth.cc_scope = evt.value()),
                                        }
                                        span { class: "text-slate-300 font-medium", "Audience" }
                                        input {
                                            autocorrect: "off",
                                            autocapitalize: "off",
                                            spellcheck: false,
                                            placeholder: "Optional",
                                            class: theme::INPUT_MONO,
                                            value: "{auth.cc_audience}",
                                            oninput: move |evt| update_active(workspace, |t| t.request.auth.cc_audience = evt.value()),
                                        }
                                        span { class: "text-slate-300 font-medium", "Client authentication" }
                                        div { class: "relative max-w-sm",
                                            select {
                                                class: SELECT,
                                                value: match auth.cc_client_auth {
                                                    ClientAuthMethod::BasicHeader => "BasicHeader",
                                                    ClientAuthMethod::Body => "Body",
                                                },
                                                onchange: move |evt| {
                                                    update_active(workspace, |t| {
                                                        t.request.auth.cc_client_auth = match evt.value().as_str() {
                                                            "Body" => ClientAuthMethod::Body,
                                                            _ => ClientAuthMethod::BasicHeader,
                                                        };
                                                    });
                                                },
                                                option { value: "BasicHeader", "Send as Basic Auth header" }
                                                option { value: "Body", "Send client credentials in body" }
                                            }
                                            ChevronDown { size: 14, class: "absolute right-3 top-1/2 -translate-y-1/2 pointer-events-none text-slate-400" }
                                        }
                                        span {}
                                        p { class: "flex items-start gap-2 text-xs text-slate-500",
                                            Info { size: 14, class: "shrink-0 mt-px" }
                                            "An access token is fetched from the token URL and sent as a Bearer token. Tokens are cached until they expire."
                                        }
                                    },
                                }
                            }
                        }
                    },
                    "Headers" => {
                        let headers = tab.request.headers.clone();
                        let auth_active = tab.request.auth.auth_type != AuthType::None;
                        // Authorization headers are overridden by the Auth tab while it is set.
                        let locked: Vec<usize> = if auth_active {
                            headers.iter().enumerate()
                                .filter(|(_, (k, _))| {
                                    let k_lower = k.to_lowercase();
                                    k_lower == "authorization" || k_lower == "authentication"
                                })
                                .map(|(i, _)| i)
                                .collect()
                        } else {
                            Vec::new()
                        };
                        rsx! {
                            div { class: "flex flex-col gap-3",
                                div { class: theme::SECTION_LABEL, "Headers" }
                                KvTable {
                                    rows: headers,
                                    key_label: "Header",
                                    add_label: "Add header",
                                    locked_rows: locked,
                                    locked_note: "Managed by the Auth tab",
                                    on_edit: move |(i, field, value): (usize, KvField, String)| {
                                        update_active(workspace, |t| match field {
                                            KvField::Key => t.request.headers[i].0 = value,
                                            KvField::Value => t.request.headers[i].1 = value,
                                        });
                                    },
                                    on_remove: move |i: usize| update_active(workspace, |t| { t.request.headers.remove(i); }),
                                    on_add: move |_| update_active(workspace, |t| t.request.headers.push((String::new(), String::new()))),
                                }
                            }
                        }
                    },
                    "Body" => {
                        let current_body_type = tab.request.body.body_type.clone();
                        rsx! {
                            div { class: "h-full flex flex-col gap-4",
                                div { class: "flex items-center gap-1 p-1 rounded-lg bg-panel border border-edge self-start",
                                    for (bt, label) in [
                                        (BodyType::None, "None"),
                                        (BodyType::Raw, "Raw"),
                                        (BodyType::Multipart, "Form Data"),
                                        (BodyType::UrlEncoded, "URL Encoded"),
                                        (BodyType::Binary, "Binary"),
                                    ] {
                                        {
                                            let is_active = current_body_type == bt;
                                            rsx! {
                                                button {
                                                    key: "{label}",
                                                    class: if is_active { SEGMENT_ON } else { SEGMENT_OFF },
                                                    onclick: move |_| {
                                                        let bt = bt.clone();
                                                        update_active(workspace, |t| t.request.body.body_type = bt);
                                                    },
                                                    "{label}"
                                                }
                                            }
                                        }
                                    }
                                }

                                match current_body_type {
                                    BodyType::None => rsx! {
                                        div { class: "flex-1 flex flex-col items-center justify-center gap-2 text-slate-500",
                                            Inbox { size: 28, class: "text-slate-600" }
                                            "This request does not have a body"
                                        }
                                    },
                                    BodyType::Raw => {
                                        let raw_content = tab.request.body.raw_content.clone();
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
                                            div { class: "flex-1 flex flex-col min-h-[200px] rounded-lg border border-edge bg-panel overflow-hidden focus-within:border-accent/60",
                                                // Sub-toolbar
                                                div { class: "flex items-center justify-between px-2 py-1.5 border-b border-edge bg-raised/60",
                                                    div { class: "flex gap-1",
                                                        button {
                                                            class: if is_json_mode { SEGMENT_ON } else { SEGMENT_OFF },
                                                            onclick: move |_| { raw_format.set((tab_id, Some(true))); },
                                                            "JSON"
                                                        }
                                                        button {
                                                            class: if !is_json_mode { SEGMENT_ON } else { SEGMENT_OFF },
                                                            onclick: move |_| { raw_format.set((tab_id, Some(false))); },
                                                            "Text"
                                                        }
                                                    }
                                                    if is_json_mode {
                                                        button {
                                                            class: "flex items-center gap-1.5 px-2.5 py-1 rounded-md text-xs font-medium text-slate-400 hover:text-slate-100 hover:bg-hover transition-colors",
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
                                                                    update_active(workspace, |t| t.request.body.raw_content = pretty.clone());
                                                                    let js_value = serde_json::to_string(&pretty)
                                                                        .unwrap_or_else(|_| "\"\"".to_string());
                                                                    let _ = eval(&format!(
                                                                        "const ta = document.getElementById('raw-body-textarea-{tab_id}'); if (ta) ta.value = {js_value};"
                                                                    ));
                                                                }
                                                            },
                                                            CodeIcon { size: 14 }
                                                            "Beautify"
                                                        }
                                                    }
                                                }
                                                // Editor: overlay (JSON mode) or plain textarea (Text mode)
                                                if is_json_mode {
                                                    div {
                                                        key: "overlay-{tab_id}",
                                                        class: "relative flex-1 min-h-0",
                                                        pre {
                                                            id: "raw-body-pre-{tab_id}",
                                                            class: "absolute inset-0 px-4 py-3 font-mono text-[13px] leading-relaxed overflow-hidden pointer-events-none whitespace-pre-wrap break-words text-slate-300",
                                                            dangerous_inner_html: "{highlighted}"
                                                        }
                                                        textarea {
                                                            id: "raw-body-textarea-{tab_id}",
                                                            autocorrect: "off",
                                                            autocapitalize: "off",
                                                            spellcheck: false,
                                                            class: "absolute inset-0 px-4 py-3 font-mono text-[13px] leading-relaxed bg-transparent text-transparent caret-slate-100 resize-none overflow-y-auto outline-none z-10",
                                                            onmounted: move |_| {
                                                                let js_value = serde_json::to_string(&raw_content_for_mount)
                                                                    .unwrap_or_else(|_| "\"\"".to_string());
                                                                let _ = eval(&format!(
                                                                    "const ta = document.getElementById('raw-body-textarea-{tab_id}'); if (ta) ta.value = {js_value};"
                                                                ));
                                                            },
                                                            oninput: move |evt| {
                                                                let raw = evt.value();
                                                                let fixed = straighten_quotes(&raw);
                                                                update_active(workspace, |t| t.request.body.raw_content = fixed.clone());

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
                                                        id: "raw-body-textarea-text-{tab_id}",
                                                        autocorrect: "off",
                                                        autocapitalize: "off",
                                                        spellcheck: false,
                                                        class: "flex-1 min-h-0 bg-transparent text-slate-200 px-4 py-3 outline-none font-mono text-[13px] leading-relaxed resize-none placeholder:text-slate-600",
                                                        placeholder: "Request body…",
                                                        onmounted: move |_| {
                                                            let js_value = serde_json::to_string(&raw_content)
                                                                .unwrap_or_else(|_| "\"\"".to_string());
                                                            let _ = eval(&format!(
                                                                "const ta = document.getElementById('raw-body-textarea-text-{tab_id}'); if (ta) ta.value = {js_value};"
                                                            ));
                                                        },
                                                        oninput: move |evt| {
                                                            let raw = evt.value();
                                                            let fixed = straighten_quotes(&raw);
                                                            update_active(workspace, |t| t.request.body.raw_content = fixed.clone());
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
                                            div { class: "rounded-lg border border-edge bg-panel overflow-hidden",
                                                div { class: "grid grid-cols-[minmax(0,2fr)_96px_minmax(0,3fr)_40px] border-b border-edge bg-raised/60 text-xs font-medium text-slate-400",
                                                    div { class: "px-4 py-2", "Key" }
                                                    div { class: "px-4 py-2 border-l border-edge-soft", "Type" }
                                                    div { class: "px-4 py-2 border-l border-edge-soft", "Value" }
                                                    div {}
                                                }
                                                for (i, field) in fields.iter().enumerate() {
                                                    div {
                                                        key: "multipart-{i}",
                                                        class: "grid grid-cols-[minmax(0,2fr)_96px_minmax(0,3fr)_40px] items-center border-b border-edge-soft group hover:bg-raised/40 transition-colors",
                                                        div { class: "px-1 py-0.5",
                                                            input {
                                                                autocorrect: "off",
                                                                autocapitalize: "off",
                                                                spellcheck: false,
                                                                class: theme::CELL_INPUT,
                                                                placeholder: "Key",
                                                                value: "{field.key}",
                                                                oninput: move |evt| update_active(workspace, |t| t.request.body.multipart_fields[i].key = evt.value()),
                                                            }
                                                        }
                                                        div { class: "px-1 py-0.5 border-l border-edge-soft relative",
                                                            select {
                                                                class: "w-full appearance-none bg-transparent text-slate-300 pl-3 pr-6 py-2.5 text-sm outline-none cursor-pointer",
                                                                value: if field.is_file { "File" } else { "Text" },
                                                                onchange: move |evt| {
                                                                    update_active(workspace, |t| {
                                                                        t.request.body.multipart_fields[i].is_file = evt.value() == "File";
                                                                        // Clear value when switching types to avoid confusion
                                                                        t.request.body.multipart_fields[i].value = String::new();
                                                                    });
                                                                },
                                                                option { value: "Text", "Text" }
                                                                option { value: "File", "File" }
                                                            }
                                                            ChevronDown { size: 12, class: "absolute right-2 top-1/2 -translate-y-1/2 pointer-events-none text-slate-500" }
                                                        }
                                                        div { class: "px-1 py-0.5 border-l border-edge-soft",
                                                            if field.is_file {
                                                                button {
                                                                    class: "w-full flex items-center gap-2 px-3 py-2 rounded text-left text-sm font-mono truncate text-slate-300 hover:bg-hover transition-colors",
                                                                    onclick: move |_| {
                                                                        spawn(async move {
                                                                            if let Some(handle) = rfd::AsyncFileDialog::new().pick_file().await {
                                                                                let path = handle.path().to_string_lossy().to_string();
                                                                                update_active(workspace, |t| {
                                                                                    if let Some(f) = t.request.body.multipart_fields.get_mut(i) {
                                                                                        f.value = path;
                                                                                    }
                                                                                });
                                                                            }
                                                                        });
                                                                    },
                                                                    Upload { size: 14, class: "shrink-0 text-slate-500" }
                                                                    span { class: "truncate", if field.value.is_empty() { "Select file…" } else { "{field.value}" } }
                                                                }
                                                            } else {
                                                                input {
                                                                    autocorrect: "off",
                                                                    autocapitalize: "off",
                                                                    spellcheck: false,
                                                                    class: theme::CELL_INPUT,
                                                                    placeholder: "Value",
                                                                    value: "{field.value}",
                                                                    oninput: move |evt| update_active(workspace, |t| t.request.body.multipart_fields[i].value = evt.value()),
                                                                }
                                                            }
                                                        }
                                                        button {
                                                            class: "mx-auto p-1.5 rounded text-slate-500 hover:text-rose-400 hover:bg-rose-500/10 opacity-0 group-hover:opacity-100 transition",
                                                            title: "Remove",
                                                            onclick: move |_| update_active(workspace, |t| { t.request.body.multipart_fields.remove(i); }),
                                                            Trash2 { size: 14 }
                                                        }
                                                    }
                                                }
                                                button {
                                                    class: "w-full flex items-center gap-2 px-4 py-2.5 text-sm text-slate-500 hover:text-accent-ink hover:bg-raised/40 transition-colors",
                                                    onclick: move |_| {
                                                        update_active(workspace, |t| {
                                                            t.request.body.multipart_fields.push(MultipartField {
                                                                key: String::new(),
                                                                value: String::new(),
                                                                is_file: false,
                                                            });
                                                        });
                                                    },
                                                    Plus { size: 14 }
                                                    "Add field"
                                                }
                                            }
                                        }
                                    },
                                    BodyType::UrlEncoded => {
                                        let fields = tab.request.body.url_encoded_fields.clone();
                                        rsx! {
                                            KvTable {
                                                rows: fields,
                                                add_label: "Add field",
                                                on_edit: move |(i, field, value): (usize, KvField, String)| {
                                                    update_active(workspace, |t| match field {
                                                        KvField::Key => t.request.body.url_encoded_fields[i].0 = value,
                                                        KvField::Value => t.request.body.url_encoded_fields[i].1 = value,
                                                    });
                                                },
                                                on_remove: move |i: usize| update_active(workspace, |t| { t.request.body.url_encoded_fields.remove(i); }),
                                                on_add: move |_| update_active(workspace, |t| t.request.body.url_encoded_fields.push((String::new(), String::new()))),
                                            }
                                        }
                                    },
                                    BodyType::Binary => rsx! {
                                        button {
                                            class: "flex flex-col items-center justify-center gap-3 py-10 rounded-lg border-2 border-dashed border-edge hover:border-accent/60 hover:bg-accent/5 transition-colors",
                                            onclick: move |_| {
                                                spawn(async move {
                                                    if let Some(handle) = rfd::AsyncFileDialog::new().pick_file().await {
                                                        let path = handle.path().to_string_lossy().to_string();
                                                        update_active(workspace, |t| t.request.body.binary_file_path = path);
                                                    }
                                                });
                                            },
                                            div { class: "size-12 rounded-full bg-accent/15 text-accent flex items-center justify-center",
                                                Upload { size: 22 }
                                            }
                                            if tab.request.body.binary_file_path.is_empty() {
                                                span { class: "text-slate-200 font-medium", "Select a file to send" }
                                                span { class: "text-xs text-slate-500", "The file's bytes are sent as the request body" }
                                            } else {
                                                span { class: "text-slate-200 font-mono text-sm break-all px-6", "{tab.request.body.binary_file_path}" }
                                                span { class: "text-xs text-slate-500", "Click to choose a different file" }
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
