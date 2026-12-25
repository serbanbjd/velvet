use dioxus::prelude::*;

use super::{Logo, REPO_URL};
use crate::icons::GitHub;

#[component]
pub fn Nav() -> Element {
    rsx! {
        header { class: "sticky top-0 z-50 border-b border-edge-soft/80 bg-canvas/75 backdrop-blur-md",
            nav { class: "max-w-6xl mx-auto flex items-center justify-between px-6 h-16",
                a { href: "/", "aria-label": "Velvet home", class: "flex items-center gap-2.5",
                    Logo { size: 30 }
                    span { class: "text-[15px] font-semibold tracking-tight text-white", "Velvet" }
                }
                div { class: "flex items-center gap-1 sm:gap-2",
                    a { href: "/#features", class: "hidden sm:block px-3 py-2 text-sm text-slate-400 hover:text-white transition-colors", "Features" }
                    a { href: "/#learn", class: "hidden sm:block px-3 py-2 text-sm text-slate-400 hover:text-white transition-colors", "Learn" }
                    a { href: "/#download", class: "hidden sm:block px-3 py-2 text-sm text-slate-400 hover:text-white transition-colors", "Download" }
                    a { href: "/#contact", class: "hidden sm:block px-3 py-2 text-sm text-slate-400 hover:text-white transition-colors", "Contact" }
                    a {
                        href: REPO_URL,
                        class: "flex items-center gap-2 px-3 py-2 text-sm text-slate-400 hover:text-white transition-colors",
                        GitHub { size: 16 }
                        span { class: "hidden md:inline", "GitHub" }
                    }
                    a {
                        href: "/#download",
                        class: "ml-1 bg-accent hover:bg-accent-hover text-white text-sm font-medium px-4 py-2 rounded-lg shadow-lg shadow-accent/20 transition-colors",
                        "Download"
                    }
                }
            }
        }
    }
}
