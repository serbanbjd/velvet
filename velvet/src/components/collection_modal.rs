use dioxus::prelude::*;
use crate::icons::*;

#[component]
pub fn CollectionModal(
    on_close: EventHandler<()>, 
    on_create: EventHandler<String>,
    #[props(default = "New Collection".to_string())] title: String,
    #[props(default = "Create Collection".to_string())] button_label: String,
) -> Element {
    let mut name = use_signal(|| String::new());

    let handle_submit = move |_: MouseEvent| {
        let trimmed_name = name.read().trim().to_string();
        if !trimmed_name.is_empty() {
            on_create.call(trimmed_name);
            on_close.call(());
        }
    };

    rsx! {
        div {
            class: "fixed inset-0 bg-slate-900/80 backdrop-blur-sm z-[60] flex items-center justify-center p-4",
            onclick: move |_| on_close.call(()),
            div {
                class: "bg-slate-800 border border-slate-700 w-full max-w-md rounded-xl shadow-2xl overflow-hidden flex flex-col",
                onclick: move |e| e.stop_propagation(),
                
                // Header
                div { class: "p-4 border-b border-slate-700 flex items-center justify-between bg-slate-800/50",
                    div { class: "flex items-center gap-2",
                        FolderPlus { size: 20, class: "text-blue-500" }
                        h3 { class: "font-bold text-sm text-slate-100", "{title}" }
                    }
                    button {
                        class: "text-slate-400 hover:text-white transition-colors",
                        onclick: move |_| on_close.call(()),
                        X { size: 20 }
                    }
                }

                // Body
                div { class: "p-6 flex flex-col gap-4",
                    div { class: "flex flex-col gap-2",
                        label { class: "text-xs font-semibold text-slate-400 uppercase tracking-wider", "Name" }
                        input {
                            autocorrect: "off",
                            autocapitalize: "off",
                            spellcheck: false,
                            class: "w-full bg-slate-700 border border-slate-600 text-white text-sm rounded-lg px-3 py-2.5 focus:outline-none focus:border-blue-500 focus:ring-1 focus:ring-blue-500 placeholder:text-slate-500",
                            placeholder: "Enter name...",
                            autofocus: true,
                            value: "{name}",
                            oninput: move |evt| name.set(evt.value()),
                            onkeydown: move |evt| {
                                if evt.key() == Key::Enter {
                                    let trimmed_name = name.read().trim().to_string();
                                    if !trimmed_name.is_empty() {
                                        on_create.call(trimmed_name);
                                        on_close.call(());
                                    }
                                } else if evt.key() == Key::Escape {
                                    on_close.call(());
                                }
                            }
                        }
                    }
                }

                // Footer
                div { class: "p-4 bg-slate-800/50 border-t border-slate-700 flex justify-end gap-3",
                    button {
                        class: "px-4 py-2 text-sm font-medium text-slate-400 hover:text-slate-200 transition-colors",
                        onclick: move |_| on_close.call(()),
                        "Cancel"
                    }
                    button {
                        class: "px-6 py-2 bg-blue-600 hover:bg-blue-500 text-white rounded-lg text-sm font-bold transition-all flex items-center gap-2",
                        onclick: handle_submit,
                        Check { size: 16 }
                        "{button_label}"
                    }
                }
            }
        }
    }
}
