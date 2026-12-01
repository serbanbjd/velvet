use crate::engine::models::ResponseData;
use crate::theme;
use dioxus::prelude::*;

/// The response pane's Timing tab: how long the server took to answer
/// (up to the headers) and how long the body took to download.
#[component]
pub fn ResponseTiming(response: ResponseData) -> Element {
    let total = response.time_ms;
    // Older saved responses and errors have no breakdown.
    let has_split = response.headers_ms > 0 && response.headers_ms <= total;
    let waiting = response.headers_ms;
    let download = total.saturating_sub(waiting);
    let percent = |part: u64| {
        if total == 0 {
            0.0
        } else {
            (part as f64 / total as f64 * 100.0).max(0.5)
        }
    };
    let rows: Vec<(&str, &str, u64, f64, f64)> = if has_split {
        vec![
            (
                "Waiting for the server",
                "Connecting, sending, and waiting until the status and headers arrive (time to first byte)",
                waiting,
                0.0,
                percent(waiting),
            ),
            (
                "Downloading the body",
                "From the headers to the last byte of the body",
                download,
                percent(waiting).min(99.5),
                percent(download),
            ),
        ]
    } else {
        Vec::new()
    };
    rsx! {
        div { class: "px-5 py-4 flex flex-col gap-4 font-sans text-sm max-w-3xl",
            div { class: "flex flex-wrap items-center gap-x-6 gap-y-2",
                Stat { label: "Total", value: theme::format_duration(total) }
                if !response.http_version.is_empty() {
                    Stat { label: "Protocol", value: response.http_version.clone() }
                }
                Stat { label: "Size", value: theme::format_size(response.size_bytes) }
            }
            if has_split {
                div { class: "flex flex-col gap-3",
                    for (label, hint, ms, offset, width) in rows {
                        div { key: "{label}", class: "grid grid-cols-[12rem_1fr_5rem] items-center gap-4", title: "{hint}",
                            span { class: "text-slate-300", "{label}" }
                            div { class: "relative h-2.5 rounded-full bg-canvas border border-edge-soft overflow-hidden",
                                div {
                                    class: "absolute inset-y-0 rounded-full bg-accent/70",
                                    style: "left: {offset}%; width: {width}%",
                                }
                            }
                            span { class: "font-mono text-xs text-slate-300 text-right tabular-nums", "{theme::format_duration(ms)}" }
                        }
                    }
                }
            } else {
                p { class: "text-xs text-slate-500",
                    "No breakdown for this response. Send the request again to see how long the server took to answer and how long the body took to download."
                }
            }
        }
    }
}

#[component]
fn Stat(label: String, value: String) -> Element {
    rsx! {
        div { class: "flex items-center gap-2",
            span { class: theme::SECTION_LABEL, "{label}" }
            span { class: "font-mono text-xs text-slate-200", "{value}" }
        }
    }
}
