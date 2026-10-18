use dioxus::prelude::*;

fn main() {
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    rsx! {
        document::Link { rel: "icon", r#type: "image/png", href: asset!("/assets/favicon.png") }
        Stylesheet { href: asset!("/assets/tailwind.css") }
        div { class: "min-h-screen bg-slate-900 text-slate-100 font-sans",
            Nav {}
            Hero {}
            Screenshot {}
            Download {}
            Features {}
            BottomCta {}
            Footer {}
        }
    }
}

#[component]
fn Nav() -> Element {
    rsx! {
        nav { class: "flex items-center justify-between px-8 py-4 border-b border-slate-800",
            span { class: "text-indigo-500 font-bold text-sm tracking-widest uppercase", "Velvet" }
            div { class: "flex items-center gap-5",
                a {
                    href: "https://github.com/serbanbjd/velvet",
                    class: "text-slate-400 text-sm hover:text-slate-200 transition-colors",
                    "GitHub"
                }
                a {
                    href: "#download",
                    class: "bg-indigo-500 hover:bg-indigo-400 text-white text-sm font-semibold px-4 py-2 rounded-md transition-colors",
                    "Download"
                }
            }
        }
    }
}

#[component]
fn Hero() -> Element {
    rsx! {
        section { class: "text-center px-8 py-20",
            div { class: "inline-block bg-slate-800 border border-slate-700 text-slate-400 text-xs px-3 py-1 rounded-full mb-6 tracking-widest uppercase",
                "Native · Fast · Minimal"
            }
            h1 { class: "text-5xl font-extrabold leading-tight mb-5 max-w-2xl mx-auto",
                "The HTTP client that doesn't eat your RAM."
            }
            p { class: "text-slate-400 text-lg max-w-xl mx-auto mb-8",
                "200MB. Not 1GB. Built with Rust — no Electron, no browser overhead. macOS, Windows, and Linux. Just fast."
            }
            div { class: "flex gap-3 justify-center",
                a {
                    href: "#download",
                    class: "bg-indigo-500 hover:bg-indigo-400 text-white font-semibold px-6 py-3 rounded-md text-sm transition-colors",
                    "Download — Free"
                }
                a {
                    href: "https://github.com/serbanbjd/velvet",
                    class: "border border-slate-700 text-slate-400 hover:text-slate-200 hover:border-slate-500 font-semibold px-6 py-3 rounded-md text-sm transition-colors",
                    "View on GitHub"
                }
            }
        }
    }
}

#[component]
fn Download() -> Element {
    const BASE: &str = "https://downloads.velvetapp.dev/latest";
    const VERSION: &str = env!("CARGO_PKG_VERSION");

    rsx! {
        section { id: "download", class: "px-8 pb-16 text-center",
            h2 { class: "text-2xl font-bold mb-2", "Download Velvet" }
            p { class: "text-slate-400 text-sm mb-8", "Free and open source" }
            div { class: "flex flex-wrap gap-3 justify-center mb-5",
                a {
                    href: "{BASE}/Velvet-macos-arm64.dmg?v={VERSION}",
                    class: "bg-indigo-500 hover:bg-indigo-400 text-white font-semibold px-5 py-3 rounded-md text-sm transition-colors",
                    "↓  macOS (Apple Silicon)"
                }
                a {
                    href: "{BASE}/Velvet-windows-x86_64.exe?v={VERSION}",
                    class: "bg-indigo-500 hover:bg-indigo-400 text-white font-semibold px-5 py-3 rounded-md text-sm transition-colors",
                    "↓  Windows (x86_64)"
                }
                a {
                    href: "{BASE}/Velvet-linux-x86_64.AppImage?v={VERSION}",
                    class: "bg-indigo-500 hover:bg-indigo-400 text-white font-semibold px-5 py-3 rounded-md text-sm transition-colors",
                    "↓  Linux (x86_64)"
                }
            }
            p { class: "text-slate-600 text-xs",
                "macOS: right-click → Open on first launch  ·  Windows: click More info → Run anyway  ·  Linux: chmod +x, then run"
            }
        }
    }
}

#[component]
fn Screenshot() -> Element {
    rsx! {
        section { class: "px-8 pb-16",
            div { class: "max-w-4xl mx-auto bg-slate-800 border border-slate-700 rounded-xl overflow-hidden",
                img {
                    src: asset!("/assets/screenshot.png"),
                    alt: "Velvet app screenshot",
                    class: "w-full block"
                }
            }
        }
    }
}

#[component]
fn Features() -> Element {
    rsx! {
        section { class: "px-8 pb-20",
            p { class: "text-center text-slate-500 text-xs uppercase tracking-widest mb-10", "Why Velvet" }
            div { class: "grid grid-cols-1 md:grid-cols-3 gap-5 max-w-4xl mx-auto",
                FeatureCard {
                    emoji: "⚡",
                    title: "Native performance",
                    body: "Built with Rust and Dioxus. Starts instantly. No JVM, no V8, no browser engine."
                }
                FeatureCard {
                    emoji: "🧠",
                    title: "200MB, not 1GB",
                    body: "No Electron tax. Free up memory for the work that actually matters."
                }
                FeatureCard {
                    emoji: "🎯",
                    title: "No bloat",
                    body: "Tabs, environments, collections. Everything you need. Nothing you don't."
                }
            }
        }
    }
}

#[component]
fn FeatureCard(emoji: &'static str, title: &'static str, body: &'static str) -> Element {
    rsx! {
        div { class: "bg-slate-800 rounded-lg p-6",
            div { class: "text-2xl mb-3", "{emoji}" }
            h3 { class: "text-sm font-semibold mb-2", "{title}" }
            p { class: "text-slate-400 text-sm leading-relaxed", "{body}" }
        }
    }
}

#[component]
fn BottomCta() -> Element {
    rsx! {
        section { class: "text-center px-8 py-16 border-t border-slate-800",
            h2 { class: "text-3xl font-bold mb-3", "Ready to switch?" }
            p { class: "text-slate-400 mb-8", "Free. Open source. Just works." }
            a {
                href: "#download",
                class: "bg-indigo-500 hover:bg-indigo-400 text-white font-semibold px-8 py-3 rounded-md text-sm transition-colors",
                "Download — Free"
            }
        }
    }
}

#[component]
fn Footer() -> Element {
    rsx! {
        footer { class: "text-center px-8 py-8 border-t border-slate-800 text-slate-600 text-xs",
            div { class: "flex items-center justify-center gap-6",
                a {
                    href: "https://github.com/serbanbjd/velvet",
                    class: "hover:text-slate-400 transition-colors",
                    "GitHub"
                }
                span { "MIT License" }
            }
        }
    }
}
