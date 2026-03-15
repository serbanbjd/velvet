use dioxus::prelude::*;

mod icons;
mod engine;
mod components;

use crate::engine::models::*;
use crate::engine::persistence::*;
use crate::components::sidebar::Sidebar;
use crate::components::tab_list::TabList;
use crate::components::workbench::Workbench;
use crate::components::response_viewer::ResponseViewer;
use crate::components::environment_manager::EnvironmentManager;

fn main() {
    dioxus::launch(App);
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum ResizingState {
    None,
    Sidebar,
    Response { initial_y: f64, initial_height: f64 },
}

#[component]
fn App() -> Element {
    let mut resizing_state = use_signal(|| ResizingState::None);
    let mut workspace = use_signal(|| Workspace {
        tabs: vec![Tab { id: 1, request: RequestState::new(HttpMethod::GET), collection_ref: None }],
        active_tab_id: 1,
        next_tab_id: 2,
        active_view: AppView::Collections,
        selected_env_index: None,
        sidebar_width: 256.0,
        response_height: 300.0,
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
                    match *resizing_state.read() {
                        ResizingState::Sidebar => {
                            workspace.write().sidebar_width = (e.client_coordinates().x as f64).clamp(150.0, 600.0);
                        },
                        ResizingState::Response { initial_y, initial_height } => {
                            let delta_y = e.client_coordinates().y as f64 - initial_y;
                            workspace.write().response_height = (initial_height - delta_y).clamp(100.0, 600.0);
                        },
                        ResizingState::None => {}
                    }
                },
                onmouseup: move |_| {
                    resizing_state.set(ResizingState::None);
                },
                Sidebar { 
                    on_resize: move |_| resizing_state.set(ResizingState::Sidebar)
                },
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
                        ResponseViewer {
                            on_resize: move |e: MouseEvent| {
                                let h = workspace.read().response_height;
                                resizing_state.set(ResizingState::Response { 
                                    initial_y: e.client_coordinates().y as f64,
                                    initial_height: h 
                                });
                            }
                        }
                    } else if active_view == AppView::Environments {
                        EnvironmentManager {}
                    }
                }
            }
        }
    }
}
