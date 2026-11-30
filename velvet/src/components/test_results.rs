use crate::components::empty_state::EmptyState;
use crate::engine::models::ScriptReport;
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;

/// The response pane's Tests tab: what the request's scripts did on the
/// last send (test results, script errors and `print` output).
#[component]
pub fn TestResults(report: ScriptReport) -> Element {
    let passed = report.tests.iter().filter(|t| t.error.is_none()).count();
    let total = report.tests.len();
    let summary_class = if passed == total {
        "text-emerald-400"
    } else {
        "text-rose-400"
    };
    rsx! {
        div { class: "px-5 py-4 flex flex-col gap-4 font-sans text-sm",
            if report.is_empty() {
                EmptyState {
                    icon: rsx! { CircleCheck { size: 20 } },
                    title: "No tests ran",
                    hint: "Add test(\"name\", res.status == 200) to the request's post-response script on its Scripts tab.",
                }
            }
            for error in report.errors.iter() {
                div { class: "flex items-start gap-2.5 rounded-lg border border-rose-500/30 bg-rose-500/10 px-4 py-3 text-rose-300",
                    AlertCircle { size: 16, class: "mt-0.5 shrink-0" }
                    pre { class: "font-mono text-[13px] whitespace-pre-wrap break-words", "{error}" }
                }
            }
            if total > 0 {
                div { class: "flex flex-col gap-1",
                    div { class: "flex items-center gap-2 mb-1",
                        span { class: theme::SECTION_LABEL, "Tests" }
                        span { class: "text-xs font-semibold {summary_class}", "{passed} of {total} passed" }
                    }
                    for (i, test) in report.tests.iter().enumerate() {
                        div { key: "{i}", class: "flex items-start gap-2.5 rounded-md px-3 py-2 bg-panel border border-edge-soft",
                            if test.error.is_none() {
                                span { class: "mt-0.5 text-emerald-400 shrink-0", Check { size: 14 } }
                            } else {
                                span { class: "mt-0.5 text-rose-400 shrink-0", X { size: 14 } }
                            }
                            div { class: "min-w-0 flex flex-col gap-0.5",
                                span { class: "text-slate-200", "{test.name}" }
                                if let Some(error) = &test.error {
                                    span { class: "font-mono text-xs text-rose-300 break-words", "{error}" }
                                }
                            }
                        }
                    }
                }
            }
            if !report.logs.is_empty() {
                div { class: "flex flex-col gap-1",
                    span { class: "{theme::SECTION_LABEL} mb-1", "Output" }
                    pre { class: "rounded-md bg-canvas border border-edge-soft px-3 py-2 font-mono text-[13px] text-slate-300 whitespace-pre-wrap break-words select-text",
                        "{report.logs.join(\"\\n\")}"
                    }
                }
            }
        }
    }
}
