use crate::components::auth_editor::{AuthEdit, AuthEditor};
use crate::components::body_editor::BodyEditor;
use crate::components::capture_editor::CaptureEditor;
use crate::components::empty_state::EmptyState;
use crate::components::headers_editor::HeadersEditor;
use crate::components::inherited_auth_note::InheritedAuthNote;
use crate::components::path_params::PathParams;
use crate::components::query_params::QueryParams;
use crate::components::save_request_modal::SaveRequestModal;
use crate::components::script_editor::ScriptEditor;
use crate::components::url_bar::UrlBar;
use crate::components::variable_popover::{go_to_variable, VarHover, VariablePopover};
use crate::engine::capture::apply_captures;
use crate::engine::collections::{find_request, replace_request};
use crate::engine::models::{
    record_history, AppData, AppView, AuthConfig, AuthType, BodyType, CollectionItem,
    RequestScripts, ResponseCapture, ScriptReport, Tab, Workspace,
};
use crate::engine::networking::{send_request, SendError};
use crate::engine::resolver::is_dynamic_variable;
use crate::engine::scripting::{apply_changes, run_scripts_async, scripts_for, Phase, ScriptVars};
use crate::engine::variables::{collection_index_for, lookup, request_auth, request_scope};
use crate::icons::SendIcon;
use crate::theme;
use crate::theme::VarState;
use dioxus::core::{spawn_forever, Task};
use dioxus::prelude::*;

/// Applies `f` to the active tab, if there is one.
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

const SUB_TABS: [&str; 7] = [
    "Params", "Path", "Auth", "Headers", "Body", "Capture", "Scripts",
];

