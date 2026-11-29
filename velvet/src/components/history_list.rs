use crate::components::sidebar::nav_row;
use crate::engine::models::{AppData, AppView, Workspace};
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;

/// The History row of the sidebar: expands to the requests sent so far;
/// clicking one opens it in a new tab.
#[component]
pub fn HistoryList() -> Element {
    let app_data = use_context::<Signal<AppData>>();
    let mut workspace = use_context::<Signal<Workspace>>();
    let history = app_data.read().history.clone();
    let mut is_history_expanded = use_signal(|| false);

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
                        div { class: "flex flex-col gap-0.5 ml-5 pl-2 border-l border-edge py-1",
                            if history.is_empty() {
                                span { class: "px-2 py-1 text-xs text-slate-500", "Requests you send show up here" }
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
                                    let req_clone = req.clone();

                                    rsx! {
                                        div {
                                            key: "{i}",
                                            class: "flex items-center gap-2 px-2 h-7 rounded-md text-slate-400 hover:text-slate-100 hover:bg-raised cursor-pointer transition-colors",
                                            title: "{req.url}",
                                            onclick: move |_| {
                                                workspace.write().add_tab(req_clone.clone(), None);
                                                workspace.write().active_view = AppView::Collections;
                                            },
                                            span { class: "w-10 shrink-0 text-[10px] font-bold {method_class}", "{method_str}" }
                                            span { class: "truncate text-xs", "{label}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
    }
}
