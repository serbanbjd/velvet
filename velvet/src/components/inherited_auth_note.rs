use crate::components::auth_editor::auth_type_label;
use crate::engine::models::{AppView, AuthConfig, Workspace};
use crate::icons::*;
use dioxus::prelude::*;

/// What an inheriting request will actually send, with a link to the
/// page of the folder or collection it comes from.
#[component]
pub fn InheritedAuthNote(
    /// Whether the request is saved in a collection.
    saved: bool,
    /// The folder or collection whose auth it gets (index path, name).
    source: Option<(Vec<usize>, String)>,
    /// The request's collection, to set auth on when nothing above sets one.
    collection: Option<usize>,
    inherited: AuthConfig,
) -> Element {
    let mut workspace = use_context::<Signal<Workspace>>();
    if !saved {
        return rsx! {
            p { class: "flex items-start gap-2 text-slate-500",
                Info { size: 16, class: "shrink-0 mt-0.5" }
                "This request isn't saved in a collection, so it is sent without authorization."
            }
        };
    }
    let label = auth_type_label(&inherited.auth_type);
    let (target, text, from) = match source {
        Some((path, name)) => {
            let kind = if path.len() == 1 {
                "collection"
            } else {
                "folder"
            };
            (Some(path), format!("Uses {label} from {kind} "), Some(name))
        }
        None => (
            collection.map(|i| vec![i]),
            "No folder or collection above this request sets auth, so it is sent without it."
                .to_string(),
            None,
        ),
    };
    rsx! {
        div { class: "flex items-center gap-3 rounded-lg border border-edge bg-raised px-4 py-3",
            Lock { size: 16, class: "shrink-0 text-accent" }
            span { class: "text-slate-300",
                "{text}"
                if let Some(from) = from {
                    span { class: "font-semibold text-slate-100", "{from}" }
                }
            }
            if let Some(target) = target {
                button {
                    class: "ml-auto shrink-0 whitespace-nowrap text-xs font-semibold text-accent-ink hover:underline",
                    onclick: move |_| {
                        let mut ws = workspace.write();
                        ws.selected_folder = Some(target.clone());
                        ws.active_view = AppView::CollectionAuth;
                    },
                    "Edit auth"
                }
            }
        }
    }
}
