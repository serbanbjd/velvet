use crate::components::auth_editor::{AuthEdit, AuthEditor};
use crate::engine::models::{AppData, CollectionItem, Workspace};
use crate::icons::*;
use dioxus::prelude::*;

/// Default authorization for one collection (opened from its sidebar menu).
/// Requests whose auth is "Inherit from collection" are sent with it.
#[component]
pub fn CollectionAuth() -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let workspace = use_context::<Signal<Workspace>>();

    let index = workspace.read().selected_collection_index;
    let collection = index.and_then(|i| match app_data.read().collections.get(i) {
        Some(CollectionItem::Folder { name, auth, .. }) => Some((name.clone(), auth.clone())),
        _ => None,
    });
    let (Some(index), Some((name, auth))) = (index, collection) else {
        return rsx! {
            div { class: "flex-1 flex items-center justify-center text-slate-500", "Pick a collection from the sidebar" }
        };
    };

    rsx! {
        div { class: "flex-1 flex flex-col min-h-0 bg-canvas",
            div { class: "flex-1 overflow-y-auto px-8 py-7",
                div { class: "mb-6",
                    div { class: "flex items-center gap-3",
                        div { class: "size-8 rounded-lg bg-accent/15 text-accent flex items-center justify-center shrink-0", Lock { size: 18 } }
                        h2 { class: "text-xl font-bold text-slate-100 truncate", "{name}" }
                        span { class: "px-2 py-0.5 rounded bg-raised border border-edge text-xs text-slate-400", "Authorization" }
                    }
                    p { class: "mt-2 text-sm text-slate-400",
                        "Requests in this collection set to "
                        span { class: "font-semibold text-slate-200", "Inherit from collection" }
                        " use this authorization. New requests inherit by default; a request can still pick its own on its Auth tab."
                    }
                }
                div { class: "rounded-xl border border-edge bg-panel p-6 text-sm",
                    AuthEditor {
                        auth,
                        allow_inherit: false,
                        collection_ref: Some((name.clone(), String::new())),
                        on_edit: move |f: AuthEdit| {
                            if let Some(CollectionItem::Folder { auth, .. }) = app_data.write().collections.get_mut(index) {
                                f(auth);
                            }
                        },
                    }
                }
            }
        }
    }
}
