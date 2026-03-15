use dioxus::prelude::*;
use crate::engine::models::{Workspace, HttpMethod, RequestState, Tab};
use crate::icons::*;
use crate::components::environment_selector::EnvironmentSelector;


#[component]
pub fn TabList(on_new_tab: EventHandler<()>) -> Element {
    let mut workspace = use_context::<Signal<Workspace>>();
    rsx! {
        div { class: "flex items-center border-b border-slate-700 bg-slate-800 pr-4",
            div { class: "flex flex-1 overflow-x-auto min-w-0 [scrollbar-width:none] [-ms-overflow-style:none] [&::-webkit-scrollbar]:hidden",
                for tab in workspace.read().tabs.iter().cloned() {
                    {
                        let is_selected = workspace.read().active_tab_id == tab.id;
                        let bg_class = if is_selected {
                            "bg-slate-900 text-blue-400 border-t-2 border-t-blue-500"
                        } else {
                            "text-slate-400 hover:bg-slate-700 border-t-2 border-t-transparent"
                        };
                        let method_str = match tab.request.method {
                            HttpMethod::GET => "GET",
                            HttpMethod::POST => "POST",
                            HttpMethod::PUT => "PUT",
                            HttpMethod::DELETE => "DEL",
                            HttpMethod::PATCH => "PTC",
                        };
                        let method_class = match tab.request.method {
                            HttpMethod::GET => "text-blue-400",
                            HttpMethod::POST => "text-green-400",
                            HttpMethod::PUT => "text-orange-400",
                            HttpMethod::DELETE => "text-red-400",
                            HttpMethod::PATCH => "text-purple-400",
                        };
                        let label = if !tab.request.name.is_empty() && tab.request.name != "Untitled Request" {
                            tab.request.name.clone()
                        } else {
                            tab.collection_ref.as_ref().map(|(_, n)| n.clone()).unwrap_or_else(|| {
                                if tab.request.url.is_empty() { "Untitled Request".to_string() } else { tab.request.url.clone() }
                            })
                        };

                        let tab_id = tab.id;
                        let close_visibility = if is_selected { "opacity-100" } else { "opacity-0 group-hover:opacity-100" };
                        rsx! {
                            div {
                                key: "{tab_id}",
                                class: "group px-3 py-1.5 border-r border-slate-700 cursor-pointer flex items-center gap-2 {bg_class}",
                                onclick: move |_| {
                                    workspace.write().active_tab_id = tab_id;
                                },
                                span { class: "text-[0.6rem] font-bold {method_class} shrink-0", "{method_str}" }
                                span { class: "truncate max-w-[140px] text-[0.7rem]", "{label}" }
                                div {
                                    class: "shrink-0 rounded p-0.5 text-slate-500 hover:text-slate-100 hover:bg-slate-600 transition-colors {close_visibility}",
                                    onclick: move |evt| {
                                        evt.stop_propagation();
                                        let mut ws = workspace.write();
                                        if let Some(idx) = ws.tabs.iter().position(|t| t.id == tab_id) {
                                            ws.tabs.remove(idx);
                                            if ws.tabs.is_empty() {
                                                let next_id = ws.next_tab_id;
                                                ws.tabs.push(Tab { id: next_id, request: RequestState::new(HttpMethod::GET), collection_ref: None });
                                                ws.active_tab_id = next_id;
                                                ws.next_tab_id += 1;
                                            } else if ws.active_tab_id == tab_id {
                                                let new_idx = idx.saturating_sub(1).min(ws.tabs.len() - 1);
                                                ws.active_tab_id = ws.tabs[new_idx].id;
                                            }
                                        }
                                    },
                                    X { size: 10 }
                                }
                            }
                        }
                    }
                }
            }
            div { class: "flex items-center gap-2 py-1",
                div {
                    class: "px-3 py-1.5 cursor-pointer text-slate-400 hover:text-slate-100 hover:bg-slate-700 flex items-center text-[0.7rem] border-r border-slate-700",
                    onclick: move |_| on_new_tab.call(()),
                    "+"
                }
                EnvironmentSelector {}
            }
        }
    }
}
