use dioxus::prelude::*;

#[derive(Props, Clone, PartialEq)]
pub struct ModalProps {
    pub is_open: bool,
    pub title: String,
    pub on_close: EventHandler<()>,
    pub children: Element,
}

#[component]
pub fn Modal(props: ModalProps) -> Element {
    let is_open = props.is_open;
    let title = props.title.clone();
    let on_close = props.on_close;
    let children = props.children.clone();

    if !is_open {
        return rsx! { div {} };
    }

    rsx! {
        div { class: "fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/60 backdrop-blur-sm",
            div { class: "bg-slate-900 border border-slate-700 w-full max-w-md rounded-xl shadow-2xl overflow-hidden flex flex-col max-h-full",
                div { class: "p-4 border-b border-slate-700 flex items-center justify-between bg-slate-800/50",
                    h3 { class: "font-bold text-sm text-slate-100", "{title}" }
                    button {
                        class: "text-slate-400 hover:text-white transition-colors",
                        onclick: move |_| on_close.call(()),
                        "✕"
                    }
                }
                div { class: "flex-1 min-h-0 overflow-y-auto w-full",
                    {children}
                }
            }
        }
    }
}
