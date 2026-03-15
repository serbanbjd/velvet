use dioxus::prelude::*;
use crate::engine::models::{AppData, Workspace, AppView, HttpMethod, CollectionItem, Tab, Environment};
use crate::engine::openapi::parse_openapi;
use crate::icons::*;
use crate::components::import_modal::ImportModal;

#[component]
pub fn Sidebar() -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let collections = app_data.read().collections.clone();
    let history = app_data.read().history.clone();
    let mut workspace = use_context::<Signal<Workspace>>();
    let mut is_creating_env = use_signal(|| false);
    let mut new_env_name = use_signal(|| String::new());
    let mut expanded_collections: Signal<std::collections::HashSet<String>> = use_signal(|| std::collections::HashSet::new());
    let mut is_creating_collection = use_signal(|| false);
    let mut is_importing_collection = use_signal(|| false);
    let mut new_collection_name = use_signal(|| String::new());
    let mut is_history_expanded = use_signal(|| false);
    let mut is_environments_expanded = use_signal(|| false);
    let mut menu_open_collection = use_signal(|| Option::<usize>::None);
    let mut collection_to_delete = use_signal(|| Option::<usize>::None);
    let mut is_updating_collection = use_signal(|| Option::<usize>::None);
    let mut update_error = use_signal(|| Option::<String>::None);
    let active_view = workspace.read().active_view.clone();

    let error_toast = if let Some(error) = update_error.read().as_ref() {
        rsx! {
            div {
                class: "fixed bottom-4 right-4 bg-red-600 text-white px-4 py-2 rounded-lg shadow-lg z-[100] flex items-center gap-2 animate-bounce",
                AlertCircle { size: 18 }
                span { class: "text-sm font-medium", "{error}" }
                button {
                    class: "ml-2 hover:bg-white/20 rounded p-1",
                    onclick: move |_| update_error.set(None),
                    X { size: 14 }
                }
            }
        }
    } else {
        rsx! {}
    };

    let modal = if let Some(idx_to_del) = collection_to_delete.read().clone() {
        let col_name = match collections.get(idx_to_del) {
            Some(CollectionItem::Folder { name, .. }) => name.clone(),
            _ => "Unknown".to_string(),
        };
        rsx! {
            div {
                class: "fixed inset-0 bg-slate-900/80 backdrop-blur-sm z-[60] flex items-center justify-center p-4",
                onclick: move |_| collection_to_delete.set(None),
                div {
                    class: "bg-slate-800 border border-slate-700 w-full max-w-sm rounded-xl shadow-2xl overflow-hidden flex flex-col",
                    onclick: move |e| e.stop_propagation(),
                    div { class: "p-6 flex flex-col gap-4",
                        div { class: "flex items-center gap-3 text-red-500",
                            Trash2 { size: 24 }
                            h3 { class: "font-bold text-lg text-slate-100", "Delete Collection" }
                        }
                        p { class: "text-sm text-slate-400",
                            "Are you sure you want to delete '"
                            span { class: "text-slate-200 font-medium", "{col_name}" }
                            "'? This action cannot be undone."
                        }
                    }
                    div { class: "p-4 bg-slate-800/50 border-t border-slate-700 flex justify-end gap-3",
                        button {
                            class: "px-4 py-2 text-sm font-medium text-slate-400 hover:text-slate-200 transition-colors",
                            onclick: move |_| collection_to_delete.set(None),
                            "Cancel"
                        }
                        button {
                            class: "px-4 py-2 bg-red-600 hover:bg-red-500 text-white rounded-lg text-sm font-bold transition-colors",
                            onclick: move |_| {
                                let mut data = app_data.write();
                                if idx_to_del < data.collections.len() {
                                    data.collections.remove(idx_to_del);
                                }
                                collection_to_delete.set(None);
                            },
                            "Delete"
                        }
                    }
                }
            }
        }
    } else {
        rsx! {}
    };

    rsx! {
        {modal}
        {error_toast}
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
                    div { class: "flex-1 flex items-center gap-2",
                        FolderOpen { size: 18 }
                        span { class: "text-sm font-medium", "Collections" }
                    }
                    if active_view == AppView::Collections {
                        button {
                            class: "hover:bg-white/20 p-1 rounded transition-colors flex items-center justify-center",
                            onclick: move |e| {
                                e.stop_propagation();
                                is_importing_collection.set(true);
                            },
                            title: "Import Collection",
                            Upload { size: 16 }
                        }
                    }
                }

                if active_view == AppView::Collections {
                    div { class: "mt-2 flex flex-col gap-0.5",
                        for (idx, item) in collections.iter().cloned().enumerate() {
                            match item {
                                CollectionItem::Folder { name: folder_name, items: folder_items, source_url } => {
                                    let is_exp = expanded_collections.read().contains(&folder_name);
                                    let fn_toggle = folder_name.clone();
                                    let fn_req_folder = folder_name.clone();
                                    let is_updating = is_updating_collection.read().as_ref() == Some(&idx);
                                    let current_source_url = source_url.clone();
                                    rsx! {
                                        div { class: "flex flex-col",
                                            key: "{idx}",
                                            div {
                                                class: "flex items-center gap-1.5 px-2 py-1.5 cursor-pointer rounded text-sm text-slate-300 hover:bg-slate-700/50 select-none group",
                                                onclick: move |_| {
                                                    let mut exp = expanded_collections.write();
                                                    if exp.contains(&fn_toggle) { exp.remove(&fn_toggle); } else { exp.insert(fn_toggle.clone()); }
                                                },
                                                if is_exp { ChevronDown { size: 14 } } else { ChevronRight { size: 14 } }
                                                span { class: "font-medium truncate flex-1", "{folder_name}" }
                                                div { class: "relative",
                                                    if is_updating {
                                                        div { class: "p-1 text-blue-500 animate-spin",
                                                            RotateCw { size: 14 }
                                                        }
                                                    } else {
                                                        button {
                                                            class: "opacity-0 group-hover:opacity-100 p-1 hover:bg-slate-600 rounded transition-all text-slate-400 hover:text-slate-100",
                                                            onclick: move |e| {
                                                                e.stop_propagation();
                                                                let mut current = menu_open_collection.write();
                                                                if current.as_ref() == Some(&idx) {
                                                                    *current = None;
                                                                } else {
                                                                    *current = Some(idx);
                                                                }
                                                            },
                                                            MoreVertical { size: 14 }
                                                        }
                                                    }
                                                    if menu_open_collection.read().as_ref() == Some(&idx) {
                                                        div {
                                                            class: "absolute right-0 top-full mt-1 w-32 bg-slate-800 border border-slate-700 rounded-md shadow-lg z-20 py-1",
                                                            onmouseleave: move |_| menu_open_collection.set(None),
                                                            
                                                            if let Some(url) = current_source_url.clone() {
                                                                button {
                                                                    class: "w-full text-left px-3 py-1.5 text-xs text-blue-400 hover:bg-slate-700 flex items-center gap-2",
                                                                    onclick: move |e| {
                                                                        e.stop_propagation();
                                                                        let url = url.clone();
                                                                        is_updating_collection.set(Some(idx));
                                                                        menu_open_collection.set(None);
                                                                        
                                                                        spawn(async move {
                                                                            match reqwest::get(&url).await {
                                                                                Ok(resp) => {
                                                                                    match resp.text().await {
                                                                                        Ok(text) => {
                                                                                            match parse_openapi(&text, Some(url)) {
                                                                                                Ok(new_col) => {
                                                                                                    let mut data = app_data.write();
                                                                                                    if idx < data.collections.len() {
                                                                                                        data.collections[idx] = new_col;
                                                                                                    }
                                                                                                }
                                                                                                Err(e) => {
                                                                                                    update_error.set(Some(format!("Failed to parse: {}", e)));
                                                                                                }
                                                                                            }
                                                                                        }
                                                                                        Err(e) => {
                                                                                            update_error.set(Some(format!("Failed to read: {}", e)));
                                                                                        }
                                                                                    }
                                                                                }
                                                                                Err(e) => {
                                                                                    update_error.set(Some(format!("Failed to fetch: {}", e)));
                                                                                }
                                                                            }
                                                                            is_updating_collection.set(None);
                                                                        });
                                                                    },
                                                                    RotateCw { size: 12 }
                                                                    "Update"
                                                                }
                                                            }

                                                            button {
                                                                class: "w-full text-left px-3 py-1.5 text-xs text-red-400 hover:bg-slate-700 flex items-center gap-2",
                                                                onclick: move |e| {
                                                                    e.stop_propagation();
                                                                    collection_to_delete.set(Some(idx));
                                                                    menu_open_collection.set(None);
                                                                },
                                                                Trash2 { size: 12 }
                                                                "Delete"
                                                            }
                                                        }
                                                    }
                                                }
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
                                                                let cref = (fn_req_folder.clone(), req_name.clone());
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
                    class: format!("flex items-center gap-2 px-3 py-2 cursor-pointer rounded-lg mt-2 {}", if *is_environments_expanded.read() { "bg-blue-600/20 text-white" } else { "text-slate-400 hover:text-slate-100" }),
                    onclick: move |_| {
                        is_environments_expanded.toggle();
                    },
                    Layers { size: 18 }
                    span { class: "text-sm font-medium", "Environments" }
                }

                if *is_environments_expanded.read() {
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
                                            let mut ws = workspace.write();
                                            ws.selected_env_index = Some(i);
                                            ws.active_view = AppView::Environments;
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
                    class: format!("flex items-center gap-2 px-3 py-2 cursor-pointer rounded-lg mt-4 {}", if *is_history_expanded.read() { "bg-blue-600/20 text-white" } else { "text-slate-400 hover:text-slate-100" }),
                    onclick: move |_| {
                        is_history_expanded.toggle();
                    },
                    HistoryIcon { size: 18 }
                    span { class: "text-sm font-medium", "History" }
                }

                if *is_history_expanded.read() {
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
                                    let next_id = ws.next_tab_id;
                                    ws.tabs.push(Tab { id: next_id, request: req_clone.clone(), collection_ref: None });
                                    ws.active_tab_id = next_id;
                                    ws.next_tab_id += 1;
                                    ws.active_view = AppView::Collections;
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
                                            app_data.write().collections.push(CollectionItem::Folder { name: name.clone(), items: vec![], source_url: None });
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
                                            app_data.write().collections.push(CollectionItem::Folder { name: name.clone(), items: vec![], source_url: None });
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
            if *is_environments_expanded.read() {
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
            if *is_importing_collection.read() {
                ImportModal {
                    on_close: move |_| is_importing_collection.set(false)
                }
            }
        }
    }
}
