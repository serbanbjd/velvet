use dioxus::prelude::*;

use super::REPO_URL;
use crate::icons::{Apple, DownloadIcon, Terminal, Windows};

const BASE: &str = "https://downloads.velvetapp.dev/latest";
const VERSION: &str = env!("CARGO_PKG_VERSION");

#[component]
pub fn Download() -> Element {
    rsx! {
        section { id: "download", class: "max-w-6xl mx-auto px-6 pt-28 sm:pt-36",
            div { class: "text-center max-w-xl mx-auto",
                p { class: "text-sm font-medium text-accent-ink mb-3", "Download" }
                h2 { class: "text-3xl sm:text-4xl font-bold tracking-tight text-white", "Get Velvet for your desktop" }
                p { class: "mt-4 text-slate-400", "Free and open source. Always the latest release." }
                p { class: "mt-2 text-sm text-slate-500",
                    "Version {VERSION} · "
                    a { href: "{REPO_URL}/blob/main/CHANGELOG.md", class: "text-accent-ink hover:text-white transition-colors", "What's new" }
                }
            }
            div { class: "mt-12 grid gap-5 md:grid-cols-3",
                PlatformCard {
                    icon: rsx! { Apple { size: 26 } },
                    name: "macOS",
                    detail: "Apple Silicon · .dmg",
                    href: "{BASE}/Velvet-macos-arm64.dmg?v={VERSION}",
                    hint: "First launch: right-click the app and choose Open.",
                }
                PlatformCard {
                    icon: rsx! { Windows { size: 24 } },
                    name: "Windows",
                    detail: "x86_64 · .exe installer",
                    href: "{BASE}/Velvet-windows-x86_64.exe?v={VERSION}",
                    hint: "If SmartScreen appears, click More info, then Run anyway.",
                }
                PlatformCard {
                    icon: rsx! { Terminal { size: 24 } },
                    name: "Linux",
                    detail: "x86_64 · AppImage",
                    href: "{BASE}/Velvet-linux-x86_64.AppImage?v={VERSION}",
                    hint: "Run chmod +x on the file, then start it.",
                }
            }
            p { class: "mt-8 text-center text-sm text-slate-500",
                "Looking for an older version? "
                a { href: "{REPO_URL}/releases", class: "text-accent-ink hover:text-white transition-colors", "Browse all releases" }
            }
        }
    }
}

#[component]
fn PlatformCard(
    icon: Element,
    name: &'static str,
    detail: &'static str,
    href: String,
    hint: &'static str,
) -> Element {
    rsx! {
        div { class: "flex flex-col rounded-2xl border border-edge bg-panel p-6 transition-colors hover:border-accent/50",
            div { class: "flex items-center gap-4",
                div { class: "inline-flex size-12 items-center justify-center rounded-xl bg-raised text-slate-200 ring-1 ring-edge",
                    {icon}
                }
                div {
                    h3 { class: "text-lg font-semibold text-white", "{name}" }
                    p { class: "text-xs text-slate-500 font-mono", "{detail}" }
                }
            }
            a {
                href,
                class: "mt-6 inline-flex items-center justify-center gap-2 rounded-lg bg-accent hover:bg-accent-hover text-white text-sm font-medium px-4 py-2.5 transition-colors",
                DownloadIcon { size: 16 }
                "Download for {name}"
            }
            p { class: "mt-4 text-xs leading-relaxed text-slate-500", "{hint}" }
        }
    }
}
