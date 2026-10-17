use dioxus::prelude::*;
use crate::engine::models::{AppData, Workspace};
use crate::icons::*;
use crate::theme;

#[component]
pub fn EnvironmentManager() -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let mut workspace = use_context::<Signal<Workspace>>();

    let selected_index = workspace.read().selected_env_index;
    let selected_env = selected_index.and_then(|idx| app_data.read().environments.get(idx).cloned());

    let Some(env) = selected_env else {
        return rsx! {
            div { class: "flex-1 flex flex-col items-center justify-center gap-3 text-slate-500",
                div { class: "size-12 rounded-full bg-raised flex items-center justify-center",
                    Layers { size: 22, class: "text-slate-400" }
                }
                p { "Select an environment from the sidebar, or create one with +" }
            }
        };
    };
    let idx = selected_index.unwrap_or_default();
    let env_name = env.name.clone();
    let is_active = env.is_active;
    let total_vars = env.variables.len();
    let dot_color = theme::env_dot_class(&env.name);

    // HashMap order changes as keys are added; sort so rows don't jump around.
    let mut variables: Vec<(String, String)> = env.variables.into_iter().collect();
    variables.sort_by(|a, b| a.0.cmp(&b.0));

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
                            },
                            Trash2 { size: 16 }
                            "Delete"
                        }
                    }
                }

                div { class: "rounded-xl border border-edge bg-panel overflow-hidden",
                    div { class: "grid grid-cols-[minmax(0,2fr)_minmax(0,3fr)_48px] border-b border-edge bg-raised/60 text-xs font-medium text-slate-400",
                        div { class: "px-5 py-3", "Variable" }
                        div { class: "px-5 py-3", "Value" }
                        div {}
                    }
                    for (key, value) in variables {
                        {
                            let key_for_edit = key.clone();
                            let key_for_remove = key.clone();
                            rsx! {
                                div {
                                    key: "{key}",
                                    class: "grid grid-cols-[minmax(0,2fr)_minmax(0,3fr)_48px] items-center border-b border-edge-soft group hover:bg-raised/40 transition-colors",
                                    div { class: "px-5 py-2.5 font-mono font-semibold text-accent-ink truncate select-text", "{key}" }
                                    div { class: "px-3 py-1.5",
                                        input {
                                            autocorrect: "off",
                                            autocapitalize: "off",
                                            spellcheck: false,
                                            class: "w-full {theme::INPUT_MONO} py-1.5 text-[13px]",
                                            value: "{value}",
                                            oninput: move |evt| {
                                                if let Some(env) = app_data.write().environments.get_mut(idx) {
                                                    env.variables.insert(key_for_edit.clone(), evt.value());
                                                }
                                            }
                                        }
                                    }
                                    button {
                                        class: "mx-auto p-1.5 rounded text-slate-500 hover:text-rose-400 hover:bg-rose-500/10 opacity-0 group-hover:opacity-100 transition",
                                        title: "Delete variable",
                                        onclick: move |_| {
                                            if let Some(env) = app_data.write().environments.get_mut(idx) {
                                                env.variables.remove(&key_for_remove);
                                            }
                                        },
                                        Trash2 { size: 16 }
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
                            onchange: move |evt| {
                                let new_key = evt.value().trim().to_string();
                                if !new_key.is_empty() {
                                    if let Some(env) = app_data.write().environments.get_mut(idx) {
                                        env.variables.entry(new_key).or_default();
                                    }
                                }
                            }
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
                        " syntax."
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
                    span { class: "font-mono text-slate-300", "{total_vars} defined" }
                }
            }
        }
    }
}
