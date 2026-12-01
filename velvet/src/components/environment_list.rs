use crate::components::environment_modal::EnvironmentModal;
use crate::components::sidebar::nav_row;
use crate::engine::models::{AppData, AppView, Environment, Workspace};
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;

/// The Environments row of the sidebar: expands to the list of
/// environments, and its + button creates one.
#[component]
pub fn EnvironmentList() -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let mut workspace = use_context::<Signal<Workspace>>();
    let mut is_creating_env = use_signal(|| false);
    let mut is_environments_expanded = use_signal(|| false);
    let active_view = workspace.read().active_view.clone();

    let environment_modal = if *is_creating_env.read() {
        rsx! {
            EnvironmentModal {
                on_close: move |_| is_creating_env.set(false),
                on_create: move |name: String| {
                    let mut data = app_data.write();
                    data.environments.push(Environment::new(name));
                    let new_index = data.environments.len() - 1;
                    drop(data);
                    workspace.write().selected_env_index = Some(new_index);
                    is_creating_env.set(false);
                }
            }
        }
    } else {
        rsx! {}
    };

    rsx! {
        {environment_modal}
                    // Environments
                    div {
                        class: "flex items-center gap-2.5 px-3 h-9 cursor-pointer rounded-lg mt-2 transition-colors {nav_row(active_view == AppView::Environments || active_view == AppView::Globals)}",
                        onclick: move |_| {
                            is_environments_expanded.toggle();
                        },
                        Layers { size: 18 }
                        span { class: "flex-1 text-sm font-medium", "Environments" }
                        button {
                            class: "p-1 rounded hover:bg-white/10 transition-colors flex items-center justify-center",
                            onclick: move |e| {
                                e.stop_propagation();
                                is_creating_env.set(true);
                            },
                            title: "New environment",
                            Plus { size: 16 }
                        }
                    }

                    if *is_environments_expanded.read() || active_view == AppView::Environments || active_view == AppView::Globals {
                        div { class: "flex flex-col gap-0.5 py-1",
                            {
                                let is_selected = active_view == AppView::Globals;
                                let row_class = if is_selected { "bg-accent/10 text-slate-100 shadow-[inset_2px_0_0_var(--color-accent)]" } else { "text-slate-400 hover:text-slate-100 hover:bg-raised" };
                                let count = app_data.read().globals.len();
                                rsx! {
                                    div {
                                        class: "flex items-center gap-2.5 pl-7 pr-2 h-7 rounded-md cursor-pointer transition-colors {row_class}",
                                        title: "Variables every request in this workspace can use",
                                        onclick: move |_| workspace.write().active_view = AppView::Globals,
                                        Globe { size: 12 }
                                        span { class: "text-[13px] flex-1 truncate", "Globals" }
                                        if count > 0 {
                                            span { class: "text-[11px] font-mono text-slate-500", "{count}" }
                                        }
                                    }
                                }
                            }
                            if app_data.read().environments.is_empty() {
                                span { class: "pl-7 pr-2 py-1 text-xs text-slate-500", "No environments yet" }
                            }
                            for (i, env) in app_data.read().environments.iter().enumerate() {
                                {
                                    let is_selected = active_view == AppView::Environments && workspace.read().selected_env_index == Some(i);
                                    let row_class = if is_selected { "bg-accent/10 text-slate-100 shadow-[inset_2px_0_0_var(--color-accent)]" } else { "text-slate-400 hover:text-slate-100 hover:bg-raised" };
                                    let dot_color = theme::env_dot_class(&env.name);

                                    rsx! {
                                        div {
                                            key: "{i}",
                                            class: "flex items-center gap-2.5 pl-7 pr-2 h-7 rounded-md cursor-pointer transition-colors {row_class}",
                                            onclick: move |_| {
                                                let mut ws = workspace.write();
                                                ws.selected_env_index = Some(i);
                                                ws.active_view = AppView::Environments;
                                            },
                                            span { class: "size-1.5 rounded-full {dot_color}" }
                                            span { class: "text-[13px] flex-1 truncate", "{env.name}" }
                                            if env.is_active {
                                                CircleCheck { size: 14, class: "text-accent" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
    }
}
