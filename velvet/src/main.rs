use dioxus::desktop::muda::accelerator::{Accelerator, Code, CMD_OR_CTRL};
use dioxus::desktop::muda::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use dioxus::prelude::*;
use std::sync::atomic::Ordering;

mod cli_install;
mod collection_sync;
mod components;
mod folder_pages;
// The engine lives in its own crate; `crate::engine::...` paths resolve here.
use velvet_core as engine;
mod icons;
mod json_highlight;
mod links;
mod live_control;
mod live_sockets;
mod theme;

use crate::components::collection_auth::CollectionAuth;
use crate::components::collection_scripts::CollectionScripts;
use crate::components::collection_variables::CollectionVariables;
use crate::components::environment_manager::EnvironmentManager;
use crate::components::response_viewer::ResponseViewer;
use crate::components::sidebar::Sidebar;
use crate::components::tab_list::TabList;
use crate::components::top_bar::TopBar;
use crate::components::workbench::Workbench;
use crate::engine::models::*;
use crate::engine::persistence::*;

/// Id of the "Close Tab" menu item. dioxus' `use_muda_event_handler` matches
/// on this to close the active tab instead of the window.
const CLOSE_TAB_MENU_ID: &str = "velvet-close-tab";
/// Id of the "Save Request" menu item (Cmd/Ctrl+S).
const SAVE_REQUEST_MENU_ID: &str = "velvet-save-request";
/// Id of the "Send Request" menu item (Cmd/Ctrl+Enter).
const SEND_REQUEST_MENU_ID: &str = "velvet-send-request";
/// Id of the "New Request" menu item (Cmd/Ctrl+T), which opens a new tab.
const NEW_REQUEST_MENU_ID: &str = "velvet-new-request";
/// Id of the "Go to URL" menu item (Cmd/Ctrl+L).
const FOCUS_URL_MENU_ID: &str = "velvet-focus-url";
/// Id of the "Install Command Line Tool…" menu item.
const INSTALL_CLI_MENU_ID: &str = "velvet-install-cli";

