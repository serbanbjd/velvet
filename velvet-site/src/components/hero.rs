use dioxus::prelude::*;

use super::{AppWindow, REPO_URL};
use crate::assets::asset;
use crate::icons::{ArrowRight, GitHub};

#[component]
pub fn Hero() -> Element {
    rsx! {
        section { class: "relative",
            div { class: "pointer-events-none absolute inset-0 bg-grid" }
            div { class: "pointer-events-none absolute left-1/2 top-0 -translate-x-1/2 h-[480px] w-[900px] max-w-full rounded-full bg-accent/15 blur-3xl" }
            div { class: "relative max-w-6xl mx-auto px-6 pt-20 sm:pt-28 text-center",
                a {
                    href: "{REPO_URL}/releases",
                    class: "inline-flex items-center gap-2 rounded-full border border-edge bg-raised/80 px-3 py-1 text-xs text-slate-300 hover:border-accent/60 transition-colors mb-8",
                    span { class: "size-1.5 rounded-full bg-accent" }
                    "Free and open source"
                    span { class: "text-slate-500", "·" }
                    span { class: "text-accent-ink", "See what's new" }
                    ArrowRight { size: 12, class: "text-accent-ink" }
                }
                h1 { class: "mx-auto max-w-3xl text-4xl sm:text-6xl font-bold tracking-tight leading-[1.05] text-white",
                    "The API client that "
                    span { class: "bg-gradient-to-r from-accent-ink to-accent bg-clip-text text-transparent", "stays out of your way" }
                }
                p { class: "mx-auto mt-6 max-w-xl text-base sm:text-lg leading-relaxed text-slate-400",
                    "Velvet is a native desktop app for building and testing HTTP, GraphQL and WebSocket APIs, and a lighter alternative to Postman and Insomnia. Built in Rust, with no Electron and no browser engine underneath."
                }
                div { class: "mt-10 flex flex-col sm:flex-row gap-3 justify-center",
                    a {
                        href: "#download",
                        class: "inline-flex items-center justify-center gap-2 bg-accent hover:bg-accent-hover text-white font-medium px-6 py-3 rounded-lg shadow-lg shadow-accent/25 transition-colors",
                        "Download for free"
                        ArrowRight { size: 16 }
                    }
                    a {
                        href: REPO_URL,
                        class: "inline-flex items-center justify-center gap-2 border border-edge bg-raised/60 hover:bg-hover text-slate-200 font-medium px-6 py-3 rounded-lg transition-colors",
                        GitHub { size: 16 }
                        "View on GitHub"
                    }
                }
                p { class: "mt-5 text-xs text-slate-500", "macOS · Windows · Linux" }
                div { class: "mt-16 sm:mt-20 text-left",
                    AppWindow {
                        src: asset("screenshots/workbench.png"),
                        alt: "Velvet showing a GET request with query parameters and a formatted JSON response",
                        glow: true,
                    }
                }
            }
        }
    }
}
