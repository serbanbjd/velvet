use dioxus::prelude::*;

use crate::icons::{Braces, FolderTree, HardDrive, Import, Palette, Zap};

// A const so the braces aren't read as rsx! format placeholders.
const VARIABLES_BODY: &str =
    "Write {{base_url}} once and switch between Production, Staging and Localhost. Secrets stay masked.";

#[component]
pub fn Features() -> Element {
    rsx! {
        section { id: "features", class: "max-w-6xl mx-auto px-6 pt-28 sm:pt-36",
            div { class: "max-w-2xl",
                p { class: "text-sm font-medium text-accent-ink mb-3", "Why Velvet" }
                h2 { class: "text-3xl sm:text-4xl font-bold tracking-tight text-white",
                    "Everything you need to work with APIs. Nothing you don't."
                }
            }
            div { class: "mt-12 grid gap-px overflow-hidden rounded-2xl border border-edge bg-edge sm:grid-cols-2 lg:grid-cols-3",
                FeatureCard {
                    icon: rsx! { Zap { size: 20 } },
                    title: "Native, not Electron",
                    body: "Built in Rust with Dioxus. Velvet opens instantly and uses around 200 MB of memory, not a gigabyte.",
                }
                FeatureCard {
                    icon: rsx! { FolderTree { size: 20 } },
                    title: "Collections and folders",
                    body: "Group requests in nested folders. Rename, duplicate and move them, and save any tab with Ctrl/⌘ + S.",
                }
                FeatureCard {
                    icon: rsx! { Braces { size: 20 } },
                    title: "Environments and variables",
                    body: VARIABLES_BODY,
                }
                FeatureCard {
                    icon: rsx! { Import { size: 20 } },
                    title: "Bring your workspace",
                    body: "Import Postman collections, Insomnia exports, Bruno collections and OpenAPI specs. Export environments in Postman format.",
                }
                FeatureCard {
                    icon: rsx! { HardDrive { size: 20 } },
                    title: "Local first",
                    body: "Collections are plain JSON files on your machine. No account to create and no sign-in wall.",
                }
                FeatureCard {
                    icon: rsx! { Palette { size: 20 } },
                    title: "Easy on the eyes",
                    body: "A calm dark interface in Velvet violet, or switch to Nord blue from the settings menu.",
                }
            }
        }
    }
}

#[component]
fn FeatureCard(icon: Element, title: &'static str, body: &'static str) -> Element {
    rsx! {
        div { class: "group bg-panel p-7 transition-colors hover:bg-raised",
            div { class: "inline-flex size-10 items-center justify-center rounded-lg bg-accent/10 text-accent-ink ring-1 ring-accent/25 group-hover:bg-accent/20 transition-colors",
                {icon}
            }
            h3 { class: "mt-5 text-base font-semibold text-white", "{title}" }
            p { class: "mt-2 text-sm leading-relaxed text-slate-400", "{body}" }
        }
    }
}
