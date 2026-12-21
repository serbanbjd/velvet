use crate::components::cookie_manager::CookieManager;
use crate::components::data_folder_conflict::DataFolderConflict;
use crate::components::data_folder_settings::DataFolderSettings;
use crate::components::network_settings::NetworkSettingsModal;
use crate::components::secrets_status::SecretsStatus;
use crate::engine::models::{AppData, ColorScheme};
use crate::icons::*;
use crate::links::{bug_report_url, contact_mailto, open_external};
use crate::theme;
use dioxus::prelude::*;
use std::path::PathBuf;

/// The released version, e.g. "0.5.0". Set by build.rs from the git tag or
/// Cargo.toml.
const APP_VERSION: &str = env!("VELVET_VERSION");

/// Gear button in the top bar opening app-wide preferences. For now this is
/// the accent color scheme (the two palettes from the Stitch design), the
/// data folder and where secrets are kept, plus ways to get in touch, with the app version in the footer.
#[component]
pub fn SettingsMenu() -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let mut is_open = use_signal(|| false);
    let mut conflict: Signal<Option<PathBuf>> = use_signal(|| None);
    let mut cookies_open = use_signal(|| false);
    let mut network_open = use_context::<crate::components::NetworkSettingsOpen>().0;
    let network_error = use_context::<crate::components::NetworkError>().0;
    let update = use_context::<crate::components::UpdateAvailable>().0;
    let check_for_updates = app_data.read().check_for_updates;
    // Store builds are updated by the store, so they don't offer the check.
    let store_managed = crate::engine::channel::Channel::current().store_managed();
    let current = app_data.read().color_scheme;

    let schemes = [
        (
            ColorScheme::Velvet,
            "Velvet",
            "Violet accent",
            "bg-[#8b5cf6]",
        ),
        (ColorScheme::Nord, "Nord", "Blue accent", "bg-[#137fec]"),
    ];

    rsx! {
        div { class: "relative",
            button {
                class: format!("relative {} {}", theme::ICON_BUTTON, if *is_open.read() { "bg-hover text-slate-100" } else { "" }),
                title: "Settings",
                onclick: move |_| is_open.toggle(),
                SettingsIcon { size: 18 }
                if update.read().is_some() {
                    span { class: "absolute top-1 right-1 size-2 rounded-full bg-accent ring-2 ring-canvas" }
                }
            }
            if *is_open.read() {
                div {
                    class: "fixed inset-0 z-40",
                    onclick: move |_| is_open.set(false),
                }
                div { class: "absolute right-0 top-full mt-2 w-80 z-50 max-h-[calc(100vh-4.5rem)] overflow-y-auto {theme::MENU}",
                    if let Some(found) = update.read().clone() {
                        button {
                            class: "{theme::MENU_ITEM} bg-accent/10",
                            onclick: move |_| {
                                open_external(&found.url);
                                is_open.set(false);
                            },
                            Download { size: 16, class: "text-accent" }
                            span { class: "flex-1 flex flex-col",
                                span { class: "text-slate-100 font-medium", "Velvet {found.version} is available" }
                                span { class: "text-xs text-slate-500", "See what's new and download it" }
                            }
                        }
                        div { class: "border-t border-edge my-1" }
                    }
                    div { class: "px-3 pt-2 pb-1.5 {theme::SECTION_LABEL}", "Color scheme" }
                    for (scheme, name, hint, swatch) in schemes {
                        button {
                            key: "{name}",
                            class: theme::MENU_ITEM,
                            onclick: move |_| {
                                app_data.write().color_scheme = scheme;
                            },
                            span { class: "size-4 rounded-full ring-2 ring-white/10 {swatch}" }
                            span { class: "flex-1 flex flex-col",
                                span { class: "text-slate-100 font-medium", "{name}" }
                                span { class: "text-xs text-slate-500", "{hint}" }
                            }
                            if current == scheme {
                                Check { size: 16, class: "text-accent" }
                            }
                        }
                    }
                    DataFolderSettings { conflict, on_close_menu: move |_| is_open.set(false) }
                    SecretsStatus {}
                    div { class: "border-t border-edge mt-1 pt-1",
                        button {
                            class: theme::MENU_ITEM,
                            onclick: move |_| {
                                cookies_open.set(true);
                                is_open.set(false);
                            },
                            CookieIcon { size: 16, class: "text-slate-400" }
                            span { class: "flex-1 flex flex-col",
                                span { class: "text-slate-100 font-medium", "Cookies" }
                                span { class: "text-xs text-slate-500", "See and clear this workspace's cookies" }
                            }
                        }
                        button {
                            class: theme::MENU_ITEM,
                            onclick: move |_| {
                                network_open.set(true);
                                is_open.set(false);
                            },
                            Globe { size: 16, class: "text-slate-400" }
                            span { class: "flex-1 flex flex-col",
                                span { class: "text-slate-100 font-medium", "Network" }
                                span { class: "text-xs text-slate-500", "Proxy and certificates" }
                            }
                            if network_error.read().is_some() {
                                AlertCircle { size: 16, class: "text-red-400" }
                            }
                        }
                    }
                    div { class: "border-t border-edge mt-1 pt-2",
                        div { class: "px-3 pb-1.5 {theme::SECTION_LABEL}", "Help" }
                        button {
                            class: theme::MENU_ITEM,
                            onclick: move |_| {
                                open_external(&contact_mailto());
                                is_open.set(false);
                            },
                            Mail { size: 16, class: "text-slate-400" }
                            span { class: "flex-1 flex flex-col",
                                span { class: "text-slate-100 font-medium", "Contact us" }
                                span { class: "text-xs text-slate-500", "Questions, feedback or ideas" }
                            }
                        }
                        button {
                            class: theme::MENU_ITEM,
                            onclick: move |_| {
                                open_external(&bug_report_url());
                                is_open.set(false);
                            },
                            Bug { size: 16, class: "text-slate-400" }
                            span { class: "flex-1 flex flex-col",
                                span { class: "text-slate-100 font-medium", "Report a bug" }
                                span { class: "text-xs text-slate-500", "Fills in your version and recent errors" }
                            }
                        }
                        button {
                            class: theme::MENU_ITEM,
                            onclick: move |_| {
                                if let Some(dir) = crate::engine::diagnostics::log_dir() {
                                    let _ = std::fs::create_dir_all(&dir);
                                    let _ = crate::engine::persistence::reveal_in_file_manager(&dir);
                                }
                                is_open.set(false);
                            },
                            FolderOpen { size: 16, class: "text-slate-400" }
                            span { class: "flex-1 flex flex-col",
                                span { class: "text-slate-100 font-medium", "Show error log" }
                                span { class: "text-xs text-slate-500", "Errors and crashes, kept on this computer" }
                            }
                        }
                    }
                    if !store_managed {
                        label { class: "border-t border-edge mt-1 px-3 py-2 flex items-center gap-2.5 text-xs text-slate-400 cursor-pointer",
                            input {
                                r#type: "checkbox",
                                class: "size-3.5",
                                checked: check_for_updates,
                                onchange: move |e| app_data.write().check_for_updates = e.checked(),
                            }
                            "Check for updates when Velvet starts"
                        }
                    }
                    div { class: "border-t border-edge pt-2 pb-1.5 px-3 flex items-center justify-between text-xs",
                        span { class: "text-slate-500", "Velvet" }
                        span { class: "font-mono text-slate-400", title: "App version", "v{APP_VERSION}" }
                    }
                }
            }
            if *network_open.read() {
                NetworkSettingsModal { on_close: move |_| network_open.set(false) }
            }
            if *cookies_open.read() {
                CookieManager { on_close: move |_| cookies_open.set(false) }
            }
            if let Some(dir) = conflict.read().clone() {
                DataFolderConflict { dir, on_close: move |_| conflict.set(None) }
            }
        }
    }
}
