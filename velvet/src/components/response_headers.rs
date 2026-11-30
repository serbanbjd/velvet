use crate::components::empty_state::EmptyState;
use crate::icons::*;
use dioxus::prelude::*;

/// The response pane's Headers tab: every header the server sent, in order.
#[component]
pub fn ResponseHeaders(headers: Vec<(String, String)>) -> Element {
    if headers.is_empty() {
        return rsx! {
            EmptyState {
                icon: rsx! { Info { size: 20 } },
                title: "No headers",
                hint: "Requests that failed before an answer, and responses saved by older versions, have no headers.",
            }
        };
    }
    rsx! {
        table { class: "w-full font-sans text-sm border-collapse",
            tbody {
                for (i, (name, value)) in headers.iter().enumerate() {
                    tr { key: "{i}", class: "border-b border-edge-soft align-top hover:bg-hover/40",
                        td { class: "pl-5 pr-4 py-2 w-1/3 max-w-xs font-mono text-[13px] text-slate-400 break-all select-text", "{name}" }
                        td { class: "pr-5 py-2 font-mono text-[13px] text-slate-200 break-all select-text", "{value}" }
                    }
                }
            }
        }
    }
}
