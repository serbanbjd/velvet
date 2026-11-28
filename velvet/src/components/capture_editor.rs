use crate::engine::models::{CaptureResult, CaptureSource, ResponseCapture};
use crate::engine::resolver::DYNAMIC_VARIABLES;
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;

const GRID: &str = "grid-cols-[minmax(0,2fr)_104px_minmax(0,3fr)_minmax(0,2fr)_40px]";

/// The Capture tab: "set variable from response" rules. Each row copies a
/// JSON path from the body, or a header, into a variable after every
/// response, and shows what the last response gave it.
#[component]
pub fn CaptureEditor(
    captures: Vec<ResponseCapture>,
    results: Vec<CaptureResult>,
    on_change: EventHandler<Vec<ResponseCapture>>,
) -> Element {
    let builtins = DYNAMIC_VARIABLES
        .iter()
        .map(|(name, _)| format!("{{{{{name}}}}}"))
        .collect::<Vec<_>>()
        .join(", ");

    rsx! {
        div { class: "flex flex-col gap-3",
            div { class: theme::SECTION_LABEL, "Set variables from the response" }
            div { class: "rounded-lg border border-edge bg-panel overflow-hidden",
                div { class: "grid {GRID} border-b border-edge bg-raised/60 text-xs font-medium text-slate-400",
                    div { class: "px-4 py-2", "Variable" }
                    div { class: "px-4 py-2 border-l border-edge-soft", "From" }
                    div { class: "px-4 py-2 border-l border-edge-soft", "JSON path or header" }
                    div { class: "px-4 py-2 border-l border-edge-soft", "Last value" }
                    div {}
                }
                if captures.is_empty() {
                    div { class: "px-4 py-6 text-center text-sm text-slate-500",
                        "Copy a token or id from each response into a variable, then use it in other requests as {{{{name}}}}."
                    }
                }
                for (i, capture) in captures.iter().enumerate() {
                    {
                        let result = results
                            .iter()
                            .find(|r| r.variable == capture.variable.trim())
                            .map(|r| r.value.clone());
                        let placeholder = match capture.source {
                            CaptureSource::Body => "$.data.token",
                            CaptureSource::Header => "X-Request-Id",
                        };
                        let source_value = match capture.source {
                            CaptureSource::Body => "body",
                            CaptureSource::Header => "header",
                        };
                        let edit = {
                            let captures = captures.clone();
                            move |f: &dyn Fn(&mut ResponseCapture)| {
                                let mut next = captures.clone();
                                f(&mut next[i]);
                                on_change.call(next);
                            }
                        };
                        let edit_variable = edit.clone();
                        let edit_source = edit.clone();
                        let edit_path = edit;
                        let remove = {
                            let captures = captures.clone();
                            move |_| {
                                let mut next = captures.clone();
                                next.remove(i);
                                on_change.call(next);
                            }
                        };
                        rsx! {
                            div {
                                key: "capture-{i}",
                                class: "grid {GRID} items-center border-b border-edge-soft last:border-b-0 group hover:bg-raised/40 transition-colors",
                                div { class: "px-1 py-0.5",
                                    input {
                                        autocorrect: "off",
                                        autocapitalize: "off",
                                        spellcheck: false,
                                        class: theme::CELL_INPUT,
                                        placeholder: "token",
                                        value: "{capture.variable}",
                                        oninput: move |evt| {
                                            let value = evt.value();
                                            edit_variable(&|c| c.variable = value.clone());
                                        },
                                    }
                                }
                                div { class: "px-1 py-0.5 border-l border-edge-soft",
                                    select {
                                        class: "w-full bg-transparent text-slate-200 px-3 py-2.5 text-sm outline-none cursor-pointer",
                                        value: source_value,
                                        onchange: move |evt| {
                                            let source = if evt.value() == "header" { CaptureSource::Header } else { CaptureSource::Body };
                                            edit_source(&|c| c.source = source);
                                        },
                                        option { class: "bg-raised", value: "body", "Body" }
                                        option { class: "bg-raised", value: "header", "Header" }
                                    }
                                }
                                div { class: "px-1 py-0.5 border-l border-edge-soft",
                                    input {
                                        autocorrect: "off",
                                        autocapitalize: "off",
                                        spellcheck: false,
                                        class: theme::CELL_INPUT,
                                        placeholder: placeholder,
                                        value: "{capture.path}",
                                        oninput: move |evt| {
                                            let value = evt.value();
                                            edit_path(&|c| c.path = value.clone());
                                        },
                                    }
                                }
                                div { class: "px-4 py-2 border-l border-edge-soft min-w-0 font-mono text-xs truncate",
                                    match result {
                                        Some(Ok(value)) => rsx! {
                                            span { class: "text-emerald-400", title: "{value}", "{value}" }
                                        },
                                        Some(Err(reason)) => rsx! {
                                            span { class: "text-rose-400 font-sans", title: "{reason}", "{reason}" }
                                        },
                                        None => rsx! {
                                            span { class: "text-slate-600 font-sans", "Not run yet" }
                                        },
                                    }
                                }
                                button {
                                    class: "mx-auto p-1.5 rounded text-slate-500 hover:text-rose-400 hover:bg-rose-500/10 opacity-0 group-hover:opacity-100 transition",
                                    title: "Remove",
                                    onclick: remove,
                                    Trash2 { size: 14 }
                                }
                            }
                        }
                    }
                }
                button {
                    class: "w-full flex items-center gap-2 px-4 py-2.5 text-sm text-slate-500 hover:text-accent-ink hover:bg-raised/40 transition-colors",
                    onclick: {
                        let captures = captures.clone();
                        move |_| {
                            let mut next = captures.clone();
                            next.push(ResponseCapture::default());
                            on_change.call(next);
                        }
                    },
                    Plus { size: 14 }
                    "Add capture"
                }
            }
            p { class: "text-xs text-slate-500 leading-relaxed",
                "Values are stored as the variable's current value in the active environment, or in this request's collection when no environment is active. Built-in variables, new on every send: "
                span { class: "font-mono text-slate-400", "{builtins}" }
            }
        }
    }
}
