use crate::components::workbench::update_active;
use crate::engine::curl::{looks_like_curl, parse_curl};
use crate::engine::models::{
    params_from_url, split_url, sync_path_params, HttpMethod, RequestKind, Workspace,
};
use crate::engine::snippet::SnippetLanguage;
use crate::engine::websocket::WsState;
use crate::icons::*;
use crate::theme;
use dioxus::document::eval;
use dioxus::prelude::*;

/// Puts `url` in the URL input itself. Needed after a curl paste whose URL
/// is the one the request already had: the `value` binding doesn't change,
/// so the input would keep the pasted command.
fn set_url_input(tab_id: usize, url: &str) {
    let url = serde_json::to_string(url).unwrap_or_default();
    let _ = eval(&format!(
        "const i = document.getElementById('url-input-{tab_id}'); if (i) i.value = {url};"
    ));
}

/// Keeps the highlighted overlay behind the URL input scrolled with it.
fn sync_url_overlay(tab_id: usize) {
    let _ = eval(&format!(
        "const i = document.getElementById('url-input-{tab_id}'); const o = document.getElementById('url-overlay-{tab_id}'); if (i && o) o.scrollLeft = i.scrollLeft;"
    ));
}

/// How many characters an edit from `before` to `after` put in: one for a
/// typed key, more for a paste, whatever the paste replaced.
fn inserted_chars(before: &str, after: &str) -> usize {
    let prefix = before
        .chars()
        .zip(after.chars())
        .take_while(|(a, b)| a == b)
        .count();
    let before_rest: Vec<char> = before.chars().skip(prefix).collect();
    let after_rest: Vec<char> = after.chars().skip(prefix).collect();
    let suffix = before_rest
        .iter()
        .rev()
        .zip(after_rest.iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    after_rest.len() - suffix
}

/// The request bar: method, URL (with `{{variables}}` highlighted by
/// `url_html`, drawn behind a transparent input), Send (Cancel while the
/// request runs), "Copy as code" and Save. Pasting a curl command into the
/// URL fills in the whole request.
///
/// A WebSocket request (`ws_state` is set) shows `WS` as its method and
/// Connect / Disconnect instead of Send; `on_send` connects and
/// `on_cancel` disconnects.
#[component]
pub fn UrlBar(
    tab_id: usize,
    method: HttpMethod,
    url: String,
    url_html: String,
    is_loading: bool,
    ws_state: Option<WsState>,
    is_saved: bool,
    just_saved: bool,
    on_send: Callback<()>,
    on_cancel: Callback<()>,
    on_save: Callback<()>,
    on_copy_as: Callback<SnippetLanguage>,
) -> Element {
    let workspace = use_context::<Signal<Workspace>>();
    let mut code_menu_open = use_signal(|| false);
    let mut copied = use_signal(|| false);
    // Why the last pasted curl command could not be read.
    let mut curl_error = use_signal(|| None::<String>);
    // The URL before this edit: a curl command is converted only when it
    // arrives in one go (a paste), not while it's being typed.
    let previous = url.clone();
    let is_websocket = ws_state.is_some();
    let (method_value, method_text, method_bg) = if is_websocket {
        ("WS", theme::WEBSOCKET_TEXT, theme::WEBSOCKET_BG)
    } else {
        (
            theme::method_label(&method),
            theme::method_text_class(&method),
            theme::method_bg_class(&method),
        )
    };
    rsx! {
        if let Some(error) = curl_error.read().clone() {
            div { class: "px-5 pt-3 -mb-2 text-xs text-rose-400", "{error}" }
        }
        div { class: "flex items-stretch gap-2 px-5 pt-4 pb-3",
            div { class: "flex-1 flex items-stretch h-10 min-w-0 rounded-lg border border-edge bg-raised transition-colors focus-within:border-accent focus-within:ring-2 focus-within:ring-accent/20",
                div { class: "relative shrink-0 border-r border-edge rounded-l-lg {method_bg}",
                    select {
                        class: "h-full appearance-none bg-transparent pl-3 pr-8 font-mono text-sm font-bold outline-none cursor-pointer {method_text}",
                        value: method_value,
                        onchange: move |evt| {
                            if evt.value() == "WS" {
                                update_active(workspace, |t| t.request.kind = RequestKind::WebSocket);
                                return;
                            }
                            // Leaving WebSocket closes its connection.
                            if ws_state.is_some_and(|s| s != WsState::Disconnected) {
                                on_cancel.call(());
                            }
                            update_active(workspace, |t| {
                                t.request.kind = RequestKind::Http;
                                t.request.method = match evt.value().as_str() {
                                    "GET" => HttpMethod::GET,
                                    "POST" => HttpMethod::POST,
                                    "PUT" => HttpMethod::PUT,
                                    "DELETE" => HttpMethod::DELETE,
                                    "PATCH" => HttpMethod::PATCH,
                                    "HEAD" => HttpMethod::HEAD,
                                    "OPTIONS" => HttpMethod::OPTIONS,
                                    _ => HttpMethod::GET,
                                };
                            });
                        },
                        for m in ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"] {
                            // `selected` too: a fresh select (one per tab) gets its
                            // value before its options exist.
                            option { key: "{m}", value: "{m}", selected: m == method_value, class: "bg-raised text-slate-200", "{m}" }
                        }
                        option { key: "WS", value: "WS", selected: is_websocket, class: "bg-raised text-slate-200", title: "WebSocket", "WS" }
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
                        placeholder: if is_websocket { "Enter a WebSocket URL, e.g. wss://{{{{host}}}}/socket" } else { "Enter a URL, e.g. {{{{base_url}}}}/users" },
                        value: "{url}",
                        oninput: move |evt| {
                            let new_url = evt.value();
                            let pasted = inserted_chars(&previous, &new_url) > 1;
                            if pasted && looks_like_curl(&new_url) {
                                match parse_curl(&new_url) {
                                    Ok(parsed) => {
                                        curl_error.set(None);
                                        update_active(workspace, |t| {
                                            let req = &mut t.request;
                                            // A saved or named request keeps its name.
                                            if req.name == "Untitled Request" {
                                                req.name = parsed.name.clone();
                                            }
                                            req.method = parsed.method.clone();
                                            req.path_params = sync_path_params(&parsed.url, &[]);
                                            req.url = parsed.url.clone();
                                            req.params = parsed.params.clone();
                                            req.headers = parsed.headers.clone();
                                            req.body = parsed.body.clone();
                                            req.auth = parsed.auth.clone();
                                        });
                                        set_url_input(tab_id, &parsed.url);
                                        sync_url_overlay(tab_id);
                                        return;
                                    }
                                    // Still typing, or not something we can read: keep
                                    // the text as the URL and say why.
                                    Err(e) => curl_error.set(Some(format!("Couldn't read this curl command: {e}"))),
                                }
                            } else {
                                curl_error.set(None);
                            }
                            let (_, new_params) = split_url(&new_url);
                            update_active(workspace, |t| {
                                t.request.path_params = sync_path_params(&new_url, &t.request.path_params);
                                t.request.url = new_url;
                                t.request.params = params_from_url(&t.request.params, new_params);
                            });
                            sync_url_overlay(tab_id);
                        },
                        onkeydown: move |evt| {
                            // Enter connects a WebSocket, but doesn't send its message.
                            if evt.key() == Key::Enter && ws_state != Some(WsState::Connected) {
                                on_send.call(());
                            }
                        },
                        onkeyup: move |_| sync_url_overlay(tab_id),
                        onscroll: move |_| sync_url_overlay(tab_id),
                        onclick: move |_| sync_url_overlay(tab_id),
                    }
                }
            }

            match ws_state {
                Some(WsState::Disconnected) => rsx! {
                    button {
                        class: "{theme::BUTTON_PRIMARY} h-10 px-5 min-w-[128px]",
                        title: "Open the connection (Enter)",
                        onclick: move |_| on_send.call(()),
                        "Connect"
                        Plug { size: 16 }
                    }
                },
                Some(WsState::Connected) => rsx! {
                    button {
                        class: "{theme::BUTTON_SECONDARY} h-10 px-5 min-w-[128px] hover:!border-rose-500/50 hover:!text-rose-300",
                        title: "Close the connection",
                        onclick: move |_| on_cancel.call(()),
                        "Disconnect"
                        Unplug { size: 16 }
                    }
                },
                Some(state) => rsx! {
                    button {
                        class: "{theme::BUTTON_SECONDARY} h-10 px-5 min-w-[128px]",
                        title: "Stop connecting",
                        onclick: move |_| on_cancel.call(()),
                        span { class: "size-4 rounded-full border-2 border-slate-500/40 border-t-slate-200 animate-spin" }
                        if state == WsState::Closing { "Closing" } else { "Cancel" }
                    }
                },
                None => rsx! {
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
                },
            }

            if !is_websocket {
                div { class: "relative",
                    button {
                        class: "{theme::BUTTON_SECONDARY} h-10 !px-3",
                        title: "Copy as code: cURL, JavaScript, Python or Rust",
                        onclick: move |_| {
                            let open = *code_menu_open.read();
                            code_menu_open.set(!open);
                        },
                        if *copied.read() {
                            Check { size: 16, class: "text-emerald-400" }
                        } else {
                            CodeIcon { size: 16 }
                        }
                    }
                    if *code_menu_open.read() {
                        div {
                            class: "fixed inset-0 z-40",
                            onclick: move |_| code_menu_open.set(false),
                        }
                        div { class: "{theme::MENU} absolute right-0 top-full mt-1 z-50 w-56",
                            div { class: "px-3 pt-1.5 pb-1 {theme::SECTION_LABEL}", "Copy as" }
                            for lang in SnippetLanguage::ALL {
                                button {
                                    key: "{lang.id()}",
                                    class: theme::MENU_ITEM,
                                    onclick: move |_| {
                                        code_menu_open.set(false);
                                        on_copy_as.call(lang);
                                        copied.set(true);
                                        spawn(async move {
                                            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                                            copied.set(false);
                                        });
                                    },
                                    "{lang.label()}"
                                }
                            }
                        }
                    }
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

#[cfg(test)]
mod tests {
    use super::inserted_chars;

    #[test]
    fn counts_what_an_edit_put_in() {
        assert_eq!(inserted_chars("curl h", "curl ht"), 1);
        assert_eq!(inserted_chars("curl ht", "curl h"), 0);
        assert_eq!(inserted_chars("", "curl https://x.dev"), 18);
        // A paste over a longer selected URL.
        assert_eq!(
            inserted_chars(
                "https://api.example.com/v2/organisations/42/members?page=1",
                "curl https://x.dev"
            ),
            18
        );
        // A typed key over a selection.
        assert_eq!(inserted_chars("https://a.dev/abc", "https://a.dev/x"), 1);
    }
}
