use crate::components::folder_picker::FolderPicker;
use crate::engine::collections::{append_to_folder, folder_has_request, folder_name_path, new_id};
use crate::engine::models::{AppData, CollectionItem, Workspace};
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;

/// "Save to collection" dialog for the active tab: name the request and pick
/// any collection or nested folder to put it in.
#[component]
pub fn SaveRequestModal(on_close: EventHandler<()>) -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let mut workspace = use_context::<Signal<Workspace>>();

    let mut name = use_signal(|| {
        let ws = workspace.read();
        ws.tabs
            .iter()
            .find(|t| t.id == ws.active_tab_id)
            .map(|t| t.request.name.clone())
            .filter(|n| n != "Untitled Request")
            .unwrap_or_default()
    });
    let mut selected = use_signal(|| {
        let has_collection = app_data
            .read()
            .collections
            .iter()
            .any(|c| matches!(c, CollectionItem::Folder { .. }));
        has_collection.then(|| vec![0usize])
    });
    let mut new_collection_name = use_signal(String::new);
    let mut is_adding_collection = use_signal(|| false);

    let collections = app_data.read().collections.clone();
    let trimmed = name.read().trim().to_string();
    let destination = selected.read().clone();
    let destination_label = destination
        .as_ref()
        .and_then(|p| folder_name_path(&collections, p));
    let error = match &destination {
        Some(path) if !trimmed.is_empty() && folder_has_request(&collections, path, &trimmed) => {
            Some(format!("\"{}\" already exists in this folder.", trimmed))
        }
        _ => None,
    };
    let can_save = !trimmed.is_empty()
        && destination.as_ref().is_some_and(|p| !p.is_empty())
        && error.is_none();

    let save = use_callback(move |_: ()| {
        let request_name = name.read().trim().to_string();
        let Some(folder_path) = selected.read().clone() else {
            return;
        };
        if request_name.is_empty() || folder_path.is_empty() {
            return;
        }
        let mut data = app_data.write();
        if folder_has_request(&data.collections, &folder_path, &request_name) {
            return;
        }
        if folder_name_path(&data.collections, &folder_path).is_none() {
            return;
        }
        let mut ws = workspace.write();
        let active_id = ws.active_tab_id;
        let Some(tab) = ws.tabs.iter_mut().find(|t| t.id == active_id) else {
            return;
        };
        let id = new_id();
        let mut request = tab.request.clone();
        request.id = id.clone();
        request.name = request_name.clone();
        request.response = None;
        request.is_loading = false;
        // A connection's messages stay with the tab.
        request.ws_log = Default::default();
        append_to_folder(
            &mut data.collections,
            &folder_path,
            CollectionItem::Request(request_name.clone(), request),
        );
        tab.request.id = id.clone();
        tab.request.name = request_name.clone();
        tab.saved_id = Some(id);
        drop(ws);
        drop(data);
        on_close.call(());
    });

    rsx! {
        div {
            class: theme::MODAL_BACKDROP,
            onclick: move |_| on_close.call(()),
            div {
                class: "{theme::MODAL_PANEL} max-w-lg",
                onclick: move |e| e.stop_propagation(),
                onkeydown: move |evt| {
                    if evt.key() == Key::Escape {
                        on_close.call(());
                    }
                },

                div { class: "px-6 py-4 border-b border-edge flex items-center justify-between",
                    div { class: "flex items-center gap-3",
                        div { class: "size-8 rounded-lg bg-accent/15 text-accent flex items-center justify-center", SaveIcon { size: 18 } }
                        h3 { class: "font-semibold text-base text-slate-100", "Save to collection" }
                    }
                    button {
                        class: theme::ICON_BUTTON,
                        onclick: move |_| on_close.call(()),
                        X { size: 18 }
                    }
                }

                div { class: "p-6 flex flex-col gap-5",
                    label { class: "flex flex-col gap-2",
                        span { class: theme::SECTION_LABEL, "Request name" }
                        input {
                            autocorrect: "off",
                            autocapitalize: "off",
                            spellcheck: false,
                            autofocus: true,
                            class: "w-full {theme::INPUT} py-2.5",
                            placeholder: "e.g. Get user profile",
                            value: "{name}",
                            oninput: move |evt| name.set(evt.value()),
                            onkeydown: move |evt| {
                                if evt.key() == Key::Enter {
                                    save.call(());
                                }
                            },
                        }
                    }
                    div { class: "flex flex-col gap-2",
                        div { class: "flex items-center justify-between",
                            span { class: theme::SECTION_LABEL, "Save in" }
                            if !*is_adding_collection.read() {
                                button {
                                    class: "inline-flex items-center gap-1 text-xs font-medium text-accent-ink hover:underline",
                                    onclick: move |_| is_adding_collection.set(true),
                                    FolderPlus { size: 13 }
                                    "New collection"
                                }
                            }
                        }
                        if *is_adding_collection.read() {
                            input {
                                autocorrect: "off",
                                autocapitalize: "off",
                                spellcheck: false,
                                autofocus: true,
                                class: "w-full {theme::INPUT} py-2",
                                placeholder: "Collection name, then Enter",
                                value: "{new_collection_name}",
                                oninput: move |evt| new_collection_name.set(evt.value()),
                                onkeydown: move |evt| {
                                    if evt.key() == Key::Enter {
                                        let collection_name = new_collection_name.read().trim().to_string();
                                        if !collection_name.is_empty() {
                                            let mut data = app_data.write();
                                            data.collections.push(CollectionItem::Folder { name: collection_name, items: vec![], source_url: None, variables: vec![], auth: Default::default(), path: None, scripts: Default::default(), headers: Vec::new(), description: String::new() });
                                            let new_index = data.collections.len() - 1;
                                            drop(data);
                                            selected.set(Some(vec![new_index]));
                                        }
                                        new_collection_name.set(String::new());
                                        is_adding_collection.set(false);
                                    } else if evt.key() == Key::Escape {
                                        evt.stop_propagation();
                                        is_adding_collection.set(false);
                                    }
                                },
                            }
                        }
                        FolderPicker { collections, selected }
                    }
                    if let Some(message) = error {
                        p { class: "flex items-center gap-2 text-sm text-rose-400",
                            AlertCircle { size: 14 }
                            "{message}"
                        }
                    }
                }

                div { class: "px-6 py-4 bg-panel border-t border-edge flex items-center justify-between gap-3",
                    span { class: "text-xs text-slate-500 truncate",
                        if let Some(label) = destination_label {
                            "Saving to "
                            span { class: "text-slate-300", "{label}" }
                        } else {
                            "Pick a collection or folder"
                        }
                    }
                    div { class: "flex gap-3 shrink-0",
                        button {
                            class: theme::BUTTON_GHOST,
                            onclick: move |_| on_close.call(()),
                            "Cancel"
                        }
                        button {
                            class: theme::BUTTON_PRIMARY,
                            disabled: !can_save,
                            onclick: move |_| save.call(()),
                            SaveIcon { size: 16 }
                            "Save"
                        }
                    }
                }
            }
        }
    }
}
