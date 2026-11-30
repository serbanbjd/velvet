use dioxus::prelude::*;

/// Centered placeholder for a pane with nothing to show yet: an icon in a
/// soft circle, a short title, an optional hint line and optional actions
/// (`children`). Used so every empty pane looks the same.
#[component]
pub fn EmptyState(
    icon: Element,
    title: String,
    #[props(default)] hint: String,
    #[props(default)] children: Element,
) -> Element {
    rsx! {
        div { class: "flex-1 h-full flex flex-col items-center justify-center gap-3 px-6 py-8 text-center font-sans",
            div { class: "size-11 rounded-full bg-raised ring-1 ring-edge flex items-center justify-center text-slate-400",
                {icon}
            }
            div { class: "flex flex-col gap-1 max-w-sm",
                span { class: "text-sm font-medium text-slate-300", "{title}" }
                if !hint.is_empty() {
                    span { class: "text-xs leading-relaxed text-slate-500", "{hint}" }
                }
            }
            {children}
        }
    }
}
