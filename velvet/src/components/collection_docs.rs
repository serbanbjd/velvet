use crate::components::docs_editor::DocsEditor;
use crate::engine::collections::{item_at, item_at_mut};
use crate::engine::models::{AppData, CollectionItem, Workspace};
use crate::icons::*;
use dioxus::prelude::*;

/// Docs for one collection or folder (opened from its sidebar menu).
#[component]
pub fn CollectionDocs() -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let workspace = use_context::<Signal<Workspace>>();

    let path = workspace.read().selected_folder.clone();
    let folder = path
        .as_ref()
        .and_then(|p| match item_at(&app_data.read().collections, p) {
            Some(CollectionItem::Folder {
                name, description, ..
            }) => Some((name.clone(), description.clone())),
            _ => None,
        });
    let (Some(path), Some((name, description))) = (path, folder) else {
        return rsx! {
            div { class: "flex-1 flex items-center justify-center text-slate-500", "Pick a collection from the sidebar" }
        };
    };
    let what = if path.len() == 1 {
        "collection"
    } else {
        "folder"
    };

    rsx! {
        div { class: "flex-1 flex flex-col min-h-0 bg-canvas",
            div { class: "flex-1 overflow-y-auto px-8 py-7",
                div { class: "mb-6",
                    div { class: "flex items-center gap-3",
                        div { class: "size-8 rounded-lg bg-accent/15 text-accent flex items-center justify-center shrink-0", BookOpen { size: 18 } }
                        h2 { class: "text-xl font-bold text-slate-100 truncate", "{name}" }
                        span { class: "px-2 py-0.5 rounded bg-raised border border-edge text-xs text-slate-400", "Docs" }
                    }
                    p { class: "mt-2 text-sm text-slate-400",
                        "Notes about this {what}, in Markdown. Each request has its own on its Docs tab."
                    }
                }
                div { class: "rounded-xl border border-edge bg-panel p-6 max-w-4xl",
                    DocsEditor {
                        key: "{path:?}",
                        id: "folder-{path:?}",
                        text: description,
                        placeholder: "Describe this {what} in Markdown: what the API does, how to authenticate, links.",
                        on_change: move |text: String| {
                            if let Some(CollectionItem::Folder { description, .. }) = item_at_mut(&mut app_data.write().collections, &path) {
                                *description = text;
                            }
                        },
                    }
                }
            }
        }
    }
}
