use crate::collection_sync::{save_collection_as_folder, LinkStatuses};
use crate::engine::collection_files::{self, LinkStatus};
use crate::engine::collections::{duplicate_item, rename_item_and_tabs, replace_collection};
use crate::engine::models::{AppData, AppView, CollectionItem, Workspace};
use crate::engine::openapi::parse_openapi;
use crate::engine::persistence::reveal_in_file_manager;
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;
use std::collections::HashSet;

/// State the whole collection tree shares: what is expanded, which menu is
/// open, and what the sidebar's dialogs should act on. The sidebar provides
/// it as context, so each entry only takes its own place in the tree.
#[derive(Clone, Copy, PartialEq)]
pub struct TreeState {
    /// Expanded folders, by state key (`"<root index>:<name>/<name>..."`).
    pub expanded_collections: Signal<HashSet<String>>,
    /// The entry whose actions menu is open.
    pub menu_open_collection: Signal<Option<String>>,
    /// The collection being re-fetched from its source URL.
    pub is_updating_collection: Signal<Option<usize>>,
    pub item_to_delete: Signal<Option<Vec<usize>>>,
    pub update_error: Signal<Option<String>>,
    /// (folder name path, state key) of the folder a new folder or request
    /// is being added to.
    pub is_creating_nested_folder: Signal<Option<(String, String)>>,
    pub is_creating_nested_request: Signal<Option<(String, String)>>,
    pub renaming_item: Signal<Option<Vec<usize>>>,
    pub rename_value: Signal<String>,
    pub move_target: Signal<Option<Vec<usize>>>,
    pub drag: Signal<TreeDrag>,
}

/// Where a dragged item would land, next to or inside the row at `row`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DropPlace {
    Before,
    After,
    Into,
}

/// A drag in the sidebar tree. It starts when an item is pressed and
/// becomes `active` once the mouse moves a few pixels, so a click is still
/// a click.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct TreeDrag {
    /// The pressed item and the mouse's y position at the press.
    pub from: Option<(Vec<usize>, f64)>,
    pub active: bool,
    pub target: Option<(Vec<usize>, DropPlace)>,
    /// Set by a drop, so the click that ends it doesn't also open the row.
    pub dropped: bool,
}

impl TreeDrag {
    /// The folder and the position in it that dropping at `row`/`place`
    /// means.
    pub fn destination(row: &[usize], place: DropPlace) -> (Vec<usize>, usize) {
        let (last, parent) = row.split_last().expect("a row has a path");
        match place {
            DropPlace::Before => (parent.to_vec(), *last),
            DropPlace::After => (parent.to_vec(), last + 1),
            DropPlace::Into => (row.to_vec(), usize::MAX),
        }
    }
}

/// The top-level folders (collections) as `(index, name)`, for
/// [`rekey_after_move`].
pub fn top_level_folders(items: &[CollectionItem]) -> Vec<(usize, String)> {
    items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| match item {
            CollectionItem::Folder { name, .. } => Some((i, name.clone())),
            _ => None,
        })
        .collect()
}

/// The open/closed key of the folder at `path`, as the tree names it: the
/// collection's position and name, then each folder's name.
pub fn folder_state_key(items: &[CollectionItem], path: &[usize]) -> Option<String> {
    let mut key = String::new();
    let mut level = items;
    for (depth, &i) in path.iter().enumerate() {
        let CollectionItem::Folder { name, items, .. } = level.get(i)? else {
            return None;
        };
        if depth == 0 {
            key = format!("{i}:{name}");
        } else {
            key.push('/');
            key.push_str(name);
        }
        level = items;
    }
    Some(key)
}

/// Keys of open folders start with their collection's position, so a move
/// that changes the top-level order moves those keys along: each
/// collection (matched by name, and by which one of that name it is) keeps
/// its open folders. A collection moved into another folder closes.
pub fn rekey_after_move(
    open: &mut std::collections::HashSet<String>,
    before: &[(usize, String)],
    after: &[CollectionItem],
) {
    let now = top_level_folders(after);
    let new_index = |old: usize, name: &str| {
        let nth = before.iter().filter(|(i, n)| n == name && *i < old).count();
        now.iter()
            .filter(|(_, n)| n == name)
            .nth(nth)
            .map(|(i, _)| *i)
    };
    let keys: Vec<String> = open.drain().collect();
    for key in keys {
        let owner = before.iter().find_map(|(i, name)| {
            let prefix = format!("{i}:{name}");
            let rest = key.strip_prefix(&prefix)?;
            (rest.is_empty() || rest.starts_with('/')).then(|| (*i, name, rest.to_string()))
        });
        match owner {
            Some((i, name, rest)) => {
                if let Some(j) = new_index(i, name) {
                    open.insert(format!("{j}:{name}{rest}"));
                }
            }
            None => {
                open.insert(key);
            }
        }
    }
}

