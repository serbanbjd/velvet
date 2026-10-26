use dioxus::prelude::*;

mod components;
mod icons;

use components::{BottomCta, Contact, Download, Features, Footer, Hero, Nav, Showcase};

fn main() {
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    rsx! {
        document::Title { "Velvet · A fast, native API client" }
        document::Meta {
            name: "description",
            content: "Velvet is a native API client for macOS, Windows and Linux. Collections, environments and variables, with no Electron underneath.",
        }
        document::Meta { name: "theme-color", content: "#101922" }
        document::Link { rel: "icon", r#type: "image/png", href: asset!("/assets/favicon.png") }
        document::Link { rel: "preconnect", href: "https://fonts.googleapis.com" }
        document::Link { rel: "preconnect", href: "https://fonts.gstatic.com", crossorigin: "anonymous" }
        document::Link {
            rel: "stylesheet",
            href: "https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600;700;800&family=JetBrains+Mono:wght@400;500&display=swap",
        }
        Stylesheet { href: asset!("/assets/tailwind.css") }
        div { class: "min-h-screen bg-canvas text-slate-100 font-sans overflow-x-hidden",
            Nav {}
            main {
                Hero {}
                Features {}
                Showcase {}
                Download {}
                Contact {}
                BottomCta {}
            }
            Footer {}
        }
    }
}
