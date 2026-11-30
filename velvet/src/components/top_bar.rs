use crate::components::environment_selector::EnvironmentSelector;
use crate::components::settings_menu::SettingsMenu;
use crate::engine::collections::{find_request, rename_item_and_tabs, request_location};
use crate::engine::models::{AppData, AppView, Workspace};
use crate::icons::*;
use dioxus::prelude::*;

/// Window-wide header: breadcrumbs for what is open on the left (the request
/// name is editable in place), environment selector and settings on the right.
#[component]
pub fn TopBar() -> Element {
    let mut workspace = use_context::<Signal<Workspace>>();
    let mut app_data = use_context::<Signal<AppData>>();
    let mut is_editing_name = use_signal(|| false);

    let ws = workspace.read();
    let active_view = ws.active_view.clone();
    let active_tab = ws.tabs.iter().find(|t| t.id == ws.active_tab_id).cloned();
    let selected_env_name = ws
        .selected_env_index
        .and_then(|i| app_data.read().environments.get(i).map(|e| e.name.clone()));
    // The selected collection and the folders down to the selected folder.
    let selected_folder_trail: Vec<String> = ws
        .selected_folder
        .as_ref()
        .and_then(|path| {
            crate::engine::collections::folder_name_path(&app_data.read().collections, path)
        })
        .map(|names| names.split('/').map(str::to_string).collect())
        .unwrap_or_default();
    drop(ws);

    // Breadcrumb segments before the final (current) item.
    let (trail, current): (Vec<String>, Option<String>) = match active_view {
        AppView::Environments => (vec!["Environments".to_string()], selected_env_name),
        AppView::Globals => (
            vec!["Environments".to_string()],
            Some("Globals".to_string()),
        ),
        AppView::CollectionVariables => {
            let mut trail = vec!["Collections".to_string()];
            trail.extend(selected_folder_trail.clone());
            (trail, Some("Variables".to_string()))
        }
        AppView::CollectionAuth => {
            let mut trail = vec!["Collections".to_string()];
            trail.extend(selected_folder_trail.clone());
            (trail, Some("Auth & headers".to_string()))
        }
        AppView::CollectionScripts => {
            let mut trail = vec!["Collections".to_string()];
            trail.extend(selected_folder_trail.clone());
            (trail, Some("Scripts".to_string()))
        }
        AppView::CollectionDocs => {
            let mut trail = vec!["Collections".to_string()];
            trail.extend(selected_folder_trail.clone());
            (trail, Some("Docs".to_string()))
        }
        AppView::Runner(ref folder) => {
            let mut trail = vec!["Collections".to_string()];
            if let Some(path) =
                crate::engine::collections::folder_name_path(&app_data.read().collections, folder)
            {
                trail.extend(path.split('/').map(str::to_string));
            }
            (trail, Some("Runner".to_string()))
        }
        AppView::Collections => match &active_tab {
            Some(tab) => {
                let mut trail = vec!["Collections".to_string()];
                match tab
                    .saved_id
                    .as_deref()
                    .and_then(|id| request_location(&app_data.read().collections, id))
                {
                    Some((folders, _)) => trail.extend(folders),
                    None => trail = vec!["Drafts".to_string()],
                }
                (trail, Some(tab.request.name.clone()))
            }
            None => (vec!["Collections".to_string()], None),
        },
    };
    let can_rename = active_view == AppView::Collections && active_tab.is_some();

    rsx! {
        header { class: "h-14 shrink-0 flex items-center justify-between gap-4 px-5 border-b border-edge bg-canvas",
            nav { class: "flex items-center gap-1.5 min-w-0 text-sm",
                for (i, segment) in trail.iter().enumerate() {
                    span { key: "crumb-{i}", class: "flex items-center gap-1.5 shrink-0",
                        span { class: "text-slate-400 truncate max-w-[180px]", "{segment}" }
                        ChevronRight { size: 14, class: "text-slate-600" }
                    }
                }
                if let Some(name) = current {
                    if can_rename && *is_editing_name.read() {
                        input {
                            autocorrect: "off",
                            autocapitalize: "off",
                            spellcheck: false,
                            class: "bg-raised text-slate-100 font-medium text-sm rounded px-2 py-1 border border-accent outline-none ring-2 ring-accent/20 min-w-[200px]",
                            value: "{name}",
                            autofocus: true,
                            oninput: move |evt| {
                                let new_name = evt.value();
                                let mut ws = workspace.write();
                                let active_id = ws.active_tab_id;
                                let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) else {
                                    return;
                                };
                                t.request.name = new_name.clone();
                                // Keep a saved request's collection entry (and its
                                // other tabs) in sync. A name a sibling already has
                                // is left for the next keystroke.
                                if let Some(id) = t.saved_id.clone() {
                                    let mut data = app_data.write();
                                    if let Some(path) = find_request(&data.collections, &id) {
                                        rename_item_and_tabs(&mut data.collections, &mut ws.tabs, &path, &new_name);
                                    }
                                }
                            },
                            onkeydown: move |evt| {
                                if evt.key() == Key::Enter || evt.key() == Key::Escape {
                                    is_editing_name.set(false);
                                }
                            },
                            onblur: move |_| is_editing_name.set(false),
                        }
                    } else if can_rename {
                        button {
                            class: "group flex items-center gap-2 min-w-0 rounded px-1.5 py-1 -mx-1.5 text-slate-100 font-medium hover:bg-raised transition-colors",
                            title: "Rename request",
                            onclick: move |_| is_editing_name.set(true),
                            span { class: "truncate", "{name}" }
                            Pencil { size: 12, class: "text-slate-500 opacity-0 group-hover:opacity-100 transition-opacity shrink-0" }
                        }
                    } else {
                        span { class: "text-slate-100 font-medium truncate", "{name}" }
                    }
                }
            }
            div { class: "flex items-center gap-2 shrink-0",
                EnvironmentSelector {}
                div { class: "w-px h-6 bg-edge mx-1" }
                SettingsMenu {}
            }
        }
    }
}
