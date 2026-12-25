use dioxus::prelude::*;

use crate::icons::{ArrowRight, Play};

const SERIES_URL: &str =
    "https://shtenko.com/series/learn-velvet-a-tour-of-the-api-client-9c1c88e8";
const EXPLAINER_URL: &str = "https://shtenko.com/e";

/// The narrated explainers, in order: page id, title, what it covers.
const EXPLAINERS: [(&str, &str, &str); 8] = [
    (
        "velvet-tour",
        "A quick tour",
        "What each part of the window does.",
    ),
    (
        "velvet-requests",
        "Send a request",
        "Parameters, bodies, timing and pasted curl commands.",
    ),
    (
        "velvet-collections",
        "Tidy collections",
        "Shared sign-in, docs, and collections kept in git.",
    ),
    (
        "velvet-variables",
        "Variables",
        "Switch servers in one click and reuse a token.",
    ),
    (
        "velvet-scripts-runner",
        "Scripts and tests",
        "Check responses and run a whole collection.",
    ),
    (
        "velvet-graphql-websockets",
        "GraphQL and WebSockets",
        "Explore a schema and watch live messages.",
    ),
    (
        "velvet-switching",
        "Switching to Velvet",
        "What comes along from Postman, Insomnia and Bruno.",
    ),
    (
        "velvet-command-line",
        "The command line",
        "Automation, CI and coding agents.",
    ),
];

#[component]
pub fn Learn() -> Element {
    rsx! {
        section { id: "learn", class: "max-w-6xl mx-auto px-6 pt-28 sm:pt-36",
            div { class: "flex flex-col gap-6 sm:flex-row sm:items-end sm:justify-between",
                div { class: "max-w-2xl",
                    p { class: "text-sm font-medium text-accent-ink mb-3", "Learn Velvet" }
                    h2 { class: "text-3xl sm:text-4xl font-bold tracking-tight text-white", "See how it works in a few minutes" }
                    p { class: "mt-4 text-slate-400", "Eight short, narrated explainers with real screenshots. Listen in order, or pick the one you need." }
                }
                a {
                    href: SERIES_URL,
                    target: "_blank",
                    rel: "noopener",
                    class: "inline-flex shrink-0 items-center justify-center gap-2 border border-edge bg-raised/60 hover:bg-hover text-slate-200 font-medium px-6 py-3 rounded-lg transition-colors",
                    Play { size: 16 }
                    "Start the series"
                    span { class: "sr-only", " (opens in a new tab)" }
                }
            }
            ol { class: "mt-12 grid gap-5 sm:grid-cols-2 lg:grid-cols-4",
                for (index , (id , title , body)) in EXPLAINERS.into_iter().enumerate() {
                    li {
                        a {
                            href: "{EXPLAINER_URL}/{id}",
                            target: "_blank",
                            rel: "noopener",
                            class: "group flex h-full flex-col rounded-2xl border border-edge bg-panel p-6 transition-colors hover:border-accent/50",
                            span { class: "font-mono text-sm text-accent-ink", "{index + 1}" }
                            h3 { class: "mt-3 text-base font-semibold text-white", "{title}" }
                            p { class: "mt-2 flex-1 text-sm leading-relaxed text-slate-400", "{body}" }
                            span { class: "mt-5 inline-flex items-center gap-2 text-sm font-medium text-accent-ink group-hover:text-white transition-colors",
                                "Listen"
                                span { class: "sr-only", " (opens in a new tab)" }
                                ArrowRight { size: 14 }
                            }
                        }
                    }
                }
            }
        }
    }
}
