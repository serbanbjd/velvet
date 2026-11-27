use crate::engine::models::AppData;
use crate::engine::persistence::{
    data_dir, has_app_data, is_default_data_dir, reveal_in_file_manager, set_data_dir,
};
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;
use std::path::PathBuf;

/// Settings menu section showing where Velvet keeps its data, with buttons
/// to open that folder and to move the data somewhere else (a synced or
/// backed-up folder). A folder that already holds Velvet data is handed to
/// `conflict` so the menu can ask which data to keep.
#[component]
pub fn DataFolderSettings(
    conflict: Signal<Option<PathBuf>>,
    on_close_menu: EventHandler<()>,
) -> Element {
    let app_data = use_context::<Signal<AppData>>();
    let mut message: Signal<Option<Result<String, String>>> = use_signal(|| None);

    let current = data_dir();
    let shown = current
        .as_ref()
        .map(|d| d.display().to_string())
        .unwrap_or_else(|| "Unavailable".to_string());
    let is_default = is_default_data_dir();

    let change = move |_| {
        spawn(async move {
            let Some(handle) = rfd::AsyncFileDialog::new()
                .set_title("Choose where Velvet keeps its data")
                .pick_folder()
                .await
            else {
                return;
            };
            let picked = handle.path().to_path_buf();
            if Some(&picked) == data_dir().as_ref() {
                return;
            }
            if has_app_data(&picked) {
                on_close_menu.call(());
                conflict.set(Some(picked));
                return;
            }
            let data = app_data.read().clone();
            message.set(Some(match set_data_dir(&picked, Some(&data)) {
                Ok(()) => Ok("Moved. The previous folder still has a copy.".to_string()),
                Err(err) => Err(format!("Couldn't use that folder: {err}")),
            }));
        });
    };

    rsx! {
        div { class: "border-t border-edge mt-1 px-3 pt-2.5 pb-2 flex flex-col gap-2",
            div { class: "flex items-center gap-2",
                span { class: theme::SECTION_LABEL, "Data folder" }
                if is_default {
                    span { class: "px-1.5 py-px rounded bg-canvas border border-edge text-[10px] text-slate-500", "Default" }
                }
            }
            p { class: "font-mono text-[11px] leading-snug text-slate-300 break-all select-text", title: "Collections, environments and history are saved here", "{shown}" }
            div { class: "flex items-center gap-1.5",
                button {
                    class: "flex-1 inline-flex items-center justify-center gap-1.5 rounded-md border border-edge bg-canvas hover:bg-hover px-2 py-1.5 text-xs font-medium text-slate-300 transition-colors",
                    disabled: current.is_none(),
                    onclick: move |_| {
                        if let Some(dir) = data_dir() {
                            if let Err(err) = reveal_in_file_manager(&dir) {
                                message.set(Some(Err(format!("Couldn't open the folder: {err}"))));
                            }
                        }
                    },
                    FolderOpen { size: 13 }
                    "Open"
                }
                button {
                    class: "flex-1 inline-flex items-center justify-center gap-1.5 rounded-md border border-accent/40 bg-accent/15 hover:bg-accent/25 px-2 py-1.5 text-xs font-semibold text-accent-ink transition-colors",
                    onclick: change,
                    FolderInput { size: 13 }
                    "Change…"
                }
            }
            match message.read().clone() {
                Some(Ok(text)) => rsx! { p { class: "flex items-start gap-1.5 text-[11px] text-emerald-400", Check { size: 12, class: "mt-px shrink-0" } "{text}" } },
                Some(Err(text)) => rsx! { p { class: "flex items-start gap-1.5 text-[11px] text-rose-300", AlertCircle { size: 12, class: "mt-px shrink-0" } "{text}" } },
                None => rsx! {
                    p { class: "text-[11px] leading-snug text-slate-500",
                        "Pick a synced or backed-up folder to keep your data safe. Each launch also keeps a copy in "
                        span { class: "font-mono", "backups/" }
                        " (last 10)."
                    }
                },
            }
        }
    }
}
