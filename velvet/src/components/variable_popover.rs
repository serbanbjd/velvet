use crate::engine::models::{AppData, AppView, EnvVariable, Workspace};
use crate::engine::resolver::{dynamic_description, is_dynamic_variable};
use crate::engine::variables::{lookup, variables_of_mut, VarSource};
use crate::icons::*;
use dioxus::prelude::*;

/// The `{{variable}}` under the mouse in the URL bar: its name, which
/// occurrence it is (0-based, for underlining), and where to anchor the
/// popover in window coordinates.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct VarHover {
    pub name: String,
    pub occurrence: usize,
    pub left: f64,
    pub top: f64,
}

/// Opens the page where `name` is defined (environment or collection) and
/// highlights it. An undefined variable is added to the active environment,
/// or to the request's collection when no environment is active, so the
/// jump lands on an empty row ready to fill in.
pub fn go_to_variable(
    mut app_data: Signal<AppData>,
    mut workspace: Signal<Workspace>,
    at: Option<&[usize]>,
    name: &str,
) {
    if is_dynamic_variable(name) {
        return;
    }
    let found = lookup(&app_data.read(), at, name).map(|info| info.source);
    let source = match found {
        Some(source) => Some(source),
        None => {
            let data = app_data.read();
            let target = data
                .environments
                .iter()
                .position(|e| e.is_active)
                .map(VarSource::Environment)
                .or_else(|| {
                    at.and_then(|at| at.first())
                        .map(|&i| VarSource::Collection(vec![i]))
                });
            drop(data);
            if let Some(target) = &target {
                if let Some(vars) = variables_of_mut(&mut app_data.write(), target) {
                    // A disabled entry with this name gets re-enabled rather than duplicated.
                    match vars.iter_mut().find(|v| v.key == name) {
                        Some(existing) => existing.enabled = true,
                        None => vars.push(EnvVariable::new(name, "")),
                    }
                }
            }
            target
        }
    };
    let mut ws = workspace.write();
    match source {
        Some(VarSource::Environment(i)) => {
            ws.selected_env_index = Some(i);
            ws.active_view = AppView::Environments;
        }
        Some(VarSource::Collection(path)) => {
            ws.selected_folder = Some(path);
            ws.active_view = AppView::CollectionVariables;
        }
        Some(VarSource::Globals) => ws.active_view = AppView::Globals,
        // The collection's page lists what its .env file holds.
        Some(VarSource::DotEnv(root)) => {
            ws.selected_folder = Some(vec![root]);
            ws.active_view = AppView::CollectionVariables;
        }
        None => {
            ws.selected_env_index = None;
            ws.active_view = AppView::Environments;
        }
    }
    ws.focus_variable = Some(name.to_string());
}

/// Popover under a hovered `{{variable}}`: its value (masked when secret),
/// where it is defined, and a link to edit it.
#[component]
pub fn VariablePopover(
    hover: VarHover,
    at: Option<Vec<usize>>,
    popover_hovered: Signal<bool>,
    on_close: EventHandler<()>,
) -> Element {
    let app_data = use_context::<Signal<AppData>>();
    let workspace = use_context::<Signal<Workspace>>();
    let mut reveal = use_signal(|| false);

    let info = lookup(&app_data.read(), at.as_deref(), &hover.name);
    let has_environment = app_data.read().environments.iter().any(|e| e.is_active);
    let in_collection = at.is_some();
    let name = hover.name.clone();
    let top = hover.top + 6.0;
    let left = hover.left.max(8.0);

    if let Some(description) = dynamic_description(&name) {
        return rsx! {
            div {
                class: "fixed z-[90] w-80 rounded-lg border border-edge bg-raised shadow-2xl shadow-black/50 p-3 flex flex-col gap-2 text-sm",
                style: "left: {left}px; top: {top}px;",
                onmouseenter: move |_| popover_hovered.set(true),
                onmouseleave: move |_| {
                    popover_hovered.set(false);
                    on_close.call(());
                },
                div { class: "flex items-center gap-2 min-w-0",
                    span { class: "font-mono font-semibold text-accent-ink truncate", "{{{{{name}}}}}" }
                    span { class: "ml-auto shrink-0 px-1.5 py-0.5 rounded bg-canvas border border-edge text-[11px] text-slate-400", "Built-in" }
                }
                p { class: "text-slate-300", "{description}, new each time the request is sent." }
            }
        };
    }

    rsx! {
        div {
            class: "fixed z-[90] w-80 rounded-lg border border-edge bg-raised shadow-2xl shadow-black/50 p-3 flex flex-col gap-2.5 text-sm",
            style: "left: {left}px; top: {top}px;",
            onmouseenter: move |_| popover_hovered.set(true),
            onmouseleave: move |_| {
                popover_hovered.set(false);
                on_close.call(());
            },
            div { class: "flex items-center gap-2 min-w-0",
                span { class: "font-mono font-semibold text-accent-ink truncate", "{{{{{name}}}}}" }
                if let Some(info) = &info {
                    span { class: "ml-auto shrink-0 px-1.5 py-0.5 rounded bg-canvas border border-edge text-[11px] text-slate-400 truncate max-w-[55%]",
                        match info.source {
                            VarSource::Environment(_) => "Environment · ",
                            VarSource::Collection(ref path) if path.len() == 1 => "Collection · ",
                            VarSource::Collection(_) => "Folder · ",
                            VarSource::Globals => "",
                            VarSource::DotEnv(_) => "File · ",
                        }
                        "{info.source_name}"
                    }
                }
            }
            match &info {
                Some(info) if info.value.is_empty() => rsx! {
                    p { class: "flex items-center gap-1.5 text-amber-300", AlertCircle { size: 14 } "Defined, but the value is empty" }
                },
                Some(info) => {
                    let masked = info.secret && !*reveal.read();
                    let shown = if masked { "••••••••••••".to_string() } else { info.value.clone() };
                    rsx! {
                        div { class: "flex items-start gap-2 rounded-md bg-canvas border border-edge px-2.5 py-2",
                            span { class: "flex-1 font-mono text-[13px] text-slate-200 break-all select-text", "{shown}" }
                            if info.secret {
                                button {
                                    class: "shrink-0 p-0.5 rounded text-slate-500 hover:text-slate-100",
                                    title: if masked { "Show value" } else { "Hide value" },
                                    onclick: move |_| reveal.toggle(),
                                    if masked { Eye { size: 14 } } else { EyeOff { size: 14 } }
                                }
                            }
                        }
                    }
                }
                None => rsx! {
                    p { class: "flex items-center gap-1.5 text-rose-300",
                        AlertCircle { size: 14 }
                        if has_environment || in_collection {
                            "Not defined for this request"
                        } else {
                            "Not defined: no environment is active"
                        }
                    }
                },
            }
            div { class: "flex items-center justify-between gap-2 pt-0.5",
                span { class: "text-[11px] text-slate-500", "Ctrl/⌘-click the variable to jump" }
                if info.is_some() || has_environment || in_collection {
                    button {
                        class: "inline-flex items-center gap-1 text-xs font-semibold text-accent-ink hover:underline",
                        onclick: move |_| {
                            popover_hovered.set(false);
                            on_close.call(());
                            go_to_variable(app_data, workspace, at.as_deref(), &hover.name);
                        },
                        if info.is_some() { "Edit variable" } else { "Define it" }
                        ChevronRight { size: 13 }
                    }
                }
            }
        }
    }
}
