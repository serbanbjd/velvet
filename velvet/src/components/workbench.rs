use crate::components::auth_editor::{AuthEdit, AuthEditor};
use crate::components::body_editor::BodyEditor;
use crate::components::capture_editor::CaptureEditor;
use crate::components::docs_editor::DocsEditor;
use crate::components::empty_state::EmptyState;
use crate::components::headers_editor::HeadersEditor;
use crate::components::inherited_auth_note::InheritedAuthNote;
use crate::components::path_params::PathParams;
use crate::components::query_params::QueryParams;
use crate::components::save_request_modal::SaveRequestModal;
use crate::components::script_editor::ScriptEditor;
use crate::components::url_bar::UrlBar;
use crate::components::variable_popover::{go_to_variable, VarHover, VariablePopover};
use crate::components::websocket_composer::WebSocketComposer;
use crate::engine::collections::{changed_elsewhere, find_request, replace_request, settle_tab};
use crate::engine::models::{
    enabled_pairs, AppData, AppView, AuthConfig, AuthType, BodyType, CollectionItem, KeyValue,
    RequestScripts, ResponseCapture, Tab, Workspace,
};
use crate::engine::networking::SendError;
use crate::engine::pipeline::{run_request, DataAccess};
use crate::engine::resolver::is_dynamic_variable;
use crate::engine::variables::{
    folder_path_for, inherited_auth_source, inherited_headers, lookup, request_auth, request_scope,
};
use crate::engine::websocket::WsState;
use crate::icons::{Info, SendIcon};
use crate::live_sockets::{self, LiveSockets};
use crate::theme;
use crate::theme::VarState;
use dioxus::core::{spawn_forever, Task};
use dioxus::prelude::*;

/// Applies `f` to the active tab, if there is one.
/// The app's data signal, for [`run_request`]: reads and writes are short
/// and never held across the request, so the UI stays editable.
#[derive(Clone, Copy)]
pub struct AppDataSignal(pub Signal<AppData>);

impl DataAccess for AppDataSignal {
    fn read<R>(&self, f: impl FnOnce(&AppData) -> R) -> R {
        f(&self.0.read())
    }
    fn write<R>(&self, f: impl FnOnce(&mut AppData) -> R) -> R {
        let mut signal = self.0;
        let mut data = signal.write();
        f(&mut data)
    }
}

pub fn update_active(mut workspace: Signal<Workspace>, f: impl FnOnce(&mut Tab)) {
    let mut ws = workspace.write();
    let active_id = ws.active_tab_id;
    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
        f(t);
    }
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

/// The sends in flight, by tab id, so Cancel can stop them. Provided by the
/// app root, so it outlives the workbench.
#[derive(Clone, Copy)]
pub struct RunningSends(pub Signal<std::collections::HashMap<usize, Task>>);

/// How many Ctrl/Cmd+Enter presses (`Workspace::send_requests`) have been
/// handled. Provided by the app root, so a press made on another page,
/// which opens the workbench, is still sent once the workbench mounts.
#[derive(Clone, Copy)]
pub struct HandledSends(pub Signal<u64>);

const SUB_TABS: [&str; 9] = [
    "Params", "Path", "Auth", "Headers", "Body", "Capture", "Scripts", "Docs", "Settings",
];

/// The sub-tabs of a WebSocket request: no body, captures or scripts, and
/// the message composer first.
const WEBSOCKET_SUB_TABS: [&str; 7] = [
    "Message", "Params", "Path", "Auth", "Headers", "Docs", "Settings",
];

