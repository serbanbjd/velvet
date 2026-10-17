use dioxus::prelude::*;
use crate::engine::models::Workspace;
use crate::icons::*;
use crate::theme;

#[component]
pub fn TabList(on_new_tab: EventHandler<()>) -> Element {
    let mut workspace = use_context::<Signal<Workspace>>();
    rsx! {
        div { class: "flex items-stretch h-10 shrink-0 border-b border-edge bg-panel",
            div { class: "flex min-w-0 overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden",
                for tab in workspace.read().tabs.iter().cloned() {
                    {
                        let is_selected = workspace.read().active_tab_id == tab.id;
                        let tab_class = if is_selected {
                            "bg-canvas text-slate-100 shadow-[inset_0_2px_0_var(--color-accent)]"
                        } else {
                            "text-slate-400 hover:text-slate-200 hover:bg-raised"
                        };
                        let method_str = theme::method_short(&tab.request.method);
                        let method_class = theme::method_text_class(&tab.request.method);
                        let label = if !tab.request.name.is_empty() && tab.request.name != "Untitled Request" {
                            tab.request.name.clone()
                        } else {
                            tab.collection_ref.as_ref().map(|(_, n)| n.clone()).unwrap_or_else(|| {
                                if tab.request.url.is_empty() { "Untitled Request".to_string() } else { tab.request.url.clone() }
                            })
                        };

                        let tab_id = tab.id;
                        let close_visibility = if is_selected { "opacity-100" } else { "opacity-0 group-hover:opacity-100" };
                        rsx! {
                            div {
                                key: "{tab_id}",
                                class: "group relative flex items-center gap-2 pl-4 pr-2 border-r border-edge cursor-pointer transition-colors {tab_class}",
                                onclick: move |_| {
                                    workspace.write().active_tab_id = tab_id;
                                },
                                // Middle-click closes a tab, like in a browser.
                                onauxclick: move |evt| {
                                    if evt.trigger_button() == Some(dioxus::html::input_data::MouseButton::Auxiliary) {
                                        workspace.write().close_tab(tab_id);
                                    }
                                },
                                span { class: "text-[10px] font-bold tracking-wide {method_class} shrink-0", "{method_str}" }
                                span { class: "truncate max-w-[160px] text-[13px]", "{label}" }
                                button {
                                    class: "shrink-0 rounded p-1 text-slate-500 hover:text-slate-100 hover:bg-hover transition {close_visibility}",
                                    title: "Close tab",
                                    onclick: move |evt| {
                                        evt.stop_propagation();
                                        workspace.write().close_tab(tab_id);
                                    },
                                    X { size: 12 }
                                }
                            }
                        }
                    }
                }
            }
            button {
                class: "shrink-0 px-3 text-slate-400 hover:text-slate-100 hover:bg-raised transition-colors flex items-center",
                title: "New tab",
                onclick: move |_| on_new_tab.call(()),
                Plus { size: 16 }
            }
            div { class: "flex-1" }
        }
    }
}
