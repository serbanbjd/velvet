use crate::engine::cookies::CookieJar;
use crate::engine::models::{AppData, Workspace};
use crate::engine::network::Clients;
use crate::engine::persistence::{load_app_data_from, set_data_dir};
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;
use std::path::PathBuf;
use std::sync::Arc;

/// Shows the data loaded from another folder, with that folder's network
/// settings. The clients in use belong to the folder that was open before, so
/// they don't stay when the new settings can't be applied.
fn open_loaded(
    loaded: AppData,
    jar: Arc<CookieJar>,
    mut app_data: Signal<AppData>,
    mut workspace: Signal<Workspace>,
    mut clients: Signal<Clients>,
) {
    clients.set(Clients::build_or_refuse(&loaded.network, Some(jar)));
    workspace.write().load_from(&loaded);
    app_data.set(loaded);
}

/// Asked when the newly picked data folder already holds Velvet data: open
/// that data, or replace it with what's open now (after backing it up).
#[component]
pub fn DataFolderConflict(dir: PathBuf, on_close: EventHandler<()>) -> Element {
    let app_data = use_context::<Signal<AppData>>();
    let workspace = use_context::<Signal<Workspace>>();
    let clients = use_context::<Signal<Clients>>();
    let jar = use_context::<Arc<CookieJar>>();
    let mut error: Signal<Option<String>> = use_signal(|| None);
    let shown = dir.display().to_string();

    let use_theirs = {
        let dir = dir.clone();
        move |_| {
            let result = load_app_data_from(&dir)
                .and_then(|loaded| set_data_dir(&dir, None).map(|()| loaded));
            match result {
                Ok(loaded) => {
                    open_loaded(loaded, jar.clone(), app_data, workspace, clients);
                    on_close.call(());
                }
                Err(err) => error.set(Some(format!("Couldn't read the data there: {err}"))),
            }
        }
    };
    let use_mine = {
        let dir = dir.clone();
        move |_| {
            let data = app_data.read().clone();
            match set_data_dir(&dir, Some(&data)) {
                Ok(()) => on_close.call(()),
                Err(err) => error.set(Some(format!("Couldn't write there: {err}"))),
            }
        }
    };

    rsx! {
        div {
            class: theme::MODAL_BACKDROP,
            onclick: move |_| on_close.call(()),
            div {
                class: "{theme::MODAL_PANEL} max-w-lg",
                onclick: move |e| e.stop_propagation(),
                div { class: "px-6 py-4 border-b border-edge flex items-center gap-3",
                    div { class: "size-8 rounded-lg bg-amber-500/15 text-amber-400 flex items-center justify-center", AlertCircle { size: 18 } }
                    h3 { class: "font-semibold text-base text-slate-100", "This folder already has Velvet data" }
                }
                div { class: "px-6 py-5 flex flex-col gap-3 text-sm text-slate-300",
                    p { class: "font-mono text-xs text-slate-400 break-all rounded-md bg-canvas border border-edge px-3 py-2", "{shown}" }
                    p { "Open the data that's there (for example, from another computer syncing this folder), or replace it with what you have open now. Replaced data is copied to its backups folder first." }
                    if let Some(err) = error.read().as_ref() {
                        p { class: "flex items-start gap-1.5 text-rose-300", AlertCircle { size: 14, class: "mt-0.5 shrink-0" } "{err}" }
                    }
                }
                div { class: "px-6 py-4 border-t border-edge bg-panel flex items-center justify-end gap-2",
                    button { class: theme::BUTTON_GHOST, onclick: move |_| on_close.call(()), "Cancel" }
                    button { class: theme::BUTTON_SECONDARY, onclick: use_mine, "Replace with mine" }
                    button { class: theme::BUTTON_PRIMARY, onclick: use_theirs, "Use the data there" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::models::{AppView, Tab};
    use crate::engine::network::NetworkSettings;

    fn data(ca_certificates: Vec<String>) -> AppData {
        AppData {
            network: NetworkSettings {
                proxy: "http://127.0.0.1:9".into(),
                ca_certificates,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn another_folders_network_settings_replace_the_ones_in_use() {
        let dom = VirtualDom::new(|| rsx! {});
        dom.in_scope(ScopeId::ROOT, || {
            let app_data = Signal::new(AppData::default());
            let workspace = Signal::new(Workspace {
                tabs: vec![Tab::blank(1)],
                active_tab_id: 1,
                next_tab_id: 2,
                active_view: AppView::Collections,
                selected_env_index: None,
                sidebar_width: 272.0,
                response_height: 320.0,
                save_requests: 0,
                send_requests: 0,
                selected_folder: None,
                focus_variable: None,
            });
            let clients = Signal::new(Clients::default());
            let jar = Arc::new(CookieJar::new());

            let missing = data(vec!["/nonexistent/ca.pem".into()]);
            open_loaded(missing.clone(), jar.clone(), app_data, workspace, clients);
            assert_eq!(app_data.peek().network, missing.network);
            let refusal = clients.peek().refusal().map(str::to_string);
            assert!(refusal.unwrap().contains("/nonexistent/ca.pem"));

            // A folder whose settings work sends again.
            open_loaded(data(vec![]), jar, app_data, workspace, clients);
            assert_eq!(clients.peek().refusal(), None);
        });
    }
}
