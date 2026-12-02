use crate::components::empty_state::EmptyState;
use crate::components::response_viewer::copy_to_clipboard;
use crate::engine::models::Workspace;
use crate::engine::websocket::{WsDirection, WsEntry, WsLog, WsState};
use crate::icons::*;
use crate::json_highlight::render;
use crate::theme;
use dioxus::prelude::*;
use std::collections::HashSet;

/// Which messages the log shows.
#[derive(Clone, Copy, PartialEq)]
enum Filter {
    All,
    Sent,
    Received,
}

/// `at_ms` (milliseconds since 1970) as a wall-clock time, `14:03:27.512`,
/// `offset_min` minutes from UTC.
fn clock(at_ms: u64, offset_min: i64) -> String {
    let local = at_ms as i64 + offset_min * 60_000;
    let day_ms = local.rem_euclid(86_400_000);
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        day_ms / 3_600_000,
        day_ms / 60_000 % 60,
        day_ms / 1000 % 60,
        day_ms % 1000
    )
}

/// A message's text, pretty-printed when it is JSON, and whether it was.
fn pretty(text: &str) -> (String, bool) {
    match serde_json::from_str::<serde_json::Value>(text) {
        Ok(json @ (serde_json::Value::Object(_) | serde_json::Value::Array(_))) => (
            serde_json::to_string_pretty(&json).unwrap_or_else(|_| text.to_string()),
            true,
        ),
        _ => (text.to_string(), false),
    }
}

