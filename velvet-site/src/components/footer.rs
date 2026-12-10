use dioxus::prelude::*;

use super::{Logo, CONTACT_EMAIL, REPO_URL};

#[component]
pub fn Footer() -> Element {
    rsx! {
        footer { class: "border-t border-edge-soft",
            div { class: "max-w-6xl mx-auto px-6 py-10 flex flex-col sm:flex-row items-center justify-between gap-6",
                div { class: "flex items-center gap-2.5",
                    Logo { size: 24 }
                    span { class: "text-sm font-semibold text-slate-200", "Velvet" }
                    span { class: "text-sm text-slate-500", "· A native API client" }
                }
                div { class: "flex items-center gap-6 text-sm text-slate-500",
                    a { href: "/#features", class: "hover:text-slate-200 transition-colors", "Features" }
                    a { href: "/#download", class: "hover:text-slate-200 transition-colors", "Download" }
                    a { href: "{REPO_URL}/releases", class: "hover:text-slate-200 transition-colors", "Releases" }
                    a { href: REPO_URL, class: "hover:text-slate-200 transition-colors", "GitHub" }
                    a { href: "/privacy/", class: "hover:text-slate-200 transition-colors", "Privacy" }
                    a { href: "mailto:{CONTACT_EMAIL}", class: "hover:text-slate-200 transition-colors", "Contact" }
                }
            }
        }
    }
}
