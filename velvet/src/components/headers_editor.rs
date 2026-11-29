use crate::components::kv_table::{KvField, KvTable};
use crate::components::workbench::update_active;
use crate::engine::models::Workspace;
use crate::theme;
use dioxus::prelude::*;

/// The Headers tab. `locked` rows are ones the Auth tab overrides.
#[component]
pub fn HeadersEditor(headers: Vec<(String, String)>, locked: Vec<usize>) -> Element {
    let workspace = use_context::<Signal<Workspace>>();
    rsx! {
        div { class: "flex flex-col gap-3",
            div { class: theme::SECTION_LABEL, "Headers" }
            KvTable {
                rows: headers,
                key_label: "Header",
                add_label: "Add header",
                locked_rows: locked,
                locked_note: "Managed by the Auth tab",
                on_edit: move |(i, field, value): (usize, KvField, String)| {
                    update_active(workspace, |t| match field {
                        KvField::Key => t.request.headers[i].0 = value,
                        KvField::Value => t.request.headers[i].1 = value,
                    });
                },
                on_remove: move |i: usize| update_active(workspace, |t| { t.request.headers.remove(i); }),
                on_add: move |_| update_active(workspace, |t| t.request.headers.push((String::new(), String::new()))),
            }
        }
    }
}
