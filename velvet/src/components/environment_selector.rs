use crate::engine::models::{AppData, AppView, Workspace};
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;

#[component]
pub fn EnvironmentSelector() -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let mut workspace = use_context::<Signal<Workspace>>();
    let mut is_dropdown_open = use_signal(|| false);

    let active_env = app_data
        .read()
        .environments
        .iter()
        .find(|e| e.is_active)
        .cloned();
    let has_active = active_env.is_some();
    let env_name = active_env
        .map(|e| e.name)
        .unwrap_or_else(|| "No Environment".to_string());
    let active_dot_color = if has_active {
        theme::env_dot_class(&env_name)
    } else {
        "bg-slate-600"
    };
    let trigger_ring = if *is_dropdown_open.read() {
        "border-accent ring-2 ring-accent/20"
    } else {
        "border-edge hover:border-slate-500"
    };

    rsx! {
        div { class: "relative",
            button {
                class: "flex items-center gap-2 bg-raised pl-3 pr-2 h-9 rounded-lg border transition-colors {trigger_ring}",
                onclick: move |_| is_dropdown_open.toggle(),
                span { class: "size-2 rounded-full {active_dot_color}" }
                span { class: if has_active { "text-sm font-medium text-slate-100" } else { "text-sm text-slate-400" }, "{env_name}" }
                ChevronDown { size: 16, class: "text-slate-400" }
            }
            if *is_dropdown_open.read() {
                div {
                    class: "fixed inset-0 z-40",
                    onclick: move |_| is_dropdown_open.set(false),
                }
                div { class: "absolute right-0 mt-2 w-64 z-50 overflow-hidden {theme::MENU}",
                    button {
                        class: theme::MENU_ITEM,
                        onclick: move |_| {
                            for e in app_data.write().environments.iter_mut() {
                                e.is_active = false;
                            }
                            is_dropdown_open.set(false);
                        },
                        span { class: "size-2 rounded-full bg-slate-600" }
                        span { class: "flex-1 text-slate-400", "No Environment" }
                        if !has_active {
                            Check { size: 16, class: "text-accent" }
                        }
                    }
                    for (i, env) in app_data.read().environments.iter().cloned().enumerate() {
                        {
                            let is_active = env.is_active;
                            let dot_color = theme::env_dot_class(&env.name);
                            rsx! {
                                button {
                                    key: "{i}",
                                    class: format!("{} {}", theme::MENU_ITEM, if is_active { "bg-accent/10" } else { "" }),
                                    onclick: move |_| {
                                        for (j, e) in app_data.write().environments.iter_mut().enumerate() {
                                            e.is_active = j == i;
                                        }
                                        is_dropdown_open.set(false);
                                    },
                                    span { class: "size-2 rounded-full {dot_color}" }
                                    span { class: if is_active { "flex-1 truncate font-medium text-slate-100" } else { "flex-1 truncate" }, "{env.name}" }
                                    if is_active {
                                        Check { size: 16, class: "text-accent" }
                                    }
                                }
                            }
                        }
                    }
                    div { class: "border-t border-edge mt-1 pt-1",
                        button {
                            class: format!("{} text-slate-400", theme::MENU_ITEM),
                            onclick: move |_| {
                                let active_index = app_data.read().environments.iter().position(|e| e.is_active);
                                let mut ws = workspace.write();
                                ws.selected_env_index = active_index.or(if app_data.read().environments.is_empty() { None } else { Some(0) });
                                ws.active_view = AppView::Environments;
                                is_dropdown_open.set(false);
                            },
                            SettingsIcon { size: 16 }
                            "Manage Environments…"
                        }
                    }
                }
            }
        }
    }
}
