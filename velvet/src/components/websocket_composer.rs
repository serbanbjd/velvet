use crate::components::body_editor::{beautify_json, straighten_quotes};
use crate::components::workbench::update_active;
use crate::engine::models::{SavedMessage, WebSocketMessages, Workspace};
use crate::icons::*;
use crate::json_highlight::highlight_json;
use crate::theme;
use dioxus::document::eval;
use dioxus::prelude::*;

/// Puts `text` in the composer of tab `tab_id` (the textarea isn't bound
/// to its value, so the cursor stays put while typing).
fn set_composer(tab_id: usize, text: &str) {
    let js_value = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string());
    let _ = eval(&format!(
        "const ta = document.getElementById('ws-message-{tab_id}'); if (ta) ta.value = {js_value};"
    ));
}

/// The Message tab of a WebSocket request: the message to send (with
/// `{{variables}}`, JSON colored), Send, and the messages saved with the
/// request.
#[component]
pub fn WebSocketComposer(
    tab_id: usize,
    messages: WebSocketMessages,
    connected: bool,
    on_send: Callback<String>,
) -> Element {
    let workspace = use_context::<Signal<Workspace>>();
    // The name typed for "Save message", while that row is open.
    let mut naming = use_signal(|| None::<String>);
    let message = messages.message.clone();
    let looks_like_json = serde_json::from_str::<serde_json::Value>(&message)
        .is_ok_and(|v| v.is_object() || v.is_array());
    let highlighted = highlight_json(&message);
    let for_mount = message.clone();
    let for_send = message.clone();
    let for_save = message.clone();
    let is_empty = message.trim().is_empty();
    let can_send = connected && !is_empty;
    let send_title = if connected {
        "Send this message (Ctrl/Cmd+Enter)"
    } else {
        "Connect first to send messages"
    };

    rsx! {
        div { class: "h-full flex flex-col gap-4",
            div { class: "flex-1 flex flex-col min-h-[160px] rounded-lg border border-edge bg-panel overflow-hidden focus-within:border-accent/60",
                div { class: "flex items-center justify-between gap-2 px-2 py-1.5 border-b border-edge bg-raised/60",
                    div { class: "flex items-center gap-1",
                        span { class: "px-2 {theme::SECTION_LABEL}", if looks_like_json { "JSON" } else { "Text" } }
                        if looks_like_json {
                            button {
                                class: "flex items-center gap-1.5 px-2.5 py-1 rounded-md text-xs font-medium text-slate-400 hover:text-slate-100 hover:bg-hover transition-colors",
                                onclick: move |_| {
                                    if let Some(pretty) = beautify_json(&message) {
                                        update_active(workspace, |t| t.request.websocket.message = pretty.clone());
                                        set_composer(tab_id, &pretty);
                                    }
                                },
                                CodeIcon { size: 14 }
                                "Beautify"
                            }
                        }
                        button {
                            class: "flex items-center gap-1.5 px-2.5 py-1 rounded-md text-xs font-medium text-slate-400 hover:text-slate-100 hover:bg-hover transition-colors disabled:opacity-40 disabled:pointer-events-none",
                            title: "Keep this message with the request, to send again later",
                            disabled: is_empty,
                            onclick: move |_| naming.set(Some(String::new())),
                            Bookmark { size: 14 }
                            "Save message"
                        }
                    }
                    button {
                        class: "{theme::BUTTON_PRIMARY} !py-1 !px-3 text-xs",
                        title: send_title,
                        disabled: !can_send,
                        onclick: move |_| on_send.call(for_send.clone()),
                        "Send"
                        SendIcon { size: 14 }
                    }
                }
                if let Some(name) = naming.read().clone() {
                    div { class: "flex items-center gap-2 px-3 py-2 border-b border-edge bg-raised/30",
                        input {
                            class: "{theme::INPUT} flex-1 !py-1.5",
                            placeholder: "Name, e.g. Subscribe",
                            value: "{name}",
                            autofocus: true,
                            oninput: move |evt| naming.set(Some(evt.value())),
                            onkeydown: move |evt| {
                                if evt.key() == Key::Escape {
                                    naming.set(None);
                                }
                            },
                        }
                        button {
                            class: "{theme::BUTTON_PRIMARY} !py-1.5 text-xs",
                            disabled: name.trim().is_empty(),
                            onclick: move |_| {
                                let name = naming.read().clone().unwrap_or_default();
                                let text = for_save.clone();
                                update_active(workspace, |t| {
                                    let saved = &mut t.request.websocket.saved;
                                    // The same name replaces the older message.
                                    saved.retain(|m| m.name != name.trim());
                                    saved.push(SavedMessage { name: name.trim().to_string(), text });
                                });
                                naming.set(None);
                            },
                            "Save"
                        }
                        button {
                            class: "{theme::BUTTON_GHOST} !py-1.5 text-xs",
                            onclick: move |_| naming.set(None),
                            "Cancel"
                        }
                    }
                }
                div { class: "relative flex-1 min-h-0",
                    pre {
                        id: "ws-message-pre-{tab_id}",
                        class: "absolute inset-0 px-4 py-3 font-mono text-[13px] leading-relaxed overflow-hidden pointer-events-none whitespace-pre-wrap break-words text-slate-300",
                        dangerous_inner_html: "{highlighted}"
                    }
                    textarea {
                        id: "ws-message-{tab_id}",
                        autocorrect: "off",
                        autocapitalize: "off",
                        spellcheck: false,
                        placeholder: "Message to send. {{{{variables}}}} are filled in when it is sent.",
                        class: "absolute inset-0 px-4 py-3 font-mono text-[13px] leading-relaxed bg-transparent text-transparent caret-slate-100 placeholder:text-slate-600 resize-none overflow-y-auto outline-none z-10",
                        onmounted: move |_| set_composer(tab_id, &for_mount),
                        oninput: move |evt| {
                            let raw = evt.value();
                            let fixed = straighten_quotes(&raw);
                            update_active(workspace, |t| t.request.websocket.message = fixed.clone());
                            if fixed != raw {
                                let js_value = serde_json::to_string(&fixed).unwrap_or_else(|_| "\"\"".to_string());
                                let _ = eval(&format!(
                                    "const ta = document.getElementById('ws-message-{tab_id}'); if (ta) {{ const pos = ta.selectionStart; ta.value = {js_value}; ta.setSelectionRange(pos, pos); }}"
                                ));
                            }
                        },
                        onscroll: move |_| {
                            let _ = eval(&format!(
                                "const ta = document.getElementById('ws-message-{tab_id}'); const pre = document.getElementById('ws-message-pre-{tab_id}'); if (ta && pre) {{ pre.scrollTop = ta.scrollTop; }}"
                            ));
                        },
                    }
                }
            }

            if !messages.saved.is_empty() {
                div { class: "flex flex-col gap-2",
                    div { class: theme::SECTION_LABEL, "Saved messages" }
                    div { class: "rounded-lg border border-edge bg-panel divide-y divide-edge-soft",
                        for (i, saved) in messages.saved.iter().cloned().enumerate() {
                            {
                                let to_load = saved.text.clone();
                                let to_send = saved.text.clone();
                                rsx! {
                                    div {
                                        key: "{i}-{saved.name}",
                                        class: "group flex items-center gap-3 pl-3 pr-1.5 py-1.5",
                                        Bookmark { size: 14, class: "shrink-0 text-slate-500" }
                                        span { class: "shrink-0 max-w-[30%] truncate text-sm font-medium text-slate-200", "{saved.name}" }
                                        span { class: "flex-1 min-w-0 truncate font-mono text-xs text-slate-500", "{saved.text}" }
                                        button {
                                            class: "{theme::BUTTON_GHOST} !px-2 !py-1 text-xs",
                                            title: "Put this message in the composer",
                                            onclick: move |_| {
                                                let text = to_load.clone();
                                                update_active(workspace, |t| t.request.websocket.message = text.clone());
                                                set_composer(tab_id, &text);
                                            },
                                            "Load"
                                        }
                                        button {
                                            class: "{theme::BUTTON_SECONDARY} !px-2.5 !py-1 text-xs disabled:opacity-40",
                                            title: send_title,
                                            disabled: !connected,
                                            onclick: move |_| on_send.call(to_send.clone()),
                                            "Send"
                                        }
                                        button {
                                            class: theme::ICON_BUTTON,
                                            title: "Delete this saved message",
                                            onclick: move |_| update_active(workspace, |t| {
                                                if i < t.request.websocket.saved.len() {
                                                    t.request.websocket.saved.remove(i);
                                                }
                                            }),
                                            Trash2 { size: 14 }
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
}
