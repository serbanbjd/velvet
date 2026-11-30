use dioxus::prelude::*;

use super::Logo;
use crate::icons::ArrowRight;

#[component]
pub fn BottomCta() -> Element {
    rsx! {
        section { class: "max-w-6xl mx-auto px-6 py-28 sm:py-36",
            div { class: "relative overflow-hidden rounded-3xl border border-accent/30 bg-raised px-6 py-16 text-center",
                div { class: "pointer-events-none absolute -top-24 left-1/2 -translate-x-1/2 h-64 w-[640px] max-w-full rounded-full bg-accent/30 blur-3xl" }
                div { class: "relative",
                    Logo { size: 48 }
                    h2 { class: "mt-6 text-3xl sm:text-4xl font-bold tracking-tight text-white", "Ready to switch?" }
                    p { class: "mt-4 text-slate-400", "Import your Postman, Insomnia or Bruno collections and you're up and running." }
                    a {
                        href: "#download",
                        class: "mt-8 inline-flex items-center gap-2 bg-accent hover:bg-accent-hover text-white font-medium px-6 py-3 rounded-lg shadow-lg shadow-accent/25 transition-colors",
                        "Download Velvet"
                        ArrowRight { size: 16 }
                    }
                }
            }
        }
    }
}
