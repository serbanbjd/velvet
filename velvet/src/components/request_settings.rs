use crate::components::workbench::update_active;
use crate::engine::models::{RequestSettings, Workspace};
use crate::theme;
use dioxus::prelude::*;

/// The Settings tab: how this request is sent where it differs from the
/// network settings.
#[component]
pub fn RequestSettingsEditor(settings: RequestSettings) -> Element {
    let workspace = use_context::<Signal<Workspace>>();
    let edit = move |change: Box<dyn FnOnce(&mut RequestSettings)>| {
        update_active(workspace, |t| change(&mut t.request.settings));
    };
    let timeout = settings
        .timeout_secs
        .map(|s| s.to_string())
        .unwrap_or_default();

    rsx! {
        div { class: "flex flex-col gap-6 max-w-2xl",
            section { class: "flex flex-col gap-2",
                div { class: theme::SECTION_LABEL, "Timeout" }
                div { class: "flex items-center gap-2",
                    input {
                        class: "{theme::INPUT_MONO} w-28",
                        r#type: "number",
                        min: "0",
                        placeholder: "Default",
                        value: "{timeout}",
                        onchange: move |e| {
                            // Empty, or anything that isn't a whole number, uses the default.
                            let secs = e.value().trim().parse::<u64>().ok().filter(|s| *s > 0);
                            edit(Box::new(move |s| s.timeout_secs = secs));
                        },
                    }
                    span { class: "text-sm text-slate-400", "seconds" }
                }
                p { class: "text-xs text-slate-500",
                    "How long the whole request may take, from connecting to the last byte of the response. Empty uses the timeout in Network settings."
                }
            }
            Toggle {
                label: "Follow redirects",
                help: "Follow 3xx responses to their Location (up to 10). Off shows the redirect itself.",
                checked: settings.follow_redirects,
                on_change: move |on: bool| edit(Box::new(move |s| s.follow_redirects = on)),
            }
            Toggle {
                label: "Check TLS certificates",
                help: "Refuse servers whose certificate isn't valid for them. Turn off for a local server with a self-signed certificate; the connection is still encrypted but anyone in between could read it.",
                checked: settings.verify_tls,
                on_change: move |on: bool| edit(Box::new(move |s| s.verify_tls = on)),
            }
            Toggle {
                label: "HTTP/1.1 only",
                help: "Velvet offers HTTP/2 to HTTPS servers and uses it when they agree. Turn on for a server whose HTTP/2 misbehaves.",
                checked: settings.http1_only,
                on_change: move |on: bool| edit(Box::new(move |s| s.http1_only = on)),
            }
        }
    }
}

#[component]
fn Toggle(label: String, help: String, checked: bool, on_change: EventHandler<bool>) -> Element {
    rsx! {
        label { class: "flex items-start gap-3 cursor-pointer",
            input {
                r#type: "checkbox",
                class: "mt-1 size-4 shrink-0 cursor-pointer",
                checked,
                onchange: move |e| on_change.call(e.checked()),
            }
            div { class: "flex flex-col gap-1",
                span { class: "text-sm text-slate-200", "{label}" }
                span { class: "text-xs text-slate-500", "{help}" }
            }
        }
    }
}
