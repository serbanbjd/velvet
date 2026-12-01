use crate::components::empty_state::EmptyState;
use crate::components::workbench::AppDataSignal;
use crate::engine::collections::folder_name_path;
use crate::engine::models::{AppData, AppView, Workspace};
use crate::engine::network::Clients;
use crate::engine::runner::{requests_at, run_collection, RunnerOptions, RunnerStep};
use crate::icons::*;
use crate::theme;
use dioxus::core::{spawn_forever, Task};
use dioxus::prelude::*;

/// The runner's progress, kept at the app root so a run goes on (and its
/// results stay) while you look at other views.
#[derive(Clone, Copy)]
pub struct RunnerState {
    /// Finished requests of the current or last run.
    pub steps: Signal<Vec<RunnerStep>>,
    /// How many requests the run will send in all.
    pub total: Signal<usize>,
    /// What was run, e.g. `Shop/Users`.
    pub label: Signal<String>,
    /// Index path of the folder that was run, so a folder with the same
    /// name doesn't show its results.
    pub folder: Signal<Vec<usize>>,
    pub task: Signal<Option<Task>>,
}

impl RunnerState {
    pub fn new() -> Self {
        Self {
            steps: Signal::new(Vec::new()),
            total: Signal::new(0),
            label: Signal::new(String::new()),
            folder: Signal::new(Vec::new()),
            task: Signal::new(None),
        }
    }

    /// Stops the run in progress, if any.
    pub fn stop(&self) {
        let mut task = self.task;
        let running = task.write().take();
        if let Some(handle) = running {
            handle.cancel();
        }
    }

    /// Stops the run and forgets its results, when other data is loaded.
    pub fn reset(&self) {
        self.stop();
        let Self {
            mut steps,
            mut total,
            mut label,
            mut folder,
            ..
        } = *self;
        steps.set(Vec::new());
        total.set(0);
        label.set(String::new());
        folder.set(Vec::new());
    }
}

