use crate::components::sidebar::nav_row;
use crate::engine::models::{now_secs, time_ago, AppData, AppView, Workspace};
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;

/// The History row of the sidebar: expands to the requests sent so far,
/// failed ones included, with their status and when they were sent;
/// clicking one opens it in a new tab.
#[component]
pub fn HistoryList() -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let mut workspace = use_context::<Signal<Workspace>>();
    let history = app_data.read().history.clone();
    let mut is_history_expanded = use_signal(|| false);
    // Clearing asks for a second click on the same button.
    let mut confirm_clear = use_signal(|| false);
    let now = now_secs();

    rsx! {
                    // History
                    div {
                        class: "flex items-center gap-2.5 px-3 h-9 cursor-pointer rounded-lg mt-1 transition-colors {nav_row(false)}",
                        onclick: move |_| {
                            is_history_expanded.toggle();
                        },
                        HistoryIcon { size: 18 }
                        span { class: "flex-1 text-sm font-medium", "History" }
                        if !history.is_empty() {
                            span { class: "text-[11px] text-slate-500 tabular-nums", "{history.len()}" }
                        }
                    }

                    if *is_history_expanded.read() {
                        div { class: "flex flex-col gap-0.5 py-1",
                            if history.is_empty() {
                                span { class: "pl-7 pr-2 py-1 text-xs text-slate-500", "Requests you send show up here" }
                            }
                            for (i, req) in history.iter().enumerate() {
                                {
                                    let method_str = theme::method_short(&req.method);
                                    let method_class = theme::method_text_class(&req.method);
                                    let label = if !req.name.is_empty() && req.name != "Untitled Request" {
                                        req.name.as_str()
                                    } else if req.url.is_empty() {
                                        "Untitled Request"
                                    } else {
                                        req.url.as_str()
                                    };
                                    let mut req_clone = req.clone();
                                    // The tab is a fresh copy, not a history entry.
                                    req_clone.sent_at = None;
                                    let status = req.response.as_ref().map(|r| r.status);
                                    let (status_text, status_class) = match status {
                                        Some(0) => ("ERR".to_string(), "text-rose-400"),
                                        Some(code) => (code.to_string(), status_text_class(code)),
                                        None => (String::new(), ""),
                                    };
                                    let ago = req.sent_at.map(|t| time_ago(t, now));
                                    let tooltip = match &ago {
                                        Some(ago) => format!("{}\nSent {ago}", req.url),
                                        None => req.url.clone(),
                                    };

                                    rsx! {
                                        div {
                                            key: "{i}",
                                            class: "flex items-center gap-2 pl-7 pr-2 h-7 rounded-md text-slate-400 hover:text-slate-100 hover:bg-raised cursor-pointer transition-colors",
                                            title: "{tooltip}",
                                            onclick: move |_| {
                                                workspace.write().add_tab(req_clone.clone(), None);
                                                workspace.write().active_view = AppView::Collections;
                                            },
                                            span { class: "w-10 shrink-0 text-[10px] font-bold {method_class}", "{method_str}" }
                                            span { class: "flex-1 min-w-0 truncate text-[13px]", "{label}" }
                                            span { class: "shrink-0 font-mono text-[10px] tabular-nums {status_class}", "{status_text}" }
                                        }
                                    }
                                }
                            }
                            if !history.is_empty() {
                                button {
                                    class: "self-start ml-7 mt-1 px-2 h-6 rounded-md text-[11px] text-slate-500 hover:text-rose-400 hover:bg-raised transition-colors",
                                    onclick: move |_| {
                                        if *confirm_clear.peek() {
                                            app_data.write().history.clear();
                                            confirm_clear.set(false);
                                        } else {
                                            confirm_clear.set(true);
                                        }
                                    },
                                    onmouseleave: move |_| confirm_clear.set(false),
                                    if *confirm_clear.read() { "Click again to clear history" } else { "Clear history" }
                                }
                            }
                        }
                    }
    }
}

/// Text color for a status code in the history list.
fn status_text_class(status: u16) -> &'static str {
    match status {
        200..=299 => "text-emerald-400",
        300..=399 => "text-sky-400",
        400..=499 => "text-amber-400",
        _ => "text-rose-400",
    }
}
