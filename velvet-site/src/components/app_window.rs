use dioxus::prelude::*;

/// A screenshot of the app in a desktop window frame.
#[component]
pub fn AppWindow(src: String, alt: &'static str, #[props(default)] glow: bool) -> Element {
    rsx! {
        div { class: "relative",
            if glow {
                div { class: "pointer-events-none absolute -inset-x-10 -top-10 bottom-0 rounded-[3rem] bg-accent/25 blur-3xl" }
            }
            div { class: "relative overflow-hidden rounded-xl border border-edge bg-panel shadow-2xl shadow-black/60 ring-1 ring-white/5",
                div { class: "flex items-center gap-2 h-9 px-4 border-b border-edge-soft bg-raised",
                    span { class: "size-3 rounded-full bg-[#ff5f57]" }
                    span { class: "size-3 rounded-full bg-[#febc2e]" }
                    span { class: "size-3 rounded-full bg-[#28c840]" }
                    span { class: "flex-1 text-center text-xs font-medium text-slate-500 pr-14", "Velvet" }
                }
                img { src, alt, class: "block w-full", loading: if glow { "eager" } else { "lazy" }, width: "1440", height: "875" }
            }
        }
    }
}
