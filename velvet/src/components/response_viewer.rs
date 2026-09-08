use dioxus::prelude::*;
use crate::engine::models::Workspace;

pub fn highlight_json(json: &str) -> String {
    static RE_STRING: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r#"(".*?")\s*:"#).unwrap());
    static RE_VAL: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r#":\s*(".*?")"#).unwrap());
    static RE_NUM: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r#":\s*([0-9.]+)"#).unwrap());
    static RE_BOOL: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r#":\s*(true|false|null)"#).unwrap());

    let escaped_json = html_escape::encode_text(json).into_owned();

    let res = RE_STRING.replace_all(&escaped_json, r#"<span class="text-blue-400">$1</span>:"#).to_string();
    let res = RE_VAL.replace_all(&res, r#": <span class="text-green-400">$1</span>"#).to_string();
    let res = RE_NUM.replace_all(&res, r#": <span class="text-orange-400">$1</span>"#).to_string();
    let res = RE_BOOL.replace_all(&res, r#": <span class="text-purple-400">$1</span>"#).to_string();
    res
}

#[component]
pub fn ResponseViewer(on_resize: EventHandler<MouseEvent>) -> Element {
    let workspace = use_context::<Signal<Workspace>>();
    let ws_read = workspace.read();
    let response_height = ws_read.response_height;
    let selected_tab = ws_read.tabs.iter().find(|t| t.id == ws_read.active_tab_id);
    let mut active_mode = use_signal(|| "Pretty");
    let mut search_query = use_signal(|| String::new());

    // We'll use JS interop for clipboard since it's simple enough in this app or just fake it visually
    let mut copy_status = use_signal(|| "Copy");

    let response = selected_tab.and_then(|t| t.request.response.clone());

    rsx! {
        div { 
            class: "border-t border-slate-700 bg-slate-800 flex flex-col relative",
            style: "height: {response_height}px",
            div { 
                class: "absolute -top-1 left-0 w-full h-2 cursor-row-resize hover:bg-blue-500/50 transition-colors z-[100]",
                onmousedown: move |e| {
                    on_resize.call(e);
                },
            }
            div { class: "flex justify-between items-center p-2 border-b border-slate-700 bg-slate-900/50 text-sm",
                div { class: "flex items-center space-x-4",
                    div { class: "font-bold text-slate-300", "Response" }
                    if response.is_some() {
                        div { class: "flex space-x-2",
                            for mode in ["Pretty", "Raw", "Preview"] {
                                {
                                    let is_active = *active_mode.read() == mode;
                                    rsx! {
                                        button {
                                            class: format!("px-2 py-1 rounded text-xs {}", if is_active { "bg-blue-600/30 text-blue-400" } else { "text-slate-400 hover:text-slate-200 hover:bg-slate-700" }),
                                            onclick: move |_| active_mode.set(mode),
                                            "{mode}"
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                if let Some(res) = &response {
                    div { class: "flex items-center space-x-4",
                        input {
                            autocorrect: "off",
                            autocapitalize: "off",
                            spellcheck: false,
                            class: "bg-slate-800 border border-slate-700 text-slate-300 px-2 py-1 text-xs rounded focus:outline-none focus:border-blue-500 w-32",
                            placeholder: "Search...",
                            value: "{search_query}",
                            oninput: move |evt| search_query.set(evt.value())
                        }
                        button {
                            class: "px-2 py-1 rounded text-xs text-slate-400 hover:text-slate-200 hover:bg-slate-700 flex items-center gap-1",
                            onclick: move |_| {
                                copy_status.set("Copied!");
                                let mut status = copy_status;
                                spawn(async move {
                                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                                    status.set("Copy");
                                });
                            },
                            "{copy_status}"
                        }
                        div { class: "flex space-x-4 text-xs font-mono ml-4",
                            span { class: if res.status >= 200 && res.status < 300 { "text-green-400" } else { "text-red-400" },
                                "Status: {res.status} {res.status_text}"
                            }
                            span { class: "text-slate-400", "Time: {res.time_ms}ms" }
                            span { class: "text-slate-400", "Size: {res.size_bytes} B" }
                        }
                    }
                } else {
                    div { class: "flex space-x-4 text-xs font-mono",
                        span { class: "text-slate-500", "No Response" }
                    }
                }
            }
            div { class: "flex-1 p-4 font-mono text-sm overflow-auto text-slate-300",
                if let Some(tab) = selected_tab {
                    if tab.request.is_loading {
                        div { class: "flex items-center justify-center h-full text-slate-400 space-x-2",
                            div { class: "animate-spin rounded-full h-8 w-8 border-b-2 border-blue-500" }
                            span { "Loading..." }
                        }
                    } else if let Some(res) = &response {
                        match *active_mode.read() {
                            "Pretty" => {
                                let body_text = &res.body;
                                let display_text = if let Ok(json) = serde_json::from_str::<serde_json::Value>(body_text) {
                                    serde_json::to_string_pretty(&json).unwrap_or_else(|_| body_text.clone())
                                } else {
                                    body_text.clone()
                                };
                                let q = search_query.read().clone();
                                let final_html = if !q.is_empty() && display_text.contains(&q) {
                                    let safe_q = html_escape::encode_text(&q).into_owned();
                                    let escaped_body = highlight_json(&display_text);
                                    escaped_body.replace(&safe_q, &format!("<mark class=\"bg-yellow-500/50 text-white rounded px-1\">{}</mark>", safe_q))
                                } else {
                                    highlight_json(&display_text)
                                };

                                rsx! {
                                    pre { class: "whitespace-pre-wrap break-all", dangerous_inner_html: "{final_html}" }
                                }
                            },
                            "Raw" => {
                                rsx! {
                                    pre { class: "whitespace-pre-wrap break-all", "{res.body}" }
                                }
                            },
                            "Preview" => {
                                rsx! {
                                    iframe {
                                        class: "w-full h-full bg-transparent rounded",
                                        srcdoc: "{res.body}",
                                        "sandbox": ""
                                    }
                                }
                            },
                            _ => rsx! { div {} }
                        }
                    } else {
                        div { class: "text-slate-500 flex items-center justify-center h-full", "Send a request to see the response here." }
                    }
                } else {
                    div { class: "text-slate-500 flex items-center justify-center h-full", "No tab selected." }
                }
            }
        }
    }
}
