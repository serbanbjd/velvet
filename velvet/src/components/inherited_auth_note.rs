use crate::components::auth_editor::auth_type_label;
use crate::engine::models::{AppView, AuthConfig, Workspace};
use crate::icons::*;
use dioxus::prelude::*;

/// What an inheriting request will actually send, with a link to the
/// collection's Authorization page.
#[component]
pub fn InheritedAuthNote(
    collection_index: Option<usize>,
    collection_name: Option<String>,
    inherited: AuthConfig,
) -> Element {
    let mut workspace = use_context::<Signal<Workspace>>();
    let (Some(index), Some(name)) = (collection_index, collection_name) else {
        return rsx! {
            p { class: "flex items-start gap-2 text-slate-500",
                Info { size: 16, class: "shrink-0 mt-0.5" }
                "This request isn't saved in a collection, so it is sent without authorization."
            }
        };
    };
    let label = auth_type_label(&inherited.auth_type);
    rsx! {
        div { class: "flex items-center gap-3 rounded-lg border border-edge bg-raised px-4 py-3",
            Lock { size: 16, class: "shrink-0 text-accent" }
            span { class: "text-slate-300",
                "Uses "
                span { class: "font-semibold text-slate-100", "{label}" }
                " from collection "
                span { class: "font-semibold text-slate-100", "{name}" }
            }
            button {
                class: "ml-auto shrink-0 whitespace-nowrap text-xs font-semibold text-accent-ink hover:underline",
                onclick: move |_| {
                    let mut ws = workspace.write();
                    ws.selected_collection_index = Some(index);
                    ws.active_view = AppView::CollectionAuth;
                },
                "Edit collection auth"
            }
        }
    }
}
