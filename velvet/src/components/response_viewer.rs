use crate::components::empty_state::EmptyState;
use crate::components::response_cookies::ResponseCookies;
use crate::components::response_headers::ResponseHeaders;
use crate::components::response_timing::ResponseTiming;
use crate::components::test_results::TestResults;
use crate::engine::models::{media_type, ResponseData, Workspace};
use crate::icons::*;
use crate::json_highlight::{find_matches, match_id, render};
use crate::theme;
use dioxus::document::eval;
use dioxus::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// Bodies longer than this (after pretty-printing) show only their start
/// until "Show all" is clicked: highlighting and laying out megabytes of
/// text freezes the window.
const SHOWN_LIMIT: usize = 256 * 1024;

/// What identifies one response of one tab, cheaply: the cached body view
/// is reused while this stays the same. The body itself isn't compared,
/// since that costs as much as a long body is slow to show.
#[derive(Clone, PartialEq)]
struct ResponseKey {
    tab_id: usize,
    status: u16,
    time_ms: u64,
    headers_ms: u64,
    size_bytes: usize,
    body_len: usize,
    /// A few bytes from each end, to tell apart two same-sized answers.
    edges: (u64, u64),
    /// Which response this is: two answers can match in all of the above.
    serial: u64,
}

impl ResponseKey {
    fn of(tab_id: usize, res: &ResponseData) -> Self {
        let bytes = res.body.as_bytes();
        let hash = |part: &[u8]| {
            part.iter().fold(0xcbf29ce484222325u64, |h, b| {
                (h ^ *b as u64).wrapping_mul(0x100000001b3)
            })
        };
        let head = &bytes[..bytes.len().min(4096)];
        let tail = &bytes[bytes.len().saturating_sub(4096)..];
        Self {
            tab_id,
            status: res.status,
            time_ms: res.time_ms,
            headers_ms: res.headers_ms,
            size_bytes: res.size_bytes,
            body_len: bytes.len(),
            edges: (hash(head), hash(tail)),
            serial: res.serial,
        }
    }
}

/// The body as shown in Pretty or Raw: highlighted HTML with line numbers
/// and search marks.
struct BodyView {
    html: String,
    matches: usize,
    current: usize,
    /// The whole text's length, and whether only the start of it is shown.
    total_len: usize,
    truncated: bool,
}

