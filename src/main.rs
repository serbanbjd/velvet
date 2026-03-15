use dioxus::prelude::*;

mod icons;
mod engine;
mod components;

use crate::engine::models::*;
use crate::engine::persistence::*;
use crate::components::header::Header;
use crate::components::sidebar::Sidebar;
use crate::components::tab_list::TabList;
use crate::components::workbench::Workbench;
use crate::components::response_viewer::ResponseViewer;
use crate::components::environment_manager::EnvironmentManager;

fn main() {
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    let mut is_resizing = use_signal(|| false);
    let mut workspace = use_signal(|| Workspace {
        tabs: vec![Tab { id: 1, request: RequestState::new(HttpMethod::GET), collection_ref: None }],
        active_tab_id: 1,
        next_tab_id: 2,
        active_view: AppView::Collections,
        selected_env_index: None,
        sidebar_width: 256.0,
    });
    use_context_provider(|| workspace);

    let app_data = use_signal(|| load_app_data());
    use_context_provider(|| app_data);

    use_effect(move || {
        let data = app_data.read().clone();
        spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            save_app_data(&data);
        });
    });

    let active_view = workspace.read().active_view.clone();

    rsx! {
        Stylesheet { href: asset!("/assets/tailwind.css") }
        div { class: "h-screen w-screen flex flex-col bg-slate-900 text-slate-100 font-sans",
            div { 
                class: "flex-1 flex overflow-hidden",
                onmousemove: move |e| {
                    if *is_resizing.read() {
                        workspace.write().sidebar_width = (e.client_coordinates().x as f64).clamp(150.0, 600.0);
                    }
                },
                onmouseup: move |_| {
                    is_resizing.set(false);
                },
                Sidebar { is_resizing },
                div { class: "flex-1 flex flex-col min-w-0 bg-slate-900",
                    if active_view == AppView::Collections {
                        TabList {
                            on_new_tab: move |_| {
                                let mut ws = workspace.write();
                                let next = ws.next_tab_id;
                                ws.tabs.push(Tab { id: next, request: RequestState::new(HttpMethod::GET), collection_ref: None });
                                ws.active_tab_id = next;
                                ws.next_tab_id += 1;
                            }
                        }
                        Workbench {}
                        ResponseViewer {}
                    } else if active_view == AppView::Environments {
                        EnvironmentManager {}
                    }
                }
            }
        }
    }
}
