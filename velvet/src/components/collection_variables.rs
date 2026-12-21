use crate::components::variable_table::VariableTable;
use crate::engine::collections::item_at;
use crate::engine::models::{AppData, CollectionItem, Workspace};
use crate::engine::variables::VarSource;
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;

/// Variables page for one collection or folder (opened from its sidebar
/// menu).
#[component]
pub fn CollectionVariables() -> Element {
    let app_data = use_context::<Signal<AppData>>();
    let workspace = use_context::<Signal<Workspace>>();

    let path = workspace.read().selected_folder.clone();
    let folder = path
        .as_ref()
        .and_then(|p| match item_at(&app_data.read().collections, p) {
            Some(CollectionItem::Folder {
                name, variables, ..
            }) => Some((name.clone(), variables.clone())),
            _ => None,
        });
    // A collection kept as a folder can have a .env file beside it.
    let dotenv_dir = path.as_ref().filter(|p| p.len() == 1).and_then(|p| {
        match app_data.read().collections.get(p[0]) {
            Some(CollectionItem::Folder {
                path: Some(dir), ..
            }) => Some(dir.clone()),
            _ => None,
        }
    });
    let dotenv_names: Vec<String> = dotenv_dir
        .as_deref()
        .map(|dir| {
            crate::engine::dotenv::variables(std::path::Path::new(dir))
                .into_iter()
                .map(|v| v.key)
                .collect()
        })
        .unwrap_or_default();
    let (Some(path), Some((name, variables))) = (path, folder) else {
        return rsx! {
            div { class: "flex-1 flex items-center justify-center text-slate-500", "Pick a collection from the sidebar" }
        };
    };

    let active_env = app_data
        .read()
        .environments
        .iter()
        .find(|e| e.is_active)
        .cloned();
    let overridden: Vec<String> = match &active_env {
        Some(env) => variables
            .iter()
            .filter(|v| v.enabled && env.variables.iter().any(|e| e.enabled && e.key == v.key))
            .map(|v| v.key.clone())
            .collect(),
        None => Vec::new(),
    };
    let total = variables.len();
    let is_collection = path.len() == 1;
    let kind = if is_collection {
        "Collection"
    } else {
        "Folder"
    };
    let kind_lower = kind.to_lowercase();

    rsx! {
        div { class: "flex-1 flex flex-col min-h-0 bg-canvas",
            div { class: "flex-1 overflow-y-auto px-8 py-7",
                div { class: "mb-6",
                    div { class: "flex items-center gap-3",
                        div { class: "size-8 rounded-lg bg-accent/15 text-accent flex items-center justify-center shrink-0", FolderOpen { size: 18 } }
                        h2 { class: "text-xl font-bold text-slate-100 truncate", "{name}" }
                        span { class: "px-2 py-0.5 rounded bg-raised border border-edge text-xs text-slate-400", "{kind} variables" }
                    }
                    p { class: "mt-2 text-sm text-slate-400",
                        "Every request in this {kind_lower} can use these as "
                        code { class: "font-mono text-accent-ink", "{{{{name}}}}" }
                        if is_collection {
                            ". A folder's variable of the same name wins inside that folder, and the active environment's value wins over both."
                        } else {
                            ". They win over the collection's and outer folders' variables of the same name; the active environment's value wins over all of them."
                        }
                    }
                }

                VariableTable { source: VarSource::Collection(path.clone()), identity: "folder-{path:?}-{name}" }

                if let Some(dir) = dotenv_dir {
                    div { class: "mt-4 flex items-start gap-2 rounded-lg border border-edge bg-panel px-4 py-3 text-sm text-slate-400",
                        Info { size: 16, class: "shrink-0 mt-0.5" }
                        div { class: "flex flex-col gap-1 min-w-0",
                            span {
                                "Values in "
                                span { class: "font-mono text-slate-300 break-all", "{dir}/.env" }
                                " (kept out of git) are available as "
                                code { class: "font-mono text-accent-ink", "{{{{process.env.NAME}}}}" }
                                "."
                            }
                            if dotenv_names.is_empty() {
                                span { class: "text-xs text-slate-500", "There's no .env file there yet." }
                            } else {
                                span { class: "font-mono text-xs text-slate-300 break-all", "{dotenv_names.join(\", \")}" }
                            }
                        }
                    }
                }

                if !overridden.is_empty() {
                    div { class: "mt-4 flex items-start gap-2 rounded-lg border border-amber-500/30 bg-amber-500/10 px-4 py-3 text-sm text-amber-200",
                        Info { size: 16, class: "shrink-0 mt-0.5 text-amber-400" }
                        span {
                            "Overridden by the active environment "
                            span { class: "font-semibold", "{active_env.as_ref().map(|e| e.name.clone()).unwrap_or_default()}" }
                            ": "
                            span { class: "font-mono", "{overridden.join(\", \")}" }
                        }
                    }
                }
            }
            div { class: "h-11 shrink-0 flex items-center gap-6 px-8 border-t border-edge bg-panel text-xs",
                div { class: "flex items-center gap-2",
                    span { class: theme::SECTION_LABEL, "Scope" }
                    span { class: "px-2 py-0.5 rounded bg-accent/15 text-accent-ink font-semibold border border-accent/30", "{kind} ({name})" }
                }
                div { class: "flex items-center gap-2",
                    span { class: theme::SECTION_LABEL, "Total variables" }
                    span { class: "font-mono text-slate-300", "{total} defined" }
                }
            }
        }
    }
}
