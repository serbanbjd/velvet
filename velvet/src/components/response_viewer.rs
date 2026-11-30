use crate::components::empty_state::EmptyState;
use crate::components::test_results::TestResults;
use crate::engine::models::{media_type, Workspace};
use crate::icons::*;
use crate::json_highlight::{find_matches, match_id, render};
use crate::theme;
use dioxus::document::eval;
use dioxus::prelude::*;

/// Splits already-escaped (and possibly highlighted) HTML into lines with a
/// line-number gutter. Highlight spans and search marks never cross a line
/// break (see [`crate::json_highlight`]).
pub fn with_line_numbers(html: &str) -> String {
    let lines: Vec<&str> = html.split('\n').collect();
    let digits = lines.len().to_string().len().max(2);
    let mut out = String::with_capacity(html.len() + lines.len() * 160);
    for (i, line) in lines.iter().enumerate() {
        // An empty line still needs height in a flex row.
        let text = if line.is_empty() { " " } else { line };
        out.push_str(&format!(
            "<div class=\"flex\"><span class=\"shrink-0 pl-3 pr-4 text-right text-slate-600 select-none tabular-nums\" style=\"width: calc({}ch + 1.75rem)\">{}</span><span class=\"min-w-0 flex-1 whitespace-pre-wrap break-all\">{}</span></div>",
            digits,
            i + 1,
            text
        ));
    }
    out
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
    // Which search match is current, for Enter / Shift+Enter.
    let mut current_match = use_signal(|| 0usize);
    // The match count and current match of the last render, for the search
    // box's key handler.
    let match_count = use_hook(|| std::rc::Rc::new(std::cell::Cell::new((0usize, 0usize))));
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
    let script_report = selected_tab
        .as_ref()
        .map(|t| t.request.script_report.clone())
        .unwrap_or_default();
    // The Tests view is offered once the scripts reported something.
    let has_tests = !script_report.is_empty();
    let tests_label = match script_report.tests.len() {
        0 => "Tests".to_string(),
        total => {
            let passed = script_report
                .tests
                .iter()
                .filter(|t| t.error.is_none())
                .count();
            format!("Tests {passed}/{total}")
        }
    };
    // Tests is hidden when this tab's scripts reported nothing; show the
    // body (as Pretty) then, even if Tests was picked for another tab.
    let mode: &str = match *active_mode.read() {
        "Tests" if !has_tests => "Pretty",
        picked => picked,
    };
    // The body as highlighted HTML with search marks, for Pretty and Raw.
    let body_view = response
        .as_ref()
        .filter(|_| matches!(mode, "Pretty" | "Raw"))
        .map(|res| {
            let pretty = (mode == "Pretty")
                .then(|| serde_json::from_str::<serde_json::Value>(&res.body).ok())
                .flatten()
                .and_then(|json| serde_json::to_string_pretty(&json).ok());
            let text = pretty.as_deref().unwrap_or(&res.body);
            let query = search_query.read().clone();
            // The current match may be past the end after the response,
            // tab or mode changed under the same query.
            let count = find_matches(text, &query).len();
            let current = (*current_match.read()).min(count.saturating_sub(1));
            let (html, _) = render(text, mode == "Pretty", &query, current);
            (html, count, current)
        });
    let (count, current) = body_view
        .as_ref()
        .map(|(_, n, c)| (*n, *c))
        .unwrap_or((0, 0));
    match_count.set((count, current));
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
                                oninput: move |evt| {
                                    search_query.set(evt.value());
                                    current_match.set(0);
                                    scroll_to_match(0);
                                },
                                onkeydown: move |evt| {
                                    let (count, current) = match_count.get();
                                    if evt.key() == Key::Enter && count > 0 {
                                        let next = if evt.modifiers().shift() {
                                            (current + count - 1) % count
                                        } else {
                                            (current + 1) % count
                                        };
                                        current_match.set(next);
                                        scroll_to_match(next);
                                    }
                                },
                            }
                        }
                        if !search_query.read().is_empty() && matches!(mode, "Pretty" | "Raw") {
                            span {
                                class: "text-xs tabular-nums text-slate-500 whitespace-nowrap",
                                title: "Enter: next match, Shift+Enter: previous",
                                if count == 0 {
                                    "No matches"
                                } else {
                                    "{current + 1} of {count}"
                                }
                            }
                        }
                        div { class: theme::SEGMENTED,
                            for option in ["Pretty", "Raw", "Preview", "Tests"].into_iter().filter(|m| *m != "Tests" || has_tests) {
                                {
                                    let is_active = mode == option;
                                    let label = if option == "Tests" { tests_label.clone() } else { option.to_string() };
                                    rsx! {
                                        button {
                                            key: "{option}",
                                            class: theme::segment(is_active),
                                            onclick: move |_| active_mode.set(option),
                                            "{label}"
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
                    div { class: "flex items-center gap-3",
                        span { class: "text-sm font-semibold text-slate-300", "Response" }
                        if is_loading {
                            span { class: "text-xs text-slate-500", "Waiting for the server…" }
                        } else {
                            span { class: "text-xs text-slate-500", "Not sent yet" }
                        }
                    }
                }
            }
            div { class: "flex-1 min-h-0 overflow-auto font-mono text-[13px] leading-relaxed text-slate-300 select-text",
                if selected_tab.is_none() {
                    EmptyState {
                        icon: rsx! { SendIcon { size: 20 } },
                        title: "No request open",
                        hint: "Open a request from the sidebar, or start a new one.",
                    }
                } else if is_loading {
                    div { class: "h-full flex items-center justify-center gap-3 font-sans text-sm text-slate-400",
                        span { class: "size-5 rounded-full border-2 border-accent/30 border-t-accent animate-spin" }
                        "Sending request…"
                    }
                } else if mode == "Tests" {
                    TestResults { report: script_report.clone() }
                } else if let (Some(src), false) = (&image_src, mode == "Raw") {
                    div { class: "h-full flex items-center justify-center p-4 bg-canvas",
                        img { class: "max-w-full max-h-full object-contain", src: "{src}", alt: "Response image" }
                    }
                } else if let Some(res) = &response {
                    match mode {
                        "Pretty" | "Raw" => {
                            let html = body_view.as_ref().map(|(html, _, _)| with_line_numbers(html)).unwrap_or_default();
                            rsx! {
                                div { class: "py-3 pr-5", dangerous_inner_html: "{html}" }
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
                    EmptyState {
                        icon: rsx! { SendIcon { size: 20 } },
                        title: "Send a request to see the response here",
                        hint: "Press Enter in the URL bar, or click Send.",
                    }
                }
            }
        }
    }
}

/// Scrolls the response pane to search match `index`, once it is drawn.
fn scroll_to_match(index: usize) {
    let _ = eval(&format!(
        "requestAnimationFrame(() => {{ const m = document.getElementById('{}'); if (m) m.scrollIntoView({{ block: 'center' }}); }});",
        match_id(index)
    ));
}

#[cfg(test)]
mod tests {
    use super::with_line_numbers;

    #[test]
    fn numbers_every_line_and_keeps_empty_ones() {
        let html = with_line_numbers("{\n\n}");
        assert_eq!(html.matches("<div class=\"flex\">").count(), 3);
        assert!(html.contains(">1</span>"));
        assert!(html.contains(">3</span>"));
        // The empty middle line gets a space so it keeps its height.
        assert!(html.contains("break-all\"> </span>"));
    }
}
