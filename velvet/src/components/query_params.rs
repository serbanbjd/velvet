use crate::components::kv_table::{KvField, KvTable};
use crate::components::workbench::update_active;
use crate::engine::models::{build_url_with_params, split_url, Workspace};
use crate::theme;
use dioxus::prelude::*;

/// The Params tab: query parameters, kept in sync with the URL.
#[component]
pub fn QueryParams(params: Vec<(String, String)>) -> Element {
    let workspace = use_context::<Signal<Workspace>>();
    rsx! {
        div { class: "flex flex-col gap-3",
            div { class: theme::SECTION_LABEL, "Query parameters" }
            KvTable {
                rows: params,
                add_label: "Add parameter",
                on_edit: move |(i, field, value): (usize, KvField, String)| {
                    update_active(workspace, |t| {
                        match field {
                            KvField::Key => t.request.params[i].0 = value,
                            KvField::Value => t.request.params[i].1 = value,
                        }
                        let (base, _) = split_url(&t.request.url);
                        t.request.url = build_url_with_params(&base, &t.request.params);
                    });
                },
                on_remove: move |i: usize| {
                    update_active(workspace, |t| {
                        t.request.params.remove(i);
                        let (base, _) = split_url(&t.request.url);
                        t.request.url = build_url_with_params(&base, &t.request.params);
                    });
                },
                on_add: move |_| {
                    update_active(workspace, |t| t.request.params.push((String::new(), String::new())));
                },
            }
        }
    }
}