#[component]
pub fn Workbench() -> Element {
    let mut workspace = use_context::<Signal<Workspace>>();
    let mut app_data = use_context::<Signal<AppData>>();
    let clients = use_context::<Signal<crate::engine::network::Clients>>();
    let mut is_save_open = use_signal(|| false);
    let mut just_saved = use_signal(|| false);
    // A WebSocket request opens on its message; an HTTP one on its params.
    let mut active_sub_tab = use_signal(|| {
        let ws = workspace.peek();
        let websocket = ws
            .tabs
            .iter()
            .any(|t| t.id == ws.active_tab_id && t.request.is_websocket());
        if websocket {
            "Message"
        } else {
            "Params"
        }
    });
    let raw_format = use_signal(|| (usize::MAX, None::<bool>));
    let ws_read = workspace.read();
    let selected_tab = ws_read
        .tabs
        .iter()
        .find(|t| t.id == ws_read.active_tab_id)
        .cloned();
    drop(ws_read);

    // "Copy as code": the active request with the auth and variables it
    // would be sent with.
    let copy_as = use_callback(move |lang: crate::engine::snippet::SnippetLanguage| {
        let ws = workspace.read();
        let Some(tab) = ws.tabs.iter().find(|t| t.id == ws.active_tab_id) else {
            return;
        };
        let app = app_data.read();
        let at = folder_path_for(&app, tab.saved_id.as_deref());
        let auth = request_auth(&app, at.as_deref(), &tab.request.auth);
        let scope = request_scope(&app, at.as_deref());
        let mut request = tab.request.clone();
        request.headers = crate::engine::variables::with_inherited_headers(
            inherited_headers(&app, at.as_deref()),
            request.headers,
        );
        let code = crate::engine::snippet::snippet(&request, &auth, scope.as_ref(), lang);
        crate::components::response_viewer::copy_to_clipboard(&code);
    });

    let mut running = use_context::<RunningSends>();
    let sockets = use_context::<LiveSockets>();
    // A WebSocket request connects, or sends its message once connected.
    let websocket_action = move |tab_id: usize| -> bool {
        let state = {
            let ws = workspace.read();
            ws.tabs
                .iter()
                .find(|t| t.id == tab_id && t.request.is_websocket())
                .map(|t| (t.request.ws_log.state, t.request.websocket.message.clone()))
        };
        match state {
            None => false,
            Some((WsState::Disconnected, _)) => {
                live_sockets::connect(workspace, app_data, clients, sockets, running, tab_id);
                true
            }
            Some((WsState::Connected, message)) => {
                if !message.trim().is_empty() {
                    live_sockets::send_message(workspace, app_data, sockets, tab_id, message);
                }
                true
            }
            Some(_) => true,
        }
    };
    let send = use_callback(move |_: ()| {
        // Not inline: the read must end before the action writes.
        let active_id = workspace.read().active_tab_id;
        if websocket_action(active_id) {
            return;
        }
        let req = {
            let mut ws = workspace.write();
            let active_id = ws.active_tab_id;
            match ws.tabs.iter_mut().find(|t| t.id == active_id) {
                Some(t) if !t.request.is_loading => {
                    t.request.is_loading = true;
                    Some((t.request.clone(), t.saved_id.clone()))
                }
                _ => None,
            }
        };
        if let Some((req, saved_id)) = req {
            let tab_id = workspace.read().active_tab_id;
            // Not tied to this component: opening Environments unmounts the
            // workbench, and the send must still finish (#117).
            let task = spawn_forever(async move {
                let outcome = run_request(
                    &AppDataSignal(app_data),
                    &clients(),
                    req,
                    saved_id.as_deref(),
                    true,
                )
                .await;
                running.0.write().remove(&tab_id);
                let mut ws = workspace.write();
                if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == tab_id) {
                    t.request.response = Some(outcome.response);
                    t.request.capture_results = outcome.capture_results;
                    t.request.script_report = outcome.report;
                    t.request.is_loading = false;
                }
            });
            running.0.write().insert(tab_id, task);
        }
    });

    // Stops the active tab's send. Whatever the scripts or captures already
    // changed stays; the tab shows that the request was cancelled.
    let cancel = use_callback(move |_: ()| {
        let tab_id = workspace.read().active_tab_id;
        let is_websocket = workspace
            .read()
            .tabs
            .iter()
            .any(|t| t.id == tab_id && t.request.is_websocket());
        if is_websocket {
            live_sockets::disconnect(workspace, sockets, running, tab_id);
            return;
        }
        if let Some(task) = running.0.write().remove(&tab_id) {
            task.cancel();
        }
        update_active(workspace, |t| {
            if t.request.is_loading {
                t.request.is_loading = false;
                t.request.response = Some(SendError::Cancelled.to_response());
            }
        });
    });

    // Saves the active tab back to its collection entry, or opens the "Save
    // to collection" dialog for a draft. Also triggered by Ctrl/Cmd+S.
    let save = use_callback(move |_: ()| {
        let saved = {
            let ws = workspace.read();
            ws.tabs.iter().find(|t| t.id == ws.active_tab_id).map(|t| {
                let mut request = t.request.clone();
                // A connection's messages stay with the tab.
                request.ws_log = Default::default();
                (t.saved_id.clone(), request)
            })
        };
        // Changed elsewhere since this tab was edited: the banner asks which
        // version to keep, and nothing is overwritten before that.
        let conflict = {
            let ws = workspace.read();
            ws.tabs
                .iter()
                .find(|t| t.id == ws.active_tab_id)
                .is_some_and(|t| changed_elsewhere(&app_data.read().collections, t))
        };
        if conflict {
            return;
        }
        match saved {
            Some((Some(id), request)) => {
                let mut data = app_data.write();
                match find_request(&data.collections, &id) {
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
    // The URL bar and the body, GraphQL and WebSocket message editors hold
    // their own text and only write it back to the tab. When the tab's
    // request is replaced under them (a newer saved version is taken), put
    // the new text in, or the next keystroke would write the old text back.
    let mut shown_revisions = use_signal(std::collections::HashMap::<usize, u64>::new);
    use_effect(move || {
        let ws = workspace.read();
        let Some(tab) = ws.tabs.iter().find(|t| t.id == ws.active_tab_id) else {
            return;
        };
        if shown_revisions.peek().get(&tab.id).copied().unwrap_or(0) == tab.revision {
            return;
        }
        shown_revisions.write().insert(tab.id, tab.revision);
        let id = tab.id;
        let request = &tab.request;
        let texts = serde_json::json!([
            [format!("url-input-{id}"), request.url],
            [format!("raw-body-textarea-{id}"), request.body.raw_content],
            [
                format!("raw-body-textarea-text-{id}"),
                request.body.raw_content
            ],
            [format!("graphql-query-{id}"), request.body.graphql_query],
            [format!("graphql-vars-{id}"), request.body.graphql_variables],
            [format!("ws-message-{id}"), request.websocket.message],
        ]);
        let _ = dioxus::document::eval(&format!(
            "for (const [id, text] of {texts}) {{ const el = document.getElementById(id); if (el && el.value !== text) el.value = text; }}"
        ));
    });
    let HandledSends(mut handled_send_requests) = use_context::<HandledSends>();
    use_effect(move || {
        let requested = workspace.read().send_requests;
        if requested != *handled_send_requests.peek() {
            handled_send_requests.set(requested);
            send.call(());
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
                        let saved_id = {
                            let ws = workspace.read();
                            ws.tabs
                                .iter()
                                .find(|t| t.id == ws.active_tab_id)
                                .and_then(|t| t.saved_id.clone())
                        };
                        let at = folder_path_for(&app_data.read(), saved_id.as_deref());
                        go_to_variable(app_data, workspace, at.as_deref(), &hit.name);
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
            EmptyState {
                icon: rsx! { SendIcon { size: 20 } },
                title: "No request open",
                hint: "Open a request from the sidebar, or press + to start a new one.",
            }
        };
    };

    let tab_id = tab.id;
    let _method = tab.request.method.clone();

    let hovered = var_hover.read().clone();
    let at = folder_path_for(&app_data.read(), tab.saved_id.as_deref());
    let url_html = {
        let data = app_data.read();
        theme::highlight_variables(
            &tab.request.url,
            |name| match lookup(&data, at.as_deref(), name) {
                _ if is_dynamic_variable(name) => VarState::Defined,
                Some(info) if info.value.is_empty() => VarState::Empty,
                Some(_) => VarState::Defined,
                None => VarState::Missing,
            },
            hovered.as_ref().map(|h| h.occurrence),
        )
    };
    let is_loading = tab.request.is_loading;
    let is_websocket = tab.request.is_websocket();
    let ws_state = is_websocket.then_some(tab.request.ws_log.state);
    let sub_tabs: &[&'static str] = if is_websocket {
        &WEBSOCKET_SUB_TABS
    } else {
        &SUB_TABS
    };
    // The picked sub-tab, or the first one when this kind of request has
    // no such tab (Body on a WebSocket, Message on HTTP).
    let picked: &'static str = *active_sub_tab.read();
    let current_sub: &'static str = if sub_tabs.contains(&picked) {
        picked
    } else if is_websocket {
        "Message"
    } else {
        "Params"
    };

    let param_count = tab.request.params.iter().filter(|p| p.enabled).count();
    let path_count = tab.request.path_params.len();
    let header_count = tab.request.headers.iter().filter(|h| h.enabled).count();
    let capture_count = tab.request.captures.len();
    let has_scripts = !tab.request.scripts.is_empty();
    let has_docs = !tab.request.description.trim().is_empty();
    let has_settings = !tab.request.settings.is_default();
    let effective_auth = request_auth(&app_data.read(), at.as_deref(), &tab.request.auth);
    let has_auth = effective_auth.auth_type != AuthType::None;
    let has_body = tab.request.body.body_type != BodyType::None;

    let is_saved = tab.saved_id.is_some();
    let is_changed_elsewhere = changed_elsewhere(&app_data.read().collections, &tab);
    let settle = move |reload: bool| {
        let data = app_data.read();
        update_active(workspace, |t| settle_tab(&data.collections, t, reload));
    };

    rsx! {
        div { class: "flex-1 flex flex-col min-h-0",
            // Request bar: method + URL, Send, Save
            UrlBar {
                // One per tab, so a curl error stays with the tab it's about.
                key: "{tab_id}",
                tab_id,
                method: tab.request.method.clone(),
                url: tab.request.url.clone(),
                url_html,
                is_loading,
                ws_state,
                is_saved,
                just_saved: *just_saved.read(),
                on_send: send,
                on_cancel: cancel,
                on_save: save,
                on_copy_as: copy_as,
            }

            if is_changed_elsewhere {
                div { class: "shrink-0 flex items-center gap-3 px-4 py-2 border-b border-amber-500/30 bg-amber-500/10 text-sm text-amber-200",
                    crate::icons::AlertCircle { size: 16, class: "shrink-0 text-amber-400" }
                    span { class: "flex-1 min-w-0",
                        "This request was changed outside this tab (by velvet-cli or in its collection folder) while you were editing it. Saving is paused until you pick a version."
                    }
                    button {
                        class: "shrink-0 px-3 py-1 rounded-md border border-amber-500/40 font-medium hover:bg-amber-500/15 transition-colors",
                        title: "Drop this tab's edits and show the request as it is saved now",
                        onclick: move |_| settle(true),
                        "Load the new version"
                    }
                    button {
                        class: "shrink-0 px-3 py-1 rounded-md border border-amber-500/40 font-medium hover:bg-amber-500/15 transition-colors",
                        title: "Keep what this tab shows. Save then replaces the other version",
                        onclick: move |_| settle(false),
                        "Keep mine"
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
                    at: at.clone(),
                    popover_hovered,
                    on_close: move |_| var_hover.set(None),
                }
            }

            // Request section tabs
            div { class: "flex items-end gap-1 px-5 border-b border-edge",
                for &sub in sub_tabs {
                    {
                        let is_active = current_sub == sub;
                        let tab_class = if is_active {
                            "border-accent text-slate-100"
                        } else {
                            "border-transparent text-slate-400 hover:text-slate-200"
                        };
                        let count = match sub {
                            "Params" => param_count,
                            "Path" => path_count,
                            "Headers" => header_count,
                            "Capture" => capture_count,
                            _ => 0,
                        };
                        let dot = match sub {
                            "Auth" => has_auth,
                            "Body" => has_body,
                            "Scripts" => has_scripts,
                            "Docs" => has_docs,
                            "Settings" => has_settings,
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
                match current_sub {
                    "Message" => rsx! {
                        WebSocketComposer {
                            key: "{tab_id}",
                            tab_id,
                            messages: tab.request.websocket.clone(),
                            connected: ws_state == Some(WsState::Connected),
                            on_send: move |text: String| live_sockets::send_message(workspace, app_data, sockets, tab_id, text),
                        }
                    },
                    "Params" => rsx! { QueryParams { params: tab.request.params.clone() } },
                    "Path" => rsx! { PathParams { path_params: tab.request.path_params.clone() } },
                    "Auth" => {
                        let inherited = request_auth(&app_data.read(), at.as_deref(), &AuthConfig::inherit());
                        let source = inherited_auth_source(&app_data.read(), at.as_deref());
                        let collection = at.as_ref().and_then(|p| p.first().copied());
                        rsx! {
                            AuthEditor {
                                auth: tab.request.auth.clone(),
                                allow_inherit: true,
                                at: at.clone(),
                                on_edit: move |f: AuthEdit| update_active(workspace, |t| f(&mut t.request.auth)),
                                InheritedAuthNote { saved: at.is_some(), source, collection, inherited }
                            }
                        }
                    },
                    "Headers" => {
                        // Headers the Auth tab sets are overridden while it is set.
                        let locked: Vec<usize> = tab.request.headers.iter().enumerate()
                            .filter(|(_, h)| h.enabled && effective_auth.overrides_header(&h.key))
                            .map(|(i, _)| i)
                            .collect();
                        // Headers the request's folders add, unless it sets them itself.
                        let from_folders: Vec<KeyValue> = inherited_headers(&app_data.read(), at.as_deref())
                            .into_iter()
                            .filter(|h| !tab.request.headers.iter().any(|o| o.enabled && o.key.trim().eq_ignore_ascii_case(h.key.trim())))
                            .collect();
                        rsx! {
                            HeadersEditor { headers: tab.request.headers.clone(), locked }
                            if !from_folders.is_empty() {
                                div { class: "mt-4 rounded-lg border border-edge bg-panel px-4 py-3 text-xs text-slate-400",
                                    div { class: "mb-2 flex items-center gap-2",
                                        Info { size: 14, class: "shrink-0" }
                                        "Also sent, from this request's folders (a header of the same name above replaces one):"
                                    }
                                    for h in from_folders {
                                        div { class: "font-mono text-slate-300 truncate", "{h.key}: {h.value}" }
                                    }
                                }
                            }
                        }
                    },
                    "Capture" => rsx! {
                        CaptureEditor {
                            captures: tab.request.captures.clone(),
                            results: tab.request.capture_results.clone(),
                            on_change: move |captures: Vec<ResponseCapture>| update_active(workspace, |t| t.request.captures = captures),
                        }
                    },
                    "Scripts" => {
                        // The folders above whose scripts run first, outermost first.
                        let with_scripts: Vec<(Vec<usize>, String)> = {
                            let data = app_data.read();
                            let path = at.clone().unwrap_or_default();
                            (1..=path.len())
                                .filter_map(|depth| match crate::engine::collections::item_at(&data.collections, &path[..depth]) {
                                    Some(CollectionItem::Folder { name, scripts, .. }) if !scripts.is_empty() => Some((path[..depth].to_vec(), name.clone())),
                                    _ => None,
                                })
                                .collect()
                        };
                        let collection_scripts = with_scripts.last().cloned().map(|(path, _)| {
                            let names = with_scripts.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>().join(", ");
                            (path, names)
                        });
                        rsx! {
                            ScriptEditor {
                                id: "{tab_id}",
                                scripts: tab.request.scripts.clone(),
                                on_change: move |scripts: RequestScripts| update_active(workspace, |t| t.request.scripts = scripts),
                                note: collection_scripts.map(|(path, name)| rsx! {
                                    div { class: "flex items-center justify-between gap-3 rounded-lg border border-edge bg-panel px-4 py-2.5 text-xs text-slate-400",
                                        span {
                                            "The scripts of "
                                            span { class: "font-semibold text-slate-200", "{name}" }
                                            " run first, before these."
                                        }
                                        button {
                                            class: "text-accent-ink hover:underline font-medium",
                                            onclick: move |_| {
                                                let mut ws = workspace.write();
                                                ws.selected_folder = Some(path.clone());
                                                ws.active_view = AppView::CollectionScripts;
                                            },
                                            "Open scripts"
                                        }
                                    }
                                }),
                            }
                        }
                    },
                    "Settings" => rsx! {
                        crate::components::request_settings::RequestSettingsEditor {
                            settings: tab.request.settings.clone(),
                        }
                    },
                    "Docs" => rsx! {
                        DocsEditor {
                            key: "{tab_id}",
                            id: "request-{tab_id}",
                            text: tab.request.description.clone(),
                            placeholder: "Describe this request in Markdown: what it does, its parameters, example responses.",
                            on_change: move |text: String| update_active(workspace, |t| t.request.description = text),
                        }
                    },
                    "Body" => rsx! {
                        BodyEditor {
                            tab_id,
                            body: tab.request.body.clone(),
                            headers: enabled_pairs(&tab.request.headers),
                            raw_format,
                        }
                    },
                    _ => rsx! { div {} },
                }
            }
        }
    }
}
