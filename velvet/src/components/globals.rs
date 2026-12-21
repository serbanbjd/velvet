use crate::components::variable_table::VariableTable;
use crate::engine::models::AppData;
use crate::engine::variables::VarSource;
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;

/// The workspace's global variables (Environments → Globals).
#[component]
pub fn Globals() -> Element {
    let app_data = use_context::<Signal<AppData>>();
    let total = app_data.read().globals.len();
    let workspace_id = app_data.read().active_workspace_id.clone();

    rsx! {
        div { class: "flex-1 flex flex-col min-h-0 bg-canvas",
            div { class: "flex-1 overflow-y-auto px-8 py-7",
                div { class: "mb-6",
                    div { class: "flex items-center gap-3",
                        div { class: "size-8 rounded-lg bg-accent/15 text-accent flex items-center justify-center shrink-0", Globe { size: 18 } }
                        h2 { class: "text-xl font-bold text-slate-100 truncate", "Globals" }
                        span { class: "px-2 py-0.5 rounded bg-raised border border-edge text-xs text-slate-400", "Workspace variables" }
                    }
                    p { class: "mt-2 text-sm text-slate-400",
                        "Every request in this workspace can use these as "
                        code { class: "font-mono text-accent-ink", "{{{{name}}}}" }
                        ", whatever its collection or environment. A collection's, folder's or environment's variable of the same name wins."
                    }
                }
                VariableTable { source: VarSource::Globals, identity: "globals-{workspace_id}" }
            }
            div { class: "h-11 shrink-0 flex items-center gap-6 px-8 border-t border-edge bg-panel text-xs",
                div { class: "flex items-center gap-2",
                    span { class: theme::SECTION_LABEL, "Scope" }
                    span { class: "px-2 py-0.5 rounded bg-accent/15 text-accent-ink font-semibold border border-accent/30", "Workspace" }
                }
                div { class: "flex items-center gap-2",
                    span { class: theme::SECTION_LABEL, "Total variables" }
                    span { class: "font-mono text-slate-300", "{total} defined" }
                }
            }
        }
    }
}