/// Classes that mark a row as the drop target.
fn drop_mark(drag: &TreeDrag, row: &[usize]) -> &'static str {
    match &drag.target {
        Some((at, place)) if drag.active && at == row => match place {
            DropPlace::Before => "shadow-[inset_0_2px_0_var(--color-accent)]",
            DropPlace::After => "shadow-[inset_0_-2px_0_var(--color-accent)]",
            DropPlace::Into => "bg-accent/15 ring-1 ring-accent/60",
        },
        _ => match &drag.from {
            Some((from, _)) if drag.active && from == row => "opacity-40",
            _ => "",
        },
    }
}

/// Invisible strips over a row while something is dragged: hovering one
/// picks where the item would go. A folder has a middle strip for
/// dropping into it. An expanded folder has no "after" strip: its children
/// show below it, so the line would not be where the item lands.
#[component]
fn DropZones(index_path: Vec<usize>, folder_key: Option<String>, expanded: bool) -> Element {
    let is_folder = folder_key.is_some();
    let app_data = use_context::<Signal<AppData>>();
    let TreeState { mut drag, .. } = use_context::<TreeState>();
    if !drag.read().active {
        return rsx! {};
    }
    let zones: &[(DropPlace, &str)] = if is_folder && expanded {
        &[
            (DropPlace::Before, "top-0 h-1/4"),
            (DropPlace::Into, "top-1/4 h-3/4"),
        ]
    } else if is_folder {
        &[
            (DropPlace::Before, "top-0 h-1/4"),
            (DropPlace::Into, "top-1/4 h-1/2"),
            (DropPlace::After, "bottom-0 h-1/4"),
        ]
    } else {
        &[
            (DropPlace::Before, "top-0 h-1/2"),
            (DropPlace::After, "bottom-0 h-1/2"),
        ]
    };
    rsx! {
        for (place, position) in zones.iter().copied() {
            {
                let row = index_path.clone();
                rsx! {
                    div {
                        key: "{place:?}",
                        class: "absolute inset-x-0 {position} z-30",
                        onmouseenter: move |_| {
                            let Some((from, _)) = drag.read().from.clone() else { return };
                            let (folder, _) = TreeDrag::destination(&row, place);
                            let allowed = crate::engine::collections::check_move(
                                &app_data.read().collections,
                                &from,
                                &folder,
                            )
                            .is_ok()
                                && !row.starts_with(&from);
                            let target = allowed.then(|| (row.clone(), place));
                            if drag.read().target != target {
                                drag.write().target = target;
                            }
                        },
                    }
                }
            }
        }
    }
}

