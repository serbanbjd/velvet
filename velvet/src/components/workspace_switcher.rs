use crate::engine::models::{create_workspace, switch_workspace, AppData, Workspace};
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;

/// The brand row at the top of the sidebar, which opens the workspace
/// menu: switch to another workspace or create one.
#[component]
pub fn WorkspaceSwitcher() -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let mut workspace = use_context::<Signal<Workspace>>();
    let active_workspace_name = app_data.read().active_workspace_name.clone();
    let other_workspaces_list = app_data.read().other_workspaces.clone();
    let mut ws_dropdown_open = use_signal(|| false);
    let mut is_creating_workspace = use_signal(|| false);
    let mut new_workspace_name = use_signal(String::new);

    rsx! {
                div { class: "h-14 px-3 flex items-center border-b border-edge relative shrink-0",
                    button {
                        class: "flex-1 flex items-center gap-3 min-w-0 rounded-lg px-2 py-1.5 hover:bg-raised transition-colors text-left",
                        onclick: move |_| {
                            ws_dropdown_open.toggle();
                            is_creating_workspace.set(false);
                            new_workspace_name.set(String::new());
                        },
                        div { class: "size-8 rounded-lg bg-accent/20 text-accent flex items-center justify-center shrink-0",
                            VelvetLogo { size: 20 }
                        }
                        div { class: "flex-1 min-w-0",
                            h1 { class: "text-sm font-bold tracking-tight text-slate-100 leading-tight", "Velvet" }
                            p { class: "text-xs text-slate-400 truncate leading-tight", "Workspace: {active_workspace_name}" }
                        }
                        ChevronDown { size: 14, class: "text-slate-500 shrink-0" }
                    }
                    if *ws_dropdown_open.read() {
                        div {
                            class: "fixed inset-0 z-[150]",
                            onclick: move |_| {
                                ws_dropdown_open.set(false);
                                is_creating_workspace.set(false);
                                new_workspace_name.set(String::new());
                            },
                        }
                        div {
                            class: "absolute left-3 right-3 top-full mt-1 z-[200] {theme::MENU}",
                            onclick: move |e| e.stop_propagation(),
                            div { class: "px-3 pt-1.5 pb-1 {theme::SECTION_LABEL}", "Workspaces" }
                            div {
                                class: "px-3 py-2 flex items-center gap-2.5 text-sm text-slate-100 bg-accent/10",
                                Check { size: 14, class: "text-accent" }
                                span { class: "flex-1 truncate font-medium", "{active_workspace_name}" }
                            }
                            for entry in other_workspaces_list.iter() {
                                {
                                    let entry_id = entry.id.clone();
                                    let entry_name = entry.name.clone();
                                    rsx! {
                                        button {
                                            key: "{entry_id}",
                                            class: theme::MENU_ITEM,
                                            onclick: move |_| {
                                                {
                                                    let mut ad = app_data.write();
                                                    let mut ws = workspace.write();
                                                    switch_workspace(&mut ad, &mut ws, &entry_id);
                                                }
                                                ws_dropdown_open.set(false);
                                            },
                                            span { class: "w-[14px] shrink-0" }
                                            span { class: "flex-1 truncate", "{entry_name}" }
                                        }
                                    }
                                }
                            }
                            div { class: "border-t border-edge my-1" }
                            if *is_creating_workspace.read() {
                                div { class: "px-2 py-1.5",
                                    input {
                                        autocorrect: "off",
                                        autocapitalize: "off",
                                        spellcheck: false,
                                        class: "w-full {theme::INPUT} py-1.5",
                                        placeholder: "Workspace name…",
                                        autofocus: true,
                                        value: "{new_workspace_name}",
                                        oninput: move |e| new_workspace_name.set(e.value()),
                                        onkeydown: move |e| {
                                            if e.key() == Key::Enter {
                                                let name = new_workspace_name.read().trim().to_string();
                                                if !name.is_empty() {
                                                    {
                                                        let mut ad = app_data.write();
                                                        let mut ws = workspace.write();
                                                        create_workspace(&mut ad, &mut ws, name);
                                                    }
                                                    ws_dropdown_open.set(false);
                                                    is_creating_workspace.set(false);
                                                    new_workspace_name.set(String::new());
                                                }
                                            } else if e.key() == Key::Escape {
                                                is_creating_workspace.set(false);
                                                new_workspace_name.set(String::new());
                                            }
                                        }
                                    }
                                }
                            } else {
                                button {
                                    class: format!("{} text-slate-400", theme::MENU_ITEM),
                                    onclick: move |_| is_creating_workspace.set(true),
                                    Plus { size: 14 }
                                    span { "New Workspace" }
                                }
                            }
                        }
                    }
                }
    }
}
