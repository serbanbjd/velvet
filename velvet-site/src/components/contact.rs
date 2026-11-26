use dioxus::prelude::*;

use super::{CONTACT_EMAIL, REPO_URL};
use crate::icons::{ArrowRight, Bug, Mail};

#[component]
pub fn Contact() -> Element {
    rsx! {
        section { id: "contact", class: "max-w-6xl mx-auto px-6 pt-28 sm:pt-36",
            div { class: "text-center max-w-xl mx-auto",
                p { class: "text-sm font-medium text-accent-ink mb-3", "Contact" }
                h2 { class: "text-3xl sm:text-4xl font-bold tracking-tight text-white", "Get in touch" }
                p { class: "mt-4 text-slate-400", "Questions, feedback or a feature you're missing? We read everything." }
            }
            div { class: "mt-12 grid gap-5 md:grid-cols-2 max-w-4xl mx-auto",
                ContactCard {
                    icon: rsx! { Mail { size: 24 } },
                    title: "Email us",
                    body: "For questions, feedback, or anything else.",
                    href: "mailto:{CONTACT_EMAIL}",
                    action: CONTACT_EMAIL.to_string(),
                }
                ContactCard {
                    icon: rsx! { Bug { size: 24 } },
                    title: "Report a bug",
                    body: "Found something broken or want to request a feature? Open an issue on GitHub.",
                    href: "{REPO_URL}/issues/new",
                    action: "Open an issue".to_string(),
                }
            }
        }
    }
}

#[component]
fn ContactCard(
    icon: Element,
    title: &'static str,
    body: &'static str,
    href: String,
    action: String,
) -> Element {
    rsx! {
        a {
            href,
            class: "group flex flex-col rounded-2xl border border-edge bg-panel p-6 transition-colors hover:border-accent/50",
            div { class: "inline-flex size-12 items-center justify-center rounded-xl bg-raised text-slate-200 ring-1 ring-edge", {icon} }
            h3 { class: "mt-5 text-lg font-semibold text-white", "{title}" }
            p { class: "mt-2 text-sm text-slate-400 flex-1", "{body}" }
            span { class: "mt-5 inline-flex items-center gap-2 text-sm font-medium text-accent-ink group-hover:text-white transition-colors",
                "{action}"
                ArrowRight { size: 14 }
            }
        }
    }
}