#[component]
pub fn Workbench() -> Element {
    let mut workspace = use_context::<Signal<Workspace>>();
    let mut app_data = use_context::<Signal<AppData>>();
    let clients = use_context::<Signal<crate::engine::network::Clients>>();
    let mut is_save_open = use_signal(|| false);
    let mut just_saved = use_signal(|| false);
    let mut active_sub_tab = use_signal(|| "Params");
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
        let collection = collection_index_for(&app, tab.saved_id.as_deref());
        let auth = request_auth(&app, collection, &tab.request.auth);
        let scope = request_scope(&app, collection);
        let code = crate::engine::snippet::snippet(&tab.request, &auth, scope.as_ref(), lang);
        crate::components::response_viewer::copy_to_clipboard(&code);
    });

    let mut running = use_context::<RunningSends>();
    let send = use_callback(move |_: ()| {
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
                let collection = collection_index_for(&app_data.read(), saved_id.as_deref());
                let mut req = req;
                // History entries have no collection, so they keep the resolved auth.
                req.auth = request_auth(&app_data.read(), collection, &req.auth);
                let mut report = ScriptReport::default();
                // History keeps the request as written: its scripts run again
                // when it is sent from there.
                let as_written = req.clone();

                // Pre-request scripts (the collection's, then the request's)
                // run on a copy of the request and variables, off the UI
                // thread; their variable changes are applied before sending.
                let mut script_error = None;
                let pre = scripts_for(&app_data.read(), collection, &req, Phase::PreRequest);
                if !pre.is_empty() {
                    let vars = ScriptVars::from_app(&app_data.read(), collection);
                    let run =
                        run_scripts_async(Phase::PreRequest, pre, req.clone(), None, vars).await;
                    let collection = collection_index_for(&app_data.read(), saved_id.as_deref());
                    apply_changes(&mut app_data.write(), collection, &run.changes);
                    if run.failed() {
                        script_error = Some(run.report.errors.join("\n"));
                    } else {
                        req = run.request;
                    }
                    report.extend(run.report);
                }

                let active_env = request_scope(&app_data.read(), collection);
                let req_clone = req.clone();
                let response = match script_error {
                    Some(error) => SendError::Script(error).to_response(),
                    None => match send_request(&clients(), req, active_env).await {
                        Ok(response) => response,
                        // Shown in the response pane as an "Error" response.
                        Err(err) => err.to_response(),
                    },
                };

                let capture_results = if req_clone.captures.is_empty() {
                    Vec::new()
                } else {
                    // Looked up again: the request may have moved while it ran.
                    let collection = collection_index_for(&app_data.read(), saved_id.as_deref());
                    apply_captures(
                        &mut app_data.write(),
                        collection,
                        &req_clone.captures,
                        &response,
                    )
                };

                // Post-response scripts, after captures so they can see and
                // override what the captures stored. Nothing to test when no
                // response arrived.
                if response.status != 0 {
                    let collection = collection_index_for(&app_data.read(), saved_id.as_deref());
                    let post = scripts_for(
                        &app_data.read(),
                        collection,
                        &req_clone,
                        Phase::PostResponse,
                    );
                    if !post.is_empty() {
                        let vars = ScriptVars::from_app(&app_data.read(), collection);
                        let run = run_scripts_async(
                            Phase::PostResponse,
                            post,
                            req_clone.clone(),
                            Some(response.clone()),
                            vars,
                        )
                        .await;
                        let collection =
                            collection_index_for(&app_data.read(), saved_id.as_deref());
                        apply_changes(&mut app_data.write(), collection, &run.changes);
                        report.extend(run.report);
                    }
                }

                record_history(&mut app_data.write().history, as_written, response.clone());

                running.0.write().remove(&tab_id);
                let mut ws = workspace.write();
                if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == tab_id) {
                    t.request.response = Some(response);
                    t.request.capture_results = capture_results;
                    t.request.script_report = report;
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
            ws.tabs
                .iter()
                .find(|t| t.id == ws.active_tab_id)
                .map(|t| (t.saved_id.clone(), t.request.clone()))
        };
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
                        let collection =
                            collection_index_for(&app_data.read(), saved_id.as_deref());
                        go_to_variable(app_data, workspace, collection, &hit.name);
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
    let collection = collection_index_for(&app_data.read(), tab.saved_id.as_deref());
    let url_html = {
        let data = app_data.read();
        theme::highlight_variables(
            &tab.request.url,
            |name| match lookup(&data, collection, name) {
                _ if is_dynamic_variable(name) => VarState::Defined,
                Some(info) if info.value.is_empty() => VarState::Empty,
                Some(_) => VarState::Defined,
                None => VarState::Missing,
            },
            hovered.as_ref().map(|h| h.occurrence),
        )
    };
    let is_loading = tab.request.is_loading;

    let param_count = tab.request.params.len();
    let path_count = tab.request.path_params.len();
    let header_count = tab.request.headers.len();
    let capture_count = tab.request.captures.len();
    let has_scripts = !tab.request.scripts.is_empty();
    let effective_auth = request_auth(&app_data.read(), collection, &tab.request.auth);
    let has_auth = effective_auth.auth_type != AuthType::None;
    let has_body = tab.request.body.body_type != BodyType::None;

    let is_saved = tab.saved_id.is_some();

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
                is_saved,
                just_saved: *just_saved.read(),
                on_send: send,
                on_cancel: cancel,
                on_save: save,
                on_copy_as: copy_as,
            }

            if *is_save_open.read() {
                SaveRequestModal { on_close: move |_| is_save_open.set(false) }
            }

            if let Some(hover) = hovered {
                VariablePopover {
                    key: "{hover.name}-{hover.occurrence}",
                    hover,
                    collection,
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
                            "Capture" => capture_count,
                            _ => 0,
                        };
                        let dot = match sub {
                            "Auth" => has_auth,
                            "Body" => has_body,
                            "Scripts" => has_scripts,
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
                    "Params" => rsx! { QueryParams { params: tab.request.params.clone() } },
                    "Path" => rsx! { PathParams { path_params: tab.request.path_params.clone() } },
                    "Auth" => {
                        let inherited = request_auth(&app_data.read(), collection, &AuthConfig::inherit());
                        let collection_name = collection.and_then(|i| match app_data.read().collections.get(i) {
                            Some(CollectionItem::Folder { name, .. }) => Some(name.clone()),
                            _ => None,
                        });
                        rsx! {
                            AuthEditor {
                                auth: tab.request.auth.clone(),
                                allow_inherit: true,
                                collection,
                                on_edit: move |f: AuthEdit| update_active(workspace, |t| f(&mut t.request.auth)),
                                InheritedAuthNote { collection_index: collection, collection_name, inherited }
                            }
                        }
                    },
                    "Headers" => {
                        // Headers the Auth tab sets are overridden while it is set.
                        let locked: Vec<usize> = tab.request.headers.iter().enumerate()
                            .filter(|(_, (k, _))| effective_auth.overrides_header(k))
                            .map(|(i, _)| i)
                            .collect();
                        rsx! { HeadersEditor { headers: tab.request.headers.clone(), locked } }
                    },
                    "Capture" => rsx! {
                        CaptureEditor {
                            captures: tab.request.captures.clone(),
                            results: tab.request.capture_results.clone(),
                            on_change: move |captures: Vec<ResponseCapture>| update_active(workspace, |t| t.request.captures = captures),
                        }
                    },
                    "Scripts" => {
                        let collection_scripts = collection.and_then(|i| match app_data.read().collections.get(i) {
                            Some(CollectionItem::Folder { name, scripts, .. }) if !scripts.is_empty() => Some((i, name.clone())),
                            _ => None,
                        });
                        rsx! {
                            ScriptEditor {
                                id: "{tab_id}",
                                scripts: tab.request.scripts.clone(),
                                on_change: move |scripts: RequestScripts| update_active(workspace, |t| t.request.scripts = scripts),
                                note: collection_scripts.map(|(index, name)| rsx! {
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
                                                ws.selected_collection_index = Some(index);
                                                ws.active_view = AppView::CollectionScripts;
                                            },
                                            "Open collection scripts"
                                        }
                                    }
                                }),
                            }
                        }
                    },
                    "Body" => rsx! {
                        BodyEditor {
                            tab_id,
                            body: tab.request.body.clone(),
                            headers: tab.request.headers.clone(),
                            raw_format,
                        }
                    },
                    _ => rsx! { div {} },
                }
            }
        }
    }
}
