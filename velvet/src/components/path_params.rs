use crate::components::kv_table::{KvField, KvTable};
use crate::components::workbench::update_active;
use crate::engine::models::{rows, Workspace};
use crate::theme;
use dioxus::prelude::*;

/// The Path tab: values for the `{{name}}` segments of the URL path.
#[component]
pub fn PathParams(path_params: Vec<(String, String)>) -> Element {
    let workspace = use_context::<Signal<Workspace>>();
    rsx! {
        div { class: "flex flex-col gap-3",
            div { class: theme::SECTION_LABEL, "Path variables" }
            KvTable {
                rows: rows(path_params),
                readonly_keys: true,
                empty_note: "No path variables. Use {{{{name}}}} in the URL path to add one.",
                on_edit: move |(i, field, value): (usize, KvField, String)| {
                    if field == KvField::Value {
                        update_active(workspace, |t| t.request.path_params[i].1 = value);
                    }
                },
            }
        }
    }
}
