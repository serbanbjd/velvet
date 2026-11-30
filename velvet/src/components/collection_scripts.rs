use crate::components::script_editor::ScriptEditor;
use crate::engine::collections::{item_at, item_at_mut};
use crate::engine::models::{AppData, CollectionItem, RequestScripts, Workspace};
use crate::icons::*;
use dioxus::prelude::*;

/// Scripts for one collection or folder (opened from its sidebar menu).
/// They run for every request inside, before the request's own scripts.
#[component]
pub fn CollectionScripts() -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let workspace = use_context::<Signal<Workspace>>();

    let path = workspace.read().selected_folder.clone();
    let folder = path
        .as_ref()
        .and_then(|p| match item_at(&app_data.read().collections, p) {
            Some(CollectionItem::Folder { name, scripts, .. }) => {
                Some((name.clone(), scripts.clone()))
            }
            _ => None,
        });
    let (Some(path), Some((name, scripts))) = (path, folder) else {
        return rsx! {
            div { class: "flex-1 flex items-center justify-center text-slate-500", "Pick a collection from the sidebar" }
        };
    };

    rsx! {
        div { class: "flex-1 flex flex-col min-h-0 bg-canvas",
            div { class: "flex-1 overflow-y-auto px-8 py-7",
                div { class: "mb-6",
                    div { class: "flex items-center gap-3",
                        div { class: "size-8 rounded-lg bg-accent/15 text-accent flex items-center justify-center shrink-0", CodeIcon { size: 18 } }
                        h2 { class: "text-xl font-bold text-slate-100 truncate", "{name}" }
                        span { class: "px-2 py-0.5 rounded bg-raised border border-edge text-xs text-slate-400", "Scripts" }
                    }
                    p { class: "mt-2 text-sm text-slate-400",
                        if path.len() == 1 {
                            "These scripts run for every request in this collection, before the scripts of its folders and the request's own (on its Scripts tab)."
                        } else {
                            "These scripts run for every request in this folder, after the scripts of the collection and the folders above it, and before the request's own (on its Scripts tab)."
                        }
                    }
                }
                div { class: "rounded-xl border border-edge bg-panel p-6 text-sm",
                    ScriptEditor {
                        id: "folder-{path:?}",
                        scripts,
                        on_change: move |next: RequestScripts| {
                            if let Some(CollectionItem::Folder { scripts, .. }) = item_at_mut(&mut app_data.write().collections, &path) {
                                *scripts = next;
                            }
                        },
                    }
                }
            }
        }
    }
}