/// The response pane of a WebSocket request: the connection's state and
/// every message sent and received, newest first. A message opens to its
/// full, pretty-printed text.
#[component]
pub fn WebSocketLog(on_resize: EventHandler<MouseEvent>) -> Element {
    let mut workspace = use_context::<Signal<Workspace>>();
    let (tab_id, log, response_height) = {
        let ws = workspace.read();
        let tab = ws.tabs.iter().find(|t| t.id == ws.active_tab_id);
        (
            tab.map(|t| t.id).unwrap_or_default(),
            tab.map(|t| t.request.ws_log.clone()).unwrap_or_default(),
            ws.response_height,
        )
    };
    let mut filter = use_signal(|| Filter::All);
    let mut search = use_signal(String::new);
    let mut expanded = use_signal(HashSet::<u64>::new);
    let mut copied = use_signal(|| None::<u64>);
    // Minutes from UTC, from the webview, for the times.
    let mut offset_min = use_signal(|| 0i64);
    use_hook(move || {
        spawn(async move {
            let offset = dioxus::document::eval("return -new Date().getTimezoneOffset();")
                .join::<i64>()
                .await;
            if let Ok(offset) = offset {
                offset_min.set(offset);
            }
        });
    });

    let sent = log
        .entries
        .iter()
        .filter(|e| e.direction == WsDirection::Sent)
        .count();
    let received = log
        .entries
        .iter()
        .filter(|e| e.direction == WsDirection::Received)
        .count();
    let query = search.read().to_lowercase();
    let current_filter = *filter.read();
    let shown: Vec<WsEntry> = log
        .entries
        .iter()
        .rev()
        .filter(|e| match current_filter {
            Filter::All => true,
            Filter::Sent => e.direction == WsDirection::Sent,
            Filter::Received => e.direction == WsDirection::Received,
        })
        .filter(|e| query.is_empty() || e.text.to_lowercase().contains(&query))
        .cloned()
        .collect();
    let refused = log.handshake.clone().filter(|h| h.status != 101);
    let offset = *offset_min.read();

    rsx! {
        div {
            class: "border-t border-edge bg-panel flex flex-col relative shrink-0",
            style: "height: {response_height}px",
            div {
                class: "absolute -top-1 left-0 w-full h-2 cursor-row-resize hover:bg-accent/40 transition-colors z-[100]",
                onmousedown: move |e| on_resize.call(e),
            }
            div { class: "flex items-center justify-between gap-4 h-12 px-5 border-b border-edge shrink-0",
                div { class: "flex items-center gap-5 text-xs min-w-0",
                    StatePill { log: log.clone(), offset }
                    div { class: "flex items-center gap-3 font-mono text-slate-300 tabular-nums",
                        span { class: "flex items-center gap-1", title: "Messages sent",
                            ArrowUpRight { size: 14, class: "text-accent-ink" }
                            "{sent}"
                        }
                        span { class: "flex items-center gap-1", title: "Messages received",
                            ArrowDownLeft { size: 14, class: "text-emerald-400" }
                            "{received}"
                        }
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
                            placeholder: "Filter messages",
                            value: "{search}",
                            oninput: move |evt| search.set(evt.value()),
                        }
                    }
                    div { class: theme::SEGMENTED,
                        for (f, label) in [(Filter::All, "All"), (Filter::Sent, "Sent"), (Filter::Received, "Received")] {
                            button {
                                key: "{label}",
                                class: theme::segment(current_filter == f),
                                onclick: move |_| filter.set(f),
                                "{label}"
                            }
                        }
                    }
                    button {
                        class: theme::ICON_BUTTON,
                        title: "Clear the messages",
                        onclick: move |_| {
                            let mut ws = workspace.write();
                            if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == tab_id) {
                                t.request.ws_log.entries.clear();
                            }
                        },
                        Trash2 { size: 15 }
                    }
                }
            }
            div { class: "flex-1 min-h-0 overflow-y-auto select-text",
                if let Some(answer) = refused {
                    div { class: "mx-5 mt-4 rounded-lg border border-edge bg-raised/60 overflow-hidden",
                        div { class: "flex items-center gap-3 px-4 py-2 border-b border-edge text-xs",
                            span { class: theme::SECTION_LABEL, "Server answer" }
                            span { class: "px-2 py-0.5 rounded border font-mono font-semibold {theme::status_pill_class(answer.status)}",
                                "{answer.status} {answer.status_text}"
                            }
                        }
                        if !answer.body.trim().is_empty() {
                            pre { class: "px-4 py-3 max-h-40 overflow-auto font-mono text-xs text-slate-300 whitespace-pre-wrap break-all",
                                "{answer.body}"
                            }
                        }
                    }
                }
                if log.entries.is_empty() {
                    EmptyState {
                        icon: rsx! { Plug { size: 20 } },
                        title: "Not connected",
                        hint: "Press Connect to open the connection. Messages you send and receive show up here, newest first.",
                    }
                } else if shown.is_empty() {
                    EmptyState {
                        icon: rsx! { SearchIcon { size: 20 } },
                        title: "No messages match",
                        hint: "Try another filter.",
                    }
                } else {
                    for entry in shown {
                        {
                            let id = entry.id;
                            let is_open = expanded.read().contains(&id);
                            let is_message = matches!(entry.direction, WsDirection::Sent | WsDirection::Received);
                            let (icon_class, label) = match entry.direction {
                                WsDirection::Sent => ("bg-accent/15 text-accent-ink", "Sent"),
                                WsDirection::Received => ("bg-emerald-500/10 text-emerald-400", "Received"),
                                WsDirection::Info => ("bg-raised text-slate-400", "Connection"),
                                WsDirection::Error => ("bg-rose-500/10 text-rose-400", "Error"),
                            };
                            let text_class = match entry.direction {
                                WsDirection::Error => "text-rose-300",
                                WsDirection::Info => "text-slate-400",
                                _ => "text-slate-200",
                            };
                            let body_html = if is_open && is_message && !entry.binary {
                                let (text, json) = pretty(&entry.text);
                                Some(render(&text, json, &query, usize::MAX).0)
                            } else {
                                None
                            };
                            let copy_text = entry.text.clone();
                            let time = clock(entry.at_ms, offset);
                            rsx! {
                                div {
                                    key: "{id}",
                                    class: "group flex items-start gap-3 px-5 py-2 border-b border-edge-soft transition-colors",
                                    class: if is_message { "cursor-pointer hover:bg-raised/50" },
                                    onclick: move |_| {
                                        if is_message {
                                            let mut open = expanded.write();
                                            if !open.remove(&id) {
                                                open.insert(id);
                                            }
                                        }
                                    },
                                    div { class: "mt-0.5 size-6 shrink-0 rounded-md flex items-center justify-center {icon_class}", title: "{label}",
                                        match entry.direction {
                                            WsDirection::Sent => rsx! { ArrowUpRight { size: 14 } },
                                            WsDirection::Received => rsx! { ArrowDownLeft { size: 14 } },
                                            WsDirection::Info => rsx! { Plug { size: 13 } },
                                            WsDirection::Error => rsx! { AlertCircle { size: 14 } },
                                        }
                                    }
                                    div { class: "flex-1 min-w-0 pt-0.5",
                                        if let Some(html) = body_html {
                                            pre {
                                                class: "font-mono text-[13px] leading-relaxed text-slate-300 whitespace-pre-wrap break-all",
                                                onclick: move |evt| evt.stop_propagation(),
                                                dangerous_inner_html: "{html}",
                                            }
                                        } else if is_message {
                                            div { class: "font-mono text-[13px] truncate {text_class}",
                                                if entry.binary {
                                                    span { class: "mr-2 px-1.5 py-px rounded bg-raised text-[10px] font-sans font-semibold uppercase tracking-wide text-slate-400", "Binary" }
                                                }
                                                "{entry.text}"
                                            }
                                        } else {
                                            div { class: "text-xs leading-5 {text_class}", "{entry.text}" }
                                        }
                                    }
                                    div { class: "flex items-center gap-3 shrink-0 pt-0.5 text-[11px] font-mono tabular-nums text-slate-500",
                                        if is_message {
                                            button {
                                                class: "opacity-0 group-hover:opacity-100 text-slate-500 hover:text-slate-200 transition",
                                                title: "Copy the message",
                                                onclick: move |evt| {
                                                    evt.stop_propagation();
                                                    copy_to_clipboard(&copy_text);
                                                    copied.set(Some(id));
                                                },
                                                if *copied.read() == Some(id) {
                                                    Check { size: 13, class: "text-emerald-400" }
                                                } else {
                                                    CopyIcon { size: 13 }
                                                }
                                            }
                                            span { "{theme::format_size(entry.size)}" }
                                        }
                                        span { "{time}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The connection's state: a colored dot and a word, plus since when it
/// has been connected.
#[component]
fn StatePill(log: WsLog, offset: i64) -> Element {
    let (dot, label, pill) = match log.state {
        WsState::Connected => (
            "bg-emerald-400 shadow-[0_0_0_3px] shadow-emerald-400/20",
            "Connected",
            "text-emerald-400 border-emerald-500/30 bg-emerald-500/10",
        ),
        WsState::Connecting => (
            "bg-amber-400 animate-pulse",
            "Connecting…",
            "text-amber-400 border-amber-500/30 bg-amber-500/10",
        ),
        WsState::Closing => (
            "bg-amber-400 animate-pulse",
            "Closing…",
            "text-amber-400 border-amber-500/30 bg-amber-500/10",
        ),
        WsState::Disconnected => (
            "bg-slate-500",
            "Disconnected",
            "text-slate-400 border-edge bg-raised",
        ),
    };
    rsx! {
        div { class: "flex items-center gap-2",
            span { class: "flex items-center gap-2 px-2 py-0.5 rounded border font-semibold {pill}",
                span { class: "size-1.5 rounded-full {dot}" }
                "{label}"
            }
            if let Some(since) = log.connected_at {
                span { class: "text-slate-500", "since " span { class: "font-mono text-slate-300", "{clock(since, offset).get(..8).unwrap_or_default()}" } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_times_follow_the_offset() {
        // 2026-12-02 07:13:29.512 UTC
        let at = 1_796_195_609_512;
        assert_eq!(clock(at, 0), "07:13:29.512");
        assert_eq!(clock(at, 120), "09:13:29.512");
        assert_eq!(clock(at, -480), "23:13:29.512");
    }

    #[test]
    fn json_messages_are_pretty_printed() {
        assert_eq!(pretty(r#"{"a":1}"#), ("{\n  \"a\": 1\n}".to_string(), true));
        assert_eq!(pretty("hello"), ("hello".to_string(), false));
        assert_eq!(pretty("42"), ("42".to_string(), false));
    }
}