/// One folder or request in the sidebar's collection tree, with its
/// actions menu; folders render their children recursively.
#[component]
pub fn CollectionEntry(
    item: CollectionItem,
    parent_path: String,
    parent_state_key: String,
    depth: usize,
    root_idx: Option<usize>,
    index_path: Vec<usize>,
) -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let mut workspace = use_context::<Signal<Workspace>>();
    let TreeState {
        mut expanded_collections,
        mut menu_open_collection,
        mut is_updating_collection,
        mut item_to_delete,
        mut update_error,
        mut is_creating_nested_folder,
        mut is_creating_nested_request,
        mut renaming_item,
        mut rename_value,
        mut move_target,
        mut drag,
    } = use_context::<TreeState>();
    let statuses = use_context::<LinkStatuses>();
    match item {
        CollectionItem::Folder {
            name: folder_name,
            items: folder_items,
            source_url,
            path: folder_path,
            ..
        } => {
            let linked = folder_path
                .filter(|_| root_idx.is_some())
                .map(std::path::PathBuf::from);
            let link_status = linked.as_deref().map(|dir| statuses.get(dir));
            let link_badge: Element = match (&linked, &link_status) {
                (Some(dir), Some(LinkStatus::Conflict)) => rsx! {
                    span {
                        class: "shrink-0 text-amber-400",
                        title: "Changed in Velvet and in {dir.display()}. Velvet isn't saving to the folder until you pick a version in this menu.",
                        AlertCircle { size: 13 }
                    }
                },
                (Some(dir), Some(LinkStatus::Missing)) => rsx! {
                    span {
                        class: "shrink-0 text-slate-600",
                        title: "{dir.display()} isn't there. Velvet saves to it again once it is back.",
                        FolderSync { size: 13 }
                    }
                },
                (Some(dir), Some(LinkStatus::Error(error))) => rsx! {
                    span {
                        class: "shrink-0 text-rose-400",
                        title: "{dir.display()}: {error}",
                        AlertCircle { size: 13 }
                    }
                },
                (Some(dir), _) => rsx! {
                    span {
                        class: "shrink-0 text-slate-500",
                        title: "Kept in sync with {dir.display()}",
                        FolderSync { size: 13 }
                    }
                },
                _ => rsx! {},
            };
            let in_conflict = link_status == Some(LinkStatus::Conflict);
            let linked_for_reveal = linked.clone();
            let linked_for_disk = linked.clone();
            let linked_for_keep = linked.clone();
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
            let folder_menu_open = menu_open_collection.read().as_ref() == Some(&state_key);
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
            let index_path_for_run = index_path.clone();
            let index_path_for_vars = index_path.clone();
            let index_path_for_auth = index_path.clone();
            let index_path_for_scripts = index_path.clone();
            let index_path_for_docs = index_path.clone();
            let index_path_for_export = index_path.clone();

            let folder_name_display = folder_name.clone();
            let index_path_for_toggle_guard = index_path.clone();
            let is_renaming_this = renaming_item.read().as_ref() == Some(&index_path_for_display);
            let folder_mark = drop_mark(&drag.read(), &index_path);
            let index_path_for_drag = index_path.clone();
            let index_path_for_zones = index_path.clone();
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
                        class: "relative flex items-center gap-1.5 pr-1.5 h-8 cursor-pointer rounded-md text-sm text-slate-300 hover:bg-raised hover:text-slate-100 transition-colors group {folder_mark}",
                        style: "padding-left: {depth * 14 + 6}px",
                        onmousedown: move |e| {
                            if e.trigger_button() == Some(dioxus::html::input_data::MouseButton::Primary)
                                && renaming_item.read().is_none()
                            {
                                *drag.write() = TreeDrag {
                                    from: Some((index_path_for_drag.clone(), e.client_coordinates().y)),
                                    ..TreeDrag::default()
                                };
                            }
                        },
                        onclick: move |_| {
                            if drag.read().dropped {
                                return;
                            }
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
                        {link_badge}
                        DropZones { index_path: index_path_for_zones, folder_key: Some(state_key.clone()), expanded: is_exp }

                        div { class: "relative",
                            if is_updating {
                                div { class: "p-1 text-accent animate-spin",
                                    RotateCw { size: 12 }
                                }
                            } else {
                                button {
                                    class: if folder_menu_open { "p-1 rounded text-slate-100 bg-hover" } else { "opacity-0 group-hover:opacity-100 p-1 hover:bg-hover rounded transition-all text-slate-400 hover:text-slate-100" },
                                    title: "Folder actions",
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
                                    class: "fixed inset-0 z-10 cursor-default",
                                    onclick: move |e| {
                                        e.stop_propagation();
                                        menu_open_collection.set(None);
                                    },
                                }
                                div {
                                    class: "absolute right-0 top-full mt-1 w-44 z-20 {theme::MENU}",
                                    onclick: move |e| e.stop_propagation(),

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
                                    button {
                                        class: theme::MENU_ITEM,
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            let mut ws = workspace.write();
                                            ws.selected_folder = Some(index_path_for_vars.clone());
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
                                            ws.selected_folder = Some(index_path_for_auth.clone());
                                            ws.active_view = AppView::CollectionAuth;
                                            menu_open_collection.set(None);
                                        },
                                        Lock { size: 14 }
                                        "Auth & headers"
                                    }
                                    button {
                                        class: theme::MENU_ITEM,
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            let mut ws = workspace.write();
                                            ws.selected_folder = Some(index_path_for_scripts.clone());
                                            ws.active_view = AppView::CollectionScripts;
                                            menu_open_collection.set(None);
                                        },
                                        CodeIcon { size: 14 }
                                        "Scripts"
                                    }
                                    button {
                                        class: theme::MENU_ITEM,
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            let mut ws = workspace.write();
                                            ws.selected_folder = Some(index_path_for_docs.clone());
                                            ws.active_view = AppView::CollectionDocs;
                                            menu_open_collection.set(None);
                                        },
                                        BookOpen { size: 14 }
                                        "Docs"
                                    }
                                    button {
                                        class: theme::MENU_ITEM,
                                        title: "Send every request in this folder in order",
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            workspace.write().active_view = AppView::Runner(index_path_for_run.clone());
                                            menu_open_collection.set(None);
                                        },
                                        SendIcon { size: 14 }
                                        "Run…"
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
                                    button {
                                        class: theme::MENU_ITEM,
                                        title: "Save as a Postman Collection v2.1 file, which Postman, Insomnia, Bruno and others can import",
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            menu_open_collection.set(None);
                                            let path = index_path_for_export.clone();
                                            spawn(async move {
                                                if let Err(e) = export_to_postman(app_data, path).await {
                                                    update_error.set(Some(e));
                                                }
                                            });
                                        },
                                        Download { size: 14 }
                                        "Export to Postman…"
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
                                    if let Some(idx) = root_idx {
                                        div { class: "border-t border-edge my-1" }
                                        if in_conflict {
                                            button {
                                                class: format!("{} text-amber-300", theme::MENU_ITEM),
                                                title: "Write Velvet's version to the folder, replacing the changes made there",
                                                onclick: move |e| {
                                                    e.stop_propagation();
                                                    menu_open_collection.set(None);
                                                    let Some(dir) = linked_for_keep.clone() else { return };
                                                    spawn(async move {
                                                        let _ = tokio::task::spawn_blocking(move || collection_files::keep_app_version(&dir)).await;
                                                        // Save again so the folder gets this version now.
                                                        app_data.write();
                                                    });
                                                },
                                                SaveIcon { size: 14 }
                                                "Keep Velvet's Version"
                                            }
                                            button {
                                                class: format!("{} text-amber-300", theme::MENU_ITEM),
                                                title: "Replace Velvet's version with what is in the folder",
                                                onclick: move |e| {
                                                    e.stop_propagation();
                                                    menu_open_collection.set(None);
                                                    let Some(dir) = linked_for_disk.clone() else { return };
                                                    spawn(async move {
                                                        let read = {
                                                            let dir = dir.clone();
                                                            tokio::task::spawn_blocking(move || collection_files::reread(&dir)).await
                                                        };
                                                        match read {
                                                            Ok(Ok(reread)) => {
                                                                let mut data = app_data.write();
                                                                collection_files::apply_changed(&mut data.collections, &mut workspace.write().tabs, reread);
                                                            }
                                                            Ok(Err(e)) => update_error.set(Some(format!("Could not read {}: {e}", dir.display()))),
                                                            _ => {}
                                                        }
                                                    });
                                                },
                                                Download { size: 14 }
                                                "Use the Folder's Version"
                                            }
                                        }
                                        if let Some(dir) = linked_for_reveal.clone() {
                                            button {
                                                class: theme::MENU_ITEM,
                                                onclick: move |e| {
                                                    e.stop_propagation();
                                                    menu_open_collection.set(None);
                                                    if let Err(err) = reveal_in_file_manager(&dir) {
                                                        update_error.set(Some(format!("Could not open {}: {err}", dir.display())));
                                                    }
                                                },
                                                FolderOpen { size: 14 }
                                                "Show Folder"
                                            }
                                            if !collection_files::is_placeholder(&dir) {
                                            button {
                                                class: theme::MENU_ITEM,
                                                title: "Keep this collection in Velvet's own data only. The folder stays on disk.",
                                                onclick: move |e| {
                                                    e.stop_propagation();
                                                    menu_open_collection.set(None);
                                                    if let Some(CollectionItem::Folder { path, .. }) = app_data.write().collections.get_mut(idx) {
                                                        *path = None;
                                                    }
                                                },
                                                X { size: 14 }
                                                "Stop Syncing Folder"
                                            }
                                            }
                                        } else {
                                            button {
                                                class: theme::MENU_ITEM,
                                                title: "Keep this collection as a folder of YAML files, one per request, that you can commit to git",
                                                onclick: move |e| {
                                                    e.stop_propagation();
                                                    menu_open_collection.set(None);
                                                    spawn(async move {
                                                        if let Err(e) = save_collection_as_folder(app_data, idx).await {
                                                            update_error.set(Some(e));
                                                        }
                                                    });
                                                },
                                                FolderSync { size: 14 }
                                                "Save as Folder…"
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
                                            root_idx: None,
                                            index_path: child_path,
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
            let request_mark = drop_mark(&drag.read(), &index_path);
            let path_for_drag = index_path.clone();
            let path_for_zones = index_path.clone();

            rsx! {
                div {
                    key: "{req_name}",
                    class: "relative flex items-center gap-2 pr-1.5 h-7 text-[13px] rounded-md cursor-pointer transition-colors group {row_class} {request_mark}",
                    style: "padding-left: {depth * 14 + 26}px",
                    onmousedown: move |e| {
                        if e.trigger_button() == Some(dioxus::html::input_data::MouseButton::Primary)
                            && renaming_item.read().is_none()
                        {
                            *drag.write() = TreeDrag {
                                from: Some((path_for_drag.clone(), e.client_coordinates().y)),
                                ..TreeDrag::default()
                            };
                        }
                    },
                    onclick: move |_| {
                        if drag.read().dropped {
                            return;
                        }
                        if renaming_item.read().as_ref() != Some(&path_for_blur) {
                            let mut ws = workspace.write();
                            ws.add_tab(req.clone(), Some(req.id.clone()));
                            ws.active_view = AppView::Collections;
                        }
                    },
                    DropZones { index_path: path_for_zones, folder_key: None, expanded: false }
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
                            class: "fixed inset-0 z-10 cursor-default",
                            onclick: move |e| {
                                e.stop_propagation();
                                menu_open_collection.set(None);
                            },
                        }
                        div {
                            class: "absolute right-0 top-full mt-1 w-44 z-20 {theme::MENU}",
                            onclick: move |e| e.stop_propagation(),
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

/// Asks where to save the collection or folder at `path` as a Postman
/// collection, and writes it there.
async fn export_to_postman(app_data: Signal<AppData>, path: Vec<usize>) -> Result<(), String> {
    let (name, json) = {
        let data = app_data.read();
        let name = match crate::engine::collections::item_at(&data.collections, &path) {
            Some(CollectionItem::Folder { name, .. }) => name.clone(),
            _ => return Err("That folder no longer exists.".into()),
        };
        let json = crate::engine::postman_export::export_postman(&data.collections, &path)
            .ok_or("That folder no longer exists.")?;
        (name, json)
    };
    let file_name: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let Some(handle) = rfd::AsyncFileDialog::new()
        .set_file_name(format!("{}.postman_collection.json", file_name.trim()))
        .add_filter("JSON", &["json"])
        .save_file()
        .await
    else {
        return Ok(());
    };
    handle
        .write(json.as_bytes())
        .await
        .map_err(|e| format!("Could not export {name}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str, items: Vec<CollectionItem>) -> CollectionItem {
        CollectionItem::Folder {
            name: name.into(),
            items,
            source_url: None,
            variables: Vec::new(),
            auth: Default::default(),
            path: None,
            scripts: Default::default(),
            headers: Vec::new(),
            description: String::new(),
        }
    }

    #[test]
    fn open_folders_follow_their_collection_when_the_order_changes() {
        let before = vec![
            folder("A", vec![folder("Sub", Vec::new())]),
            folder("B", Vec::new()),
            folder("C", Vec::new()),
        ];
        let mut open: HashSet<String> = ["0:A", "0:A/Sub", "2:C"]
            .into_iter()
            .map(String::from)
            .collect();
        let old = top_level_folders(&before);
        // C dragged before A.
        let after = vec![before[2].clone(), before[0].clone(), before[1].clone()];
        rekey_after_move(&mut open, &old, &after);
        let mut keys: Vec<_> = open.iter().cloned().collect();
        keys.sort();
        assert_eq!(keys, vec!["0:C", "1:A", "1:A/Sub"]);
        assert_eq!(
            folder_state_key(&after, &[1, 0]).as_deref(),
            Some("1:A/Sub")
        );
    }
}
