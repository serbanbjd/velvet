use dioxus::prelude::*;

use super::AppWindow;
use crate::assets::asset;
use crate::icons::Check;

#[component]
pub fn Showcase() -> Element {
    rsx! {
        section { class: "max-w-6xl mx-auto px-6 pt-28 sm:pt-36 space-y-28 sm:space-y-36",
            ShowcaseRow {
                eyebrow: "Environments",
                title: "One request, every environment",
                body: "Keep shared initial values separate from the current values on your machine, mark keys as secret, and switch environments from the top bar.",
                points: ["Initial and current values", "Masked secrets", "Postman-compatible export"],
                image: asset("screenshots/environments.png"),
                alt: "The environment editor with base_url, api_key and active_user_id variables",
                flip: false,
            }
            ShowcaseRow {
                eyebrow: "Themes",
                title: "Make it yours",
                body: "Velvet ships with two color schemes built on the same design system. Pick the one you like from the settings menu.",
                points: ["Velvet violet or Nord blue", "Consistent across every screen", "Switches instantly"],
                image: asset("screenshots/nord-theme.png"),
                alt: "Velvet in the Nord blue theme with the environment switcher open",
                flip: true,
            }
        }
    }
}

#[component]
fn ShowcaseRow(
    eyebrow: &'static str,
    title: &'static str,
    body: &'static str,
    points: [&'static str; 3],
    image: String,
    alt: &'static str,
    flip: bool,
) -> Element {
    let order = if flip { "lg:order-last" } else { "" };
    rsx! {
        div { class: "grid items-center gap-12 lg:grid-cols-5",
            div { class: "lg:col-span-2 {order}",
                p { class: "text-sm font-medium text-accent-ink mb-3", "{eyebrow}" }
                h2 { class: "text-3xl font-bold tracking-tight text-white", "{title}" }
                p { class: "mt-4 text-slate-400 leading-relaxed", "{body}" }
                ul { class: "mt-6 space-y-3",
                    for point in points {
                        li { class: "flex items-center gap-3 text-sm text-slate-300",
                            span { class: "inline-flex size-5 items-center justify-center rounded-full bg-accent/15 text-accent-ink",
                                Check { size: 12 }
                            }
                            "{point}"
                        }
                    }
                }
            }
            div { class: "lg:col-span-3",
                AppWindow { src: image, alt }
            }
        }
    }
}
