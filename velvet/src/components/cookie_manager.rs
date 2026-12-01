use crate::engine::cookies::{CookieInfo, CookieJar};
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;
use std::sync::Arc;

/// Lists the active workspace's cookies, with ways to remove one or all.
#[component]
pub fn CookieManager(on_close: EventHandler<()>) -> Element {
    let jar = use_context::<Arc<CookieJar>>();
    // Bumped after a change so the list is read again.
    let mut changes = use_signal(|| 0u32);
    let _ = changes.read();
    let cookies = jar.list();
    let count = match cookies.len() {
        1 => "1 cookie".to_string(),
        n => format!("{n} cookies"),
    };

    let clear_jar = jar.clone();
    rsx! {
        div {
            class: theme::MODAL_BACKDROP,
            onclick: move |_| on_close.call(()),
            div {
                class: "{theme::MODAL_PANEL} max-w-3xl max-h-[80vh]",
                onclick: move |e| e.stop_propagation(),

                div { class: "px-6 py-4 border-b border-edge flex items-center justify-between",
                    div { class: "flex items-center gap-3",
                        div { class: "size-8 rounded-lg bg-accent/15 text-accent flex items-center justify-center", CookieIcon { size: 18 } }
                        div { class: "flex flex-col",
                            h3 { class: "font-semibold text-base text-slate-100", "Cookies" }
                            span { class: "text-xs text-slate-500", "Sent back to matching URLs in this workspace until Velvet quits" }
                        }
                    }
                    button {
                        class: theme::ICON_BUTTON,
                        title: "Close",
                        onclick: move |_| on_close.call(()),
                        X { size: 18 }
                    }
                }

                div { class: "flex-1 min-h-0 overflow-auto",
                    if cookies.is_empty() {
                        div { class: "px-6 py-10 text-center text-sm text-slate-500",
                            "No cookies yet. Cookies that responses set appear here."
                        }
                    } else {
                        table { class: "w-full text-sm",
                            thead {
                                tr { class: "text-left border-b border-edge",
                                    th { class: "px-6 py-2 {theme::SECTION_LABEL}", "Domain" }
                                    th { class: "px-3 py-2 {theme::SECTION_LABEL}", "Name" }
                                    th { class: "px-3 py-2 {theme::SECTION_LABEL}", "Value" }
                                    th { class: "px-3 py-2 {theme::SECTION_LABEL}", "Path" }
                                    th { class: "px-3 py-2" }
                                }
                            }
                            tbody {
                                for cookie in cookies.iter().cloned() {
                                    CookieRow { key: "{cookie_key(&cookie)}", cookie, on_removed: move |_| *changes.write() += 1 }
                                }
                            }
                        }
                    }
                }

                div { class: "px-6 py-3 border-t border-edge flex items-center justify-between",
                    span { class: "text-xs text-slate-500", "{count}" }
                    button {
                        class: theme::BUTTON_SECONDARY,
                        disabled: cookies.is_empty(),
                        onclick: move |_| {
                            clear_jar.clear();
                            *changes.write() += 1;
                        },
                        Trash2 { size: 16 }
                        "Clear all"
                    }
                }
            }
        }
    }
}

#[component]
fn CookieRow(cookie: CookieInfo, on_removed: EventHandler<()>) -> Element {
    let jar = use_context::<Arc<CookieJar>>();
    // Built with format! rather than "{path}" in rsx: release builds turn
    // all-interpolation strings into `String + &String`, which stops compiling once
    // smartstring (via rhai) adds a second `Add` impl for String.
    let path = if cookie.persistent {
        cookie.path.clone()
    } else {
        format!("{} (session)", cookie.path)
    };
    let target = cookie.clone();
    rsx! {
        tr { class: "border-b border-edge-soft align-top",
            td { class: "px-6 py-2 font-mono text-slate-300 break-all", "{cookie.domain}" }
            td { class: "px-3 py-2 font-mono text-slate-100 break-all", "{cookie.name}" }
            td { class: "px-3 py-2 font-mono text-slate-400 break-all select-text", "{cookie.value}" }
            td { class: "px-3 py-2 font-mono text-slate-500", "{path}" }
            td { class: "px-3 py-1 text-right",
                button {
                    class: theme::ICON_BUTTON,
                    title: "Remove cookie",
                    onclick: move |_| {
                        jar.remove(&target);
                        on_removed.call(());
                    },
                    Trash2 { size: 16 }
                }
            }
        }
    }
}

/// A stable key for a cookie row: domain, path and name identify a cookie.
fn cookie_key(cookie: &CookieInfo) -> String {
    format!("{}{}{}", cookie.domain, cookie.path, cookie.name)
}
