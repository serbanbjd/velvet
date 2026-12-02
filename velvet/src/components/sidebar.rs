use crate::components::collection_modal::CollectionModal;
use crate::components::collection_tree::{CollectionEntry, TreeDrag, TreeState};
use crate::components::environment_list::EnvironmentList;
use crate::components::history_list::HistoryList;
use crate::components::import_modal::ImportModal;
use crate::components::move_item_modal::MoveItemModal;
use crate::components::workspace_switcher::WorkspaceSwitcher;
use crate::engine::collections::{item_at, item_name, new_id, remove_item_and_tabs};
use crate::engine::models::{add_item_to_path, RequestState};
use crate::engine::models::{AppData, AppView, CollectionItem, HttpMethod, Workspace};
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;

#[component]
pub fn Sidebar(on_resize: EventHandler<MouseEvent>) -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let collections = app_data.read().collections.clone();
    let mut workspace = use_context::<Signal<Workspace>>();
    let runner = use_context::<crate::components::collection_runner::RunnerState>();
    let mut expanded_collections: Signal<std::collections::HashSet<String>> =
        use_signal(std::collections::HashSet::new);
    let mut is_creating_collection = use_signal(|| false);
    let mut is_collection_menu_open = use_signal(|| false);
    let mut is_importing_collection = use_signal(|| false);
    let mut menu_open_collection = use_signal(|| Option::<String>::None);
    let mut item_to_delete = use_signal(|| Option::<Vec<usize>>::None);
    let mut renaming_item = use_signal(|| Option::<Vec<usize>>::None);
    let mut move_target = use_signal(|| Option::<Vec<usize>>::None);
    let rename_value = use_signal(String::new);
    let is_updating_collection = use_signal(|| Option::<usize>::None);
    let mut update_error = use_signal(|| Option::<String>::None);
    let mut is_creating_nested_folder = use_signal(|| Option::<(String, String)>::None);
    let mut is_creating_nested_request = use_signal(|| Option::<(String, String)>::None);
    let mut drag = use_signal(TreeDrag::default);
    use_context_provider(|| TreeState {
        expanded_collections,
        menu_open_collection,
        is_updating_collection,
        item_to_delete,
        update_error,
        is_creating_nested_folder,
        is_creating_nested_request,
        renaming_item,
        rename_value,
        move_target,
        drag,
    });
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
        let linked_dir = target
            .as_ref()
            .filter(|_| path.len() == 1)
            .and_then(crate::engine::collection_files::linked_dir)
            .map(|dir| dir.display().to_string());
        let is_linked = linked_dir.is_some();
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
                        if let Some(dir) = linked_dir.clone() {
                            p { class: "text-sm text-slate-400",
                                "Remove '"
                                span { class: "text-slate-200 font-medium", "{col_name}" }
                                "' from Velvet? Its folder stays on disk at "
                                span { class: "text-slate-200 font-mono text-xs break-all", "{dir}" }
                                ", and you can open it again."
                            }
                        } else {
                            p { class: "text-sm text-slate-400",
                                "Are you sure you want to delete '"
                                span { class: "text-slate-200 font-medium", "{col_name}" }
                                "'? This action cannot be undone."
                            }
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
                            if is_linked { "Remove" } else { "Delete" }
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
                    app_data.write().collections.push(CollectionItem::Folder { name: name.clone(), items: vec![], source_url: None, variables: vec![], auth: Default::default(), path: None, scripts: Default::default(), headers: Vec::new(), description: String::new() });
                    expanded_collections.write().insert(format!("{}:{}", new_idx, name));
                    is_creating_collection.set(false);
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
                    let new_item = CollectionItem::Folder { name: name.clone(), items: vec![], source_url: None, variables: vec![], auth: Default::default(), path: None, scripts: Default::default(), headers: Vec::new(), description: String::new() };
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
        AppView::Collections
            | AppView::CollectionVariables
            | AppView::CollectionAuth
            | AppView::CollectionScripts
            | AppView::CollectionDocs
            | AppView::Runner(_)
    );

    rsx! {
        {modal}
        {error_toast}
        {import_modal}
        {collection_modal}
        {nested_folder_modal}
        {nested_request_modal}
        {move_modal}
        div {
            class: "flex shrink-0 h-full relative",
            style: "width: {workspace.read().sidebar_width}px",
            aside {
                class: "w-full flex flex-col border-r border-edge bg-panel h-full",
                // Brand + workspace switcher
                WorkspaceSwitcher {}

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
                                class: format!("p-1 rounded transition-colors flex items-center justify-center {}", if collections_active { "hover:bg-white/10" } else { "hover:bg-hover" }),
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
                                    button {
                                        class: theme::MENU_ITEM,
                                        title: "Open a collection kept as a folder of files, such as one in a git repository",
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            is_collection_menu_open.set(false);
                                            spawn(async move {
                                                if let Err(e) = crate::collection_sync::open_collection_folder(app_data).await {
                                                    update_error.set(Some(e));
                                                }
                                            });
                                        },
                                        FolderSync { size: 16 }
                                        "Open Collection Folder…"
                                    }
                                }
                            }
                        }
                    }

                    if collections_active {
                        div {
                            class: if drag.read().active { "flex flex-col gap-0.5 py-1 select-none cursor-grabbing" } else { "flex flex-col gap-0.5 py-1" },
                            // Dragging: a press becomes a drag once the mouse
                            // moves a few pixels; letting go drops it.
                            onmousemove: move |e| {
                                let start = match &drag.read().from {
                                    Some((_, y)) if !drag.read().active => Some(*y),
                                    _ => None,
                                };
                                if let Some(y) = start {
                                    if !e.held_buttons().contains(dioxus::html::input_data::MouseButton::Primary) {
                                        *drag.write() = TreeDrag::default();
                                    } else if (e.client_coordinates().y - y).abs() > 4.0 {
                                        drag.write().active = true;
                                        menu_open_collection.set(None);
                                    }
                                }
                            },
                            onmouseup: move |_| {
                                let current = drag.read().clone();
                                let mut dropped = false;
                                if let (true, Some((from, _)), Some((row, place))) =
                                    (current.active, current.from, current.target)
                                {
                                    let (folder, index) = TreeDrag::destination(&row, place);
                                    // An update in flight writes its collection back by
                                    // position, so nothing moves until it's done.
                                    let updating = is_updating_collection.read().is_some();
                                    let before = crate::components::collection_tree::top_level_folders(
                                        &app_data.read().collections,
                                    );
                                    let moved = if updating {
                                        Err("Wait for the collection update to finish before moving items.".to_string())
                                    } else {
                                        crate::engine::collections::move_item_to(
                                            &mut app_data.write().collections,
                                            &from,
                                            &folder,
                                            index,
                                        )
                                        .map_err(|e| e.to_string())
                                    };
                                    match moved {
                                        Ok(new_path) => {
                                            use crate::components::collection_tree::{
                                                folder_state_key, rekey_after_move,
                                            };
                                            use crate::engine::collections::path_after_move;
                                            // Pages open on a folder keep showing it.
                                            {
                                                let mut ws = workspace.write();
                                                if let Some(path) = ws.selected_folder.as_mut() {
                                                    *path = path_after_move(path, &from, &new_path);
                                                }
                                                if let AppView::Runner(path) = &mut ws.active_view {
                                                    *path = path_after_move(path, &from, &new_path);
                                                }
                                            }
                                            let mut run_folder = runner.folder;
                                            if !run_folder.read().is_empty() {
                                                let moved = path_after_move(&run_folder.read(), &from, &new_path);
                                                run_folder.set(moved);
                                            }
                                            let data = app_data.read();
                                            let mut open = expanded_collections.write();
                                            rekey_after_move(&mut open, &before, &data.collections);
                                            // Dropped into a folder: it opens.
                                            if place == crate::components::collection_tree::DropPlace::Into {
                                                let parent = &new_path[..new_path.len().saturating_sub(1)];
                                                if let Some(key) = folder_state_key(&data.collections, parent) {
                                                    open.insert(key);
                                                }
                                            }
                                        }
                                        Err(e) => update_error.set(Some(e)),
                                    }
                                    dropped = true;
                                } else if current.active {
                                    dropped = true;
                                }
                                *drag.write() = TreeDrag { dropped, ..TreeDrag::default() };
                            },
                            onmouseleave: move |_| {
                                if drag.read().from.is_some() {
                                    *drag.write() = TreeDrag::default();
                                }
                            },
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
                                    root_idx: Some(idx),
                                    index_path: vec![idx],
                                }
                            }
                        }
                    }

                    EnvironmentList {}

                    HistoryList {}
                }

                div { class: "p-3 border-t border-edge shrink-0 flex gap-2",
                    button {
                        class: "flex-1 {theme::BUTTON_PRIMARY}",
                        onclick: move |_| {
                            let mut ws = workspace.write();
                            ws.add_tab(RequestState::new(HttpMethod::GET), None);
                            ws.active_view = AppView::Collections;
                        },
                        Plus { size: 16 }
                        "New Request"
                    }
                    button {
                        class: "{theme::BUTTON_SECONDARY} !px-3",
                        title: "New WebSocket request",
                        onclick: move |_| {
                            let mut ws = workspace.write();
                            ws.add_tab(RequestState::websocket(), None);
                            ws.active_view = AppView::Collections;
                        },
                        Plug { size: 16 }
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

/// Classes for a top-level sidebar row (Collections, Environments, History).
pub fn nav_row(active: bool) -> &'static str {
    if active {
        "bg-accent/15 text-slate-50 ring-1 ring-inset ring-accent/30 [&>svg]:text-accent-ink"
    } else {
        "text-slate-400 hover:text-slate-100 hover:bg-raised"
    }
}
