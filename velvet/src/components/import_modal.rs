use dioxus::prelude::*;
use dioxus::html::HasFileData;
use crate::icons::*;
use crate::engine::format::parse_json_or_yaml;
use crate::engine::openapi::parse_openapi;
use crate::engine::postman::{is_postman_collection, parse_postman};
use crate::engine::insomnia::{is_insomnia_collection, parse_insomnia};
use crate::engine::models::{AppData, Environment};

#[component]
pub fn ImportModal(on_close: EventHandler<()>) -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let mut import_url = use_signal(|| String::new());
    let mut import_content = use_signal(|| String::new());
    let mut error_message = use_signal(|| Option::<String>::None);
    let mut is_loading = use_signal(|| false);
    let mut hovered = use_signal(|| false);

    let mut handle_import = move |content: String, url: Option<String>| {
        // Sniff the format from a JSON-or-YAML parse of the content so
        // Postman/Insomnia collections authored as YAML (e.g. Insomnia v5's
        // default export) are routed to their own parser instead of falling
        // through to the OpenAPI importer.
        let result: Result<(_, Vec<Environment>), String> = if let Ok(v) = parse_json_or_yaml(&content) {
            if is_postman_collection(&v) {
                parse_postman(&content).map(|c| (c, Vec::new())).map_err(|e| format!("Failed to parse Postman collection: {}", e))
            } else if is_insomnia_collection(&v) {
                parse_insomnia(&content).map_err(|e| format!("Failed to parse Insomnia collection: {}", e))
            } else {
                parse_openapi(&content, url).map(|c| (c, Vec::new())).map_err(|e| format!("Failed to parse OpenAPI: {}", e))
            }
        } else {
            parse_openapi(&content, url).map(|c| (c, Vec::new())).map_err(|e| format!("Failed to parse: {}", e))
        };
        match result {
            Ok((collection, environments)) => {
                let mut data = app_data.write();
                data.collections.push(collection);
                data.environments.extend(environments);
                drop(data);
                on_close.call(());
            }
            Err(e) => {
                error_message.set(Some(e));
            }
        }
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
                Ok(resp) => {
                    match resp.text().await {
                        Ok(text) => {
                            handle_import(text, Some(url_clone));
                        }
                        Err(e) => {
                            error_message.set(Some(format!("Failed to read response: {}", e)));
                        }
                    }
                }
                Err(e) => {
                    error_message.set(Some(format!("Failed to fetch URL: {}", e)));
                }
            }
            is_loading.set(false);
        });
    };

    rsx! {
        div {
            class: "fixed inset-0 bg-slate-900/80 backdrop-blur-sm z-50 flex items-center justify-center p-4",
            onclick: move |_| on_close.call(()),
            div {
                class: "bg-slate-800 border border-slate-700 w-full max-w-lg rounded-xl shadow-2xl overflow-hidden flex flex-col",
                onclick: move |e| e.stop_propagation(),
                
                // Header
                div { class: "p-4 border-b border-slate-700 flex items-center justify-between bg-slate-800/50",
                    div { class: "flex items-center gap-2",
                        Upload { size: 20, class: "text-blue-500" }
                        h3 { class: "font-bold text-sm text-slate-100", "Import Collection" }
                    }
                    button {
                        class: "text-slate-400 hover:text-white transition-colors",
                        onclick: move |_| on_close.call(()),
                        X { size: 20 }
                    }
                }

                // Body
                div { class: "p-6 flex flex-col gap-6",
                    // File Upload
                    div {
                        class: format!(
                            "border-2 border-dashed rounded-lg p-8 flex flex-col items-center justify-center gap-3 transition-colors group cursor-pointer {}",
                            if *hovered.read() { "border-blue-500 bg-blue-500/10" } else { "border-slate-700 hover:border-blue-500/50" }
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
                        onclick: move |_| {
                            // Trigger the hidden file input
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
                            class: "flex flex-col items-center justify-center gap-3 cursor-pointer",
                            Upload { size: 32, class: if *hovered.read() { "text-blue-500" } else { "text-slate-500 group-hover:text-blue-500" } }
                            p { class: "text-xs text-slate-400 text-center",
                                "Drag and drop or "
                                span { class: "text-blue-500 hover:underline", "click to browse" }
                                br {}
                                "OpenAPI "
                                span { class: "text-slate-200", "JSON" }
                                " / "
                                span { class: "text-slate-200", "YAML" }
                                ", Postman "
                                span { class: "text-slate-200", "Collection v2.1" }
                                " or Insomnia "
                                span { class: "text-slate-200", "v4 / v5 export" }
                            }
                        }
                    }

                    // URL Import
                    div { class: "flex flex-col gap-2",
                        label { class: "text-xs font-bold text-slate-500 uppercase tracking-wider", "Import from URL" }
                        div { class: "flex gap-2",
                            input {
                                autocorrect: "off",
                                autocapitalize: "off",
                                spellcheck: false,
                                class: "flex-1 bg-slate-900 border border-slate-700 rounded-lg text-sm px-3 py-2 text-slate-200 focus:ring-1 focus:ring-blue-500 focus:border-blue-500 outline-none",
                                placeholder: "https://api.example.com/openapi.json",
                                r#type: "text",
                                value: "{import_url}",
                                oninput: move |e| import_url.set(e.value())
                            }
                        }
                    }

                    // Raw Content Import
                    div { class: "flex flex-col gap-2",
                        label { class: "text-xs font-bold text-slate-500 uppercase tracking-wider", "Paste Collection Content" }
                        textarea {
                            autocorrect: "off",
                            autocapitalize: "off",
                            spellcheck: false,
                            class: "w-full bg-slate-900 border border-slate-700 rounded-lg text-sm px-3 py-2 text-slate-200 focus:ring-1 focus:ring-blue-500 focus:border-blue-500 outline-none min-h-[120px] font-mono",
                            placeholder: "Paste OpenAPI, Postman, or Insomnia collection JSON / YAML...",
                            value: "{import_content}",
                            oninput: move |e| import_content.set(e.value())
                        }
                    }

                    if let Some(error) = error_message.read().as_ref() {
                        div { class: "text-red-400 text-xs bg-red-400/10 p-2 rounded border border-red-400/20",
                            "{error}"
                        }
                    }
                }

                // Footer
                div { class: "p-4 border-t border-slate-700 flex justify-end gap-3 bg-slate-800/50",
                    button {
                        class: "px-4 py-2 text-sm font-medium text-slate-400 hover:text-slate-200",
                        onclick: move |_| on_close.call(()),
                        "Cancel"
                    }
                    button {
                        class: "bg-blue-600 hover:bg-blue-500 text-white px-5 py-2 rounded-lg text-sm font-bold disabled:opacity-50 flex items-center gap-2",
                        disabled: *is_loading.read(),
                        onclick: move |_| {
                            let content = import_content.read().clone();
                            if !content.is_empty() {
                                handle_import(content, None);
                            } else {
                                fetch_and_import(());
                            }
                        },
                        if *is_loading.read() {
                             "Importing..."
                        } else {
                             "Import"
                        }
                    }
                }
            }
        }
    }
}
