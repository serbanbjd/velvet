use crate::engine::models::{AppData, EnvVariable, Workspace};
use crate::engine::variables::{variables_of, variables_of_mut, VarSource};
use crate::icons::*;
use dioxus::prelude::*;
use std::collections::HashSet;

/// Columns: enabled, variable, initial value, current value, description, actions.
const GRID: &str =
    "grid grid-cols-[44px_minmax(0,1.1fr)_minmax(0,1.4fr)_minmax(0,1.4fr)_minmax(0,1.3fr)_76px]";

const VALUE_INPUT: &str = "w-full bg-canvas border border-edge text-slate-200 placeholder:text-slate-600 rounded-md pl-3 pr-8 py-1.5 text-[13px] font-mono outline-none transition-colors focus:border-accent focus:ring-2 focus:ring-accent/20";

/// Applies `f` to the variable at `var_index` of `source`.
fn update_var(
    mut app_data: Signal<AppData>,
    source: &VarSource,
    var_index: usize,
    f: impl FnOnce(&mut EnvVariable),
) {
    let mut data = app_data.write();
    if let Some(var) = variables_of_mut(&mut data, source).and_then(|vars| vars.get_mut(var_index))
    {
        f(var);
    }
}

/// DOM id of a variable's row, for scrolling to it.
fn row_id(key: &str) -> String {
    let safe: String = key
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    format!("var-row-{}", safe)
}

/// Editable table of an environment's or collection's variables: enabled
/// checkbox, name, initial and current value, description, secret toggle.
///
/// `identity` names what `source` points at (an index alone is reused when
/// an environment is deleted or duplicated). It must not change when the
/// environment or folder is only renamed. When it changes the table
/// starts over, so revealed secrets and a half-typed name don't carry over
/// to another environment or folder.
#[component]
pub fn VariableTable(source: VarSource, identity: String) -> Element {
    // Dioxus only honours a `key` on the first node of a list body, so the
    // table is keyed here and not by its callers, where a key on a nested
    // node is dropped silently.
    rsx! {
        for id in [identity] {
            VariableRows { key: "{id}", source: source.clone() }
        }
    }
}

