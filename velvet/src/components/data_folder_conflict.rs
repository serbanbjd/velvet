use crate::engine::models::{AppData, Workspace};
use crate::engine::persistence::{load_app_data_from, set_data_dir};
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;
use std::path::PathBuf;

/// Asked when the newly picked data folder already holds Velvet data: open
/// that data, or replace it with what's open now (after backing it up).
#[component]
pub fn DataFolderConflict(dir: PathBuf, on_close: EventHandler<()>) -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let mut workspace = use_context::<Signal<Workspace>>();
    let mut error: Signal<Option<String>> = use_signal(|| None);
    let shown = dir.display().to_string();

    let use_theirs = {
        let dir = dir.clone();
        move |_| {
            let result = load_app_data_from(&dir)
                .and_then(|loaded| set_data_dir(&dir, None).map(|()| loaded));
            match result {
                Ok(loaded) => {
                    workspace.write().load_from(&loaded);
                    app_data.set(loaded);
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
