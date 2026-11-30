use crate::engine::bru::{is_bruno_dir, parse_bruno_dir};
use crate::engine::bruno::{is_bruno_collection, parse_bruno_json};
use crate::engine::collections::add_collection;
use crate::engine::format::parse_json_or_yaml;
use crate::engine::insomnia::{is_insomnia_collection, parse_insomnia};
use crate::engine::models::{AppData, Environment};
use crate::engine::openapi::parse_openapi;
use crate::engine::postman::{is_postman_collection, parse_postman};
use crate::icons::*;
use crate::theme;
use dioxus::html::HasFileData;
use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum ImportMode {
    File,
    Url,
    Raw,
}

#[component]
pub fn ImportModal(on_close: EventHandler<()>) -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let mut import_url = use_signal(String::new);
    let mut import_content = use_signal(String::new);
    let mut error_message = use_signal(|| Option::<String>::None);
    let mut is_loading = use_signal(|| false);
    let mut hovered = use_signal(|| false);
    let mut import_mode = use_signal(|| ImportMode::File);

    let mut finish_import = move |result: Result<(_, Vec<Environment>), String>| match result {
        Ok((collection, environments)) => {
            let mut data = app_data.write();
            add_collection(&mut data.collections, collection);
            data.environments.extend(environments);
            drop(data);
            on_close.call(());
        }
        Err(e) => {
            error_message.set(Some(e));
        }
    };

    let mut handle_import = move |content: String, url: Option<String>| {
        // Sniff the format from a JSON-or-YAML parse of the content so
        // Postman/Insomnia collections authored as YAML (e.g. Insomnia v5's
        // default export) are routed to their own parser instead of falling
        // through to the OpenAPI importer.
        let result: Result<(_, Vec<Environment>), String> =
            if let Ok(v) = parse_json_or_yaml(&content) {
                if is_postman_collection(&v) {
                    parse_postman(&content)
                        .map(|c| (c, Vec::new()))
                        .map_err(|e| format!("Failed to parse Postman collection: {}", e))
                } else if is_insomnia_collection(&v) {
                    parse_insomnia(&content)
                        .map_err(|e| format!("Failed to parse Insomnia collection: {}", e))
                } else if is_bruno_collection(&v) {
                    parse_bruno_json(&content)
                        .map_err(|e| format!("Failed to parse Bruno collection: {}", e))
                } else {
                    parse_openapi(&content, url)
                        .map(|c| (c, Vec::new()))
                        .map_err(|e| format!("Failed to parse OpenAPI: {}", e))
                }
            } else {
                parse_openapi(&content, url)
                    .map(|c| (c, Vec::new()))
                    .map_err(|e| format!("Failed to parse: {}", e))
            };
        finish_import(result);
    };

    // Bruno keeps a collection as a folder of `.bru` files, which the file
    // picker can't select.
    let import_bruno_folder = move |_| async move {
        let Some(handle) = rfd::AsyncFileDialog::new()
            .set_title("Import Bruno Collection Folder")
            .pick_folder()
            .await
        else {
            return;
        };
        let dir = handle.path().to_path_buf();
        if !is_bruno_dir(&dir) {
            error_message.set(Some(format!(
                "{} is not a Bruno collection: it has no bruno.json",
                dir.display()
            )));
            return;
        }
        is_loading.set(true);
        error_message.set(None);
        let parsed = tokio::task::spawn_blocking(move || parse_bruno_dir(&dir))
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r);
        is_loading.set(false);
        finish_import(parsed.map_err(|e| format!("Failed to read Bruno collection: {}", e)));
    };

    let mut fetch_and_import = move |_| {
        let url = import_url.read().clone();
        if url.is_empty() {
            error_message.set(Some("Please enter a URL".to_string()));
            return;
        }

        is_loading.set(true);
        error_message.set(None);

        let url_clone = url.clone();
        spawn(async move {
            match reqwest::get(&url_clone).await {
                Ok(resp) => match resp.text().await {
                    Ok(text) => {
                        handle_import(text, Some(url_clone));
                    }
                    Err(e) => {
                        error_message.set(Some(format!("Failed to read response: {}", e)));
                    }
                },
                Err(e) => {
                    error_message.set(Some(format!("Failed to fetch URL: {}", e)));
                }
            }
            is_loading.set(false);
        });
    };

    let mode = *import_mode.read();
    let tab_class = |active: bool| {
        if active {
            "flex items-center gap-2 px-1 pb-3 -mb-px border-b-2 border-accent text-accent-ink text-sm font-medium"
        } else {
            "flex items-center gap-2 px-1 pb-3 -mb-px border-b-2 border-transparent text-slate-400 hover:text-slate-200 text-sm font-medium transition-colors"
        }
    };

    rsx! {
        div {
            class: theme::MODAL_BACKDROP,
            onclick: move |_| on_close.call(()),
            div {
                class: "{theme::MODAL_PANEL} max-w-xl",
                onclick: move |e| e.stop_propagation(),

                // Header
                div { class: "px-6 py-4 border-b border-edge flex items-center justify-between",
                    div { class: "flex items-center gap-3",
                        div { class: "size-8 rounded-lg bg-accent/15 text-accent flex items-center justify-center",
                            Upload { size: 18 }
                        }
                        h3 { class: "font-semibold text-base text-slate-100", "Import Collection" }
                    }
                    button {
                        class: theme::ICON_BUTTON,
                        onclick: move |_| on_close.call(()),
                        X { size: 18 }
                    }
                }

                // Source tabs
                div { class: "flex gap-6 px-6 pt-3 border-b border-edge",
                    button {
                        class: tab_class(mode == ImportMode::File),
                        onclick: move |_| { import_mode.set(ImportMode::File); error_message.set(None); },
                        File { size: 16 }
                        "File"
                    }
                    button {
                        class: tab_class(mode == ImportMode::Url),
                        onclick: move |_| { import_mode.set(ImportMode::Url); error_message.set(None); },
                        Link { size: 16 }
                        "URL"
                    }
                    button {
                        class: tab_class(mode == ImportMode::Raw),
                        onclick: move |_| { import_mode.set(ImportMode::Raw); error_message.set(None); },
                        CodeIcon { size: 16 }
                        "Raw Text"
                    }
                }

                // Body
                div { class: "p-6 flex flex-col gap-4",
                    match mode {
                        ImportMode::File => rsx! {
                            div {
                                class: format!(
                                    "relative border-2 border-dashed rounded-xl px-8 py-10 flex flex-col items-center justify-center gap-3 transition-colors group {}",
                                    if *hovered.read() { "border-accent bg-accent/10" } else { "border-edge hover:border-accent/50 bg-panel" }
                                ),
                                ondragover: move |e| {
                                    e.prevent_default();
                                    hovered.set(true);
                                },
                                ondragleave: move |_| hovered.set(false),
                                ondrop: move |e| async move {
                                    e.prevent_default();
                                    hovered.set(false);
                                    for file in e.files() {
                                        if let Ok(contents) = file.read_string().await {
                                            handle_import(contents, None);
                                        }
                                    }
                                },

                                // Hidden file input
                                input {
                                    r#type: "file",
                                    accept: ".json,.yaml,.yml",
                                    multiple: false,
                                    class: "hidden",
                                    id: "file-upload",
                                    onchange: move |e| async move {
                                        for file in e.files() {
                                            if let Ok(contents) = file.read_string().await {
                                                handle_import(contents, None);
                                            }
                                        }
                                    }
                                }

                                label {
                                    r#for: "file-upload",
                                    class: "flex flex-col items-center justify-center gap-3 cursor-pointer text-center",
                                    div { class: "size-14 rounded-full bg-accent/15 text-accent flex items-center justify-center group-hover:scale-105 transition-transform",
                                        CloudUpload { size: 26 }
                                    }
                                    p { class: "text-base font-semibold text-slate-100", "Drag and drop a file here" }
                                    p { class: "text-sm text-slate-400",
                                        "or "
                                        span { class: "text-accent-ink hover:underline", "browse your computer" }
                                    }
                                    p { class: "text-xs text-slate-500 max-w-sm leading-relaxed",
                                        "Supported: OpenAPI JSON / YAML, Postman Collection v2.1, Insomnia v4 / v5 export, Bruno JSON export"
                                    }
                                }
                            }
                            div { class: "flex items-center justify-between gap-4 rounded-lg border border-edge bg-panel px-4 py-3",
                                div { class: "flex flex-col gap-0.5",
                                    span { class: "text-sm font-medium text-slate-200", "Bruno collection folder" }
                                    span { class: "text-xs text-slate-500", "Pick the folder that holds bruno.json and your .bru files." }
                                }
                                button {
                                    class: "{theme::BUTTON_SECONDARY} shrink-0",
                                    disabled: *is_loading.read(),
                                    onclick: import_bruno_folder,
                                    FolderOpen { size: 16 }
                                    if *is_loading.read() { "Reading…" } else { "Choose Folder" }
                                }
                            }
                        },
                        ImportMode::Url => rsx! {
                            label { class: "flex flex-col gap-2",
                                span { class: theme::SECTION_LABEL, "Collection or spec URL" }
                                input {
                                    autocorrect: "off",
                                    autocapitalize: "off",
                                    spellcheck: false,
                                    autofocus: true,
                                    class: "{theme::INPUT_MONO} py-2.5",
                                    placeholder: "https://api.example.com/openapi.json",
                                    r#type: "text",
                                    value: "{import_url}",
                                    oninput: move |e| import_url.set(e.value()),
                                    onkeydown: move |e| {
                                        if e.key() == Key::Enter {
                                            fetch_and_import(());
                                        }
                                    }
                                }
                                span { class: "text-xs text-slate-500", "Collections imported from a URL can be refreshed later from the folder menu." }
                            }
                        },
                        ImportMode::Raw => rsx! {
                            label { class: "flex flex-col gap-2",
                                span { class: theme::SECTION_LABEL, "Paste collection content" }
                                textarea {
                                    autocorrect: "off",
                                    autocapitalize: "off",
                                    spellcheck: false,
                                    autofocus: true,
                                    class: "{theme::INPUT_MONO} min-h-[220px] resize-y text-[13px]",
                                    placeholder: "Paste OpenAPI, Postman, Insomnia or Bruno collection JSON / YAML…",
                                    value: "{import_content}",
                                    oninput: move |e| import_content.set(e.value())
                                }
                            }
                        },
                    }

                    if let Some(error) = error_message.read().as_ref() {
                        div { class: "flex items-start gap-2 text-rose-300 text-sm bg-rose-500/10 px-3 py-2.5 rounded-lg border border-rose-500/30",
                            AlertCircle { size: 16, class: "shrink-0 mt-0.5" }
                            span { "{error}" }
                        }
                    }
                }

                // Footer
                div { class: "px-6 py-4 border-t border-edge flex justify-end gap-3 bg-panel",
                    button {
                        class: theme::BUTTON_GHOST,
                        onclick: move |_| on_close.call(()),
                        "Cancel"
                    }
                    if mode != ImportMode::File {
                        button {
                            class: theme::BUTTON_PRIMARY,
                            disabled: *is_loading.read(),
                            onclick: move |_| {
                                if mode == ImportMode::Raw {
                                    let content = import_content.read().clone();
                                    if content.trim().is_empty() {
                                        error_message.set(Some("Paste a collection first".to_string()));
                                    } else {
                                        handle_import(content, None);
                                    }
                                } else {
                                    fetch_and_import(());
                                }
                            },
                            if *is_loading.read() {
                                span { class: "size-4 rounded-full border-2 border-white/30 border-t-white animate-spin" }
                                "Importing…"
                            } else {
                                "Import"
                            }
                        }
                    }
                }
            }
        }
    }
}
