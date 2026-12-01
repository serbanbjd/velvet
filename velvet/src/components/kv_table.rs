use crate::engine::models::KeyValue;
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;

/// Which half of a key/value row an edit applies to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum KvField {
    Key,
    Value,
    Description,
}

/// Bordered key/value grid used for query params, path params, headers and
/// url-encoded bodies. The rows are owned by the caller; edits come back
/// through the handlers. With `on_toggle`, each row gets an on/off
/// checkbox and a description column; a row that is off stays in the table
/// but isn't sent.
#[component]
pub fn KvTable(
    rows: Vec<KeyValue>,
    on_edit: EventHandler<(usize, KvField, String)>,
    #[props(default)] on_toggle: Option<EventHandler<(usize, bool)>>,
    #[props(default)] on_remove: Option<EventHandler<usize>>,
    #[props(default)] on_add: Option<EventHandler<()>>,
    #[props(default = "Key".to_string())] key_label: String,
    #[props(default = "Value".to_string())] value_label: String,
    #[props(default = "Add row".to_string())] add_label: String,
    /// Keys are shown but not editable (e.g. path params derived from the URL).
    #[props(default)]
    readonly_keys: bool,
    /// Rows controlled elsewhere: shown dimmed and read-only, with this note
    /// as the value placeholder.
    #[props(default)]
    locked_rows: Vec<usize>,
    #[props(default)] locked_note: String,
    #[props(default)] empty_note: String,
) -> Element {
    let removable = on_remove.is_some();
    let toggles = on_toggle.is_some();
    let grid = match (toggles, removable) {
        (true, true) => "grid-cols-[36px_minmax(0,2fr)_minmax(0,3fr)_minmax(0,2fr)_40px]",
        (true, false) => "grid-cols-[36px_minmax(0,2fr)_minmax(0,3fr)_minmax(0,2fr)]",
        (false, true) => "grid-cols-[minmax(0,2fr)_minmax(0,3fr)_40px]",
        (false, false) => "grid-cols-[minmax(0,2fr)_minmax(0,3fr)]",
    };

    rsx! {
        div { class: "rounded-lg border border-edge bg-panel overflow-hidden",
            div { class: "grid {grid} border-b border-edge bg-raised/60 text-xs font-medium text-slate-400",
                if toggles { div {} }
                div { class: "px-4 py-2", "{key_label}" }
                div { class: "px-4 py-2 border-l border-edge-soft", "{value_label}" }
                if toggles { div { class: "px-4 py-2 border-l border-edge-soft", "Description" } }
                if removable { div {} }
            }
            if rows.is_empty() && !empty_note.is_empty() {
                div { class: "px-4 py-6 text-center text-sm text-slate-500", "{empty_note}" }
            }
            for (i, row) in rows.iter().enumerate() {
                {
                    let k = &row.key;
                    let v = &row.value;
                    let description = row.description.clone();
                    let enabled = row.enabled;
                    let locked = locked_rows.contains(&i);
                    let key_readonly = readonly_keys || locked;
                    let dim = if locked { "opacity-60" } else { "" };
                    // A row that is off is faded, but the checkbox stays clear.
                    let off = if enabled { "" } else { "opacity-50" };
                    let key_class = if key_readonly { "text-slate-400 cursor-default focus:bg-transparent focus:ring-0" } else { "" };
                    let value = if locked { String::new() } else { v.clone() };
                    let value_placeholder = if locked { locked_note.clone() } else { value_label.clone() };
                    rsx! {
                        div {
                            key: "row-{i}",
                            class: "grid {grid} items-center border-b border-edge-soft last:border-b-0 group hover:bg-raised/40 transition-colors {dim}",
                            if let Some(on_toggle) = on_toggle {
                                div { class: "flex justify-center",
                                    input {
                                        r#type: "checkbox",
                                        class: "size-4 cursor-pointer",
                                        title: if enabled { "Turn off: keep the row but don't send it" } else { "Turn on" },
                                        checked: enabled,
                                        disabled: locked,
                                        onchange: move |evt| on_toggle.call((i, evt.checked())),
                                    }
                                }
                            }
                            div { class: "px-1 py-0.5 {off}",
                                input {
                                    autocorrect: "off",
                                    autocapitalize: "off",
                                    spellcheck: false,
                                    class: "{theme::CELL_INPUT} {key_class}",
                                    placeholder: "{key_label}",
                                    value: "{k}",
                                    readonly: key_readonly,
                                    oninput: move |evt| on_edit.call((i, KvField::Key, evt.value())),
                                }
                            }
                            div { class: "px-1 py-0.5 border-l border-edge-soft {off}",
                                input {
                                    autocorrect: "off",
                                    autocapitalize: "off",
                                    spellcheck: false,
                                    class: theme::CELL_INPUT,
                                    placeholder: "{value_placeholder}",
                                    value: "{value}",
                                    readonly: locked,
                                    oninput: move |evt| on_edit.call((i, KvField::Value, evt.value())),
                                }
                            }
                            if toggles {
                                div { class: "px-1 py-0.5 border-l border-edge-soft {off}",
                                    input {
                                        class: "{theme::CELL_INPUT} font-sans text-slate-400",
                                        placeholder: "Description",
                                        value: "{description}",
                                        readonly: locked,
                                        oninput: move |evt| on_edit.call((i, KvField::Description, evt.value())),
                                    }
                                }
                            }
                            if let Some(on_remove) = on_remove {
                                button {
                                    class: "mx-auto p-1.5 rounded text-slate-500 hover:text-rose-400 hover:bg-rose-500/10 opacity-0 group-hover:opacity-100 transition",
                                    title: "Remove",
                                    onclick: move |_| on_remove.call(i),
                                    Trash2 { size: 14 }
                                }
                            }
                        }
                    }
                }
            }
            if let Some(on_add) = on_add {
                button {
                    class: "w-full flex items-center gap-2 px-4 py-2.5 text-sm text-slate-500 hover:text-accent-ink hover:bg-raised/40 transition-colors",
                    onclick: move |_| on_add.call(()),
                    Plus { size: 14 }
                    "{add_label}"
                }
            }
        }
    }
}
