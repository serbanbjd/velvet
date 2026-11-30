use crate::engine::models::RequestScripts;
use crate::icons::*;
use crate::links::{open_external, SCRIPTING_DOCS_URL};
use crate::theme;
use dioxus::prelude::*;

/// Replaces smart quotes that macOS text substitution inserts while typing,
/// which Rhai would read as unknown characters.
fn straighten_quotes(raw: &str) -> String {
    raw.replace(['\u{201C}', '\u{201D}'], "\"")
        .replace(['\u{2018}', '\u{2019}'], "'")
}

const PRE_PLACEHOLDER: &str = "// Runs before the request is sent, e.g.\n\
req.set_header(\"X-Request-Time\", unix_time());\n\
env.set(\"nonce\", uuid());";

const POST_PLACEHOLDER: &str = "// Runs after the response arrives, e.g.\n\
test(\"status is 200\", res.status == 200);\n\
env.set(\"token\", res.json().token);";

/// Pre-request and post-response scripts, for a request's Scripts tab and
/// a collection's Scripts page. `id` keeps each textarea's DOM id unique
/// (a tab id or a collection index), so switching between requests
/// remounts the editors with the other request's scripts.
#[component]
pub fn ScriptEditor(
    id: String,
    scripts: RequestScripts,
    on_change: EventHandler<RequestScripts>,
    /// Shown above the editors, e.g. that the collection's scripts run first.
    note: Option<Element>,
) -> Element {
    let sections = [
        (
            "pre",
            "Before sending",
            "Change the request or set variables. If it fails, the request is not sent.",
            PRE_PLACEHOLDER,
            scripts.pre_request.clone(),
        ),
        (
            "post",
            "After the response",
            "Read the response, set variables and run tests. Results show in the response's Tests tab.",
            POST_PLACEHOLDER,
            scripts.post_response.clone(),
        ),
    ];
    rsx! {
        div { class: "flex flex-col gap-5",
            div { class: "flex items-center justify-between gap-4",
                p { class: "text-sm text-slate-400",
                    "Scripts are written in "
                    span { class: "font-semibold text-slate-200", "Rhai" }
                    ", with "
                    code { class: "font-mono text-slate-200", "req" }
                    ", "
                    code { class: "font-mono text-slate-200", "res" }
                    ", "
                    code { class: "font-mono text-slate-200", "env" }
                    ", "
                    code { class: "font-mono text-slate-200", "collection" }
                    " and "
                    code { class: "font-mono text-slate-200", "vars" }
                    "."
                }
                button {
                    class: theme::BUTTON_GHOST,
                    onclick: move |_| open_external(SCRIPTING_DOCS_URL),
                    ExternalLink { size: 14 }
                    "Scripting guide"
                }
            }
            {note}
            for (which, title, help, placeholder, source) in sections {
                {
                    let scripts = scripts.clone();
                    rsx! {
                        div { key: "{which}-{id}", class: "flex flex-col gap-2",
                            div { class: "flex items-baseline gap-3",
                                span { class: theme::SECTION_LABEL, "{title}" }
                                span { class: "text-xs text-slate-500", "{help}" }
                            }
                            textarea {
                                id: "script-{which}-{id}",
                                autocorrect: "off",
                                autocapitalize: "off",
                                spellcheck: false,
                                class: "min-h-40 h-48 resize-y rounded-lg border border-edge bg-canvas px-4 py-3 font-mono text-[13px] leading-relaxed text-slate-200 placeholder:text-slate-600 outline-none transition-colors focus:border-accent focus:ring-2 focus:ring-accent/20",
                                placeholder: "{placeholder}",
                                value: "{source}",
                                oninput: move |evt| {
                                    let text = straighten_quotes(&evt.value());
                                    let mut next = scripts.clone();
                                    if which == "pre" {
                                        next.pre_request = text;
                                    } else {
                                        next.post_response = text;
                                    }
                                    on_change.call(next);
                                },
                            }
                        }
                    }
                }
            }
        }
    }
}
