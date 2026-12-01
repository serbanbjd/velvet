use crate::components::kv_table::{KvField, KvTable};
use crate::components::workbench::update_active;
use crate::engine::models::{build_url_with_params, enabled_pairs, split_url, KeyValue, Workspace};
use crate::theme;
use dioxus::prelude::*;

/// The Params tab: query parameters, kept in sync with the URL.
#[component]
pub fn QueryParams(params: Vec<KeyValue>) -> Element {
    let workspace = use_context::<Signal<Workspace>>();
    rsx! {
        div { class: "flex flex-col gap-3",
            div { class: theme::SECTION_LABEL, "Query parameters" }
            KvTable {
                rows: params,
                add_label: "Add parameter",
                on_edit: move |(i, field, value): (usize, KvField, String)| {
                    update_active(workspace, |t| {
                        let row = &mut t.request.params[i];
                        match field {
                            KvField::Key => row.key = value,
                            KvField::Value => row.value = value,
                            KvField::Description => row.description = value,
                        }
                        sync_url(&mut t.request);
                    });
                },
                on_toggle: move |(i, on): (usize, bool)| {
                    update_active(workspace, |t| {
                        t.request.params[i].enabled = on;
                        sync_url(&mut t.request);
                    });
                },
                on_remove: move |i: usize| {
                    update_active(workspace, |t| {
                        t.request.params.remove(i);
                        sync_url(&mut t.request);
                    });
                },
                on_add: move |_| {
                    update_active(workspace, |t| t.request.params.push(KeyValue::default()));
                },
            }
        }
    }
}

/// Rewrites the URL's query from the rows that are on.
fn sync_url(request: &mut crate::engine::models::RequestState) {
    let (base, _) = split_url(&request.url);
    request.url = build_url_with_params(&base, &enabled_pairs(&request.params));
}
