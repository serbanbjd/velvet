use dioxus::prelude::*;
use crate::engine::models::{AppData, Workspace, AppView, HttpMethod, CollectionItem, Environment, switch_workspace, create_workspace, rename_folder_at_index_path, delete_folder_at_index_path, get_folder_name_at_index_path};
use crate::engine::openapi::parse_openapi;
use crate::icons::*;
use crate::components::import_modal::ImportModal;
use crate::components::collection_modal::CollectionModal;
use crate::components::environment_modal::EnvironmentModal;
use crate::engine::models::{RequestState, add_item_to_path};

#[component]
pub fn Sidebar(on_resize: EventHandler<MouseEvent>) -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let collections = app_data.read().collections.clone();
    let history = app_data.read().history.clone();
    let active_workspace_name = app_data.read().active_workspace_name.clone();
    let other_workspaces_list = app_data.read().other_workspaces.clone();
    let mut workspace = use_context::<Signal<Workspace>>();
    let mut ws_dropdown_open = use_signal(|| false);
    let mut is_creating_workspace = use_signal(|| false);
    let mut new_workspace_name = use_signal(|| String::new());
    let mut is_creating_env = use_signal(|| false);
    let mut expanded_collections: Signal<std::collections::HashSet<String>> = use_signal(|| std::collections::HashSet::new());
    let mut is_creating_collection = use_signal(|| false);
    let mut is_collection_menu_open = use_signal(|| false);
    let mut is_environment_menu_open = use_signal(|| false);
    let mut is_importing_collection = use_signal(|| false);
    let mut is_history_expanded = use_signal(|| false);
    let mut is_environments_expanded = use_signal(|| false);
    let menu_open_collection = use_signal(|| Option::<String>::None);
    let mut folder_to_delete = use_signal(|| Option::<Vec<usize>>::None);
    let mut renaming_folder = use_signal(|| Option::<Vec<usize>>::None);
    let mut rename_value = use_signal(|| String::new());
    let is_updating_collection = use_signal(|| Option::<usize>::None);
    let mut update_error = use_signal(|| Option::<String>::None);
    let mut is_creating_nested_folder = use_signal(|| Option::<(String, String)>::None);
    let mut is_creating_nested_request = use_signal(|| Option::<(String, String)>::None);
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

    let modal = if let Some(path) = folder_to_delete.read().clone() {
        let col_name = get_folder_name_at_index_path(&app_data.read().collections, &path)
            .unwrap_or_else(|| "Unknown".to_string());
        let path_for_delete = path.clone();
        rsx! {
            div {
                class: "fixed inset-0 bg-slate-900/80 backdrop-blur-sm z-[60] flex items-center justify-center p-4",
                onclick: move |_| folder_to_delete.set(None),
                div {
                    class: "bg-slate-800 border border-slate-700 w-full max-w-sm rounded-xl shadow-2xl overflow-hidden flex flex-col",
                    onclick: move |e| e.stop_propagation(),
                    div { class: "p-6 flex flex-col gap-4",
                        div { class: "flex items-center gap-3 text-red-500",
                            Trash2 { size: 24 }
                            h3 { class: "font-bold text-lg text-slate-100", "Delete Folder" }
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
                            onclick: move |_| folder_to_delete.set(None),
                            "Cancel"
                        }
                        button {
                            class: "px-4 py-2 bg-red-600 hover:bg-red-500 text-white rounded-lg text-sm font-bold transition-colors",
                            onclick: move |_| {
                                delete_folder_at_index_path(&mut app_data.write().collections, &path_for_delete);
                                folder_to_delete.set(None);
                                renaming_folder.set(None);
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

    let import_modal = if *is_importing_collection.read() {
        rsx! {
            ImportModal {
                on_close: move |_| is_importing_collection.set(false)
            }
        }
    } else {
        rsx! {}
    };

    let collection_modal = if *is_creating_collection.read() {
        rsx! {
            CollectionModal {
                on_close: move |_| is_creating_collection.set(false),
                on_create: move |name: String| {
                    let new_idx = app_data.read().collections.len();
                    app_data.write().collections.push(CollectionItem::Folder { name: name.clone(), items: vec![], source_url: None });
                    expanded_collections.write().insert(format!("{}:{}", new_idx, name));
                    is_creating_collection.set(false);
                }
            }
        }
    } else {
        rsx! {}
    };

    let environment_modal = if *is_creating_env.read() {
        rsx! {
            EnvironmentModal {
                on_close: move |_| is_creating_env.set(false),
                on_create: move |name: String| {
                    let mut data = app_data.write();
                    data.environments.push(Environment {
                        name,
                        variables: std::collections::HashMap::new(),
                        is_active: false,
                    });
                    let new_index = data.environments.len() - 1;
                    drop(data);
                    workspace.write().selected_env_index = Some(new_index);
                    is_creating_env.set(false);
                }
            }
        }
    } else {
        rsx! {}
    };

    let nested_folder_modal = if let Some((nav_path, state_key)) = is_creating_nested_folder.read().clone() {
        let nav_path_clone = nav_path.clone();
        let state_key_clone = state_key.clone();
        rsx! {
            CollectionModal {
                title: "New Folder".to_string(),
                button_label: "Create Folder".to_string(),
                on_close: move |_| is_creating_nested_folder.set(None),
                on_create: move |name: String| {
                    let new_item = CollectionItem::Folder { name: name.clone(), items: vec![], source_url: None };
                    let mut data = app_data.write();
                    add_item_to_path(&mut data.collections, &nav_path_clone, "", new_item);
                    expanded_collections.write().insert(format!("{}/{}", state_key_clone, name));
                    is_creating_nested_folder.set(None);
                }
            }
        }
    } else {
        rsx! {}
    };

    let nested_request_modal = if let Some((nav_path, state_key)) = is_creating_nested_request.read().clone() {
        let nav_path_clone = nav_path.clone();
        let state_key_clone = state_key.clone();
        rsx! {
            CollectionModal {
                title: "New Request".to_string(),
                button_label: "Create Request".to_string(),
                on_close: move |_| is_creating_nested_request.set(None),
                on_create: move |name: String| {
                    let mut new_req = RequestState::new(HttpMethod::GET);
                    new_req.name = name.clone();
                    let new_item = CollectionItem::Request(name.clone(), new_req.clone());
                    let mut data = app_data.write();
                    add_item_to_path(&mut data.collections, &nav_path_clone, "", new_item);
                    expanded_collections.write().insert(state_key_clone.clone());
                    workspace.write().add_tab(new_req, Some((nav_path_clone.clone(), name.clone())));
                    is_creating_nested_request.set(None);
                }
            }
        }
    } else {
        rsx! {}
    };

    rsx! {
        {modal}
        {error_toast}
        {import_modal}
        {collection_modal}
        {environment_modal}
        {nested_folder_modal}
        {nested_request_modal}
        div { 
            class: "flex shrink-0 h-full relative group/sidebar",
            style: "width: {workspace.read().sidebar_width}px",
            div { 
                class: "w-full flex flex-col border-r border-slate-700 bg-slate-800 shrink-0 h-full",
                div { class: "p-3 flex items-center gap-2 border-b border-slate-700 relative",
                    div { class: "bg-blue-600/20 p-1.5 rounded-lg text-blue-500 shrink-0",
                        Zap { size: 14 }
                    }
                    button {
                        class: "flex-1 text-left min-w-0 hover:bg-slate-700/50 rounded px-1 transition-colors",
                        onclick: move |_| {
                            ws_dropdown_open.toggle();
                            is_creating_workspace.set(false);
                            new_workspace_name.set(String::new());
                        },
                        h1 { class: "text-[0.7rem] font-bold tracking-tight text-slate-100", "Velvet" }
                        div { class: "flex items-center gap-1",
                            p { class: "text-[0.6rem] text-slate-400 truncate", "{active_workspace_name}" }
                            ChevronDown { size: 8 }
                        }
                    }
                    if *ws_dropdown_open.read() {
                        div {
                            class: "fixed inset-0 z-[150]",
                            onclick: move |_| {
                                ws_dropdown_open.set(false);
                                is_creating_workspace.set(false);
                                new_workspace_name.set(String::new());
                            },
                        }
                        div {
                            class: "absolute left-0 top-full w-full bg-slate-800 border border-slate-700 rounded-b-lg shadow-xl z-[200] py-1",
                            onclick: move |e| e.stop_propagation(),
                            div {
                                class: "px-3 py-1.5 flex items-center gap-2 text-[0.65rem] text-slate-200 bg-slate-700/30",
                                Check { size: 10 }
                                span { class: "flex-1 truncate font-medium", "{active_workspace_name}" }
                            }
                            for entry in other_workspaces_list.iter() {
                                {
                                    let entry_id = entry.id.clone();
                                    let entry_name = entry.name.clone();
                                    rsx! {
                                        button {
                                            key: "{entry_id}",
                                            class: "w-full px-3 py-1.5 flex items-center gap-2 text-[0.65rem] text-slate-400 hover:bg-slate-700 hover:text-slate-200 transition-colors text-left",
                                            onclick: move |_| {
                                                {
                                                    let mut ad = app_data.write();
                                                    let mut ws = workspace.write();
                                                    switch_workspace(&mut *ad, &mut *ws, &entry_id);
                                                }
                                                ws_dropdown_open.set(false);
                                            },
                                            span { class: "w-[10px] shrink-0" }
                                            span { class: "flex-1 truncate", "{entry_name}" }
                                        }
                                    }
                                }
                            }
                            div { class: "border-t border-slate-700 my-1" }
                            if *is_creating_workspace.read() {
                                div { class: "px-3 py-1.5",
                                    input {
                                        autocorrect: "off",
                                        autocapitalize: "off",
                                        spellcheck: false,
                                        class: "w-full bg-slate-700 text-slate-100 text-[0.65rem] rounded px-2 py-1 outline-none border border-slate-600 focus:border-blue-500",
                                        placeholder: "Workspace name...",
                                        autofocus: true,
                                        value: "{new_workspace_name}",
                                        oninput: move |e| new_workspace_name.set(e.value()),
                                        onkeydown: move |e| {
                                            if e.key() == Key::Enter {
                                                let name = new_workspace_name.read().trim().to_string();
                                                if !name.is_empty() {
                                                    {
                                                        let mut ad = app_data.write();
                                                        let mut ws = workspace.write();
                                                        create_workspace(&mut *ad, &mut *ws, name);
                                                    }
                                                    ws_dropdown_open.set(false);
                                                    is_creating_workspace.set(false);
                                                    new_workspace_name.set(String::new());
                                                }
                                            } else if e.key() == Key::Escape {
                                                is_creating_workspace.set(false);
                                                new_workspace_name.set(String::new());
                                            }
                                        }
                                    }
                                }
                            } else {
                                button {
                                    class: "w-full px-3 py-1.5 flex items-center gap-2 text-[0.65rem] text-slate-400 hover:bg-slate-700 hover:text-slate-200 transition-colors text-left",
                                    onclick: move |_| is_creating_workspace.set(true),
                                    Plus { size: 10 }
                                    span { "New Workspace" }
                                }
                            }
                        }
                    }
                }
                div { class: "p-3 flex flex-col gap-0.5 overflow-y-auto flex-1",
                    div {
                        class: format!("flex items-center gap-2 px-2 py-1.5 cursor-pointer rounded-lg {}", if active_view == AppView::Collections { "bg-blue-600 text-white" } else { "text-slate-400 hover:text-slate-100" }),
                        onclick: move |_| {
                            workspace.write().active_view = AppView::Collections;
                        },
                        div { class: "flex-1 flex items-center gap-2",
                            FolderOpen { size: 14 }
                            span { class: "text-[0.7rem] font-medium", "Collections" }
                        }
                        if active_view == AppView::Collections {
                            div { class: "relative",
                                button {
                                    class: "hover:bg-white/20 p-0.5 rounded transition-colors flex items-center justify-center",
                                    onclick: move |e| {
                                        e.stop_propagation();
                                        let current = *is_collection_menu_open.read();
                                        is_collection_menu_open.set(!current);
                                    },
                                    title: "Collection Options",
                                    Plus { size: 12 }
                                }
                                if *is_collection_menu_open.read() {
                                    div {
                                        class: "absolute right-0 top-full mt-1 w-40 bg-slate-800 border border-slate-700 rounded-md shadow-lg z-50 py-1",
                                        onmouseleave: move |_| is_collection_menu_open.set(false),
                                        button {
                                            class: "w-full text-left px-3 py-1.5 text-[0.65rem] text-slate-300 hover:bg-slate-700 flex items-center gap-2",
                                            onclick: move |e| {
                                                e.stop_propagation();
                                                is_creating_collection.set(true);
                                                is_collection_menu_open.set(false);
                                            },
                                            FolderPlus { size: 12 }
                                            "Create Collection"
                                        }
                                        button {
                                            class: "w-full text-left px-3 py-1.5 text-[0.65rem] text-slate-300 hover:bg-slate-700 flex items-center gap-2 border-t border-slate-700",
                                            onclick: move |e| {
                                                e.stop_propagation();
                                                is_importing_collection.set(true);
                                                is_collection_menu_open.set(false);
                                            },
                                            Upload { size: 12 }
                                            "Import Collection"
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if active_view == AppView::Collections {
                        div { class: "mt-2 flex flex-col gap-0.5",
                            for (idx, item) in collections.iter().cloned().enumerate() {
                                CollectionEntry {
                                    item: item,
                                    parent_path: String::new(),
                                    parent_state_key: String::new(),
                                    depth: 0,
                                    app_data: app_data,
                                    workspace: workspace,
                                    expanded_collections: expanded_collections,
                                    root_idx: Some(idx),
                                    menu_open_collection: menu_open_collection,
                                    is_updating_collection: is_updating_collection,
                                    folder_to_delete: folder_to_delete,
                                    update_error: update_error,
                                    is_creating_nested_folder: is_creating_nested_folder,
                                    is_creating_nested_request: is_creating_nested_request,
                                    index_path: vec![idx],
                                    renaming_folder: renaming_folder,
                                    rename_value: rename_value,
                                }
                            }
                        }
                    }

                    div {
                                class: format!("flex items-center gap-2 px-2 py-1.5 cursor-pointer rounded-lg mt-1 {}", if *is_environments_expanded.read() { "bg-blue-600/20 text-white" } else { "text-slate-400 hover:text-slate-100" }),
                                onclick: move |_| {
                                    is_environments_expanded.toggle();
                                },
                                div { class: "flex-1 flex items-center gap-2",
                                    Layers { size: 14 }
                                    span { class: "text-[0.7rem] font-medium", "Environments" }
                                }
                                div { class: "relative",
                                    button {
                                        class: "hover:bg-white/20 p-0.5 rounded transition-colors flex items-center justify-center",
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            let current = *is_environment_menu_open.read();
                                            is_environment_menu_open.set(!current);
                                        },
                                        title: "Environment Options",
                                        Plus { size: 12 }
                                    }
                                    if *is_environment_menu_open.read() {
                                        div {
                                            class: "absolute right-0 top-full mt-1 w-32 bg-slate-800 border border-slate-700 rounded-md shadow-lg z-50 py-1",
                                            onmouseleave: move |_| is_environment_menu_open.set(false),
                                            button {
                                                class: "w-full text-left px-2 py-1 text-[0.65rem] text-slate-300 hover:bg-slate-700 flex items-center gap-2",
                                                onclick: move |e| {
                                                    e.stop_propagation();
                                                    is_creating_env.set(true);
                                                    is_environment_menu_open.set(false);
                                                },
                                                Plus { size: 12 }
                                                "Create Environment"
                                            }
                                        }
                                    }
                                }
                            }
    
                            if *is_environments_expanded.read() {
                                div { class: "flex flex-col gap-0.5 ml-3 border-l border-slate-700/50 pl-2 mt-1",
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
                                                    class: "flex items-center gap-2 px-2 py-1 rounded cursor-pointer group {bg_class}",
                                                    onclick: move |_| {
                                                        let mut ws = workspace.write();
                                                        ws.selected_env_index = Some(i);
                                                        ws.active_view = AppView::Environments;
                                                    },
                                                    div { class: "w-1 h-1 rounded-full {dot_color}" }
                                                    span { class: "text-[0.65rem] flex-1 truncate", "{env.name}" }
                                                    if env.is_active {
                                                        CircleCheck { size: 12, class: "text-blue-500".to_owned() }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
        
                            div {
                                class: format!("flex items-center gap-2 px-2 py-1.5 cursor-pointer rounded-lg mt-2 {}", if *is_history_expanded.read() { "bg-blue-600/20 text-white" } else { "text-slate-400 hover:text-slate-100" }),
                                onclick: move |_| {
                                    is_history_expanded.toggle();
                                },
                                HistoryIcon { size: 14 }
                                span { class: "text-[0.7rem] font-medium", "History" }
                            }
        
                            if *is_history_expanded.read() {
                                div { class: "mt-1 flex flex-col gap-0.5 ml-3 border-l border-slate-700/50 pl-2",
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
                                            let label = if !req.name.is_empty() && req.name != "Untitled Request" {
                                                req.name.as_str()
                                            } else if req.url.is_empty() {
                                                "Untitled Request"
                                            } else {
                                                req.url.as_str()
                                            };
                                            let req_clone = req.clone();
        
                                            rsx! {
                                                div {
                                                    key: "{i}",
                                                    class: "pl-2 text-[0.65rem] text-slate-400 py-0.5 hover:bg-slate-700 rounded cursor-pointer flex items-center space-x-2 truncate",
                                                    onclick: move |_| {
                                                        workspace.write().add_tab(req_clone.clone(), None);
                                                        workspace.write().active_view = AppView::Collections;
                                                    },
                                                    span { class: "font-bold text-[0.6rem] {method_class} shrink-0", "{method_str}" }
                                                    span { class: "truncate text-[0.6rem]", "{label}" }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                }
            }
            div { 
                class: "absolute top-0 -right-1 w-2 h-full cursor-col-resize hover:bg-blue-500/50 transition-colors z-[100]",
                onmousedown: move |e| {
                    on_resize.call(e);
                },
            }
        }
    }
}

#[component]
fn CollectionEntry(
    item: CollectionItem,
    parent_path: String,
    parent_state_key: String,
    depth: usize,
    app_data: Signal<AppData>,
    workspace: Signal<Workspace>,
    expanded_collections: Signal<std::collections::HashSet<String>>,
    root_idx: Option<usize>,
    menu_open_collection: Signal<Option<String>>,
    is_updating_collection: Signal<Option<usize>>,
    folder_to_delete: Signal<Option<Vec<usize>>>,
    update_error: Signal<Option<String>>,
    is_creating_nested_folder: Signal<Option<(String, String)>>,
    is_creating_nested_request: Signal<Option<(String, String)>>,
    index_path: Vec<usize>,
    renaming_folder: Signal<Option<Vec<usize>>>,
    rename_value: Signal<String>,
) -> Element {
    match item {
        CollectionItem::Folder { name: folder_name, items: folder_items, source_url } => {
            let nav_path = if parent_path.is_empty() { folder_name.clone() } else { format!("{}/{}", parent_path, folder_name) };
            let state_key = if parent_state_key.is_empty() {
                if let Some(idx) = root_idx {
                    format!("{}:{}", idx, folder_name)
                } else {
                    folder_name.clone()
                }
            } else {
                format!("{}/{}", parent_state_key, folder_name)
            };
            let is_exp = expanded_collections.read().contains(&state_key);
            let sk_for_toggle = state_key.clone();
            let is_updating = root_idx.is_some() && is_updating_collection.read().as_ref() == root_idx.as_ref();
            let current_source_url = source_url.clone();

            let sk_for_menu_toggle = state_key.clone();
            let sk_for_menu_check = state_key.clone();
            let nav_for_new_folder = nav_path.clone();
            let sk_for_new_folder = state_key.clone();
            let nav_for_new_req = nav_path.clone();
            let sk_for_new_req = state_key.clone();
            let index_path_for_rename = index_path.clone();
            let folder_name_for_rename = folder_name.clone();
            let index_path_for_display = index_path.clone();
            let index_path_for_confirm = index_path.clone();
            let index_path_for_delete = index_path.clone();
            let index_path_for_blur = index_path.clone();

            let folder_name_display = folder_name.clone();
            let index_path_for_toggle_guard = index_path.clone();
            let is_renaming_this = renaming_folder.read().as_ref() == Some(&index_path_for_display);
            let name_element: Element = if is_renaming_this {
                rsx! {
                    input {
                        autocorrect: "off",
                        autocapitalize: "off",
                        spellcheck: false,
                        class: "font-medium flex-1 bg-slate-700 text-slate-100 text-[0.7rem] rounded px-1 outline-none border border-blue-500 min-w-0",
                        autofocus: true,
                        value: "{rename_value}",
                        onclick: move |e| e.stop_propagation(),
                        oninput: move |e| rename_value.set(e.value()),
                        onkeydown: move |e| {
                            if e.key() == Key::Enter {
                                let trimmed = rename_value.read().trim().to_string();
                                if !trimmed.is_empty() {
                                    rename_folder_at_index_path(
                                        &mut app_data.write().collections,
                                        &index_path_for_confirm,
                                        trimmed,
                                    );
                                }
                                renaming_folder.set(None);
                            } else if e.key() == Key::Escape {
                                renaming_folder.set(None);
                            }
                        },
                        onblur: move |_| {
                            if renaming_folder.read().as_ref() == Some(&index_path_for_blur) {
                                renaming_folder.set(None);
                            }
                        },
                    }
                }
            } else {
                rsx! {
                    span { class: "font-medium truncate flex-1", "{folder_name_display}" }
                }
            };

            rsx! {
                div { class: "flex flex-col",
                    div {
                        class: "flex items-center gap-1 px-2 py-1.5 cursor-pointer rounded text-[0.7rem] text-slate-300 hover:bg-slate-700/50 select-none group",
                        style: "padding-left: {depth * 16 + 8}px",
                        onclick: move |_| {
                            if renaming_folder.read().as_ref() != Some(&index_path_for_toggle_guard) {
                                let mut exp = expanded_collections.write();
                                if exp.contains(&sk_for_toggle) {
                                    exp.remove(&sk_for_toggle);
                                } else {
                                    exp.insert(sk_for_toggle.clone());
                                }
                            }
                        },
                        if is_exp { 
                            ChevronDown { size: 12 } 
                        } else { 
                            ChevronRight { size: 12 } 
                        }
                        {name_element}

                        div { class: "relative",
                            if is_updating {
                                div { class: "p-1 text-blue-500 animate-spin",
                                    RotateCw { size: 12 }
                                }
                            } else {
                                button {
                                    class: "opacity-0 group-hover:opacity-100 p-0.5 hover:bg-slate-600 rounded transition-all text-slate-400 hover:text-slate-100",
                                    onclick: move |e| {
                                        e.stop_propagation();
                                        let mut current = menu_open_collection.write();
                                        if current.as_ref() == Some(&sk_for_menu_toggle) {
                                            *current = None;
                                        } else {
                                            *current = Some(sk_for_menu_toggle.clone());
                                        }
                                    },
                                    MoreVertical { size: 12 }
                                }
                            }
                            if menu_open_collection.read().as_ref() == Some(&sk_for_menu_check) {
                                div {
                                    class: "absolute right-0 top-full mt-1 w-36 bg-slate-800 border border-slate-700 rounded-md shadow-lg z-20 py-1",
                                    onmouseleave: move |_| menu_open_collection.set(None),
                                    
                                    button {
                                        class: "w-full text-left px-3 py-1.5 text-[0.65rem] text-slate-300 hover:bg-slate-700 flex items-center gap-2 border-b border-slate-700",
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            rename_value.set(folder_name_for_rename.clone());
                                            renaming_folder.set(Some(index_path_for_rename.clone()));
                                            menu_open_collection.set(None);
                                        },
                                        Pencil { size: 10 }
                                        "Rename"
                                    }
                                    button {
                                        class: "w-full text-left px-3 py-1.5 text-[0.65rem] text-slate-300 hover:bg-slate-700 flex items-center gap-2",
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            is_creating_nested_folder.set(Some((nav_for_new_folder.clone(), sk_for_new_folder.clone())));
                                            menu_open_collection.set(None);
                                        },
                                        FolderPlus { size: 10 }
                                        "New Folder"
                                    }
                                    button {
                                        class: "w-full text-left px-3 py-1.5 text-[0.65rem] text-slate-300 hover:bg-slate-700 flex items-center gap-2 border-b border-slate-700",
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            is_creating_nested_request.set(Some((nav_for_new_req.clone(), sk_for_new_req.clone())));
                                            menu_open_collection.set(None);
                                        },
                                        Plus { size: 10 }
                                        "New Request"
                                    }

                                    if let Some(idx) = root_idx {
                                        if let Some(url) = current_source_url.clone() {
                                            button {
                                                class: "w-full text-left px-3 py-1.5 text-[0.65rem] text-blue-400 hover:bg-slate-700 flex items-center gap-2",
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
                                                RotateCw { size: 10 }
                                                "Update"
                                            }
                                        }
                                    }
                                    button {
                                        class: "w-full text-left px-3 py-1.5 text-[0.65rem] text-red-400 hover:bg-slate-700 flex items-center gap-2",
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            folder_to_delete.set(Some(index_path_for_delete.clone()));
                                            menu_open_collection.set(None);
                                        },
                                        Trash2 { size: 10 }
                                        "Delete"
                                    }
                                }
                            }
                        }
                    }
                    if is_exp {
                        div { class: "flex flex-col gap-0.5",
                            for (child_idx, child) in folder_items.iter().cloned().enumerate() {
                                {
                                    let mut child_path = index_path.clone();
                                    child_path.push(child_idx);
                                    rsx! {
                                        CollectionEntry {
                                            item: child,
                                            parent_path: nav_path.clone(),
                                            parent_state_key: state_key.clone(),
                                            depth: depth + 1,
                                            app_data: app_data,
                                            workspace: workspace,
                                            expanded_collections: expanded_collections,
                                            root_idx: None,
                                            menu_open_collection: menu_open_collection,
                                            is_updating_collection: is_updating_collection,
                                            folder_to_delete: folder_to_delete,
                                            update_error: update_error,
                                            is_creating_nested_folder: is_creating_nested_folder,
                                            is_creating_nested_request: is_creating_nested_request,
                                            index_path: child_path,
                                            renaming_folder: renaming_folder,
                                            rename_value: rename_value,
                                        }
                                    }
                                }
                            }
                            if folder_items.is_empty() {
                                div { 
                                    class: "px-2 py-1 text-[0.65rem] text-slate-600 italic", 
                                    style: "padding-left: {(depth + 1) * 16 + 24}px",
                                    "No items" 
                                }
                            }
                        }
                    }
                }
            }
        }
        CollectionItem::Request(req_name, req) => {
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
            let cref = (parent_path.clone(), req_name.clone());
            rsx! {
                div {
                    key: "{req_name}",
                    class: "flex items-center gap-1.5 px-2 py-0.5 text-[0.7rem] text-slate-400 hover:bg-slate-700/50 rounded cursor-pointer",
                    style: "padding-left: {depth * 16 + 24}px",
                    onclick: move |_| {
                        workspace.write().add_tab(req.clone(), Some(cref.clone()));
                    },
                    span { class: "font-bold text-[0.6rem] {method_class} shrink-0", "{method_str}" }
                    span { class: "truncate", "{req_name}" }
                }
            }
        }
    }
}