/// Mirrors dioxus' default desktop menu bar, but swaps the built-in
/// "Close Window" item (which natively binds Cmd/Ctrl+W to closing the
/// whole window) for a "Close Tab" item bound to the same shortcut, so
/// Cmd/Ctrl+W closes the active tab like it does in a browser.
fn build_menu_bar() -> Menu {
    let menu = Menu::new();

    let window_menu = Submenu::new("Window", true);
    window_menu
        .append_items(&[
            &PredefinedMenuItem::fullscreen(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::hide(None),
            &PredefinedMenuItem::hide_others(None),
            &PredefinedMenuItem::show_all(None),
            &PredefinedMenuItem::maximize(None),
            &PredefinedMenuItem::minimize(None),
            &MenuItem::with_id(
                CLOSE_TAB_MENU_ID,
                "Close Tab",
                true,
                Some(Accelerator::new(Some(CMD_OR_CTRL), Code::KeyW)),
            ),
        ])
        .unwrap();
    // A sandboxed (store) build can't put anything on the PATH, and doesn't
    // ship velvet-cli.
    if !crate::engine::channel::Channel::current().store_managed() {
        window_menu
            .append_items(&[
                &PredefinedMenuItem::separator(),
                &MenuItem::with_id(
                    INSTALL_CLI_MENU_ID,
                    "Install Command Line Tool…",
                    true,
                    None,
                ),
            ])
            .unwrap();
    }
    window_menu
        .append_items(&[
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::quit(None),
        ])
        .unwrap();

    let edit_menu = Submenu::new("Edit", true);
    edit_menu
        .append_items(&[
            &PredefinedMenuItem::undo(None),
            &PredefinedMenuItem::redo(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::cut(None),
            &PredefinedMenuItem::copy(None),
            &PredefinedMenuItem::paste(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::select_all(None),
        ])
        .unwrap();

    let request_menu = Submenu::new("Request", true);
    request_menu
        .append_items(&[
            &MenuItem::with_id(
                SEND_REQUEST_MENU_ID,
                "Send Request",
                true,
                Some(Accelerator::new(Some(CMD_OR_CTRL), Code::Enter)),
            ),
            &MenuItem::with_id(
                SAVE_REQUEST_MENU_ID,
                "Save Request",
                true,
                Some(Accelerator::new(Some(CMD_OR_CTRL), Code::KeyS)),
            ),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id(
                NEW_REQUEST_MENU_ID,
                "New Request",
                true,
                Some(Accelerator::new(Some(CMD_OR_CTRL), Code::KeyT)),
            ),
            &MenuItem::with_id(
                FOCUS_URL_MENU_ID,
                "Go to URL",
                true,
                Some(Accelerator::new(Some(CMD_OR_CTRL), Code::KeyL)),
            ),
        ])
        .unwrap();

    menu.append_items(&[&window_menu, &edit_menu, &request_menu])
        .unwrap();

    #[cfg(target_os = "macos")]
    {
        window_menu.set_as_windows_menu_for_nsapp();
    }

    menu
}

/// Focuses and selects the URL of tab `tab_id` once it's on screen.
fn focus_url_input(tab_id: usize) {
    let _ = dioxus::document::eval(&format!(
        "requestAnimationFrame(() => requestAnimationFrame(() => {{ const i = document.getElementById('url-input-{tab_id}'); if (i) {{ i.focus(); i.select(); }} }}));"
    ));
}

fn main() {
    // Crashes go to the local error log (see engine::diagnostics).
    crate::engine::diagnostics::install_panic_hook();
    // One Velvet at a time: two copies would overwrite each other's data.
    // If one is already running, bring it forward and stop here.
    #[cfg(any(unix, windows))]
    if let Ok(Some(response)) =
        crate::engine::control::send(&crate::engine::control::ControlRequest::Focus)
    {
        if response["ok"] == true {
            return;
        }
    }
    let config = dioxus::desktop::Config::new()
        .with_menu(build_menu_bar())
        .with_window(
            dioxus::desktop::WindowBuilder::new()
                .with_title("Velvet")
                .with_maximized(false),
        )
        // Without this, dioxus falls back to its own logo for the window and
        // taskbar icon on Linux (and on Windows outside a bundled build).
        .with_icon(
            dioxus::desktop::icon_from_memory(include_bytes!("../assets/icon.png"))
                .expect("bundled icon is a valid PNG"),
        );
    dioxus::LaunchBuilder::desktop()
        .with_cfg(config)
        .launch(App);
}

/// The window's size and position in logical pixels, which is what the
/// window is restored with on the next launch.
fn current_window_state() -> WindowState {
    let window = dioxus::desktop::window();
    let scale = window.scale_factor();
    let size = window.inner_size().to_logical::<f64>(scale);
    let pos = window
        .outer_position()
        .map(|p| p.to_logical::<f64>(scale))
        .unwrap_or(dioxus::desktop::LogicalPosition::new(0.0, 0.0));
    WindowState {
        width: size.width,
        height: size.height,
        x: pos.x,
        y: pos.y,
    }
}

/// The newest save written, by its number among the queued saves, held
/// while a save is being written.
static SAVING: std::sync::Mutex<u64> = std::sync::Mutex::new(0);

/// Writes what the debounced save has not written yet, on the spot, when
/// the app is about to exit: an edit from the last half second, the open
/// tabs and where the window is. Waits for a save already being written.
fn save_before_exit(
    app_data: Signal<AppData>,
    workspace: Signal<Workspace>,
    live_control: &live_control::LiveControl,
    pending_saves: &std::cell::Cell<u64>,
) {
    let mut data = app_data.peek().clone();
    // The effects that copy these into the data may not have run yet.
    {
        let ws = workspace.peek();
        data.tabs = strip_responses(&ws.tabs);
        data.active_tab_id = ws.active_tab_id;
        data.next_tab_id = ws.next_tab_id;
    }
    // Minimized windows report an off-screen position and no size.
    if !dioxus::desktop::window().is_minimized() {
        let state = current_window_state();
        if state.is_usable() {
            data.window_state = Some(state);
        }
    }
    let unchanged = data == *app_data.peek();
    // Later than every queued save, so the ones still waiting don't run.
    let queued = pending_saves.get();
    let generation = queued + 1;
    pending_saves.set(generation);
    let mut written = SAVING.lock().unwrap_or_else(|e| e.into_inner());
    if unchanged && *written >= queued {
        return;
    }
    let Some(path) = get_app_data_file_path() else {
        return;
    };
    if live_control.window_may_save() {
        save_app_data_to(&path, &data);
        *written = generation;
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum ResizingState {
    None,
    Sidebar,
    Response { initial_y: f64, initial_height: f64 },
}

#[component]
fn App() -> Element {
    // Responses' cookies are kept per workspace and sent back on later
    // requests (see engine::cookies).
    let cookie_jar = use_hook(|| std::sync::Arc::new(velvet_core::cookies::CookieJar::new()));
    use_context_provider(|| cookie_jar.clone());

    // Loaded once for both signals below: loading assigns ids to saved
    // requests that have none, so two loads would disagree about them.
    let initial_data = use_hook(|| std::rc::Rc::new(load_app_data()));
    let mut app_data = use_signal({
        let initial_data = initial_data.clone();
        move || (*initial_data).clone()
    });
    use_context_provider(|| app_data);

    // The HTTP clients follow the network settings. When an edit makes the
    // settings wrong, the last clients that worked stay, and settings shows
    // why. When they are already wrong at launch there are no such clients:
    // nothing is sent until they are fixed (see `Clients::refusing`), since
    // default clients would send around the configured proxy.
    let network = use_memo(move || app_data.read().network.clone());
    let mut clients = use_signal({
        let jar = cookie_jar.clone();
        move || {
            velvet_core::network::Clients::build(&network.peek(), Some(jar))
                .unwrap_or_else(|e| velvet_core::network::Clients::refusing(&e))
        }
    });
    use_context_provider(|| clients);
    let mut network_error = use_context_provider(|| components::NetworkError(Signal::new(None)));
    let mut network_open =
        use_context_provider(|| components::NetworkSettingsOpen(Signal::new(false))).0;
    use_effect({
        let jar = cookie_jar.clone();
        move || match velvet_core::network::Clients::build(&network.read(), Some(jar.clone())) {
            Ok(built) => {
                clients.set(built);
                network_error.0.set(None);
            }
            Err(e) => network_error.0.set(Some(e)),
        }
    });
    // Once per launch, unless turned off in the gear menu.
    let mut update = use_context_provider(|| components::UpdateAvailable(Signal::new(None)));
    use_hook(move || {
        // Store builds are updated by the store.
        if !app_data.peek().check_for_updates
            || crate::engine::channel::Channel::current().store_managed()
        {
            return;
        }
        // No check while the network settings can't be applied.
        let Ok(client) = clients
            .peek()
            .for_url(velvet_core::updates::LATEST_RELEASE_URL)
            .cloned()
        else {
            return;
        };
        spawn(async move {
            if let Ok(found) = velvet_core::updates::check(&client, env!("VELVET_VERSION")).await {
                update.0.set(found);
            }
        });
    });
    let live_control = live_control::use_live_control(app_data);

    use_effect(move || {
        cookie_jar.set_workspace(&app_data.read().active_workspace_id);
    });

    let mut initial_set = use_signal(|| false);
    use_effect(move || {
        if *initial_set.read() {
            return;
        }

        let window = dioxus::desktop::window();
        let current_state = app_data.read().window_state.clone();

        // A saved state from a minimized window, or one on a monitor
        // that is no longer connected, would open the window off screen.
        let monitors: Vec<(f64, f64, f64, f64)> = window
            .available_monitors()
            .map(|m| {
                let scale = m.scale_factor();
                let pos = m.position().to_logical::<f64>(scale);
                let size = m.size().to_logical::<f64>(scale);
                (pos.x, pos.y, size.width, size.height)
            })
            .collect();
        let current_state = current_state.filter(|state| {
            state.is_usable() && (monitors.is_empty() || state.is_visible_on(&monitors))
        });

        if let Some(state) = current_state {
            window.set_inner_size(dioxus::desktop::LogicalSize::new(state.width, state.height));
            window.set_outer_position(dioxus::desktop::LogicalPosition::new(state.x, state.y));
        } else if let Some(monitor) = window.current_monitor() {
            // Centred on the monitor, in logical pixels like the saved state.
            let scale = monitor.scale_factor();
            let size = monitor.size().to_logical::<f64>(scale);
            let origin = monitor.position().to_logical::<f64>(scale);
            let width = size.width * 0.8;
            let height = size.height * 0.8;
            let x = origin.x + (size.width - width) / 2.0;
            let y = origin.y + (size.height - height) / 2.0;
            window.set_inner_size(dioxus::desktop::LogicalSize::new(width, height));
            window.set_outer_position(dioxus::desktop::LogicalPosition::new(x, y));
        }

        initial_set.set(true);
    });

    let mut resizing_state = use_signal(|| ResizingState::None);
    let mut workspace = use_signal(|| {
        // From the same load as app_data: use_signal closures run during
        // component init before signals are readable.
        let (tabs, active_tab_id, next_tab_id) = Workspace::tabs_from(&initial_data);
        Workspace {
            tabs,
            active_tab_id,
            next_tab_id,
            active_view: AppView::Collections,
            selected_env_index: None,
            sidebar_width: 272.0,
            response_height: 320.0,
            save_requests: 0,
            send_requests: 0,
            selected_folder: None,
            focus_variable: None,
        }
    });
    use_context_provider(|| workspace);
    // Sends in flight. Kept here, not in the workbench, so a send survives
    // switching to another view.
    use_context_provider(|| components::workbench::RunningSends(Signal::new(Default::default())));
    use_context_provider(|| components::workbench::HandledSends(Signal::new(0)));
    // Open WebSocket connections. Closing a tab, or opening another
    // workspace, closes its connection.
    let sockets =
        use_context_provider(|| live_sockets::LiveSockets(Signal::new(Default::default())));
    use_effect(move || live_sockets::close_orphans(workspace, app_data, sockets));
    // The collection runner's progress, so a run survives switching views.
    let runner = use_context_provider(components::collection_runner::RunnerState::new);
    // A run reads and writes the live data, so it stops when another
    // workspace (or data folder) is loaded in its place.
    let mut run_workspace = use_signal(|| app_data.peek().active_workspace_id.clone());
    use_effect(move || {
        let id = app_data.read().active_workspace_id.clone();
        if id != *run_workspace.peek() {
            run_workspace.set(id);
            runner.reset();
        }
    });
    collection_sync::use_collection_sync(app_data, workspace);
    folder_pages::use_folder_pages(app_data, workspace, runner);
    // When the collections change under open tabs (velvet-cli, a collection
    // folder read again), tabs without edits of their own show the new
    // version of their request; edited ones ask (see the workbench).
    use_effect(move || {
        let data = app_data.read();
        let stale = crate::engine::collections::tabs_need_refresh(
            &data.collections,
            &workspace.peek().tabs,
        );
        if stale {
            crate::engine::collections::refresh_tabs(
                &data.collections,
                &mut workspace.write().tabs,
            );
        }
    });

    dioxus::desktop::use_muda_event_handler(move |event| {
        if event.id().0 == CLOSE_TAB_MENU_ID {
            let active_tab_id = workspace.read().active_tab_id;
            workspace.write().close_tab(active_tab_id);
        } else if event.id().0 == SAVE_REQUEST_MENU_ID {
            workspace.write().save_requests += 1;
        } else if event.id().0 == SEND_REQUEST_MENU_ID {
            let mut ws = workspace.write();
            ws.active_view = AppView::Collections;
            ws.send_requests += 1;
        } else if event.id().0 == NEW_REQUEST_MENU_ID {
            let mut ws = workspace.write();
            ws.add_tab(
                crate::engine::models::RequestState::new(crate::engine::models::HttpMethod::GET),
                None,
            );
            ws.active_view = AppView::Collections;
            drop(ws);
            focus_url_input(workspace.peek().active_tab_id);
        } else if event.id().0 == FOCUS_URL_MENU_ID {
            workspace.write().active_view = AppView::Collections;
            focus_url_input(workspace.peek().active_tab_id);
        } else if event.id().0 == INSTALL_CLI_MENU_ID {
            // The administrator prompt blocks, so install off the UI thread.
            let (done, result) = tokio::sync::oneshot::channel();
            std::thread::spawn(move || {
                let _ = done.send(cli_install::install());
            });
            spawn(async move {
                let Ok(result) = result.await else { return };
                let (level, text) = match result {
                    Ok(text) => (rfd::MessageLevel::Info, text),
                    Err(text) => (rfd::MessageLevel::Warning, text),
                };
                rfd::AsyncMessageDialog::new()
                    .set_title("Command Line Tool")
                    .set_level(level)
                    .set_description(text)
                    .show()
                    .await;
            });
        }
    });

    // Remember the window's size and position once it settles after a move
    // or resize. Events arrive many times a second while dragging, so only
    // the last one in a quiet 300 ms window is saved.
    let window_events = use_hook(|| std::rc::Rc::new(std::cell::Cell::new(0u64)));
    // Saves waiting out their 500 ms (see the save effect below).
    let pending_saves = use_hook(|| std::rc::Rc::new(std::cell::Cell::new(0u64)));
    let exit_saves = pending_saves.clone();
    let exit_control = live_control.clone();
    dioxus::desktop::use_wry_event_handler(move |event, _| {
        use dioxus::desktop::tao::event::Event;
        use dioxus::desktop::WindowEvent;
        // Quitting ends the process without running the tasks still
        // waiting, so what they would have saved is saved here first.
        // Closing the window asks first; the Quit menu item on macOS
        // (`terminate:`) only ever gets as far as the loop ending.
        if matches!(
            event,
            Event::LoopDestroyed
                | Event::WindowEvent {
                    event: WindowEvent::CloseRequested,
                    ..
                }
        ) {
            save_before_exit(app_data, workspace, &exit_control, &exit_saves);
            return;
        }
        let Event::WindowEvent {
            event: WindowEvent::Moved(_) | WindowEvent::Resized(_),
            ..
        } = event
        else {
            return;
        };
        let generation = window_events.get() + 1;
        window_events.set(generation);
        let window_events = window_events.clone();
        spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            if window_events.get() != generation {
                return;
            }
            // Minimized windows report an off-screen position and no size.
            if dioxus::desktop::window().is_minimized() {
                return;
            }
            let new_state = current_window_state();
            if !new_state.is_usable() {
                return;
            }
            if app_data.peek().window_state.as_ref() != Some(&new_state) {
                app_data.write().window_state = Some(new_state);
            }
        });
    });

    // Keep the saved tabs in step with the open ones (without responses).
    use_effect(move || {
        let (tabs, active_tab_id, next_tab_id) = {
            let ws = workspace.read();
            (strip_responses(&ws.tabs), ws.active_tab_id, ws.next_tab_id)
        };
        let changed = {
            let current = app_data.peek();
            current.tabs != tabs
                || current.active_tab_id != active_tab_id
                || current.next_tab_id != next_tab_id
        };
        if changed {
            let mut data = app_data.write();
            data.tabs = tabs;
            data.active_tab_id = active_tab_id;
            data.next_tab_id = next_tab_id;
        }
    });

    // Save 500 ms after the last change: typing in the URL bar changes the
    // data on every keystroke, and only the newest pending save runs.
    use_effect(move || {
        let data = app_data.read().clone();
        // Resolve the path now: if the data folder changes in the meantime,
        // this older snapshot must not land in the new folder.
        let Some(path) = get_app_data_file_path() else {
            return;
        };
        let live_control = live_control.clone();
        let generation = pending_saves.get() + 1;
        pending_saves.set(generation);
        let queued = collection_sync::SAVE_QUEUED.fetch_add(1, Ordering::SeqCst) + 1;
        let pending_saves = pending_saves.clone();
        spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            if pending_saves.get() != generation {
                return;
            }
            if !live_control.window_may_save() {
                collection_sync::SAVE_WRITTEN.fetch_max(queued, Ordering::SeqCst);
                return;
            }
            // A CLI change applied since the snapshot is already on disk;
            // save the current data so the snapshot doesn't undo it.
            let latest = app_data.peek().clone();
            let data = if get_app_data_file_path().as_ref() == Some(&path) {
                latest
            } else {
                data
            };
            // Saving stores secrets in the system keychain, which can block
            // (an unlock prompt, a slow D-Bus call): keep it off the UI
            // thread. Saves queued behind a slow one can get the lock in any
            // order, so one older than the last written is dropped.
            let _ = tokio::task::spawn_blocking(move || {
                let mut written = SAVING.lock().unwrap_or_else(|e| e.into_inner());
                if *written < generation {
                    save_app_data_to(&path, &data);
                    *written = generation;
                }
            })
            .await;
            collection_sync::SAVE_WRITTEN.fetch_max(queued, Ordering::SeqCst);
        });
    });

    let active_view = workspace.read().active_view.clone();
    let active_is_websocket = {
        let ws = workspace.read();
        ws.tabs
            .iter()
            .any(|t| t.id == ws.active_tab_id && t.request.is_websocket())
    };
    let data_theme = app_data.read().color_scheme.data_theme();
    // Network settings that were already wrong at launch: nothing is sent.
    let network_blocked = clients.read().refusal().is_some();
    let network_problem = network_error.0.read().clone().unwrap_or_default();

    rsx! {
        Stylesheet { href: asset!("/assets/tailwind.css") }
        div {
            class: "h-screen w-screen flex overflow-hidden bg-canvas text-slate-200 font-sans text-sm antialiased select-none",
            "data-theme": "{data_theme}",
            onmousemove: move |e| {
                match *resizing_state.read() {
                    ResizingState::Sidebar => {
                        workspace.write().sidebar_width = e.client_coordinates().x.clamp(200.0, 600.0);
                    },
                    ResizingState::Response { initial_y, initial_height } => {
                        let delta_y = e.client_coordinates().y - initial_y;
                        workspace.write().response_height = (initial_height - delta_y).clamp(120.0, 800.0);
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
            div { class: "flex-1 flex flex-col min-w-0 bg-canvas",
                TopBar {}
                if network_blocked {
                    div { class: "shrink-0 flex items-center gap-3 px-4 py-2 border-b border-red-500/30 bg-red-500/10 text-sm text-red-300 select-text",
                        icons::AlertCircle { size: 16, class: "shrink-0" }
                        span { class: "flex-1 min-w-0",
                            span { class: "font-semibold", "Requests are not being sent. " }
                            "The network settings could not be applied: {network_problem}."
                        }
                        button {
                            class: "shrink-0 px-3 py-1 rounded-md border border-red-500/40 font-medium text-red-200 hover:bg-red-500/15 transition-colors",
                            onclick: move |_| network_open.set(true),
                            "Open Network settings"
                        }
                    }
                }
                if active_view == AppView::Collections {
                    TabList {
                        on_new_tab: move |_| {
                            workspace.write().add_tab(RequestState::new(HttpMethod::GET), None);
                        }
                    }
                    Workbench {}
                    if active_is_websocket {
                        components::websocket_log::WebSocketLog {
                            on_resize: move |e: MouseEvent| {
                                let h = workspace.read().response_height;
                                resizing_state.set(ResizingState::Response {
                                    initial_y: e.client_coordinates().y,
                                    initial_height: h
                                });
                            }
                        }
                    } else {
                        ResponseViewer {
                            on_resize: move |e: MouseEvent| {
                                let h = workspace.read().response_height;
                                resizing_state.set(ResizingState::Response {
                                    initial_y: e.client_coordinates().y,
                                    initial_height: h
                                });
                            }
                        }
                    }
                } else if active_view == AppView::Environments {
                    EnvironmentManager {}
                } else if active_view == AppView::CollectionVariables {
                    CollectionVariables {}
                } else if active_view == AppView::CollectionAuth {
                    CollectionAuth {}
                } else if active_view == AppView::CollectionScripts {
                    CollectionScripts {}
                } else if active_view == AppView::Globals {
                    components::globals::Globals {}
                } else if active_view == AppView::CollectionDocs {
                    components::collection_docs::CollectionDocs {}
                } else if matches!(active_view, AppView::Runner(_)) {
                    components::collection_runner::CollectionRunner {}
                }
            }
        }
    }
}
