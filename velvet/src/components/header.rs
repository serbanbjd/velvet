use dioxus::prelude::*;

#[component]
pub fn Header() -> Element {
    rsx! {
        header { class: "w-full border-b border-slate-700 bg-slate-800 px-6 h-16 flex items-center justify-between",
            div { class: "flex items-center gap-3",
                div { class: "flex items-center justify-center size-8 bg-blue-600 rounded-lg text-white font-bold",
                    "V"
                }
                h1 { class: "text-lg font-bold tracking-tight text-white", "Velvet" }
            }
        }
    }
}
