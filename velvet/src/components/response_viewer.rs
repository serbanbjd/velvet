use crate::engine::models::{media_type, Workspace};
use crate::icons::*;
use crate::theme;
use dioxus::document::eval;
use dioxus::prelude::*;

pub fn highlight_json(json: &str) -> String {
    static RE_STRING: once_cell::sync::Lazy<regex::Regex> =
        once_cell::sync::Lazy::new(|| regex::Regex::new(r#"(".*?")\s*:"#).unwrap());
    static RE_VAL: once_cell::sync::Lazy<regex::Regex> =
        once_cell::sync::Lazy::new(|| regex::Regex::new(r#":\s*(".*?")"#).unwrap());
    static RE_NUM: once_cell::sync::Lazy<regex::Regex> =
        once_cell::sync::Lazy::new(|| regex::Regex::new(r#":\s*([0-9.]+)"#).unwrap());
    static RE_BOOL: once_cell::sync::Lazy<regex::Regex> =
        once_cell::sync::Lazy::new(|| regex::Regex::new(r#":\s*(true|false|null)"#).unwrap());

    let escaped_json = html_escape::encode_text(json).into_owned();

    let res = RE_STRING
        .replace_all(&escaped_json, r#"<span class="text-sky-300">$1</span>:"#)
        .to_string();
    let res = RE_VAL
        .replace_all(&res, r#": <span class="text-emerald-400">$1</span>"#)
        .to_string();
    let res = RE_NUM
        .replace_all(&res, r#": <span class="text-amber-400">$1</span>"#)
        .to_string();
    let res = RE_BOOL
        .replace_all(&res, r#": <span class="text-accent-ink">$1</span>"#)
        .to_string();
    res
}

#[component]
pub fn ResponseViewer(on_resize: EventHandler<MouseEvent>) -> Element {
    let workspace = use_context::<Signal<Workspace>>();
    let ws_read = workspace.read();
    let response_height = ws_read.response_height;
    let selected_tab = ws_read
        .tabs
        .iter()
        .find(|t| t.id == ws_read.active_tab_id)
        .cloned();
    drop(ws_read);
    let mut active_mode = use_signal(|| "Pretty");
    let mut search_query = use_signal(String::new);
    let mut is_copied = use_signal(|| false);

    let response = selected_tab
        .as_ref()
        .and_then(|t| t.request.response.clone());
    // Images are shown as images in Pretty and Preview; Raw keeps the text.
    // This renders on every workspace change (each keystroke), so the data
    // URL is encoded once per response. The cache keeps the bytes alive, so
    // `ptr_eq` can't match a new response that reused the address.
    let image_cache = use_hook(|| {
        std::rc::Rc::new(std::cell::RefCell::new(
            None::<(std::sync::Arc<Vec<u8>>, String)>,
        ))
    });
    let image_src = response.as_ref().and_then(|res| {
        use base64::Engine as _;
        let bytes = res.binary.as_ref().filter(|_| res.is_image())?;
        let mut cache = image_cache.borrow_mut();
        match cache.as_ref() {
            Some((cached, src)) if std::sync::Arc::ptr_eq(cached, bytes) => Some(src.clone()),
            _ => {
                let src = format!(
                    "data:{};base64,{}",
                    media_type(&res.content_type),
                    base64::engine::general_purpose::STANDARD.encode(bytes.as_slice())
                );
                *cache = Some((bytes.clone(), src.clone()));
                Some(src)
            }
        }
    });
    let is_loading = selected_tab
        .as_ref()
        .map(|t| t.request.is_loading)
        .unwrap_or(false);

    rsx! {
        div {
            class: "border-t border-edge bg-panel flex flex-col relative shrink-0",
            style: "height: {response_height}px",
            div {
                class: "absolute -top-1 left-0 w-full h-2 cursor-row-resize hover:bg-accent/40 transition-colors z-[100]",
                onmousedown: move |e| {
                    on_resize.call(e);
                },
            }
            div { class: "flex items-center justify-between gap-4 h-12 px-5 border-b border-edge shrink-0",
                if let Some(res) = &response {
                    div { class: "flex items-center gap-5 text-xs",
                        div { class: "flex items-center gap-2",
                            span { class: theme::SECTION_LABEL, "Status" }
                            span { class: "px-2 py-0.5 rounded border font-mono font-semibold {theme::status_pill_class(res.status)}",
                                if res.status == 0 { "Error" } else { "{res.status} {res.status_text}" }
                            }
                        }
                        div { class: "flex items-center gap-2",
                            span { class: theme::SECTION_LABEL, "Time" }
                            span { class: "font-mono text-slate-200", "{theme::format_duration(res.time_ms)}" }
                        }
                        div { class: "flex items-center gap-2",
                            span { class: theme::SECTION_LABEL, "Size" }
                            span { class: "font-mono text-slate-200", "{theme::format_size(res.size_bytes)}" }
                        }
                    }
                    div { class: "flex items-center gap-2",
                        div { class: "relative",
                            SearchIcon { size: 14, class: "absolute left-2.5 top-1/2 -translate-y-1/2 text-slate-500 pointer-events-none" }
                            input {
                                autocorrect: "off",
                                autocapitalize: "off",
                                spellcheck: false,
                                class: "w-40 bg-canvas border border-edge text-slate-200 placeholder:text-slate-500 rounded-md pl-8 pr-2 py-1.5 text-xs outline-none transition-colors focus:border-accent focus:ring-2 focus:ring-accent/20",
                                placeholder: "Search",
                                value: "{search_query}",
                                oninput: move |evt| search_query.set(evt.value())
                            }
                        }
                        div { class: "flex items-center gap-0.5 p-0.5 rounded-lg bg-canvas border border-edge",
                            for mode in ["Pretty", "Raw", "Preview"] {
                                {
                                    let is_active = *active_mode.read() == mode;
                                    rsx! {
                                        button {
                                            key: "{mode}",
                                            class: if is_active { "px-3 py-1 rounded-md text-xs font-semibold bg-accent text-white" } else { "px-3 py-1 rounded-md text-xs font-medium text-slate-400 hover:text-slate-100 transition-colors" },
                                            onclick: move |_| active_mode.set(mode),
                                            "{mode}"
                                        }
                                    }
                                }
                            }
                        }
                        {
                            let body = res.body.clone();
                            rsx! {
                                button {
                                    class: format!("{} {}", theme::ICON_BUTTON, if *is_copied.read() { "!text-emerald-400" } else { "" }),
                                    title: if *is_copied.read() { "Copied" } else { "Copy response body" },
                                    onclick: move |_| {
                                        let js_value = serde_json::to_string(&body).unwrap_or_else(|_| "\"\"".to_string());
                                        // navigator.clipboard is not available in every webview, so fall
                                        // back to a hidden textarea + execCommand.
                                        let _ = eval(&format!(r#"
                                            const text = {js_value};
                                            const fallback = () => {{
                                                const ta = document.createElement('textarea');
                                                ta.value = text;
                                                ta.style.position = 'fixed';
                                                ta.style.opacity = '0';
                                                document.body.appendChild(ta);
                                                ta.select();
                                                document.execCommand('copy');
                                                document.body.removeChild(ta);
                                            }};
                                            if (navigator.clipboard && navigator.clipboard.writeText) {{
                                                navigator.clipboard.writeText(text).catch(fallback);
                                            }} else {{
                                                fallback();
                                            }}
                                        "#));
                                        is_copied.set(true);
                                        spawn(async move {
                                            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                                            is_copied.set(false);
                                        });
                                    },
                                    if *is_copied.read() { Check { size: 16 } } else { CopyIcon { size: 16 } }
                                }
                            }
                        }
                    }
                } else {
                    span { class: "text-sm font-semibold text-slate-300", "Response" }
                }
            }
            div { class: "flex-1 min-h-0 overflow-auto font-mono text-[13px] leading-relaxed text-slate-300 select-text",
                if selected_tab.is_none() {
                    div { class: "h-full flex items-center justify-center font-sans text-sm text-slate-500", "No tab selected." }
                } else if is_loading {
                    div { class: "h-full flex items-center justify-center gap-3 font-sans text-sm text-slate-400",
                        span { class: "size-5 rounded-full border-2 border-accent/30 border-t-accent animate-spin" }
                        "Sending request…"
                    }
                } else if let (Some(src), false) = (&image_src, *active_mode.read() == "Raw") {
                    div { class: "h-full flex items-center justify-center p-4 bg-canvas",
                        img { class: "max-w-full max-h-full object-contain", src: "{src}", alt: "Response image" }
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
                                escaped_body.replace(&safe_q, &format!("<mark class=\"bg-amber-400/40 text-white rounded-sm\">{}</mark>", safe_q))
                            } else {
                                highlight_json(&display_text)
                            };

                            rsx! {
                                pre { class: "px-5 py-4 whitespace-pre-wrap break-all", dangerous_inner_html: "{final_html}" }
                            }
                        },
                        "Raw" => {
                            rsx! {
                                pre { class: "px-5 py-4 whitespace-pre-wrap break-all", "{res.body}" }
                            }
                        },
                        "Preview" => {
                            rsx! {
                                iframe {
                                    class: "w-full h-full bg-white",
                                    srcdoc: "{res.body}",
                                    "sandbox": ""
                                }
                            }
                        },
                        _ => rsx! { div {} }
                    }
                } else {
                    div { class: "h-full flex flex-col items-center justify-center gap-2 font-sans text-sm text-slate-500",
                        SendIcon { size: 28, class: "text-slate-600" }
                        span { "Send a request to see the response here" }
                        span { class: "text-xs text-slate-600", "Press Enter in the URL bar to send" }
                    }
                }
            }
        }
    }
}