/// The collection runner page (sidebar folder menu → Run): sends every
/// request of a collection or folder in order, with captures and scripts
/// feeding the requests after them.
#[component]
pub fn CollectionRunner() -> Element {
    let app_data = use_context::<Signal<AppData>>();
    let workspace = use_context::<Signal<Workspace>>();
    let clients = use_context::<Signal<Clients>>();
    let state = use_context::<RunnerState>();
    let RunnerState {
        mut steps,
        mut total,
        mut label,
        folder: mut run_folder,
        mut task,
    } = state;

    let mut iterations = use_signal(|| "1".to_string());
    let mut delay = use_signal(|| "0".to_string());
    let mut stop_on_failure = use_signal(|| false);

    let AppView::Runner(folder) = workspace.read().active_view.clone() else {
        return rsx! {};
    };
    let data = app_data.read();
    let Some(name) = folder_name_path(&data.collections, &folder) else {
        return rsx! {
            div { class: "flex-1 flex items-center justify-center text-slate-500", "That folder is gone. Pick one from the sidebar." }
        };
    };
    let items = requests_at(&data.collections, &folder);
    drop(data);
    let count = items.len();
    let running = task.read().is_some();
    let shows_this = *label.read() == name && *run_folder.read() == folder;
    let done = steps.read().len();
    let passed = steps.read().iter().filter(|s| s.passed()).count();
    let failed = done - passed;
    let total_ms: u64 = steps
        .read()
        .iter()
        .map(|s| s.outcome.response.time_ms)
        .sum();
    let iterations_n: u32 = iterations.read().trim().parse().unwrap_or(1).clamp(1, 1000);

    let start = {
        let name = name.clone();
        move |_| {
            if task.read().is_some() {
                return;
            }
            let options = RunnerOptions {
                iterations: iterations.read().trim().parse().unwrap_or(1).clamp(1, 1000),
                delay_ms: delay.read().trim().parse().unwrap_or(0),
                stop_on_failure: *stop_on_failure.read(),
            };
            let items = items.clone();
            steps.set(Vec::new());
            total.set(items.len() * options.iterations as usize);
            label.set(name.clone());
            run_folder.set(folder.clone());
            // Not tied to this page: the run goes on in other views.
            let handle = spawn_forever(async move {
                run_collection(
                    &AppDataSignal(app_data),
                    &clients(),
                    &items,
                    &options,
                    |step| steps.write().push(step.clone()),
                )
                .await;
                task.set(None);
            });
            task.set(Some(handle));
        }
    };

    rsx! {
        div { class: "flex-1 flex flex-col min-h-0 bg-canvas",
            div { class: "flex-1 overflow-y-auto px-8 py-7",
                div { class: "mb-6",
                    div { class: "flex items-center gap-3",
                        div { class: "size-8 rounded-lg bg-accent/15 text-accent flex items-center justify-center shrink-0", SendIcon { size: 18 } }
                        h2 { class: "text-xl font-bold text-slate-100 truncate", "{name}" }
                        span { class: "px-2 py-0.5 rounded bg-raised border border-edge text-xs text-slate-400", "Runner" }
                    }
                    p { class: "mt-2 text-sm text-slate-400",
                        "Sends the {count} requests in this folder in order, like pressing Send on each. Captures and scripts in one request feed the ones after it. A request passes when it gets a status below 400 and all its tests pass."
                    }
                }

                div { class: "rounded-xl border border-edge bg-panel px-6 py-5 flex flex-wrap items-end gap-6",
                    label { class: "flex flex-col gap-1.5",
                        span { class: theme::SECTION_LABEL, "Iterations" }
                        input {
                            class: "{theme::INPUT_MONO} w-24",
                            r#type: "number",
                            min: "1",
                            value: "{iterations}",
                            disabled: running,
                            oninput: move |e| iterations.set(e.value()),
                        }
                    }
                    label { class: "flex flex-col gap-1.5",
                        span { class: theme::SECTION_LABEL, "Delay (ms)" }
                        input {
                            class: "{theme::INPUT_MONO} w-28",
                            r#type: "number",
                            min: "0",
                            value: "{delay}",
                            disabled: running,
                            oninput: move |e| delay.set(e.value()),
                        }
                    }
                    label { class: "flex items-center gap-2 pb-2 text-sm text-slate-300 cursor-pointer select-none",
                        input {
                            r#type: "checkbox",
                            class: "accent-accent",
                            checked: *stop_on_failure.read(),
                            disabled: running,
                            onchange: move |e| stop_on_failure.set(e.checked()),
                        }
                        "Stop at the first failure"
                    }
                    div { class: "flex-1" }
                    if running {
                        button {
                            class: "{theme::BUTTON_SECONDARY} h-10",
                            onclick: move |_| {
                                if let Some(handle) = task.write().take() {
                                    handle.cancel();
                                }
                            },
                            span { class: "size-4 rounded-full border-2 border-slate-400/30 border-t-slate-200 animate-spin" }
                            "Stop"
                        }
                    } else {
                        button {
                            class: "{theme::BUTTON_PRIMARY} h-10 px-5",
                            disabled: count == 0,
                            onclick: start,
                            if iterations_n > 1 { "Run {count * iterations_n as usize} requests" } else { "Run {count} requests" }
                            SendIcon { size: 16 }
                        }
                    }
                }

                if running && !shows_this {
                    p { class: "mt-4 text-sm text-slate-400", "A run of {label} is in progress. Stop it to run this folder." }
                }

                if shows_this && (done > 0 || running) {
                    div { class: "mt-6 flex flex-col gap-3",
                        div { class: "flex items-center gap-4 text-sm",
                            span { class: "text-slate-300 tabular-nums",
                                if running { "Running… {done} of {total}" } else { "Finished {done} of {total}" }
                            }
                            span { class: "text-emerald-400 tabular-nums", "{passed} passed" }
                            span { class: if failed > 0 { "text-rose-400 tabular-nums" } else { "text-slate-500 tabular-nums" }, "{failed} failed" }
                            span { class: "text-slate-500 tabular-nums", "{theme::format_duration(total_ms)}" }
                        }
                        div { class: "h-1.5 rounded-full bg-raised overflow-hidden",
                            div {
                                class: if failed > 0 { "h-full bg-rose-500/70 transition-all" } else { "h-full bg-accent transition-all" },
                                style: "width: {(done as f64 / (*total.read()).max(1) as f64 * 100.0)}%",
                            }
                        }
                        div { class: "rounded-xl border border-edge bg-panel overflow-hidden",
                            for (i, step) in steps.read().iter().enumerate() {
                                StepRow { key: "{i}", step: step.clone(), show_iteration: iterations_n > 1 || step.iteration > 1 }
                            }
                        }
                    }
                } else if count == 0 {
                    div { class: "mt-6",
                        EmptyState {
                            icon: rsx! { Inbox { size: 20 } },
                            title: "No requests in this folder",
                            hint: "Add requests to it, then run it here.",
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn StepRow(step: RunnerStep, show_iteration: bool) -> Element {
    let res = &step.outcome.response;
    let tests = &step.outcome.report.tests;
    let passed_tests = tests.iter().filter(|t| t.error.is_none()).count();
    let failure = step.failure();
    rsx! {
        div { class: "flex items-start gap-3 px-5 py-2.5 border-b border-edge-soft last:border-b-0 text-sm",
            span { class: if step.passed() { "mt-0.5 text-emerald-400 shrink-0" } else { "mt-0.5 text-rose-400 shrink-0" },
                if step.passed() { Check { size: 15 } } else { X { size: 15 } }
            }
            if show_iteration {
                span { class: "mt-px text-xs text-slate-500 tabular-nums w-6 shrink-0", "#{step.iteration}" }
            }
            span { class: "mt-px w-14 shrink-0 font-mono text-xs font-bold {theme::method_text_class(&step.method)}", "{step.method.as_str()}" }
            div { class: "min-w-0 flex-1 flex flex-col gap-0.5",
                span { class: "text-slate-200 truncate", "{step.path}" }
                if !step.passed() && !failure.is_empty() {
                    span { class: "text-xs text-rose-300 break-words", "{failure}" }
                }
            }
            if !tests.is_empty() {
                span { class: if passed_tests == tests.len() { "text-xs text-emerald-400 tabular-nums" } else { "text-xs text-rose-400 tabular-nums" },
                    "tests {passed_tests}/{tests.len()}"
                }
            }
            span { class: "px-2 py-0.5 rounded border font-mono text-xs font-semibold shrink-0 {theme::status_pill_class(res.status)}",
                if res.status == 0 { "Error" } else { "{res.status}" }
            }
            span { class: "w-16 text-right font-mono text-xs text-slate-400 tabular-nums shrink-0", "{theme::format_duration(res.time_ms)}" }
        }
    }
}
