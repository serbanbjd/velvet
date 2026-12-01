use crate::components::empty_state::EmptyState;
use crate::components::kv_table::{KvField, KvTable};
use crate::components::workbench::update_active;
use crate::engine::models::{BodyType, KeyValue, MultipartField, RequestBody, Workspace};
use crate::icons::*;
use crate::json_highlight::highlight_json;
use crate::theme;
use dioxus::document::eval;
use dioxus::prelude::*;

pub fn detect_json_mode(headers: &[(String, String)]) -> bool {
    headers.iter().any(|(key, value)| {
        key.eq_ignore_ascii_case("content-type")
            && value.to_lowercase().contains("application/json")
    })
}

pub fn beautify_json(input: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(input)
        .ok()
        .and_then(|value| serde_json::to_string_pretty(&value).ok())
}

/// Replaces smart quotes that macOS text substitution inserts while typing.
pub(crate) fn straighten_quotes(raw: &str) -> String {
    raw.replace(['\u{201C}', '\u{201D}'], "\"")
        .replace(['\u{2018}', '\u{2019}'], "'")
}

/// The Body tab of the active request: the body type picker and the editor
/// for that type (raw text or JSON, form fields, or a file).
///
/// `raw_format` is the JSON/Text choice for the raw editor, as
/// `(tab id, choice)`; it lives in the workbench so it survives switching
/// sub-tabs, and is ignored for other tabs (they follow Content-Type).
#[component]
pub fn BodyEditor(
    tab_id: usize,
    body: RequestBody,
    headers: Vec<(String, String)>,
    mut raw_format: Signal<(usize, Option<bool>)>,
) -> Element {
    let workspace = use_context::<Signal<Workspace>>();
    let current_body_type = body.body_type.clone();
    rsx! {
                div { class: "h-full flex flex-col gap-4",
                    div { class: "{theme::SEGMENTED} self-start",
                        for (bt, label) in [
                            (BodyType::None, "None"),
                            (BodyType::Raw, "Raw"),
                            (BodyType::GraphQL, "GraphQL"),
                            (BodyType::Multipart, "Form Data"),
                            (BodyType::UrlEncoded, "URL Encoded"),
                            (BodyType::Binary, "Binary"),
                        ] {
                            {
                                let is_active = current_body_type == bt;
                                rsx! {
                                    button {
                                        key: "{label}",
                                        class: theme::segment(is_active),
                                        onclick: move |_| {
                                            let bt = bt.clone();
                                            update_active(workspace, |t| {
                                                // GraphQL servers take queries as POST.
                                                if bt == BodyType::GraphQL
                                                    && t.request.method == crate::engine::models::HttpMethod::GET
                                                {
                                                    t.request.method = crate::engine::models::HttpMethod::POST;
                                                }
                                                t.request.body.body_type = bt;
                                            });
                                        },
                                        "{label}"
                                    }
                                }
                            }
                        }
                    }

                    match current_body_type {
                        BodyType::None => rsx! {
                            EmptyState {
                                icon: rsx! { Inbox { size: 20 } },
                                title: "This request has no body",
                                hint: "Pick Raw, GraphQL, Form Data, URL Encoded or Binary above to add one.",
                            }
                        },
                        BodyType::Raw => {
                            let raw_content = body.raw_content.clone();
                            let tab_headers = headers.clone();

                            let (last_tab_id, user_override) = *raw_format.read();
                            let is_json_mode = if last_tab_id == tab_id {
                                user_override.unwrap_or_else(|| detect_json_mode(&tab_headers))
                            } else {
                                detect_json_mode(&tab_headers)
                            };
                            let highlighted = if is_json_mode {
                                highlight_json(&raw_content)
                            } else {
                                String::new()
                            };
                            let raw_content_for_mount = raw_content.clone();

                            rsx! {
                                div { class: "flex-1 flex flex-col min-h-[200px] rounded-lg border border-edge bg-panel overflow-hidden focus-within:border-accent/60",
                                    // Sub-toolbar
                                    div { class: "flex items-center justify-between px-2 py-1.5 border-b border-edge bg-raised/60",
                                        div { class: theme::SEGMENTED,
                                            button {
                                                class: theme::segment(is_json_mode),
                                                onclick: move |_| { raw_format.set((tab_id, Some(true))); },
                                                "JSON"
                                            }
                                            button {
                                                class: theme::segment(!is_json_mode),
                                                onclick: move |_| { raw_format.set((tab_id, Some(false))); },
                                                "Text"
                                            }
                                        }
                                        if is_json_mode {
                                            button {
                                                class: "flex items-center gap-1.5 px-2.5 py-1 rounded-md text-xs font-medium text-slate-400 hover:text-slate-100 hover:bg-hover transition-colors",
                                                onclick: move |_| {
                                                    let current = {
                                                        let ws = workspace.read();
                                                        let active_id = ws.active_tab_id;
                                                        ws.tabs.iter()
                                                            .find(|t| t.id == active_id)
                                                            .map(|t| t.request.body.raw_content.clone())
                                                            .unwrap_or_default()
                                                    };
                                                    if let Some(pretty) = beautify_json(&current) {
                                                        update_active(workspace, |t| t.request.body.raw_content = pretty.clone());
                                                        let js_value = serde_json::to_string(&pretty)
                                                            .unwrap_or_else(|_| "\"\"".to_string());
                                                        let _ = eval(&format!(
                                                            "const ta = document.getElementById('raw-body-textarea-{tab_id}'); if (ta) ta.value = {js_value};"
                                                        ));
                                                    }
                                                },
                                                CodeIcon { size: 14 }
                                                "Beautify"
                                            }
                                        }
                                    }
                                    // Editor: overlay (JSON mode) or plain textarea (Text mode)
                                    if is_json_mode {
                                        div {
                                            key: "overlay-{tab_id}",
                                            class: "relative flex-1 min-h-0",
                                            pre {
                                                id: "raw-body-pre-{tab_id}",
                                                class: "absolute inset-0 px-4 py-3 font-mono text-[13px] leading-relaxed overflow-hidden pointer-events-none whitespace-pre-wrap break-words text-slate-300",
                                                dangerous_inner_html: "{highlighted}"
                                            }
                                            textarea {
                                                id: "raw-body-textarea-{tab_id}",
                                                autocorrect: "off",
                                                autocapitalize: "off",
                                                spellcheck: false,
                                                class: "absolute inset-0 px-4 py-3 font-mono text-[13px] leading-relaxed bg-transparent text-transparent caret-slate-100 resize-none overflow-y-auto outline-none z-10",
                                                onmounted: move |_| {
                                                    let js_value = serde_json::to_string(&raw_content_for_mount)
                                                        .unwrap_or_else(|_| "\"\"".to_string());
                                                    let _ = eval(&format!(
                                                        "const ta = document.getElementById('raw-body-textarea-{tab_id}'); if (ta) ta.value = {js_value};"
                                                    ));
                                                },
                                                oninput: move |evt| {
                                                    let raw = evt.value();
                                                    let fixed = straighten_quotes(&raw);
                                                    update_active(workspace, |t| t.request.body.raw_content = fixed.clone());

                                                    if fixed != raw {
                                                        let js_value = serde_json::to_string(&fixed)
                                                            .unwrap_or_else(|_| "\"\"".to_string());
                                                        let _ = eval(&format!(
                                                            "const ta = document.getElementById('raw-body-textarea-{tab_id}'); if (ta) {{ const pos = ta.selectionStart; ta.value = {js_value}; ta.setSelectionRange(pos, pos); }}"
                                                        ));
                                                    }
                                                },
                                                onscroll: move |_| {
                                                    let _ = eval(&format!(r"
                                                        const ta = document.getElementById('raw-body-textarea-{tab_id}');
                                                        const pre = document.getElementById('raw-body-pre-{tab_id}');
                                                        if (ta && pre) {{
                                                            pre.scrollTop = ta.scrollTop;
                                                            pre.scrollLeft = ta.scrollLeft;
                                                        }}
                                                    "));
                                                }
                                            }
                                        }
                                    } else {
                                        textarea {
                                            key: "text-{tab_id}",
                                            id: "raw-body-textarea-text-{tab_id}",
                                            autocorrect: "off",
                                            autocapitalize: "off",
                                            spellcheck: false,
                                            class: "flex-1 min-h-0 bg-transparent text-slate-200 px-4 py-3 outline-none font-mono text-[13px] leading-relaxed resize-none placeholder:text-slate-600",
                                            placeholder: "Request body…",
                                            onmounted: move |_| {
                                                let js_value = serde_json::to_string(&raw_content)
                                                    .unwrap_or_else(|_| "\"\"".to_string());
                                                let _ = eval(&format!(
                                                    "const ta = document.getElementById('raw-body-textarea-text-{tab_id}'); if (ta) ta.value = {js_value};"
                                                ));
                                            },
                                            oninput: move |evt| {
                                                let raw = evt.value();
                                                let fixed = straighten_quotes(&raw);
                                                update_active(workspace, |t| t.request.body.raw_content = fixed.clone());
                                                if fixed != raw {
                                                    let js_value = serde_json::to_string(&fixed)
                                                        .unwrap_or_else(|_| "\"\"".to_string());
                                                    let _ = eval(&format!(
                                                        "const ta = document.getElementById('raw-body-textarea-text-{tab_id}'); if (ta) {{ const pos = ta.selectionStart; ta.value = {js_value}; ta.setSelectionRange(pos, pos); }}"
                                                    ));
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        },
                        BodyType::Multipart => {
                            let fields = body.multipart_fields.clone();
                            rsx! {
                                div { class: "rounded-lg border border-edge bg-panel overflow-hidden",
                                    div { class: "grid grid-cols-[36px_minmax(0,2fr)_96px_minmax(0,3fr)_minmax(0,2fr)_40px] border-b border-edge bg-raised/60 text-xs font-medium text-slate-400",
                                        div {}
                                        div { class: "px-4 py-2", "Key" }
                                        div { class: "px-4 py-2 border-l border-edge-soft", "Type" }
                                        div { class: "px-4 py-2 border-l border-edge-soft", "Value" }
                                        div { class: "px-4 py-2 border-l border-edge-soft", "Description" }
                                        div {}
                                    }
                                    for (i, field) in fields.iter().enumerate() {
                                        {
                                        let off = if field.enabled { "" } else { "opacity-50" };
                                        rsx! {
                                        div {
                                            key: "multipart-{i}",
                                            class: "grid grid-cols-[36px_minmax(0,2fr)_96px_minmax(0,3fr)_minmax(0,2fr)_40px] items-center border-b border-edge-soft group hover:bg-raised/40 transition-colors",
                                            div { class: "flex justify-center",
                                                input {
                                                    r#type: "checkbox",
                                                    class: "size-4 cursor-pointer",
                                                    title: if field.enabled { "Turn off: keep the field but don't send it" } else { "Turn on" },
                                                    checked: field.enabled,
                                                    onchange: move |evt| update_active(workspace, |t| t.request.body.multipart_fields[i].enabled = evt.checked()),
                                                }
                                            }
                                            div { class: "px-1 py-0.5 {off}",
                                                input {
                                                    autocorrect: "off",
                                                    autocapitalize: "off",
                                                    spellcheck: false,
                                                    class: theme::CELL_INPUT,
                                                    placeholder: "Key",
                                                    value: "{field.key}",
                                                    oninput: move |evt| update_active(workspace, |t| t.request.body.multipart_fields[i].key = evt.value()),
                                                }
                                            }
                                            div { class: "px-1 py-0.5 border-l border-edge-soft relative {off}",
                                                select {
                                                    class: "w-full appearance-none bg-transparent text-slate-300 pl-3 pr-6 py-2.5 text-sm outline-none cursor-pointer",
                                                    value: if field.is_file { "File" } else { "Text" },
                                                    onchange: move |evt| {
                                                        update_active(workspace, |t| {
                                                            t.request.body.multipart_fields[i].is_file = evt.value() == "File";
                                                            // Clear value when switching types to avoid confusion
                                                            t.request.body.multipart_fields[i].value = String::new();
                                                        });
                                                    },
                                                    option { value: "Text", "Text" }
                                                    option { value: "File", "File" }
                                                }
                                                ChevronDown { size: 12, class: "absolute right-2 top-1/2 -translate-y-1/2 pointer-events-none text-slate-500" }
                                            }
                                            div { class: "px-1 py-0.5 border-l border-edge-soft {off}",
                                                if field.is_file {
                                                    button {
                                                        class: "w-full flex items-center gap-2 px-3 py-2 rounded text-left text-sm font-mono truncate text-slate-300 hover:bg-hover transition-colors",
                                                        onclick: move |_| {
                                                            spawn(async move {
                                                                if let Some(handle) = rfd::AsyncFileDialog::new().pick_file().await {
                                                                    let path = handle.path().to_string_lossy().to_string();
                                                                    update_active(workspace, |t| {
                                                                        if let Some(f) = t.request.body.multipart_fields.get_mut(i) {
                                                                            f.value = path;
                                                                        }
                                                                    });
                                                                }
                                                            });
                                                        },
                                                        Upload { size: 14, class: "shrink-0 text-slate-500" }
                                                        span { class: "truncate", if field.value.is_empty() { "Select file…" } else { "{field.value}" } }
                                                    }
                                                } else {
                                                    input {
                                                        autocorrect: "off",
                                                        autocapitalize: "off",
                                                        spellcheck: false,
                                                        class: theme::CELL_INPUT,
                                                        placeholder: "Value",
                                                        value: "{field.value}",
                                                        oninput: move |evt| update_active(workspace, |t| t.request.body.multipart_fields[i].value = evt.value()),
                                                    }
                                                }
                                            }
                                            div { class: "px-1 py-0.5 border-l border-edge-soft {off}",
                                                input {
                                                    class: "{theme::CELL_INPUT} font-sans text-slate-400",
                                                    placeholder: "Description",
                                                    value: "{field.description}",
                                                    oninput: move |evt| update_active(workspace, |t| t.request.body.multipart_fields[i].description = evt.value()),
                                                }
                                            }
                                            button {
                                                class: "mx-auto p-1.5 rounded text-slate-500 hover:text-rose-400 hover:bg-rose-500/10 opacity-0 group-hover:opacity-100 transition",
                                                title: "Remove",
                                                onclick: move |_| update_active(workspace, |t| { t.request.body.multipart_fields.remove(i); }),
                                                Trash2 { size: 14 }
                                            }
                                        }
                                        }
                                        }
                                    }
                                    button {
                                        class: "w-full flex items-center gap-2 px-4 py-2.5 text-sm text-slate-500 hover:text-accent-ink hover:bg-raised/40 transition-colors",
                                        onclick: move |_| {
                                            update_active(workspace, |t| {
                                                t.request.body.multipart_fields.push(MultipartField {
                                                    key: String::new(),
                                                    value: String::new(),
                                                    is_file: false,
                                                    enabled: true,
                                                    description: String::new(),
                                                });
                                            });
                                        },
                                        Plus { size: 14 }
                                        "Add field"
                                    }
                                }
                            }
                        },
                        BodyType::UrlEncoded => {
                            let fields = body.url_encoded_fields.clone();
                            rsx! {
                                KvTable {
                                    rows: fields,
                                    add_label: "Add field",
                                    on_edit: move |(i, field, value): (usize, KvField, String)| {
                                        update_active(workspace, |t| {
                                            let row = &mut t.request.body.url_encoded_fields[i];
                                            match field {
                                                KvField::Key => row.key = value,
                                                KvField::Value => row.value = value,
                                                KvField::Description => row.description = value,
                                            }
                                        });
                                    },
                                    on_toggle: move |(i, on): (usize, bool)| update_active(workspace, |t| t.request.body.url_encoded_fields[i].enabled = on),
                                    on_remove: move |i: usize| update_active(workspace, |t| { t.request.body.url_encoded_fields.remove(i); }),
                                    on_add: move |_| update_active(workspace, |t| t.request.body.url_encoded_fields.push(KeyValue::default())),
                                }
                            }
                        },
                        BodyType::GraphQL => rsx! {
                            crate::components::graphql_editor::GraphqlEditor {
                                key: "{tab_id}",
                                tab_id,
                                query: body.graphql_query.clone(),
                                variables: body.graphql_variables.clone(),
                            }
                        },
                        BodyType::Binary => rsx! {
                            button {
                                class: "flex flex-col items-center justify-center gap-3 py-10 rounded-lg border-2 border-dashed border-edge hover:border-accent/60 hover:bg-accent/5 transition-colors",
                                onclick: move |_| {
                                    spawn(async move {
                                        if let Some(handle) = rfd::AsyncFileDialog::new().pick_file().await {
                                            let path = handle.path().to_string_lossy().to_string();
                                            update_active(workspace, |t| t.request.body.binary_file_path = path);
                                        }
                                    });
                                },
                                div { class: "size-12 rounded-full bg-accent/15 text-accent flex items-center justify-center",
                                    Upload { size: 22 }
                                }
                                if body.binary_file_path.is_empty() {
                                    span { class: "text-slate-200 font-medium", "Select a file to send" }
                                    span { class: "text-xs text-slate-500", "The file's bytes are sent as the request body" }
                                } else {
                                    span { class: "text-slate-200 font-mono text-sm break-all px-6", "{body.binary_file_path}" }
                                    span { class: "text-xs text-slate-500", "Click to choose a different file" }
                                }
                            }
                        },
                    }
                }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_json_mode_matches_application_json() {
        let headers = vec![("Content-Type".to_string(), "application/json".to_string())];
        assert!(detect_json_mode(&headers));
    }

    #[test]
    fn detect_json_mode_is_case_insensitive() {
        let headers = vec![(
            "content-type".to_string(),
            "Application/JSON; charset=utf-8".to_string(),
        )];
        assert!(detect_json_mode(&headers));
    }

    #[test]
    fn detect_json_mode_returns_false_for_other_content_types() {
        let headers = vec![
            ("Content-Type".to_string(), "text/plain".to_string()),
            ("Accept".to_string(), "application/json".to_string()),
        ];
        assert!(!detect_json_mode(&headers));
    }

    #[test]
    fn detect_json_mode_returns_false_for_empty_headers() {
        assert!(!detect_json_mode(&[]));
    }

    #[test]
    fn beautify_json_formats_compact_json() {
        let result = beautify_json(r#"{"a":1,"b":"hello"}"#).unwrap();
        assert!(result.contains("  \"a\": 1"));
        assert!(result.contains("  \"b\": \"hello\""));
    }

    #[test]
    fn beautify_json_returns_none_for_invalid_input() {
        assert!(beautify_json("not json").is_none());
        assert!(beautify_json("").is_none());
        assert!(beautify_json("{bad: json}").is_none());
    }

    #[test]
    fn beautify_json_handles_already_pretty_json() {
        let input = "{\n  \"a\": 1\n}";
        let result = beautify_json(input).unwrap();
        assert!(result.contains("\"a\": 1"));
    }
}