#[component]
fn VariableRows(source: VarSource) -> Element {
    // Follows the prop: event handlers read it when they run, so an edit
    // always goes to the source this render shows.
    let mut current = use_hook(|| CopyValue::new(source.clone()));
    if *current.peek() != source {
        current.set(source);
    }
    let source = current;
    let app_data = use_context::<Signal<AppData>>();
    let mut workspace = use_context::<Signal<Workspace>>();
    let mut hide_values = use_signal(|| false);
    let mut revealed: Signal<HashSet<usize>> = use_signal(HashSet::new);
    let mut new_var_name = use_signal(String::new);

    let variables = variables_of(&app_data.read(), &source.read())
        .cloned()
        .unwrap_or_default();
    let all_hidden = *hide_values.read();
    let focus = workspace.read().focus_variable.clone();

    // Arriving from a `{{variable}}` jump: scroll its row into view and put
    // the cursor in its current value, then let the highlight fade.
    use_effect(move || {
        let Some(key) = workspace.read().focus_variable.clone() else {
            return;
        };
        let id = row_id(&key);
        let _ = dioxus::document::eval(&format!(
            "requestAnimationFrame(() => {{ const row = document.getElementById('{id}'); if (row) {{ row.scrollIntoView({{block: 'center'}}); const input = row.querySelector('[data-current]'); if (input) input.focus(); }} }});"
        ));
        spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
            if workspace.peek().focus_variable.as_deref() == Some(key.as_str()) {
                workspace.write().focus_variable = None;
            }
        });
    });

    rsx! {
        div { class: "flex items-center justify-between mb-2.5",
            p { class: "text-xs text-slate-500",
                "Initial values are what Export shares. Current values stay on this machine and are what requests use."
            }
            button {
                class: "inline-flex items-center gap-1.5 text-xs font-medium text-accent-ink hover:underline shrink-0 ml-4",
                onclick: move |_| {
                    hide_values.toggle();
                    revealed.write().clear();
                },
                if all_hidden { Eye { size: 14 } } else { EyeOff { size: 14 } }
                if all_hidden { "Show values" } else { "Hide values" }
            }
        }

        div { class: "rounded-xl border border-edge bg-panel overflow-hidden",
            div { class: "{GRID} border-b border-edge bg-raised/60 text-xs font-medium text-slate-400",
                div {}
                div { class: "px-3 py-3", "Variable" }
                div { class: "px-3 py-3", "Initial Value" }
                div { class: "px-3 py-3", "Current Value" }
                div { class: "px-3 py-3", "Description" }
                div {}
            }
            if variables.is_empty() {
                div { class: "px-5 py-8 border-b border-edge-soft text-center",
                    p { class: "text-sm font-medium text-slate-300", "No variables yet" }
                    p { class: "mt-1 text-xs text-slate-500",
                        "Add one below, such as "
                        code { class: "font-mono text-accent-ink", "base_url" }
                        " or "
                        code { class: "font-mono text-accent-ink", "token" }
                        ", then use it in requests as "
                        code { class: "font-mono text-accent-ink", "{{{{name}}}}" }
                        "."
                    }
                }
            }
            for (var_index, var) in variables.iter().cloned().enumerate() {
                {
                    let is_revealed = revealed.read().contains(&var_index);
                    let masked = (var.secret || all_hidden) && !is_revealed;
                    let input_type = if masked { "password" } else { "text" };
                    let current_placeholder = if masked { "••••••••".to_string() } else { var.initial_value.clone() };
                    let row_dim = if var.enabled { "" } else { "opacity-50" };
                    let key_class = if var.enabled { "text-accent-ink" } else { "text-slate-500 line-through" };
                    let secret_class = if var.secret { "text-amber-400 hover:text-amber-300 hover:bg-amber-500/10" } else { "text-slate-500 hover:text-slate-100 hover:bg-hover opacity-0 group-hover:opacity-100" };
                    let focused = focus.as_deref() == Some(var.key.as_str());
                    let row_highlight = if focused { "bg-accent/10 shadow-[inset_3px_0_0_var(--color-accent)]" } else { "hover:bg-raised/40" };
                    let dom_id = row_id(&var.key);
                    rsx! {
                        div {
                            key: "{var_index}",
                            id: "{dom_id}",
                            class: "{GRID} items-center border-b border-edge-soft group transition-colors duration-500 {row_highlight}",
                            div { class: "flex justify-center",
                                input {
                                    r#type: "checkbox",
                                    class: "size-4 cursor-pointer",
                                    title: if var.enabled { "Disable variable" } else { "Enable variable" },
                                    checked: var.enabled,
                                    onchange: move |evt| update_var(app_data, &source.read(), var_index, |v| v.enabled = evt.checked()),
                                }
                            }
                            div { class: "px-1.5 py-1.5 {row_dim}",
                                input {
                                    autocorrect: "off",
                                    autocapitalize: "off",
                                    spellcheck: false,
                                    class: "w-full bg-transparent px-1.5 py-1.5 rounded font-mono text-[13px] font-semibold outline-none focus:bg-canvas focus:ring-1 focus:ring-accent/40 {key_class}",
                                    value: "{var.key}",
                                    placeholder: "name",
                                    oninput: move |evt| update_var(app_data, &source.read(), var_index, |v| v.key = evt.value().trim().to_string()),
                                }
                            }
                            div { class: "relative px-1.5 py-1.5 {row_dim}",
                                input {
                                    autocorrect: "off",
                                    autocapitalize: "off",
                                    spellcheck: false,
                                    r#type: input_type,
                                    class: VALUE_INPUT,
                                    value: "{var.initial_value}",
                                    placeholder: "Initial value",
                                    oninput: move |evt| update_var(app_data, &source.read(), var_index, |v| v.initial_value = evt.value()),
                                }
                                if var.secret || all_hidden {
                                    RevealButton { revealed, var_index, is_revealed }
                                }
                            }
                            div { class: "relative px-1.5 py-1.5 {row_dim}",
                                input {
                                    autocorrect: "off",
                                    autocapitalize: "off",
                                    spellcheck: false,
                                    "data-current": "true",
                                    r#type: input_type,
                                    class: VALUE_INPUT,
                                    value: "{var.current_value}",
                                    placeholder: "{current_placeholder}",
                                    title: "Leave empty to use the initial value",
                                    oninput: move |evt| update_var(app_data, &source.read(), var_index, |v| v.current_value = evt.value()),
                                }
                                if var.secret || all_hidden {
                                    RevealButton { revealed, var_index, is_revealed }
                                }
                            }
                            div { class: "px-1.5 py-1.5 {row_dim}",
                                input {
                                    class: "w-full bg-transparent px-1.5 py-1.5 rounded text-[13px] italic text-slate-400 placeholder:text-slate-600 outline-none focus:bg-canvas focus:not-italic focus:ring-1 focus:ring-accent/40",
                                    value: "{var.description}",
                                    placeholder: "Add description",
                                    oninput: move |evt| update_var(app_data, &source.read(), var_index, |v| v.description = evt.value()),
                                }
                            }
                            div { class: "flex items-center justify-center gap-0.5",
                                button {
                                    class: "p-1.5 rounded transition {secret_class}",
                                    title: if var.secret { "Secret: values are masked. Click to make it a plain variable" } else { "Mark as secret" },
                                    onclick: move |_| update_var(app_data, &source.read(), var_index, |v| v.secret = !v.secret),
                                    Lock { size: 15 }
                                }
                                button {
                                    class: "p-1.5 rounded text-slate-500 hover:text-rose-400 hover:bg-rose-500/10 opacity-0 group-hover:opacity-100 transition",
                                    title: "Delete variable",
                                    onclick: move |_| {
                                        let mut data = app_data;
                                        if let Some(vars) = variables_of_mut(&mut data.write(), &source.read()) {
                                            if var_index < vars.len() {
                                                vars.remove(var_index);
                                            }
                                        }
                                        revealed.write().clear();
                                    },
                                    Trash2 { size: 15 }
                                }
                            }
                        }
                    }
                }
            }
            div { class: "flex items-center gap-2 px-5",
                Plus { size: 14, class: "text-slate-500 shrink-0" }
                input {
                    autocorrect: "off",
                    autocapitalize: "off",
                    spellcheck: false,
                    class: "flex-1 bg-transparent py-3 text-sm font-mono text-slate-200 placeholder:text-slate-500 placeholder:font-sans placeholder:italic outline-none",
                    placeholder: "Add variable… (type a name and press Enter)",
                    value: "{new_var_name}",
                    oninput: move |evt| new_var_name.set(evt.value()),
                    onkeydown: move |evt| {
                        if evt.key() != Key::Enter {
                            return;
                        }
                        let new_key = new_var_name.read().trim().to_string();
                        if new_key.is_empty() {
                            return;
                        }
                        let mut data = app_data;
                        if let Some(vars) = variables_of_mut(&mut data.write(), &source.read()) {
                            if !vars.iter().any(|v| v.key == new_key) {
                                vars.push(EnvVariable::new(new_key, ""));
                            }
                        }
                        new_var_name.set(String::new());
                    },
                }
            }
        }
    }
}

/// Eye toggle overlaid on the right edge of a masked value input.
#[component]
fn RevealButton(revealed: Signal<HashSet<usize>>, var_index: usize, is_revealed: bool) -> Element {
    rsx! {
        button {
            class: "absolute right-3 top-1/2 -translate-y-1/2 p-1 rounded text-slate-500 hover:text-slate-100 hover:bg-hover transition-colors",
            title: if is_revealed { "Hide value" } else { "Show value" },
            onclick: move |_| {
                let mut set = revealed.write();
                if !set.remove(&var_index) {
                    set.insert(var_index);
                }
            },
            if is_revealed { EyeOff { size: 14 } } else { Eye { size: 14 } }
        }
    }
}
