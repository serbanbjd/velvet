use crate::components::auth_editor::{auth_type_label, AuthEdit, AuthEditor};
use crate::components::kv_table::{KvField, KvTable};
use crate::engine::collections::{item_at, item_at_mut};
use crate::engine::models::{AppData, AuthType, CollectionItem, KeyValue, Workspace};
use crate::engine::variables::{inherited_auth_in, inherited_auth_source};
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;

/// Default authorization and headers of one collection or folder (opened
/// from its sidebar menu). Requests inside whose auth is "Inherit" use the
/// nearest folder's auth; every request inside gets the headers.
#[component]
pub fn CollectionAuth() -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let workspace = use_context::<Signal<Workspace>>();

    let path = workspace.read().selected_folder.clone();
    let folder = path
        .as_ref()
        .and_then(|p| match item_at(&app_data.read().collections, p) {
            Some(CollectionItem::Folder {
                name,
                auth,
                headers,
                ..
            }) => Some((name.clone(), auth.clone(), headers.clone())),
            _ => None,
        });
    let (Some(path), Some((name, mut auth, headers))) = (path, folder) else {
        return rsx! {
            div { class: "flex-1 flex items-center justify-center text-slate-500", "Pick a collection from the sidebar" }
        };
    };
    let is_collection = path.len() == 1;
    // In a folder, no auth means "inherit": a folder can't turn auth off.
    if !is_collection && auth.auth_type == AuthType::None {
        auth.auth_type = AuthType::Inherit;
    }
    let parent = path[..path.len() - 1].to_vec();
    let (inherited, inherited_from) = {
        let data = app_data.read();
        let at = (!parent.is_empty()).then_some(parent.as_slice());
        (
            inherited_auth_in(&data.collections, at),
            inherited_auth_source(&data, at).map(|(_, name)| name),
        )
    };
    let inherited_label = auth_type_label(&inherited.auth_type);
    let kind = if is_collection {
        "collection"
    } else {
        "folder"
    };
    let path_for_auth = path.clone();
    let path_for_edit = path.clone();
    let path_for_toggle = path.clone();
    let path_for_remove = path.clone();
    let path_for_add = path.clone();
    let mut edit_headers = move |path: &[usize], f: &dyn Fn(&mut Vec<KeyValue>)| {
        if let Some(CollectionItem::Folder { headers, .. }) =
            item_at_mut(&mut app_data.write().collections, path)
        {
            f(headers);
        }
    };

    rsx! {
        div { class: "flex-1 flex flex-col min-h-0 bg-canvas",
            div { class: "flex-1 overflow-y-auto px-8 py-7",
                div { class: "mb-6",
                    div { class: "flex items-center gap-3",
                        div { class: "size-8 rounded-lg bg-accent/15 text-accent flex items-center justify-center shrink-0", Lock { size: 18 } }
                        h2 { class: "text-xl font-bold text-slate-100 truncate", "{name}" }
                        span { class: "px-2 py-0.5 rounded bg-raised border border-edge text-xs text-slate-400", "Auth & headers" }
                    }
                    p { class: "mt-2 text-sm text-slate-400",
                        "Requests in this {kind} set to "
                        span { class: "font-semibold text-slate-200", "Inherit" }
                        " use this authorization, unless a folder closer to them sets its own. New requests inherit by default; a request can still pick its own on its Auth tab."
                    }
                }
                div { class: "rounded-xl border border-edge bg-panel p-6 text-sm",
                    AuthEditor {
                        auth,
                        allow_inherit: !is_collection,
                        allow_none: is_collection,
                        at: Some(path.clone()),
                        on_edit: move |f: AuthEdit| {
                            if let Some(CollectionItem::Folder { auth, .. }) = item_at_mut(&mut app_data.write().collections, &path_for_auth) {
                                f(auth);
                            }
                        },
                        p { class: "flex items-start gap-2 text-slate-400",
                            Info { size: 16, class: "shrink-0 mt-0.5" }
                            match inherited_from {
                                Some(from) => rsx! {
                                    span {
                                        "Uses "
                                        span { class: "font-semibold text-slate-200", "{inherited_label}" }
                                        " from "
                                        span { class: "font-semibold text-slate-200", "{from}" }
                                        "."
                                    }
                                },
                                None => rsx! { span { "Nothing above this folder sets auth, so its requests are sent without it." } },
                            }
                        }
                    }
                }
                div { class: "mt-8 mb-3",
                    div { class: theme::SECTION_LABEL, "Headers" }
                    p { class: "mt-1 text-sm text-slate-400",
                        "Sent with every request in this {kind}. A request's own header of the same name replaces one from here, and a folder's replaces the collection's."
                    }
                }
                KvTable {
                    rows: headers,
                    key_label: "Header",
                    add_label: "Add header",
                    on_edit: move |(i, field, value): (usize, KvField, String)| {
                        edit_headers(&path_for_edit, &|headers| {
                            let row = &mut headers[i];
                            match field {
                                KvField::Key => row.key = value.clone(),
                                KvField::Value => row.value = value.clone(),
                                KvField::Description => row.description = value.clone(),
                            }
                        });
                    },
                    on_toggle: move |(i, on): (usize, bool)| edit_headers(&path_for_toggle, &|headers| headers[i].enabled = on),
                    on_remove: move |i: usize| edit_headers(&path_for_remove, &|headers| { headers.remove(i); }),
                    on_add: move |_| edit_headers(&path_for_add, &|headers| headers.push(KeyValue::default())),
                }
            }
        }
    }
}
