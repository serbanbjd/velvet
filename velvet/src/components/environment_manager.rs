use dioxus::prelude::*;
use std::collections::HashSet;
use crate::engine::environment_io::{export_environment, import_environment};
use crate::engine::models::{AppData, EnvVariable, Workspace};
use crate::icons::*;
use crate::theme;

/// Columns: enabled, variable, initial value, current value, description, actions.
const GRID: &str = "grid grid-cols-[44px_minmax(0,1.1fr)_minmax(0,1.4fr)_minmax(0,1.4fr)_minmax(0,1.3fr)_76px]";

const VALUE_INPUT: &str = "w-full bg-canvas border border-edge text-slate-200 placeholder:text-slate-600 rounded-md pl-3 pr-8 py-1.5 text-[13px] font-mono outline-none transition-colors focus:border-accent focus:ring-2 focus:ring-accent/20";

/// Applies `f` to the variable at `var_index` of environment `env_index`.
fn update_var(mut app_data: Signal<AppData>, env_index: usize, var_index: usize, f: impl FnOnce(&mut EnvVariable)) {
    if let Some(var) = app_data
        .write()
        .environments
        .get_mut(env_index)
        .and_then(|env| env.variables.get_mut(var_index))
    {
        f(var);
    }
}

/// Opens a file picker and adds the chosen Postman environment as a new,
/// selected environment. Errors are reported through `status`.
fn import_from_file(mut app_data: Signal<AppData>, mut workspace: Signal<Workspace>, mut status: Signal<Option<(bool, String)>>) {
    spawn(async move {
        let Some(handle) = rfd::AsyncFileDialog::new()
            .add_filter("Environment", &["json", "yaml", "yml"])
            .pick_file()
            .await
        else {
            return;
        };
        let content = String::from_utf8_lossy(&handle.read().await).to_string();
        let fallback_name = handle.file_name().split('.').next().unwrap_or("Imported").to_string();
        match import_environment(&content, &fallback_name) {
            Ok(env) => {
                let name = env.name.clone();
                let mut data = app_data.write();
                data.environments.push(env);
                let new_index = data.environments.len() - 1;
                drop(data);
                workspace.write().selected_env_index = Some(new_index);
                status.set(Some((true, format!("Imported \"{}\"", name))));
            }
            Err(e) => status.set(Some((false, e))),
        }
    });
}

