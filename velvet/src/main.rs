use dioxus::prelude::*;
#[cfg(feature = "desktop")]
use dioxus::desktop::muda::accelerator::{Accelerator, Code, CMD_OR_CTRL};
#[cfg(feature = "desktop")]
use dioxus::desktop::muda::{Menu, MenuItem, PredefinedMenuItem, Submenu};

mod icons;
mod theme;
mod links;
mod engine;
mod components;
mod live_control;

use crate::engine::models::*;
use crate::engine::persistence::*;
use crate::components::sidebar::Sidebar;
use crate::components::tab_list::TabList;
use crate::components::workbench::Workbench;
use crate::components::response_viewer::ResponseViewer;
use crate::components::environment_manager::EnvironmentManager;
use crate::components::collection_variables::CollectionVariables;
use crate::components::collection_auth::CollectionAuth;
use crate::components::top_bar::TopBar;

/// Id of the "Close Tab" menu item. dioxus' `use_muda_event_handler` matches
/// on this to close the active tab instead of the window.
const CLOSE_TAB_MENU_ID: &str = "velvet-close-tab";
/// Id of the "Save Request" menu item (Cmd/Ctrl+S).
const SAVE_REQUEST_MENU_ID: &str = "velvet-save-request";

/// Mirrors dioxus' default desktop menu bar, but swaps the built-in
/// "Close Window" item (which natively binds Cmd/Ctrl+W to closing the
/// whole window) for a "Close Tab" item bound to the same shortcut, so
/// Cmd/Ctrl+W closes the active tab like it does in a browser.
#[cfg(feature = "desktop")]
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
        .append_items(&[&MenuItem::with_id(
            SAVE_REQUEST_MENU_ID,
            "Save Request",
            true,
            Some(Accelerator::new(Some(CMD_OR_CTRL), Code::KeyS)),
        )])
        .unwrap();

    menu.append_items(&[&window_menu, &edit_menu, &request_menu]).unwrap();

    #[cfg(target_os = "macos")]
    {
        window_menu.set_as_windows_menu_for_nsapp();
    }

    menu
}

#[cfg(not(feature = "desktop"))]
fn main() {
    use dioxus::native::{Config, LogicalSize, WindowAttributes};
    let config = Config::new().with_window_attributes(
        WindowAttributes::default()
            .with_title("Velvet")
            .with_inner_size(LogicalSize::new(1440.0, 900.0)),
    );
    dioxus::LaunchBuilder::new().with_cfg(config).launch(App);
}

/// The native renderer has no dx asset server when run with plain cargo, so
/// the compiled Tailwind sheet is inlined instead of linked.
#[cfg(not(feature = "desktop"))]
const INLINE_CSS: &str = include_str!("../assets/tailwind.css");

#[cfg(feature = "desktop")]
fn main() {
    let config = dioxus::desktop::Config::new()
        .with_menu(build_menu_bar())
        .with_window(dioxus::desktop::WindowBuilder::new()
            .with_title("Velvet")
            .with_maximized(false))
        // Without this, dioxus falls back to its own logo for the window and
        // taskbar icon on Linux (and on Windows outside a bundled build).
        .with_icon(
            dioxus::desktop::icon_from_memory(include_bytes!("../assets/icon.png"))
                .expect("bundled icon is a valid PNG"),
        );
    dioxus::LaunchBuilder::desktop().with_cfg(config).launch(App);
}

/// Blitz drops a whole selector list when one selector in it is unknown, and
/// it does not know `::file-selector-button`. Tailwind's preflight puts that
/// pseudo-element next to `button`, `input` and `*`, so without this the
/// border and button resets are lost and buttons get browser-default styling.
#[cfg(not(feature = "desktop"))]
static NATIVE_CSS: once_cell::sync::Lazy<String> = once_cell::sync::Lazy::new(|| {
    let css = INLINE_CSS
        .replace(", ::file-selector-button", "")
        .replace("::file-selector-button,", "");
    oklch_to_rgb(&css)
});

/// Blitz paints SVG strokes through usvg, which cannot parse `oklch()`, so an
/// icon whose `currentColor` is a Tailwind v4 palette color is not drawn.
/// Rewrites every `oklch(L% C H)` in the sheet as `rgb(...)`.
#[cfg(not(feature = "desktop"))]
fn oklch_to_rgb(css: &str) -> String {
    let re = regex::Regex::new(r"oklch\(([\d.]+)% ([\d.]+) ([\d.]+)\)").unwrap();
    re.replace_all(css, |c: &regex::Captures| {
        let l: f64 = c[1].parse::<f64>().unwrap() / 100.0;
        let ch: f64 = c[2].parse().unwrap();
        let h: f64 = c[3].parse::<f64>().unwrap().to_radians();
        let (a, b) = (ch * h.cos(), ch * h.sin());
        let l_ = (l + 0.3963377774 * a + 0.2158037573 * b).powi(3);
        let m_ = (l - 0.1055613458 * a - 0.0638541728 * b).powi(3);
        let s_ = (l - 0.0894841775 * a - 1.2914855480 * b).powi(3);
        let lin = [
            4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_,
            -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_,
            -0.0041960863 * l_ - 0.7034186147 * m_ + 1.7076147010 * s_,
        ];
        let to8 = |x: f64| {
            let x = x.clamp(0.0, 1.0);
            let v = if x <= 0.0031308 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 };
            (v * 255.0).round() as u8
        };
        format!("rgb({}, {}, {})", to8(lin[0]), to8(lin[1]), to8(lin[2]))
    })
    .into_owned()
}

