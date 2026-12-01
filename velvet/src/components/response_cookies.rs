use crate::components::empty_state::EmptyState;
use crate::engine::models::SetCookie;
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;

/// The response pane's Cookies tab: the cookies this response's
/// `Set-Cookie` headers set. Every stored cookie is under the gear menu.
#[component]
pub fn ResponseCookies(cookies: Vec<SetCookie>) -> Element {
    if cookies.is_empty() {
        return rsx! {
            EmptyState {
                icon: rsx! { CookieIcon { size: 20 } },
                title: "This response set no cookies",
                hint: "All the cookies Velvet keeps for this workspace are under the gear menu, in Cookies.",
            }
        };
    }
    rsx! {
        table { class: "w-full font-sans text-sm border-collapse",
            thead {
                tr { class: "border-b border-edge text-left",
                    for label in ["Name", "Value", "Domain", "Path", "Expires", ""] {
                        th { class: "{theme::SECTION_LABEL} first:pl-5 pr-4 py-2 font-semibold", "{label}" }
                    }
                }
            }
            tbody {
                for (i, cookie) in cookies.iter().enumerate() {
                    tr { key: "{i}", class: "border-b border-edge-soft align-top hover:bg-hover/40",
                        td { class: "pl-5 pr-4 py-2 font-mono text-[13px] text-slate-100 break-all select-text", "{cookie.name}" }
                        td { class: "pr-4 py-2 font-mono text-[13px] text-slate-300 break-all select-text", "{cookie.value}" }
                        td { class: "pr-4 py-2 font-mono text-[13px] text-slate-400 break-all",
                            if cookie.domain.is_empty() { "(this host)" } else { "{cookie.domain}" }
                        }
                        td { class: "pr-4 py-2 font-mono text-[13px] text-slate-400", "{cookie.path}" }
                        td { class: "pr-4 py-2 text-xs text-slate-400",
                            if cookie.expires.is_empty() { "Session" } else { "{cookie.expires}" }
                        }
                        td { class: "pr-5 py-2",
                            div { class: "flex flex-wrap gap-1",
                                if cookie.http_only { Flag { label: "HttpOnly" } }
                                if cookie.secure { Flag { label: "Secure" } }
                                if !cookie.same_site.is_empty() { Flag { label: "SameSite={cookie.same_site}" } }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn Flag(label: String) -> Element {
    rsx! {
        span { class: "px-1.5 py-0.5 rounded bg-raised border border-edge-soft text-[11px] text-slate-400 whitespace-nowrap", "{label}" }
    }
}
