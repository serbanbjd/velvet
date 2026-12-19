use dioxus::prelude::*;

use super::{CONTACT_EMAIL, REPO_URL};

/// When the policy below last changed. Update it with the text.
pub const PRIVACY_UPDATED: &str = "December 19, 2026";

/// The privacy policy at `/privacy/`. App stores link to it, so keep it true
/// to what the app does: no accounts, no telemetry, requests go only where
/// the user sends them.
#[component]
pub fn Privacy() -> Element {
    rsx! {
        main { class: "max-w-3xl mx-auto px-6 pt-20 sm:pt-28 pb-24",
            p { class: "text-sm font-medium text-accent-ink mb-3", "Privacy" }
            h1 { class: "text-3xl sm:text-4xl font-bold tracking-tight text-white", "Privacy policy" }
            p { class: "mt-4 text-sm text-slate-500", "Last updated {PRIVACY_UPDATED}" }

            div { class: "mt-10 space-y-10 text-slate-300 leading-relaxed",
                Section { title: "The short version",
                    p {
                        "Velvet does not collect, sell or share your personal data. It has no accounts, no analytics and no telemetry. "
                        "Your collections, environments, history and settings stay on your computer."
                    }
                }
                Section { title: "What the app sends over the network",
                    ul { class: "list-disc pl-5 space-y-2",
                        li {
                            "The HTTP, GraphQL and WebSocket requests you make. They go to the addresses you enter, with the headers, "
                            "body and credentials you configure, and nowhere else. Velvet does not see or keep a copy of them."
                        }
                        li {
                            "An optional update check in the version downloaded from this website. It asks GitHub "
                            "(api.github.com) for the latest Velvet release, which tells GitHub your IP address. You can turn it off "
                            "in Settings. The Microsoft Store and Mac App Store versions don't make this check, because the store updates them."
                        }
                    }
                }
                Section { title: "What the app stores on your computer",
                    p {
                        "Collections, environments and variables (including any secrets you put in them), request history "
                        "(with the responses you received), scripts and settings. They are saved as files in Velvet's data folder or in "
                        "the folders you choose. Deleting them, or uninstalling Velvet, removes them. Response headers and cookies are kept in memory only. We never receive any of it."
                    }
                    p {
                        "Velvet also keeps a small error log (velvet.log, in its data folder) with the time and text of errors you might "
                        "otherwise not see, such as a crash or a failed save. It is never sent anywhere. Report a bug in the app opens a "
                        "GitHub issue form with your Velvet version, your operating system and the last lines of that log filled in; "
                        "you can read, edit or delete them, and nothing is posted unless you submit the issue yourself."
                    }
                }
                Section { title: "This website",
                    p {
                        "http-velvet.dev sets no cookies and runs no scripts or trackers. Like any web server, its host keeps standard "
                        "access logs (such as IP address, browser and the page requested) for security and troubleshooting. "
                        "The page loads its fonts from Google Fonts, so Google receives your IP address and browser details when you visit."
                    }
                }
                Section { title: "Third parties",
                    p {
                        "If you report a bug or download a release on GitHub, GitHub's privacy policy applies there. "
                        "If you install Velvet from the Microsoft Store or Mac App Store, the store may collect data under its own policy; "
                        "we only see the aggregate install and crash reports the store shares with developers."
                    }
                }
                Section { title: "Children",
                    p { "Velvet is a developer tool and is not directed at children. We don't knowingly collect data from anyone." }
                }
                Section { title: "Changes",
                    p { "If this policy changes, the new version will be posted on this page with a new date." }
                }
                Section { title: "Contact",
                    p {
                        "Questions about privacy? Email "
                        a { href: "mailto:{CONTACT_EMAIL}", class: "text-accent-ink hover:text-white", "{CONTACT_EMAIL}" }
                        " or open an issue on "
                        a { href: REPO_URL, class: "text-accent-ink hover:text-white", "GitHub" }
                        "."
                    }
                }
            }
        }
    }
}

#[component]
fn Section(title: &'static str, children: Element) -> Element {
    rsx! {
        section {
            h2 { class: "text-xl font-semibold text-white mb-3", "{title}" }
            {children}
        }
    }
}
