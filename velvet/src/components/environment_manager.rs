use dioxus::prelude::*;
use crate::engine::models::{AppData, Workspace};
use crate::icons::*;

#[component]
pub fn EnvironmentManager() -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let mut workspace = use_context::<Signal<Workspace>>();

    let selected_index = workspace.read().selected_env_index;
    let data = app_data.read().clone();

    let (env_name, total_vars, is_active) = if let Some(idx) = selected_index {
        if let Some(env) = data.environments.get(idx) {
            (env.name.clone(), env.variables.len(), env.is_active)
        } else {
            ("No Environment Selected".to_string(), 0, false)
        }
    } else {
        ("No Environment Selected".to_string(), 0, false)
    };

    rsx! {
        div { class: "flex-1 flex flex-col bg-slate-900 overflow-hidden",
            header { class: "flex items-center justify-between px-6 py-4 border-b border-slate-700 h-16 shrink-0 bg-slate-800/50",
                div { class: "flex items-center gap-2 text-sm",
                    span { class: "text-slate-400", "Environments" }
                    ChevronRight { size: 16, class: "text-slate-600".to_owned() }
                    span { class: "font-medium text-slate-100", "{env_name}" }
                }
                div { class: "flex items-center gap-3",
                    button {
                        class: format!("px-4 py-1.5 rounded-lg text-sm font-bold flex items-center gap-2 transition-all {}", if is_active { "bg-blue-600 text-white" } else { "bg-slate-700 text-slate-300 hover:bg-slate-600" }),
                        onclick: move |_| {
                            if let Some(idx) = selected_index {
                                let mut d = app_data.write();
                                for (i, e) in d.environments.iter_mut().enumerate() {
                                    e.is_active = i == idx;
                                }
                            }
                        },
                        if is_active {
                            CircleCheck { size: 16 }
                        } else {
                            Circle { size: 16 }
                        }
                        if is_active { "Active" } else { "Set Active" }
                    }
                    button {
                        class: "px-3 py-1.5 rounded-lg text-sm font-bold flex items-center gap-2 transition-all bg-slate-700 text-red-400 hover:bg-red-500/20",
                        onclick: move |_| {
                            if let Some(idx) = selected_index {
                                let mut d = app_data.write();
                                d.environments.remove(idx);
                                let new_sel = if d.environments.is_empty() {
                                    None
                                } else {
                                    Some(idx.saturating_sub(1))
                                };
                                drop(d);
                                workspace.write().selected_env_index = new_sel;
                            }
                        },
                        Trash2 { size: 16 }
                        "Delete"
                    }
                }
            }
            if selected_index.is_some() {
                div { class: "flex-1 flex flex-col overflow-hidden",
                    div { class: "flex-1 overflow-y-auto p-6",
                        div { class: "mb-6",
                            p { class: "text-xs font-semibold text-slate-500 uppercase tracking-wider mb-1", "Environment Name" }
                            div { class: "group flex items-center gap-2 mb-3",
                                input {
                                    autocorrect: "off",
                                    autocapitalize: "off",
                                    spellcheck: false,
                                    class: "text-xl font-bold bg-transparent text-white focus:outline-none border-b-2 border-transparent focus:border-blue-500 hover:border-slate-600 transition-colors w-full pb-0.5",
                                    value: "{env_name}",
                                    placeholder: "Enter environment name...",
                                    oninput: move |evt| {
                                        if let Some(idx) = selected_index {
                                            let mut d = app_data.write();
                                            if let Some(env) = d.environments.get_mut(idx) {
                                                env.name = evt.value().clone();
                                            }
                                        }
                                    }
                                }
                                Pencil { size: 14, class: "text-slate-600 group-hover:text-slate-400 shrink-0 transition-colors".to_owned() }
                            }
                            p { class: "text-sm text-slate-400", "Manage environment-specific variables and their values." }
                        }
                        div { class: "bg-slate-800/30 border border-slate-700 rounded-xl overflow-hidden",
                            table { class: "w-full text-left text-sm",
                                thead { class: "bg-slate-800/80 border-b border-slate-700",
                                    tr {
                                        th { class: "px-4 py-3 font-semibold text-slate-400", "Variable" }
                                        th { class: "px-4 py-3 font-semibold text-slate-400", "Value" }
                                        th { class: "px-4 py-3 font-semibold text-slate-400 w-20", "" }
                                    }
                                }
                                tbody { class: "divide-y divide-slate-700/50",
                                    if let Some(env) = data.environments.get(selected_index.unwrap()) {
                                        for (key, value) in env.variables.iter() {
                                            {
                                                let key_clone = key.clone();
                                                let key_clone2 = key.clone();
                                                let val_clone = value.clone();
                                                let idx = selected_index.unwrap();
                                                rsx! {
                                                    tr { class: "hover:bg-white/5 transition-colors group",
                                                        td { class: "px-4 py-3",
                                                            input {
                                                                class: "w-full bg-transparent border-none p-0 focus:ring-0 text-blue-400 font-mono font-bold",
                                                                value: "{key_clone}",
                                                                readonly: true,
                                                            }
                                                        }
                                                        td { class: "px-4 py-3",
                                                            input {
                                                                autocorrect: "off",
                                                                autocapitalize: "off",
                                                                spellcheck: false,
                                                                class: "w-full bg-slate-800/50 border border-slate-700 rounded px-3 py-1 text-slate-300 font-mono text-xs focus:border-blue-500 focus:ring-1 focus:ring-blue-500",
                                                                value: "{val_clone}",
                                                                oninput: move |evt| {
                                                                    let mut d = app_data.write();
                                                                    if let Some(env) = d.environments.get_mut(idx) {
                                                                        env.variables.insert(key_clone.clone(), evt.value().clone());
                                                                    }
                                                                }
                                                            }
                                                        }
                                                        td { class: "px-4 py-3 flex justify-end gap-2 opacity-0 group-hover:opacity-100 transition-opacity",
                                                            button {
                                                                class: "text-slate-500 hover:text-red-400",
                                                                onclick: move |_| {
                                                                    let mut d = app_data.write();
                                                                    if let Some(env) = d.environments.get_mut(idx) {
                                                                        env.variables.remove(&key_clone2);
                                                                    }
                                                                },
                                                                Trash2 { size: 18 }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    tr {
                                        td { class: "px-4 py-3",
                                            input {
                                                autocorrect: "off",
                                                autocapitalize: "off",
                                                spellcheck: false,
                                                class: "w-full bg-transparent border-none p-0 focus:ring-0 text-slate-500 italic",
                                                placeholder: "Add variable...",
                                                onchange: move |evt| {
                                                    let new_key = evt.value();
                                                    if !new_key.is_empty() {
                                                        let mut d = app_data.write();
                                                        if let Some(idx) = selected_index {
                                                            if let Some(env) = d.environments.get_mut(idx) {
                                                                env.variables.insert(new_key, String::new());
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        td { class: "px-4 py-3" }
                                        td { class: "px-4 py-3" }
                                    }
                                }
                            }
                        }
                    }
                    div { class: "h-32 border-t border-slate-700 bg-slate-800/50 flex flex-col shrink-0",
                        div { class: "flex items-center justify-between px-6 py-3 border-b border-slate-700 bg-slate-800",
                            div { class: "flex items-center gap-6",
                                div { class: "flex items-center gap-2",
                                    span { class: "text-xs font-bold text-slate-500 uppercase tracking-wider", "Active Scope:" }
                                    span { class: "px-2 py-0.5 rounded bg-blue-600/20 text-blue-500 text-xs font-bold border border-blue-600/30",
                                        "Environment ({env_name})"
                                    }
                                }
                                div { class: "flex items-center gap-2",
                                    span { class: "text-xs font-bold text-slate-500 uppercase tracking-wider", "Total Variables:" }
                                    span { class: "text-xs font-mono text-slate-300", "{total_vars} defined" }
                                }
                            }
                        }
                        div { class: "flex-1 p-4 overflow-y-auto flex items-center justify-center",
                            div { class: "text-center",
                                p { class: "text-slate-500 text-sm max-w-md", "Variables are available across all requests using the {{variable_name}} syntax." }
                            }
                        }
                    }
                }
            } else {
                div { class: "flex-1 flex items-center justify-center",
                    p { class: "text-slate-500", "Select an environment from the sidebar." }
                }
            }
        }
    }
}
