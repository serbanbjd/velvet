use dioxus::prelude::*;
use crate::icons::*;
use crate::theme;

#[component]
pub fn EnvironmentModal(on_close: EventHandler<()>, on_create: EventHandler<String>) -> Element {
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
            class: theme::MODAL_BACKDROP,
            onclick: move |_| on_close.call(()),
            div {
                class: "{theme::MODAL_PANEL} max-w-md",
                onclick: move |e| e.stop_propagation(),
                
                // Header
                div { class: "px-6 py-4 border-b border-edge flex items-center justify-between",
                    div { class: "flex items-center gap-3",
                        div { class: "size-8 rounded-lg bg-accent/15 text-accent flex items-center justify-center", Layers { size: 18 } }
                        h3 { class: "font-semibold text-base text-slate-100", "New Environment" }
                    }
                    button {
                        class: theme::ICON_BUTTON,
                        onclick: move |_| on_close.call(()),
                        X { size: 18 }
                    }
                }

                // Body
                div { class: "p-6 flex flex-col gap-4",
                    div { class: "flex flex-col gap-2",
                        label { class: theme::SECTION_LABEL, "Environment Name" }
                        input {
                            autocorrect: "off",
                            autocapitalize: "off",
                            spellcheck: false,
                            class: "w-full {theme::INPUT} py-2.5",
                            placeholder: "Enter environment name...",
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
                div { class: "px-6 py-4 bg-panel border-t border-edge flex justify-end gap-3",
                    button {
                        class: theme::BUTTON_GHOST,
                        onclick: move |_| on_close.call(()),
                        "Cancel"
                    }
                    button {
                        class: theme::BUTTON_PRIMARY,
                        onclick: handle_submit,
                        Check { size: 16 }
                        "Create Environment"
                    }
                }
            }
        }
    }
}
