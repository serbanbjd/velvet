use crate::components::collection_modal::CollectionModal;
use crate::components::environment_modal::EnvironmentModal;
use crate::components::import_modal::ImportModal;
use crate::components::move_item_modal::MoveItemModal;
use crate::engine::collections::{
    duplicate_item, item_at, item_name, new_id, remove_item_and_tabs, rename_item_and_tabs,
    replace_collection,
};
use crate::engine::models::{add_item_to_path, RequestState};
use crate::engine::models::{
    create_workspace, switch_workspace, AppData, AppView, CollectionItem, Environment, HttpMethod,
    Workspace,
};
use crate::engine::openapi::parse_openapi;
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;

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
    let mut new_workspace_name = use_signal(String::new);
    let mut is_creating_env = use_signal(|| false);
    let mut expanded_collections: Signal<std::collections::HashSet<String>> =
        use_signal(std::collections::HashSet::new);
    let mut is_creating_collection = use_signal(|| false);
    let mut is_collection_menu_open = use_signal(|| false);
    let mut is_importing_collection = use_signal(|| false);
    let mut is_history_expanded = use_signal(|| false);
    let mut is_environments_expanded = use_signal(|| false);
    let menu_open_collection = use_signal(|| Option::<String>::None);
    let mut item_to_delete = use_signal(|| Option::<Vec<usize>>::None);
    let mut renaming_item = use_signal(|| Option::<Vec<usize>>::None);
    let mut move_target = use_signal(|| Option::<Vec<usize>>::None);
    let rename_value = use_signal(String::new);
    let is_updating_collection = use_signal(|| Option::<usize>::None);
    let mut update_error = use_signal(|| Option::<String>::None);
    let mut is_creating_nested_folder = use_signal(|| Option::<(String, String)>::None);
    let mut is_creating_nested_request = use_signal(|| Option::<(String, String)>::None);
    let active_view = workspace.read().active_view.clone();

    let error_toast = if let Some(error) = update_error.read().as_ref() {
        rsx! {
            div {
                class: "fixed bottom-4 right-4 bg-raised border border-rose-500/40 text-slate-100 pl-3 pr-2 py-2 rounded-lg shadow-2xl shadow-black/40 z-[100] flex items-center gap-2.5",
                AlertCircle { size: 18, class: "text-rose-400" }
                span { class: "text-sm font-medium", "{error}" }
                button {
                    class: "ml-1 text-slate-400 hover:text-slate-100 hover:bg-hover rounded p-1",
                    onclick: move |_| update_error.set(None),
                    X { size: 14 }
                }
            }
        }
    } else {
        rsx! {}
    };

    let modal = if let Some(path) = item_to_delete.read().clone() {
        let target = item_at(&app_data.read().collections, &path).cloned();
        let col_name = target
            .as_ref()
            .map(|i| item_name(i).to_string())
            .unwrap_or_else(|| "Unknown".to_string());
        let delete_title = if matches!(target, Some(CollectionItem::Request(..))) {
            "Delete Request"
        } else {
            "Delete Folder"
        };
        let path_for_delete = path.clone();
        rsx! {
            div {
                class: theme::MODAL_BACKDROP,
                onclick: move |_| item_to_delete.set(None),
                div {
                    class: "{theme::MODAL_PANEL} max-w-sm",
                    onclick: move |e| e.stop_propagation(),
                    div { class: "p-6 flex flex-col gap-4",
                        div { class: "flex items-center gap-3",
                            div { class: "size-10 rounded-full bg-rose-500/15 text-rose-400 flex items-center justify-center", Trash2 { size: 20 } }
                            h3 { class: "font-bold text-lg text-slate-100", "{delete_title}" }
                        }
                        p { class: "text-sm text-slate-400",
                            "Are you sure you want to delete '"
                            span { class: "text-slate-200 font-medium", "{col_name}" }
                            "'? This action cannot be undone."
                        }
                    }
                    div { class: "px-6 py-4 bg-panel border-t border-edge flex justify-end gap-3",
                        button {
                            class: theme::BUTTON_GHOST,
                            onclick: move |_| item_to_delete.set(None),
                            "Cancel"
                        }
                        button {
                            class: "inline-flex items-center gap-2 bg-rose-600 hover:bg-rose-500 text-white px-4 py-2 rounded-md text-sm font-semibold transition-colors",
                            onclick: move |_| {
                                remove_item_and_tabs(&mut app_data.write().collections, &mut workspace.write().tabs, &path_for_delete);
                                item_to_delete.set(None);
                                renaming_item.set(None);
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

    let move_modal = if let Some(path) = move_target.read().clone() {
        rsx! {
            MoveItemModal {
                index_path: path,
                on_close: move |_| move_target.set(None),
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
                    app_data.write().collections.push(CollectionItem::Folder { name: name.clone(), items: vec![], source_url: None, variables: vec![], auth: Default::default() });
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
                    data.environments.push(Environment::new(name));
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

    let nested_folder_modal = if let Some((nav_path, state_key)) =
        is_creating_nested_folder.read().clone()
    {
        let nav_path_clone = nav_path.clone();
        let state_key_clone = state_key.clone();
        rsx! {
            CollectionModal {
                title: "New Folder".to_string(),
                button_label: "Create Folder".to_string(),
                on_close: move |_| is_creating_nested_folder.set(None),
                on_create: move |name: String| {
                    let new_item = CollectionItem::Folder { name: name.clone(), items: vec![], source_url: None, variables: vec![], auth: Default::default() };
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

    let nested_request_modal =
        if let Some((nav_path, state_key)) = is_creating_nested_request.read().clone() {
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
                        new_req.id = new_id();
                        let new_item = CollectionItem::Request(name.clone(), new_req.clone());
                        let mut data = app_data.write();
                        add_item_to_path(&mut data.collections, &nav_path_clone, "", new_item);
                        expanded_collections.write().insert(state_key_clone.clone());
                        let id = new_req.id.clone();
                        workspace.write().add_tab(new_req, Some(id));
                        is_creating_nested_request.set(None);
                    }
                }
            }
        } else {
            rsx! {}
        };

    let collections_active = matches!(
        active_view,
        AppView::Collections | AppView::CollectionVariables | AppView::CollectionAuth
    );
    let nav_row = |active: bool| {
        if active {
            "bg-accent text-white shadow-lg shadow-accent/20"
        } else {
            "text-slate-400 hover:text-slate-100 hover:bg-raised"
        }
    };

    rsx! {
        {modal}
        {error_toast}
        {import_modal}
        {collection_modal}
        {environment_modal}
        {nested_folder_modal}
        {nested_request_modal}
        {move_modal}
        div {
            class: "flex shrink-0 h-full relative",
            style: "width: {workspace.read().sidebar_width}px",
            aside {
                class: "w-full flex flex-col border-r border-edge bg-panel h-full",
                // Brand + workspace switcher
                div { class: "h-14 px-3 flex items-center border-b border-edge relative shrink-0",
                    button {
                        class: "flex-1 flex items-center gap-3 min-w-0 rounded-lg px-2 py-1.5 hover:bg-raised transition-colors text-left",
                        onclick: move |_| {
                            ws_dropdown_open.toggle();
                            is_creating_workspace.set(false);
                            new_workspace_name.set(String::new());
                        },
                        div { class: "size-8 rounded-lg bg-accent/20 text-accent flex items-center justify-center shrink-0",
                            VelvetLogo { size: 20 }
                        }
                        div { class: "flex-1 min-w-0",
                            h1 { class: "text-sm font-bold tracking-tight text-slate-100 leading-tight", "Velvet" }
                            p { class: "text-xs text-slate-400 truncate leading-tight", "Workspace: {active_workspace_name}" }
                        }
                        ChevronDown { size: 14, class: "text-slate-500 shrink-0" }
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
                            class: "absolute left-3 right-3 top-full mt-1 z-[200] {theme::MENU}",
                            onclick: move |e| e.stop_propagation(),
                            div { class: "px-3 pt-1.5 pb-1 {theme::SECTION_LABEL}", "Workspaces" }
                            div {
                                class: "px-3 py-2 flex items-center gap-2.5 text-sm text-slate-100 bg-accent/10",
                                Check { size: 14, class: "text-accent" }
                                span { class: "flex-1 truncate font-medium", "{active_workspace_name}" }
                            }
                            for entry in other_workspaces_list.iter() {
                                {
                                    let entry_id = entry.id.clone();
                                    let entry_name = entry.name.clone();
                                    rsx! {
                                        button {
                                            key: "{entry_id}",
                                            class: theme::MENU_ITEM,
                                            onclick: move |_| {
                                                {
                                                    let mut ad = app_data.write();
                                                    let mut ws = workspace.write();
                                                    switch_workspace(&mut ad, &mut ws, &entry_id);
                                                }
                                                ws_dropdown_open.set(false);
                                            },
                                            span { class: "w-[14px] shrink-0" }
                                            span { class: "flex-1 truncate", "{entry_name}" }
                                        }
                                    }
                                }
                            }
                            div { class: "border-t border-edge my-1" }
                            if *is_creating_workspace.read() {
                                div { class: "px-2 py-1.5",
                                    input {
                                        autocorrect: "off",
                                        autocapitalize: "off",
                                        spellcheck: false,
                                        class: "w-full {theme::INPUT} py-1.5",
                                        placeholder: "Workspace name…",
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
                                                        create_workspace(&mut ad, &mut ws, name);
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
                                    class: format!("{} text-slate-400", theme::MENU_ITEM),
                                    onclick: move |_| is_creating_workspace.set(true),
                                    Plus { size: 14 }
                                    span { "New Workspace" }
                                }
                            }
                        }
                    }
                }

                div { class: "p-3 flex flex-col gap-1 overflow-y-auto flex-1",
                    // Collections
                    div {
                        class: "flex items-center gap-2.5 px-3 h-9 cursor-pointer rounded-lg transition-colors {nav_row(collections_active)}",
                        onclick: move |_| {
                            workspace.write().active_view = AppView::Collections;
                        },
                        if collections_active { FolderOpen { size: 18 } } else { Folder { size: 18 } }
                        span { class: "flex-1 text-sm font-medium", "Collections" }
                        div { class: "relative",
                            button {
                                class: format!("p-1 rounded transition-colors flex items-center justify-center {}", if collections_active { "hover:bg-white/20" } else { "hover:bg-hover" }),
                                onclick: move |e| {
                                    e.stop_propagation();
                                    is_collection_menu_open.toggle();
                                },
                                title: "New or import collection",
                                Plus { size: 16 }
                            }
                            if *is_collection_menu_open.read() {
                                div {
                                    class: "fixed inset-0 z-40",
                                    onclick: move |e| {
                                        e.stop_propagation();
                                        is_collection_menu_open.set(false);
                                    },
                                }
                                div {
                                    class: "absolute right-0 top-full mt-1 w-52 z-50 {theme::MENU}",
                                    button {
                                        class: theme::MENU_ITEM,
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            is_creating_collection.set(true);
                                            is_collection_menu_open.set(false);
                                        },
                                        FolderPlus { size: 16 }
                                        "New Collection"
                                    }
                                    button {
                                        class: theme::MENU_ITEM,
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            is_importing_collection.set(true);
                                            is_collection_menu_open.set(false);
                                        },
                                        Upload { size: 16 }
                                        "Import Collection"
                                    }
                                }
                            }
                        }
                    }

                    if collections_active {
                        div { class: "flex flex-col gap-0.5 py-1",
                            if collections.is_empty() {
                                div { class: "mx-1 my-2 px-3 py-4 rounded-lg border border-dashed border-edge text-center",
                                    p { class: "text-xs text-slate-500 mb-2", "No collections yet" }
                                    div { class: "flex justify-center gap-3 text-xs font-medium",
                                        button {
                                            class: "text-accent-ink hover:underline",
                                            onclick: move |_| is_creating_collection.set(true),
                                            "Create"
                                        }
                                        button {
                                            class: "text-accent-ink hover:underline",
                                            onclick: move |_| is_importing_collection.set(true),
                                            "Import"
                                        }
                                    }
                                }
                            }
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
                                    item_to_delete: item_to_delete,
                                    update_error: update_error,
                                    is_creating_nested_folder: is_creating_nested_folder,
                                    is_creating_nested_request: is_creating_nested_request,
                                    index_path: vec![idx],
                                    renaming_item: renaming_item,
                                    rename_value: rename_value,
                                    move_target: move_target,
                                }
                            }
                        }
                    }

                    // Environments
                    div {
                        class: "flex items-center gap-2.5 px-3 h-9 cursor-pointer rounded-lg mt-2 transition-colors {nav_row(active_view == AppView::Environments)}",
                        onclick: move |_| {
                            is_environments_expanded.toggle();
                        },
                        Layers { size: 18 }
                        span { class: "flex-1 text-sm font-medium", "Environments" }
                        button {
                            class: "p-1 rounded hover:bg-white/10 transition-colors flex items-center justify-center",
                            onclick: move |e| {
                                e.stop_propagation();
                                is_creating_env.set(true);
                            },
                            title: "New environment",
                            Plus { size: 16 }
                        }
                    }

                    if *is_environments_expanded.read() || active_view == AppView::Environments {
                        div { class: "flex flex-col gap-0.5 ml-5 pl-2 border-l border-edge py-1",
                            if app_data.read().environments.is_empty() {
                                span { class: "px-2 py-1 text-xs text-slate-500", "No environments" }
                            }
                            for (i, env) in app_data.read().environments.iter().enumerate() {
                                {
                                    let is_selected = active_view == AppView::Environments && workspace.read().selected_env_index == Some(i);
                                    let row_class = if is_selected { "bg-accent/15 text-slate-100" } else { "text-slate-400 hover:text-slate-100 hover:bg-raised" };
                                    let dot_color = theme::env_dot_class(&env.name);

                                    rsx! {
                                        div {
                                            key: "{i}",
                                            class: "flex items-center gap-2.5 px-2 h-8 rounded-md cursor-pointer transition-colors {row_class}",
                                            onclick: move |_| {
                                                let mut ws = workspace.write();
                                                ws.selected_env_index = Some(i);
                                                ws.active_view = AppView::Environments;
                                            },
                                            span { class: "size-1.5 rounded-full {dot_color}" }
                                            span { class: "text-[13px] flex-1 truncate", "{env.name}" }
                                            if env.is_active {
                                                CircleCheck { size: 14, class: "text-accent" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // History
                    div {
                        class: "flex items-center gap-2.5 px-3 h-9 cursor-pointer rounded-lg mt-1 transition-colors {nav_row(false)}",
                        onclick: move |_| {
                            is_history_expanded.toggle();
                        },
                        HistoryIcon { size: 18 }
                        span { class: "flex-1 text-sm font-medium", "History" }
                        if !history.is_empty() {
                            span { class: "text-[11px] text-slate-500 tabular-nums", "{history.len()}" }
                        }
                    }

                    if *is_history_expanded.read() {
                        div { class: "flex flex-col gap-0.5 ml-5 pl-2 border-l border-edge py-1",
                            if history.is_empty() {
                                span { class: "px-2 py-1 text-xs text-slate-500", "Requests you send show up here" }
                            }
                            for (i, req) in history.iter().enumerate() {
                                {
                                    let method_str = theme::method_short(&req.method);
                                    let method_class = theme::method_text_class(&req.method);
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
                                            class: "flex items-center gap-2 px-2 h-7 rounded-md text-slate-400 hover:text-slate-100 hover:bg-raised cursor-pointer transition-colors",
                                            title: "{req.url}",
                                            onclick: move |_| {
                                                workspace.write().add_tab(req_clone.clone(), None);
                                                workspace.write().active_view = AppView::Collections;
                                            },
                                            span { class: "w-10 shrink-0 text-[10px] font-bold {method_class}", "{method_str}" }
                                            span { class: "truncate text-xs", "{label}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                div { class: "p-3 border-t border-edge shrink-0",
                    button {
                        class: "w-full {theme::BUTTON_PRIMARY}",
                        onclick: move |_| {
                            let mut ws = workspace.write();
                            ws.add_tab(RequestState::new(HttpMethod::GET), None);
                            ws.active_view = AppView::Collections;
                        },
                        Plus { size: 16 }
                        "New Request"
                    }
                }
            }
            div {
                class: "absolute top-0 -right-1 w-2 h-full cursor-col-resize hover:bg-accent/40 transition-colors z-[100]",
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
    item_to_delete: Signal<Option<Vec<usize>>>,
    update_error: Signal<Option<String>>,
    is_creating_nested_folder: Signal<Option<(String, String)>>,
    is_creating_nested_request: Signal<Option<(String, String)>>,
    index_path: Vec<usize>,
    renaming_item: Signal<Option<Vec<usize>>>,
    rename_value: Signal<String>,
    move_target: Signal<Option<Vec<usize>>>,
) -> Element {
    match item {
        CollectionItem::Folder {
            name: folder_name,
            items: folder_items,
            source_url,
            ..
        } => {
            let nav_path = if parent_path.is_empty() {
                folder_name.clone()
            } else {
                format!("{}/{}", parent_path, folder_name)
            };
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
            let is_updating =
                root_idx.is_some() && is_updating_collection.read().as_ref() == root_idx.as_ref();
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
            let index_path_for_duplicate = index_path.clone();
            let index_path_for_move = index_path.clone();

            let folder_name_display = folder_name.clone();
            let index_path_for_toggle_guard = index_path.clone();
            let is_renaming_this = renaming_item.read().as_ref() == Some(&index_path_for_display);
            let name_element: Element = if is_renaming_this {
                rsx! {
                    input {
                        autocorrect: "off",
                        autocapitalize: "off",
                        spellcheck: false,
                        class: "flex-1 min-w-0 bg-canvas text-slate-100 text-sm rounded px-1.5 py-0.5 outline-none border border-accent ring-2 ring-accent/20",
                        autofocus: true,
                        value: "{rename_value}",
                        onclick: move |e| e.stop_propagation(),
                        oninput: move |e| rename_value.set(e.value()),
                        onkeydown: move |e| {
                            if e.key() == Key::Enter {
                                let trimmed = rename_value.read().trim().to_string();
                                if !trimmed.is_empty() {
                                    rename_item_and_tabs(
                                        &mut app_data.write().collections,
                                        &mut workspace.write().tabs,
                                        &index_path_for_confirm,
                                        &trimmed,
                                    );
                                }
                                renaming_item.set(None);
                            } else if e.key() == Key::Escape {
                                renaming_item.set(None);
                            }
                        },
                        onblur: move |_| {
                            if renaming_item.read().as_ref() == Some(&index_path_for_blur) {
                                renaming_item.set(None);
                            }
                        },
                    }
                }
            } else {
                rsx! {
                    span { class: "truncate flex-1", "{folder_name_display}" }
                }
            };

            rsx! {
                div { class: "flex flex-col",
                    div {
                        class: "flex items-center gap-1.5 pr-1.5 h-8 cursor-pointer rounded-md text-sm text-slate-300 hover:bg-raised hover:text-slate-100 transition-colors group",
                        style: "padding-left: {depth * 14 + 6}px",
                        onclick: move |_| {
                            if renaming_item.read().as_ref() != Some(&index_path_for_toggle_guard) {
                                let mut exp = expanded_collections.write();
                                if exp.contains(&sk_for_toggle) {
                                    exp.remove(&sk_for_toggle);
                                } else {
                                    exp.insert(sk_for_toggle.clone());
                                }
                            }
                        },
                        if is_exp {
                            ChevronDown { size: 14, class: "text-slate-500 shrink-0" }
                            FolderOpen { size: 16, class: "text-slate-400 shrink-0" }
                        } else {
                            ChevronRight { size: 14, class: "text-slate-500 shrink-0" }
                            Folder { size: 16, class: "text-slate-400 shrink-0" }
                        }
                        {name_element}

                        div { class: "relative",
                            if is_updating {
                                div { class: "p-1 text-accent animate-spin",
                                    RotateCw { size: 12 }
                                }
                            } else {
                                button {
                                    class: "opacity-0 group-hover:opacity-100 p-1 hover:bg-hover rounded transition-all text-slate-400 hover:text-slate-100",
                                    onclick: move |e| {
                                        e.stop_propagation();
                                        let mut current = menu_open_collection.write();
                                        if current.as_ref() == Some(&sk_for_menu_toggle) {
                                            *current = None;
                                        } else {
                                            *current = Some(sk_for_menu_toggle.clone());
                                        }
                                    },
                                    MoreVertical { size: 14 }
                                }
                            }
                            if menu_open_collection.read().as_ref() == Some(&sk_for_menu_check) {
                                div {
                                    class: "absolute right-0 top-full mt-1 w-44 z-20 {theme::MENU}",
                                    onmouseleave: move |_| menu_open_collection.set(None),

                                    button {
                                        class: theme::MENU_ITEM,
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            rename_value.set(folder_name_for_rename.clone());
                                            renaming_item.set(Some(index_path_for_rename.clone()));
                                            menu_open_collection.set(None);
                                        },
                                        Pencil { size: 14 }
                                        "Rename"
                                    }
                                    button {
                                        class: theme::MENU_ITEM,
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            is_creating_nested_folder.set(Some((nav_for_new_folder.clone(), sk_for_new_folder.clone())));
                                            menu_open_collection.set(None);
                                        },
                                        FolderPlus { size: 14 }
                                        "New Folder"
                                    }
                                    button {
                                        class: theme::MENU_ITEM,
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            is_creating_nested_request.set(Some((nav_for_new_req.clone(), sk_for_new_req.clone())));
                                            menu_open_collection.set(None);
                                        },
                                        Plus { size: 14 }
                                        "New Request"
                                    }
                                    if let Some(idx) = root_idx {
                                        button {
                                            class: theme::MENU_ITEM,
                                            onclick: move |e| {
                                                e.stop_propagation();
                                                let mut ws = workspace.write();
                                                ws.selected_collection_index = Some(idx);
                                                ws.active_view = AppView::CollectionVariables;
                                                menu_open_collection.set(None);
                                            },
                                            Layers { size: 14 }
                                            "Variables"
                                        }
                                        button {
                                            class: theme::MENU_ITEM,
                                            onclick: move |e| {
                                                e.stop_propagation();
                                                let mut ws = workspace.write();
                                                ws.selected_collection_index = Some(idx);
                                                ws.active_view = AppView::CollectionAuth;
                                                menu_open_collection.set(None);
                                            },
                                            Lock { size: 14 }
                                            "Authorization"
                                        }
                                    }
                                    button {
                                        class: theme::MENU_ITEM,
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            duplicate_item(&mut app_data.write().collections, &index_path_for_duplicate);
                                            menu_open_collection.set(None);
                                        },
                                        CopyIcon { size: 14 }
                                        "Duplicate"
                                    }
                                    button {
                                        class: theme::MENU_ITEM,
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            move_target.set(Some(index_path_for_move.clone()));
                                            menu_open_collection.set(None);
                                        },
                                        FolderInput { size: 14 }
                                        "Move to…"
                                    }

                                    if let Some(idx) = root_idx {
                                        if let Some(url) = current_source_url.clone() {
                                            button {
                                                class: format!("{} text-accent-ink", theme::MENU_ITEM),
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
                                                                            Ok(mut new_col) => {
                                                                                let mut data = app_data.write();
                                                                                if idx < data.collections.len() {
                                                                                    // Keep the user's collection variables;
                                                                                    // only add ones the spec newly defines.
                                                                                    if let (
                                                                                        CollectionItem::Folder { variables: old_vars, .. },
                                                                                        CollectionItem::Folder { variables: new_vars, .. },
                                                                                    ) = (&data.collections[idx], &mut new_col) {
                                                                                        let mut merged = old_vars.clone();
                                                                                        for var in new_vars.drain(..) {
                                                                                            if !merged.iter().any(|v| v.key == var.key) {
                                                                                                merged.push(var);
                                                                                            }
                                                                                        }
                                                                                        *new_vars = merged;
                                                                                    }
                                                                                    replace_collection(&mut data.collections, &mut workspace.write().tabs, idx, new_col);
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
                                                RotateCw { size: 14 }
                                                "Update"
                                            }
                                        }
                                    }
                                    div { class: "border-t border-edge my-1" }
                                    button {
                                        class: format!("{} !text-rose-400", theme::MENU_ITEM),
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            item_to_delete.set(Some(index_path_for_delete.clone()));
                                            menu_open_collection.set(None);
                                        },
                                        Trash2 { size: 14 }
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
                                            item_to_delete: item_to_delete,
                                            update_error: update_error,
                                            is_creating_nested_folder: is_creating_nested_folder,
                                            is_creating_nested_request: is_creating_nested_request,
                                            index_path: child_path,
                                            renaming_item: renaming_item,
                                            rename_value: rename_value,
                                            move_target: move_target,
                                        }
                                    }
                                }
                            }
                            if folder_items.is_empty() {
                                div {
                                    class: "py-1 text-xs text-slate-600 italic",
                                    style: "padding-left: {(depth + 1) * 14 + 30}px",
                                    "No items"
                                }
                            }
                        }
                    }
                }
            }
        }
        CollectionItem::Request(req_name, req) => {
            let method_str = theme::method_short(&req.method);
            let method_class = theme::method_text_class(&req.method);
            let is_open = {
                let ws = workspace.read();
                ws.tabs.iter().any(|t| {
                    t.id == ws.active_tab_id && t.saved_id.as_deref() == Some(req.id.as_str())
                })
            };
            let row_class = if is_open {
                "bg-accent/10 text-slate-100 shadow-[inset_2px_0_0_var(--color-accent)]"
            } else {
                "text-slate-400 hover:bg-raised hover:text-slate-100"
            };
            let menu_key = format!("req:{:?}", index_path);
            let menu_key_for_toggle = menu_key.clone();
            let menu_is_open = menu_open_collection.read().as_ref() == Some(&menu_key);
            let is_renaming_this = renaming_item.read().as_ref() == Some(&index_path);
            let path_for_rename = index_path.clone();
            let path_for_confirm = index_path.clone();
            let path_for_blur = index_path.clone();
            let path_for_duplicate = index_path.clone();
            let path_for_move = index_path.clone();
            let path_for_delete = index_path.clone();
            let name_for_rename = req_name.clone();
            let name_for_error = req_name.clone();

            rsx! {
                div {
                    key: "{req_name}",
                    class: "relative flex items-center gap-2 pr-1.5 h-7 text-[13px] rounded-md cursor-pointer transition-colors group {row_class}",
                    style: "padding-left: {depth * 14 + 26}px",
                    onclick: move |_| {
                        if renaming_item.read().as_ref() != Some(&path_for_blur) {
                            let mut ws = workspace.write();
                            ws.add_tab(req.clone(), Some(req.id.clone()));
                            ws.active_view = AppView::Collections;
                        }
                    },
                    span { class: "w-10 shrink-0 text-[10px] font-bold tracking-wide {method_class}", "{method_str}" }
                    if is_renaming_this {
                        input {
                            autocorrect: "off",
                            autocapitalize: "off",
                            spellcheck: false,
                            class: "flex-1 min-w-0 bg-canvas text-slate-100 text-[13px] rounded px-1.5 py-0.5 outline-none border border-accent ring-2 ring-accent/20",
                            autofocus: true,
                            value: "{rename_value}",
                            onclick: move |e| e.stop_propagation(),
                            oninput: move |e| rename_value.set(e.value()),
                            onkeydown: move |e| {
                                if e.key() == Key::Enter {
                                    let trimmed = rename_value.read().trim().to_string();
                                    if !trimmed.is_empty() && trimmed != name_for_error {
                                        let renamed = rename_item_and_tabs(
                                            &mut app_data.write().collections,
                                            &mut workspace.write().tabs,
                                            &path_for_confirm,
                                            &trimmed,
                                        );
                                        if !renamed {
                                            update_error.set(Some(format!("A request named \"{}\" already exists in this folder", trimmed)));
                                        }
                                    }
                                    renaming_item.set(None);
                                } else if e.key() == Key::Escape {
                                    renaming_item.set(None);
                                }
                            },
                            onblur: move |_| renaming_item.set(None),
                        }
                    } else {
                        span { class: "flex-1 truncate", "{req_name}" }
                    }
                    button {
                        class: if menu_is_open { "p-1 rounded text-slate-100 bg-hover" } else { "opacity-0 group-hover:opacity-100 p-1 hover:bg-hover rounded transition-all text-slate-400 hover:text-slate-100" },
                        title: "Request actions",
                        onclick: move |e| {
                            e.stop_propagation();
                            let mut current = menu_open_collection.write();
                            if current.as_ref() == Some(&menu_key_for_toggle) {
                                *current = None;
                            } else {
                                *current = Some(menu_key_for_toggle.clone());
                            }
                        },
                        MoreVertical { size: 14 }
                    }
                    if menu_is_open {
                        div {
                            class: "absolute right-0 top-full mt-1 w-44 z-20 {theme::MENU}",
                            onclick: move |e| e.stop_propagation(),
                            onmouseleave: move |_| menu_open_collection.set(None),
                            button {
                                class: theme::MENU_ITEM,
                                onclick: move |_| {
                                    rename_value.set(name_for_rename.clone());
                                    renaming_item.set(Some(path_for_rename.clone()));
                                    menu_open_collection.set(None);
                                },
                                Pencil { size: 14 }
                                "Rename"
                            }
                            button {
                                class: theme::MENU_ITEM,
                                onclick: move |_| {
                                    duplicate_item(&mut app_data.write().collections, &path_for_duplicate);
                                    menu_open_collection.set(None);
                                },
                                CopyIcon { size: 14 }
                                "Duplicate"
                            }
                            button {
                                class: theme::MENU_ITEM,
                                onclick: move |_| {
                                    move_target.set(Some(path_for_move.clone()));
                                    menu_open_collection.set(None);
                                },
                                FolderInput { size: 14 }
                                "Move to…"
                            }
                            div { class: "border-t border-edge my-1" }
                            button {
                                class: format!("{} !text-rose-400", theme::MENU_ITEM),
                                onclick: move |_| {
                                    item_to_delete.set(Some(path_for_delete.clone()));
                                    menu_open_collection.set(None);
                                },
                                Trash2 { size: 14 }
                                "Delete"
                            }
                        }
                    }
                }
            }
        }
    }
}