#[cfg(not(feature = "desktop"))]
fn native_style() -> Element {
    let css: &str = NATIVE_CSS.as_str();
    rsx! { style { {css} } }
}

#[cfg(feature = "desktop")]
fn native_style() -> Element {
    rsx! {}
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum ResizingState {
    None,
    Sidebar,
    Response { initial_y: f64, initial_height: f64 },
}

#[component]
fn App() -> Element {
    let client = use_hook(|| reqwest::Client::new());
    use_context_provider(|| client.clone());

    let mut app_data = use_signal(|| load_app_data());
    use_context_provider(|| app_data);
    live_control::use_live_control(app_data);

    let mut initial_set = use_signal(|| false);
    #[cfg(feature = "desktop")]
    use_effect(move || {
        if *initial_set.read() {
            return;
        }

        let window = dioxus::desktop::window();
        let current_state = app_data.read().window_state.clone();

        if let Some(state) = current_state {
            window.set_inner_size(dioxus::desktop::LogicalSize::new(state.width, state.height));
            window.set_outer_position(dioxus::desktop::LogicalPosition::new(state.x, state.y));
        } else if let Some(monitor) = window.current_monitor() {
            let size = monitor.size();
            let width = size.width as f64 * 0.8;
            let height = size.height as f64 * 0.8;
            let x = (size.width as f64 - width) / 2.0;
            let y = (size.height as f64 - height) / 2.0;
            window.set_inner_size(dioxus::desktop::LogicalSize::new(width, height));
            window.set_outer_position(dioxus::desktop::LogicalPosition::new(x, y));
        }

        initial_set.set(true);
    });

    let mut resizing_state = use_signal(|| ResizingState::None);
    let mut workspace = use_signal(|| {
        // Load independently from app_data: use_signal closures run during component
        // init before signals are readable, so we can't read app_data here.
        let (tabs, active_tab_id, next_tab_id) = Workspace::tabs_from(&load_app_data());
        Workspace {
            tabs,
            active_tab_id,
            next_tab_id,
            active_view: AppView::Collections,
            selected_env_index: None,
            sidebar_width: 272.0,
            response_height: 320.0,
            save_requests: 0,
            selected_collection_index: None,
            focus_variable: None,
        }
    });
    use_context_provider(|| workspace);

    #[cfg(feature = "desktop")]
    dioxus::desktop::use_muda_event_handler(move |event| {
        if event.id().0 == CLOSE_TAB_MENU_ID {
            let active_tab_id = workspace.read().active_tab_id;
            workspace.write().close_tab(active_tab_id);
        } else if event.id().0 == SAVE_REQUEST_MENU_ID {
            workspace.write().save_requests += 1;
        }
    });

    use_effect(move || {
        // Periodically save window state and tabs
        spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                #[cfg(feature = "desktop")]
                {
                let window = dioxus::desktop::window();
                let size = window.inner_size();
                let pos = window.outer_position().map(|p| p.to_logical::<f64>(window.scale_factor())).unwrap_or(dioxus::desktop::LogicalPosition::new(0.0, 0.0));

                let new_state = WindowState {
                    width: size.width as f64,
                    height: size.height as f64,
                    x: pos.x,
                    y: pos.y,
                };

                let mut needs_update = false;
                {
                    let current = app_data.read();
                    if current.window_state.as_ref() != Some(&new_state) {
                        needs_update = true;
                    }
                }

                if needs_update {
                    app_data.write().window_state = Some(new_state);
                }
                }

                // Snapshot current tabs (strip responses before persisting)
                let (tabs_snapshot, active_tab_id, next_tab_id) = {
                    let ws = workspace.read();
                    (strip_responses(&ws.tabs), ws.active_tab_id, ws.next_tab_id)
                };
                let tabs_changed = {
                    let current = app_data.read();
                    current.tabs != tabs_snapshot
                        || current.active_tab_id != active_tab_id
                        || current.next_tab_id != next_tab_id
                };
                if tabs_changed {
                    let mut data = app_data.write();
                    data.tabs = tabs_snapshot;
                    data.active_tab_id = active_tab_id;
                    data.next_tab_id = next_tab_id;
                }
            }
        });
    });

    use_effect(move || {
        let data = app_data.read().clone();
        // Resolve the path now: if the data folder changes in the meantime,
        // this older snapshot must not land in the new folder.
        let Some(path) = get_app_data_file_path() else { return };
        spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            save_app_data_to(&path, &data);
        });
    });

    let active_view = workspace.read().active_view.clone();
    let data_theme = app_data.read().color_scheme.data_theme();

    rsx! {
        if cfg!(feature = "desktop") {
            Stylesheet { href: asset!("/assets/tailwind.css") }
        }
        {native_style()}
        div {
            class: "h-screen w-screen flex overflow-hidden bg-canvas text-slate-200 font-sans text-sm antialiased select-none",
            "data-theme": "{data_theme}",
            onmousemove: move |e| {
                match *resizing_state.read() {
                    ResizingState::Sidebar => {
                        workspace.write().sidebar_width = (e.client_coordinates().x as f64).clamp(200.0, 600.0);
                    },
                    ResizingState::Response { initial_y, initial_height } => {
                        let delta_y = e.client_coordinates().y as f64 - initial_y;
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
                if active_view == AppView::Collections {
                    TabList {
                        on_new_tab: move |_| {
                            workspace.write().add_tab(RequestState::new(HttpMethod::GET), None);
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
                } else if active_view == AppView::CollectionVariables {
                    CollectionVariables {}
                } else if active_view == AppView::CollectionAuth {
                    CollectionAuth {}
                }
            }
        }
    }
}
