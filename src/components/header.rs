use dioxus::prelude::*;
use crate::engine::models::{AppData, Environment};

#[component]
pub fn Header() -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let mut is_dropdown_open = use_signal(|| false);

    let active_env = app_data.read().environments.iter().find(|e| e.is_active).cloned();
    let env_name = active_env.map(|e| e.name).unwrap_or_else(|| "No Environment".to_string());

    let get_color_class = |name: &str| {
        let colors = ["bg-green-500", "bg-yellow-500", "bg-blue-500", "bg-slate-500", "bg-purple-500", "bg-pink-500"];
        let hash = name.chars().fold(0, |acc, c| acc + c as usize);
        colors[hash % colors.len()]
    };

    let active_dot_color = get_color_class(&env_name);

    rsx! {
        header { class: "w-full border-b border-slate-700 bg-slate-800 px-6 h-16 flex items-center justify-between",
            div { class: "flex items-center gap-3",
                div { class: "flex items-center justify-center size-8 bg-blue-600 rounded-lg text-white font-bold",
                    "V"
                }
                h1 { class: "text-lg font-bold tracking-tight text-white", "Velvet" }
            }
            div { class: "flex items-center gap-4 flex-1 justify-end relative z-20",
                div { class: "relative",
                    div {
                        class: "flex items-center gap-2 bg-slate-900 px-3 py-1.5 rounded-lg border border-blue-600 ring-2 ring-blue-600/20 cursor-pointer",
                        onclick: move |_| {
                            let current = is_dropdown_open.read().clone();
                            is_dropdown_open.set(!current);
                        },
                        div { class: "w-2 h-2 rounded-full {active_dot_color}" }
                        span { class: "text-xs font-medium text-slate-200", "{env_name}" }
                        div {
                            class: "text-slate-400 w-4 h-4 ml-1 flex items-center justify-center",
                            dangerous_inner_html: r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m6 9 6 6 6-6"/></svg>"#
                        }
                    }
                    if *is_dropdown_open.read() {
                        div { class: "absolute right-0 mt-2 w-64 bg-slate-900 border border-slate-700 rounded-lg shadow-2xl overflow-hidden z-30",
                            div { class: "py-1",
                                for env in app_data.read().environments.iter().cloned() {
                                    {
                                        let is_active = env.is_active;
                                        let env_name_clone = env.name.clone();
                                        let dot_color = get_color_class(&env.name);
                                        rsx! {
                                            div {
                                                class: format!("flex items-center justify-between px-3 py-2 cursor-pointer transition-colors {}", if is_active { "bg-blue-600/10 hover:bg-blue-600/20" } else { "hover:bg-slate-800" }),
                                                onclick: move |_| {
                                                    let mut data = app_data.write();
                                                    for e in data.environments.iter_mut() {
                                                        e.is_active = e.name == env_name_clone;
                                                    }
                                                    is_dropdown_open.set(false);
                                                },
                                                div { class: "flex items-center gap-3",
                                                    div { class: "w-2 h-2 rounded-full {dot_color}" }
                                                    span { class: format!("text-sm {}", if is_active { "font-medium text-slate-100" } else { "text-slate-300" }), "{env.name}" }
                                                }
                                                if is_active {
                                                    div {
                                                        class: "text-blue-500 w-4 h-4 flex items-center justify-center",
                                                        dangerous_inner_html: r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 6 9 17l-5-5"/></svg>"#
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            div {
                                class: "border-t border-slate-700 p-2",
                                button {
                                    class: "w-full flex items-center gap-2 px-2 py-1.5 text-xs font-medium text-slate-400 hover:text-white hover:bg-slate-800 rounded transition-colors text-left",
                                    onclick: move |_| {
                                        let mut data = app_data.write();
                                        let new_env_name = format!("New Env {}", data.environments.len() + 1);
                                        for e in data.environments.iter_mut() {
                                            e.is_active = false;
                                        }
                                        data.environments.push(Environment {
                                            name: new_env_name,
                                            variables: std::collections::HashMap::new(),
                                            is_active: true,
                                        });
                                        is_dropdown_open.set(false);
                                    },
                                    div {
                                        class: "w-4 h-4 flex items-center justify-center",
                                        dangerous_inner_html: r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/></svg>"#
                                    }
                                    "Manage Environments..."
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
