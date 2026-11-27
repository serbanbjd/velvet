use crate::components::folder_picker::FolderPicker;
use crate::engine::collections::{check_move, item_at, item_name, move_item_and_tabs};
use crate::engine::models::{AppData, CollectionItem, Workspace};
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;

/// "Move to…" dialog for a saved request or folder in the sidebar tree.
#[component]
pub fn MoveItemModal(index_path: Vec<usize>, on_close: EventHandler<()>) -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let mut workspace = use_context::<Signal<Workspace>>();
    let selected = use_signal(|| None::<Vec<usize>>);

    let collections = app_data.read().collections.clone();
    let Some(item) = item_at(&collections, &index_path).cloned() else {
        return rsx! {};
    };
    let is_folder = matches!(item, CollectionItem::Folder { .. });
    let name = item_name(&item).to_string();
    let destination = selected.read().clone();
    let check = destination
        .as_ref()
        .map(|to| check_move(&collections, &index_path, to));
    let error = match &check {
        Some(Err(e)) => Some(e.to_string()),
        _ => None,
    };
    let can_move = matches!(check, Some(Ok(())));
    let from = index_path.clone();

    rsx! {
        div {
            class: theme::MODAL_BACKDROP,
            onclick: move |_| on_close.call(()),
            div {
                class: "{theme::MODAL_PANEL} max-w-lg",
                onclick: move |e| e.stop_propagation(),

                div { class: "px-6 py-4 border-b border-edge flex items-center justify-between",
                    div { class: "flex items-center gap-3 min-w-0",
                        div { class: "size-8 rounded-lg bg-accent/15 text-accent flex items-center justify-center shrink-0", FolderInput { size: 18 } }
                        h3 { class: "font-semibold text-base text-slate-100 truncate", "Move \"{name}\"" }
                    }
                    button {
                        class: theme::ICON_BUTTON,
                        onclick: move |_| on_close.call(()),
                        X { size: 18 }
                    }
                }

                div { class: "p-6 flex flex-col gap-3",
                    span { class: theme::SECTION_LABEL, "Move to" }
                    FolderPicker {
                        collections,
                        selected,
                        exclude: if is_folder { Some(index_path.clone()) } else { None },
                        allow_root: is_folder,
                    }
                    if let Some(message) = error {
                        p { class: "flex items-center gap-2 text-sm text-rose-400",
                            AlertCircle { size: 14 }
                            "{message}"
                        }
                    }
                }

                div { class: "px-6 py-4 bg-panel border-t border-edge flex justify-end gap-3",
                    button {
                        class: theme::BUTTON_GHOST,
                        onclick: move |_| on_close.call(()),
                        "Cancel"
                    }
                    button {
                        class: theme::BUTTON_PRIMARY,
                        disabled: !can_move,
                        onclick: move |_| {
                            let Some(to) = selected.read().clone() else { return };
                            let mut data = app_data.write();
                            let mut ws = workspace.write();
                            if move_item_and_tabs(&mut data.collections, &mut ws.tabs, &from, &to).is_ok() {
                                drop(ws);
                                drop(data);
                                on_close.call(());
                            }
                        },
                        FolderInput { size: 16 }
                        "Move"
                    }
                }
            }
        }
    }
}