#[component]
pub fn EnvironmentManager() -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let mut workspace = use_context::<Signal<Workspace>>();
    let mut hide_values = use_signal(|| false);
    let mut revealed: Signal<HashSet<(usize, usize)>> = use_signal(HashSet::new);
    let mut status: Signal<Option<(bool, String)>> = use_signal(|| None);
    let mut new_var_name = use_signal(String::new);

    let selected_index = workspace.read().selected_env_index;
    let selected_env = selected_index.and_then(|idx| app_data.read().environments.get(idx).cloned());

    let status_line = status.read().clone().map(|(ok, message)| {
        let color = if ok { "text-emerald-400" } else { "text-rose-400" };
        rsx! {
            span { class: "flex items-center gap-1.5 {color}",
                if ok { CircleCheck { size: 14 } } else { AlertCircle { size: 14 } }
                "{message}"
                button {
                    class: "ml-1 p-0.5 rounded text-slate-500 hover:text-slate-100",
                    onclick: move |_| status.set(None),
                    X { size: 12 }
                }
            }
        }
    });

    let Some(env) = selected_env else {
        return rsx! {
            div { class: "flex-1 flex flex-col items-center justify-center gap-3 text-slate-500",
                div { class: "size-12 rounded-full bg-raised flex items-center justify-center",
                    Layers { size: 22, class: "text-slate-400" }
                }
                p { "Select an environment from the sidebar, or create one with +" }
                button {
                    class: "{theme::BUTTON_SECONDARY} mt-1",
                    onclick: move |_| import_from_file(app_data, workspace, status),
                    Upload { size: 16 }
                    "Import environment"
                }
                {status_line}
            }
        };
    };
    let idx = selected_index.unwrap_or_default();
    let env_name = env.name.clone();
    let is_active = env.is_active;
    let total_vars = env.variables.len();
    let enabled_vars = env.variables.iter().filter(|v| v.enabled).count();
    let dot_color = theme::env_dot_class(&env.name);
    let all_hidden = *hide_values.read();
    let env_for_export = env.clone();

    rsx! {
        div { class: "flex-1 flex flex-col min-h-0 bg-canvas",
            div { class: "flex-1 overflow-y-auto px-8 py-7",
                div { class: "flex items-start justify-between gap-6 mb-6",
                    div { class: "flex-1 min-w-0",
                        div { class: "group flex items-center gap-3",
                            span { class: "size-2.5 rounded-full shrink-0 {dot_color}" }
                            input {
                                autocorrect: "off",
                                autocapitalize: "off",
                                spellcheck: false,
                                class: "flex-1 min-w-0 max-w-md text-xl font-bold bg-transparent text-slate-100 outline-none border-b-2 border-transparent hover:border-edge focus:border-accent transition-colors pb-0.5",
                                value: "{env_name}",
                                placeholder: "Environment name",
                                oninput: move |evt| {
                                    if let Some(env) = app_data.write().environments.get_mut(idx) {
                                        env.name = evt.value();
                                    }
                                }
                            }
                            Pencil { size: 14, class: "text-slate-600 group-hover:text-slate-400 shrink-0 transition-colors" }
                        }
                        p { class: "mt-1.5 ml-5.5 text-sm text-slate-400", "Manage environment-specific variables and their values." }
                    }
                    div { class: "flex items-center gap-2 shrink-0",
                        button {
                            class: if is_active { theme::BUTTON_PRIMARY } else { theme::BUTTON_SECONDARY },
                            onclick: move |_| {
                                for (i, e) in app_data.write().environments.iter_mut().enumerate() {
                                    e.is_active = i == idx && !is_active;
                                }
                            },
                            title: if is_active { "Click to deactivate" } else { "Use this environment for requests" },
                            if is_active { CircleCheck { size: 16 } } else { Circle { size: 16 } }
                            if is_active { "Active" } else { "Set Active" }
                        }
                        button {
                            class: theme::BUTTON_SECONDARY,
                            title: "Make a copy of this environment",
                            onclick: move |_| {
                                let mut data = app_data.write();
                                let Some(source) = data.environments.get(idx).cloned() else { return };
                                let mut copy = source;
                                copy.name = format!("{} copy", copy.name);
                                copy.is_active = false;
                                data.environments.insert(idx + 1, copy);
                                drop(data);
                                workspace.write().selected_env_index = Some(idx + 1);
                                revealed.write().clear();
                            },
                            CopyIcon { size: 16 }
                            "Duplicate"
                        }
                        button {
                            class: "inline-flex items-center gap-2 px-3 py-2 rounded-md text-sm font-semibold text-rose-400 border border-edge hover:bg-rose-500/10 hover:border-rose-500/40 transition-colors",
                            onclick: move |_| {
                                let mut d = app_data.write();
                                d.environments.remove(idx);
                                let new_sel = if d.environments.is_empty() {
                                    None
                                } else {
                                    Some(idx.saturating_sub(1))
                                };
                                drop(d);
                                workspace.write().selected_env_index = new_sel;
                                revealed.write().clear();
                            },
                            Trash2 { size: 16 }
                            "Delete"
                        }
                    }
                }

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
                    for (var_index, var) in env.variables.iter().cloned().enumerate() {
                        {
                            let row_key = (idx, var_index);
                            let is_revealed = revealed.read().contains(&row_key);
                            let masked = (var.secret || all_hidden) && !is_revealed;
                            let input_type = if masked { "password" } else { "text" };
                            let current_placeholder = if masked { "••••••••".to_string() } else { var.initial_value.clone() };
                            let row_dim = if var.enabled { "" } else { "opacity-50" };
                            let key_class = if var.enabled { "text-accent-ink" } else { "text-slate-500 line-through" };
                            let secret_class = if var.secret { "text-amber-400 hover:text-amber-300 hover:bg-amber-500/10" } else { "text-slate-500 hover:text-slate-100 hover:bg-hover opacity-0 group-hover:opacity-100" };
                            rsx! {
                                div {
                                    key: "{var_index}",
                                    class: "{GRID} items-center border-b border-edge-soft group hover:bg-raised/40 transition-colors",
                                    div { class: "flex justify-center",
                                        input {
                                            r#type: "checkbox",
                                            class: "size-4 cursor-pointer",
                                            title: if var.enabled { "Disable variable" } else { "Enable variable" },
                                            checked: var.enabled,
                                            onchange: move |evt| update_var(app_data, idx, var_index, |v| v.enabled = evt.checked()),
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
                                            oninput: move |evt| update_var(app_data, idx, var_index, |v| v.key = evt.value().trim().to_string()),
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
                                            oninput: move |evt| update_var(app_data, idx, var_index, |v| v.initial_value = evt.value()),
                                        }
                                        if var.secret || all_hidden {
                                            RevealButton { revealed, row_key, is_revealed }
                                        }
                                    }
                                    div { class: "relative px-1.5 py-1.5 {row_dim}",
                                        input {
                                            autocorrect: "off",
                                            autocapitalize: "off",
                                            spellcheck: false,
                                            r#type: input_type,
                                            class: VALUE_INPUT,
                                            value: "{var.current_value}",
                                            placeholder: "{current_placeholder}",
                                            title: "Leave empty to use the initial value",
                                            oninput: move |evt| update_var(app_data, idx, var_index, |v| v.current_value = evt.value()),
                                        }
                                        if var.secret || all_hidden {
                                            RevealButton { revealed, row_key, is_revealed }
                                        }
                                    }
                                    div { class: "px-1.5 py-1.5 {row_dim}",
                                        input {
                                            class: "w-full bg-transparent px-1.5 py-1.5 rounded text-[13px] italic text-slate-400 placeholder:text-slate-600 outline-none focus:bg-canvas focus:not-italic focus:ring-1 focus:ring-accent/40",
                                            value: "{var.description}",
                                            placeholder: "Add description",
                                            oninput: move |evt| update_var(app_data, idx, var_index, |v| v.description = evt.value()),
                                        }
                                    }
                                    div { class: "flex items-center justify-center gap-0.5",
                                        button {
                                            class: "p-1.5 rounded transition {secret_class}",
                                            title: if var.secret { "Secret: values are masked. Click to make it a plain variable" } else { "Mark as secret" },
                                            onclick: move |_| update_var(app_data, idx, var_index, |v| v.secret = !v.secret),
                                            Lock { size: 15 }
                                        }
                                        button {
                                            class: "p-1.5 rounded text-slate-500 hover:text-rose-400 hover:bg-rose-500/10 opacity-0 group-hover:opacity-100 transition",
                                            title: "Delete variable",
                                            onclick: move |_| {
                                                if let Some(env) = app_data.write().environments.get_mut(idx) {
                                                    if var_index < env.variables.len() {
                                                        env.variables.remove(var_index);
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
                                if let Some(env) = app_data.write().environments.get_mut(idx) {
                                    if !env.variables.iter().any(|v| v.key == new_key) {
                                        env.variables.push(EnvVariable::new(new_key, ""));
                                    }
                                }
                                new_var_name.set(String::new());
                            },
                        }
                    }
                }

                div { class: "mt-10 flex flex-col items-center gap-3 text-center",
                    div { class: "size-10 rounded-full bg-raised flex items-center justify-center",
                        Info { size: 18, class: "text-slate-400" }
                    }
                    p { class: "text-sm text-slate-500 max-w-md",
                        "Selecting an environment makes its variables available across all requests in the workspace using the "
                        code { class: "font-mono text-accent-ink", "{{{{variable_name}}}}" }
                        " syntax. Values can reference other variables too."
                    }
                }
            }
            div { class: "h-11 shrink-0 flex items-center gap-6 px-8 border-t border-edge bg-panel text-xs",
                div { class: "flex items-center gap-2",
                    span { class: theme::SECTION_LABEL, "Active scope" }
                    if is_active {
                        span { class: "px-2 py-0.5 rounded bg-accent/15 text-accent-ink font-semibold border border-accent/30", "Environment ({env_name})" }
                    } else {
                        span { class: "px-2 py-0.5 rounded bg-raised text-slate-400 border border-edge", "Not active" }
                    }
                }
                div { class: "flex items-center gap-2",
                    span { class: theme::SECTION_LABEL, "Total variables" }
                    span { class: "font-mono text-slate-300",
                        if enabled_vars == total_vars { "{total_vars} defined" } else { "{total_vars} defined, {enabled_vars} enabled" }
                    }
                }
                div { class: "flex-1 flex justify-end items-center gap-4",
                    {status_line}
                    button {
                        class: "inline-flex items-center gap-1.5 text-slate-400 hover:text-slate-100 transition-colors",
                        title: "Save this environment as a Postman environment file (initial values only)",
                        onclick: move |_| {
                            let env = env_for_export.clone();
                            spawn(async move {
                                let Some(handle) = rfd::AsyncFileDialog::new()
                                    .set_file_name(format!("{}.postman_environment.json", env.name))
                                    .add_filter("JSON", &["json"])
                                    .save_file()
                                    .await
                                else {
                                    return;
                                };
                                match handle.write(export_environment(&env).as_bytes()).await {
                                    Ok(()) => status.set(Some((true, format!("Exported to {}", handle.file_name())))),
                                    Err(e) => status.set(Some((false, format!("Export failed: {}", e)))),
                                }
                            });
                        },
                        Download { size: 14 }
                        "Export"
                    }
                    button {
                        class: "inline-flex items-center gap-1.5 text-slate-400 hover:text-slate-100 transition-colors",
                        title: "Add an environment from a Postman environment file",
                        onclick: move |_| import_from_file(app_data, workspace, status),
                        Upload { size: 14 }
                        "Import"
                    }
                }
            }
        }
    }
}

/// Eye toggle overlaid on the right edge of a masked value input.
#[component]
fn RevealButton(revealed: Signal<HashSet<(usize, usize)>>, row_key: (usize, usize), is_revealed: bool) -> Element {
    rsx! {
        button {
            class: "absolute right-3 top-1/2 -translate-y-1/2 p-1 rounded text-slate-500 hover:text-slate-100 hover:bg-hover transition-colors",
            title: if is_revealed { "Hide value" } else { "Show value" },
            onclick: move |_| {
                let mut set = revealed.write();
                if !set.remove(&row_key) {
                    set.insert(row_key);
                }
            },
            if is_revealed { EyeOff { size: 14 } } else { Eye { size: 14 } }
        }
    }
}
