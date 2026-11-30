use crate::components::workbench::update_active;
use crate::engine::models::{split_url, sync_path_params, HttpMethod, Workspace};
use crate::icons::*;
use crate::theme;
use dioxus::document::eval;
use dioxus::prelude::*;

/// Keeps the highlighted overlay behind the URL input scrolled with it.
fn sync_url_overlay(tab_id: usize) {
    let _ = eval(&format!(
        "const i = document.getElementById('url-input-{tab_id}'); const o = document.getElementById('url-overlay-{tab_id}'); if (i && o) o.scrollLeft = i.scrollLeft;"
    ));
}

/// The request bar: method, URL (with `{{variables}}` highlighted by
/// `url_html`, drawn behind a transparent input), Send (Cancel while the
/// request runs) and Save.
#[component]
pub fn UrlBar(
    tab_id: usize,
    method: HttpMethod,
    url: String,
    url_html: String,
    is_loading: bool,
    is_saved: bool,
    just_saved: bool,
    on_send: Callback<()>,
    on_cancel: Callback<()>,
    on_save: Callback<()>,
) -> Element {
    let workspace = use_context::<Signal<Workspace>>();
    let method_value = theme::method_label(&method);
    let method_text = theme::method_text_class(&method);
    let method_bg = theme::method_bg_class(&method);
    rsx! {
        div { class: "flex items-stretch gap-2 px-5 pt-4 pb-3",
            div { class: "flex-1 flex items-stretch h-10 min-w-0 rounded-lg border border-edge bg-raised transition-colors focus-within:border-accent focus-within:ring-2 focus-within:ring-accent/20",
                div { class: "relative shrink-0 border-r border-edge rounded-l-lg {method_bg}",
                    select {
                        class: "h-full appearance-none bg-transparent pl-3 pr-8 font-mono text-sm font-bold outline-none cursor-pointer {method_text}",
                        value: method_value,
                        onchange: move |evt| {
                            update_active(workspace, |t| {
                                t.request.method = match evt.value().as_str() {
                                    "GET" => HttpMethod::GET,
                                    "POST" => HttpMethod::POST,
                                    "PUT" => HttpMethod::PUT,
                                    "DELETE" => HttpMethod::DELETE,
                                    "PATCH" => HttpMethod::PATCH,
                                    _ => HttpMethod::GET,
                                };
                            });
                        },
                        for m in ["GET", "POST", "PUT", "PATCH", "DELETE"] {
                            option { key: "{m}", value: "{m}", class: "bg-raised text-slate-200", "{m}" }
                        }
                    }
                    ChevronDown { size: 14, class: "absolute right-2.5 top-1/2 -translate-y-1/2 pointer-events-none {method_text}" }
                }
                div { class: "relative flex-1 min-w-0",
                    div {
                        id: "url-overlay-{tab_id}",
                        class: "absolute inset-0 flex items-center px-3 font-mono text-sm text-slate-200 whitespace-pre overflow-hidden pointer-events-none",
                        dangerous_inner_html: "{url_html} "
                    }
                    input {
                        id: "url-input-{tab_id}",
                        autocorrect: "off",
                        autocapitalize: "off",
                        spellcheck: false,
                        class: "absolute inset-0 w-full h-full bg-transparent px-3 font-mono text-sm text-transparent caret-slate-100 placeholder:text-slate-500 outline-none",
                        placeholder: "Enter a URL, e.g. {{{{base_url}}}}/users",
                        value: "{url}",
                        oninput: move |evt| {
                            let new_url = evt.value();
                            let (_, new_params) = split_url(&new_url);
                            update_active(workspace, |t| {
                                t.request.path_params = sync_path_params(&new_url, &t.request.path_params);
                                t.request.url = new_url;
                                t.request.params = new_params;
                            });
                            sync_url_overlay(tab_id);
                        },
                        onkeydown: move |evt| {
                            if evt.key() == Key::Enter {
                                on_send.call(());
                            }
                        },
                        onkeyup: move |_| sync_url_overlay(tab_id),
                        onscroll: move |_| sync_url_overlay(tab_id),
                        onclick: move |_| sync_url_overlay(tab_id),
                    }
                }
            }

            button {
                class: "{theme::BUTTON_PRIMARY} h-10 px-5 min-w-[104px]",
                title: if is_loading { "Stop waiting for this request" } else { "Send (Enter)" },
                onclick: move |_| if is_loading { on_cancel.call(()) } else { on_send.call(()) },
                if is_loading {
                    span { class: "size-4 rounded-full border-2 border-white/30 border-t-white animate-spin" }
                    "Cancel"
                } else {
                    "Send"
                    SendIcon { size: 16 }
                }
            }

            button {
                class: "{theme::BUTTON_SECONDARY} h-10",
                title: if is_saved { "Save changes to the collection (Ctrl/Cmd+S)" } else { "Save to a collection (Ctrl/Cmd+S)" },
                onclick: move |_| on_save.call(()),
                if just_saved {
                    "Saved"
                    Check { size: 16, class: "text-emerald-400" }
                } else {
                    "Save"
                    SaveIcon { size: 16 }
                }
            }
        }
    }
}
