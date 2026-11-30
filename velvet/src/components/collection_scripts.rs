use crate::components::script_editor::ScriptEditor;
use crate::engine::models::{AppData, CollectionItem, RequestScripts, Workspace};
use crate::icons::*;
use dioxus::prelude::*;

/// Scripts for one collection (opened from its sidebar menu). They run for
/// every request in the collection, before the request's own scripts.
#[component]
pub fn CollectionScripts() -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let workspace = use_context::<Signal<Workspace>>();

    let index = workspace.read().selected_collection_index;
    let collection = index.and_then(|i| match app_data.read().collections.get(i) {
        Some(CollectionItem::Folder { name, scripts, .. }) => Some((name.clone(), scripts.clone())),
        _ => None,
    });
    let (Some(index), Some((name, scripts))) = (index, collection) else {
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
                        "These scripts run for every request in this collection, before the request's own scripts (on its Scripts tab)."
                    }
                }
                div { class: "rounded-xl border border-edge bg-panel p-6 text-sm",
                    ScriptEditor {
                        id: "collection-{index}",
                        scripts,
                        on_change: move |next: RequestScripts| {
                            if let Some(CollectionItem::Folder { scripts, .. }) = app_data.write().collections.get_mut(index) {
                                *scripts = next;
                            }
                        },
                    }
                }
            }
        }
    }
}