/// Where `text` should be cut to show at most [`SHOWN_LIMIT`] bytes: at the
/// end of the last whole line before the limit (or at the limit, on a
/// character boundary, for one very long line).
fn cut_point(text: &str) -> usize {
    if text.len() <= SHOWN_LIMIT {
        return text.len();
    }
    let mut end = SHOWN_LIMIT;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    match text[..end].rfind('\n') {
        Some(newline) if newline > SHOWN_LIMIT / 2 => newline,
        _ => end,
    }
}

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
    let active_tab = ws_read.tabs.iter().find(|t| t.id == ws_read.active_tab_id);
    let has_tab = active_tab.is_some();
    let tab_id = active_tab.map(|t| t.id).unwrap_or_default();
    let is_loading = active_tab.map(|t| t.request.is_loading).unwrap_or(false);
    let response = active_tab.and_then(|t| t.request.response.clone());
    let script_report = active_tab
        .map(|t| t.request.script_report.clone())
        .unwrap_or_default();
    drop(ws_read);

    // Body, Headers, Cookies, Timing or Tests.
    let mut section = use_signal(|| "Body");
    // How the body is shown: Pretty, Raw or Preview.
    let mut active_mode = use_signal(|| "Pretty");
    let mut search_query = use_signal(String::new);
    // Which search match is current, for Enter / Shift+Enter.
    let mut current_match = use_signal(|| 0usize);
    // The match count and current match of the last render, for the search
    // box's key handler.
    let match_count = use_hook(|| Rc::new(std::cell::Cell::new((0usize, 0usize))));
    let mut is_copied = use_signal(|| false);
    // The response whose whole body is shown, past SHOWN_LIMIT.
    let mut show_all_for = use_signal(|| None::<ResponseKey>);
    let mut save_status = use_signal(|| None::<(bool, String)>);

    let key = response.as_ref().map(|res| ResponseKey::of(tab_id, res));
    // Images are shown as images in Pretty and Preview; Raw keeps the text.
    // This renders on every workspace change (each keystroke), so the data
    // URL is encoded once per response. The cache keeps the bytes alive, so
    // `ptr_eq` can't match a new response that reused the address.
    let image_cache = use_hook(|| Rc::new(RefCell::new(None::<(std::sync::Arc<Vec<u8>>, String)>)));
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
    // The Tests tab is offered once the scripts reported something.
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
    // body then, even if Tests was picked for another tab.
    let section_now: &str = match *section.read() {
        "Tests" if !has_tests => "Body",
        picked => picked,
    };
    let mode: &str = *active_mode.read();
    let show_body_text = section_now == "Body" && matches!(mode, "Pretty" | "Raw");

    // Pretty-printing parses the whole body, so it is done once per
    // response and mode, not on every render.
    let text_cache = use_hook(|| Rc::new(RefCell::new(None::<((ResponseKey, bool), Rc<String>)>)));
    // The highlighted HTML, redone only when the response, mode, search or
    // "Show all" changes.
    type ViewKey = (ResponseKey, bool, String, usize, bool);
    let view_cache = use_hook(|| Rc::new(RefCell::new(None::<(ViewKey, Rc<BodyView>)>)));
    let body_view: Option<Rc<BodyView>> = match (&response, &key) {
        (Some(res), Some(key)) if show_body_text => {
            let pretty = mode == "Pretty";
            let text = {
                let mut cache = text_cache.borrow_mut();
                match cache.as_ref() {
                    Some((k, text)) if *k == (key.clone(), pretty) => text.clone(),
                    _ => {
                        let formatted = pretty
                            .then(|| serde_json::from_str::<serde_json::Value>(&res.body).ok())
                            .flatten()
                            .and_then(|json| serde_json::to_string_pretty(&json).ok());
                        let text = Rc::new(formatted.unwrap_or_else(|| res.body.clone()));
                        *cache = Some(((key.clone(), pretty), text.clone()));
                        text
                    }
                }
            };
            let query = search_query.read().clone();
            let show_all = show_all_for.read().as_ref() == Some(key);
            let view_key: ViewKey = (
                key.clone(),
                pretty,
                query.clone(),
                *current_match.read(),
                show_all,
            );
            let mut cache = view_cache.borrow_mut();
            match cache.as_ref() {
                Some((k, view)) if *k == view_key => Some(view.clone()),
                _ => {
                    let cut = if show_all {
                        text.len()
                    } else {
                        cut_point(&text)
                    };
                    let shown = &text[..cut];
                    // Search covers the shown text. The current match may
                    // be past the end after the response, tab or mode
                    // changed under the same query.
                    let count = find_matches(shown, &query).len();
                    let current = (*current_match.read()).min(count.saturating_sub(1));
                    let (html, _) = render(shown, pretty, &query, current);
                    let view = Rc::new(BodyView {
                        html: with_line_numbers(&html),
                        matches: count,
                        current,
                        total_len: text.len(),
                        truncated: cut < text.len(),
                    });
                    *cache = Some((view_key, view.clone()));
                    Some(view)
                }
            }
        }
        _ => None,
    };
    let (count, current) = body_view
        .as_ref()
        .map(|v| (v.matches, v.current))
        .unwrap_or((0, 0));
    match_count.set((count, current));

    let header_count = response.as_ref().map(|r| r.headers.len()).unwrap_or(0);
    let cookies = response
        .as_ref()
        .map(|r| r.set_cookies())
        .unwrap_or_default();
    let cookie_count = cookies.len();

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
                        button {
                            class: "flex items-center gap-2 hover:opacity-80",
                            title: "See the timing breakdown",
                            onclick: move |_| section.set("Timing"),
                            span { class: theme::SECTION_LABEL, "Time" }
                            span { class: "font-mono text-slate-200", "{theme::format_duration(res.time_ms)}" }
                        }
                        div { class: "flex items-center gap-2",
                            span { class: theme::SECTION_LABEL, "Size" }
                            span { class: "font-mono text-slate-200", "{theme::format_size(res.size_bytes)}" }
                        }
                    }
                    div { class: "flex items-center gap-2",
                        if show_body_text {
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
                            if !search_query.read().is_empty() {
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
                        }
                        if section_now == "Body" {
                            div { class: theme::SEGMENTED,
                                for option in ["Pretty", "Raw", "Preview"] {
                                    button {
                                        key: "{option}",
                                        class: theme::segment(mode == option),
                                        onclick: move |_| active_mode.set(option),
                                        "{option}"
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
                                        copy_to_clipboard(&body);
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
                        {
                            let res = res.clone();
                            rsx! {
                                button {
                                    class: theme::ICON_BUTTON,
                                    title: "Save the response body to a file",
                                    onclick: move |_| save_body(res.clone(), save_status),
                                    Download { size: 16 }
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
            if response.is_some() && !is_loading {
                div { class: "flex items-end gap-1 px-5 border-b border-edge shrink-0",
                    for (name, badge) in [
                        ("Body", 0usize),
                        ("Headers", header_count),
                        ("Cookies", cookie_count),
                        ("Timing", 0),
                        ("Tests", 0),
                    ].into_iter().filter(|(n, _)| *n != "Tests" || has_tests) {
                        {
                            let is_active = section_now == name;
                            let tab_class = if is_active {
                                "border-accent text-slate-100"
                            } else {
                                "border-transparent text-slate-400 hover:text-slate-200"
                            };
                            let label = if name == "Tests" { tests_label.clone() } else { name.to_string() };
                            rsx! {
                                button {
                                    key: "{name}",
                                    class: "flex items-center gap-2 px-3 pb-2 pt-2 -mb-px border-b-2 text-xs font-medium transition-colors {tab_class}",
                                    onclick: move |_| section.set(name),
                                    "{label}"
                                    if badge > 0 {
                                        span { class: if is_active { "px-1.5 min-w-5 text-center rounded-full bg-accent/20 text-accent-ink text-[11px] font-semibold tabular-nums" } else { "px-1.5 min-w-5 text-center rounded-full bg-raised text-slate-400 text-[11px] font-semibold tabular-nums" },
                                            "{badge}"
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if let Some((ok, message)) = save_status.read().clone() {
                div { class: if ok { "flex items-center justify-between gap-3 px-5 py-1.5 text-xs border-b border-edge-soft text-emerald-400" } else { "flex items-center justify-between gap-3 px-5 py-1.5 text-xs border-b border-edge-soft text-rose-400" },
                    span { "{message}" }
                    button { class: "text-slate-500 hover:text-slate-200", onclick: move |_| save_status.set(None), X { size: 12 } }
                }
            }
            div { class: "flex-1 min-h-0 overflow-auto font-mono text-[13px] leading-relaxed text-slate-300 select-text",
                if !has_tab {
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
                } else if let Some(res) = &response {
                    match section_now {
                        "Headers" => rsx! { ResponseHeaders { headers: res.headers.clone() } },
                        "Cookies" => rsx! { ResponseCookies { cookies: cookies.clone() } },
                        "Timing" => rsx! { ResponseTiming { response: res.clone() } },
                        "Tests" => rsx! { TestResults { report: script_report.clone() } },
                        _ => match (&image_src, mode) {
                            (Some(src), "Pretty" | "Preview") => rsx! {
                                div { class: "h-full flex items-center justify-center p-4 bg-canvas",
                                    img { class: "max-w-full max-h-full object-contain", src: "{src}", alt: "Response image" }
                                }
                            },
                            (_, "Preview") => rsx! {
                                iframe {
                                    class: "w-full h-full bg-white",
                                    srcdoc: "{res.body}",
                                    "sandbox": ""
                                }
                            },
                            _ => {
                                let view = body_view.clone();
                                let key_for_all = key.clone();
                                let res_for_save = res.clone();
                                rsx! {
                                    if let Some(view) = view {
                                        if view.truncated {
                                            div { class: "sticky top-0 z-10 flex flex-wrap items-center gap-3 px-5 py-2 font-sans text-xs bg-raised border-b border-edge text-slate-400",
                                                span {
                                                    "Showing the first {theme::format_size(SHOWN_LIMIT)} of {theme::format_size(view.total_len)}, so the window stays responsive. Search covers the part shown."
                                                }
                                                button {
                                                    class: "font-semibold text-accent-ink hover:underline",
                                                    onclick: move |_| show_all_for.set(key_for_all.clone()),
                                                    "Show all"
                                                }
                                                button {
                                                    class: "font-semibold text-accent-ink hover:underline",
                                                    onclick: move |_| save_body(res_for_save.clone(), save_status),
                                                    "Save to file"
                                                }
                                            }
                                        }
                                        div { class: "py-3 pr-5", dangerous_inner_html: "{view.html}" }
                                    }
                                }
                            }
                        },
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

/// Copies `text` to the clipboard. navigator.clipboard is not available in
/// every webview, so this falls back to a hidden textarea + execCommand.
pub fn copy_to_clipboard(text: &str) {
    let js_value = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string());
    let _ = eval(&format!(
        r#"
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
    "#
    ));
}

/// Asks where to save the response body and writes it there: the raw
/// bytes of a binary response, the text of any other.
fn save_body(res: ResponseData, mut status: Signal<Option<(bool, String)>>) {
    if res.bytes_missing() {
        status.set(Some((
            false,
            "This binary response is from an earlier session and its bytes weren't kept. Send the request again to save it.".into(),
        )));
        return;
    }
    spawn(async move {
        let file_name = format!("response.{}", file_extension(&res.content_type));
        let Some(handle) = rfd::AsyncFileDialog::new()
            .set_file_name(file_name)
            .save_file()
            .await
        else {
            return;
        };
        let bytes: &[u8] = match &res.binary {
            Some(bytes) => bytes.as_slice(),
            None => res.body.as_bytes(),
        };
        match handle.write(bytes).await {
            Ok(()) => status.set(Some((true, format!("Saved to {}", handle.file_name())))),
            Err(e) => status.set(Some((false, format!("Could not save the body: {e}")))),
        }
    });
}

/// A file extension for a `Content-Type`, for the save dialog's default name.
fn file_extension(content_type: &str) -> &'static str {
    let media = media_type(content_type);
    match media.as_str() {
        m if m.contains("json") => "json",
        m if m.contains("html") => "html",
        m if m.contains("xml") => "xml",
        m if m.contains("javascript") => "js",
        m if m.contains("yaml") => "yaml",
        m if m.contains("csv") => "csv",
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/svg+xml" => "svg",
        "application/pdf" => "pdf",
        "application/zip" => "zip",
        m if m.starts_with("text/") => "txt",
        _ => "bin",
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
    use super::{cut_point, file_extension, with_line_numbers, SHOWN_LIMIT};

    #[test]
    fn long_bodies_are_cut_at_a_line_end() {
        let short = "a\nb";
        assert_eq!(cut_point(short), short.len());
        let line = "x".repeat(99) + "\n";
        let long = line.repeat(SHOWN_LIMIT / 100 + 50);
        let cut = cut_point(&long);
        assert!(cut <= SHOWN_LIMIT);
        assert_eq!(&long[cut..cut + 1], "\n");
        // One huge line: cut at the limit, on a character boundary.
        let wide = "é".repeat(SHOWN_LIMIT);
        let cut = cut_point(&wide);
        assert!(cut <= SHOWN_LIMIT && wide.is_char_boundary(cut));
    }

    #[test]
    fn save_dialog_suggests_an_extension() {
        assert_eq!(file_extension("application/json; charset=utf-8"), "json");
        assert_eq!(file_extension("image/png"), "png");
        assert_eq!(file_extension(""), "bin");
    }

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
