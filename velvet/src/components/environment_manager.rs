use crate::components::variable_table::VariableTable;
use crate::engine::environment_io::{export_environment, import_environment};
use crate::engine::models::{AppData, Workspace};
use crate::engine::variables::VarSource;
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;

/// Opens a file picker and adds the chosen Postman environment as a new,
/// selected environment. Errors are reported through `status`.
fn import_from_file(
    mut app_data: Signal<AppData>,
    mut workspace: Signal<Workspace>,
    mut status: Signal<Option<(bool, String)>>,
) {
    spawn(async move {
        let Some(handle) = rfd::AsyncFileDialog::new()
            .add_filter("Environment", &["json", "yaml", "yml"])
            .pick_file()
            .await
        else {
            return;
        };
        let content = String::from_utf8_lossy(&handle.read().await).to_string();
        let fallback_name = handle
            .file_name()
            .split('.')
            .next()
            .unwrap_or("Imported")
            .to_string();
        match import_environment(&content, &fallback_name) {
            Ok(env) => {
                let name = env.name.clone();
                let mut data = app_data.write();
                data.environments.push(env);
                let new_index = data.environments.len() - 1;
                drop(data);
                workspace.write().selected_env_index = Some(new_index);
                status.set(Some((true, format!("Imported \"{}\"", name))));
            }
            Err(e) => status.set(Some((false, e))),
        }
    });
}

#[component]
pub fn EnvironmentManager() -> Element {
    let mut app_data = use_context::<Signal<AppData>>();
    let mut workspace = use_context::<Signal<Workspace>>();
    let mut status: Signal<Option<(bool, String)>> = use_signal(|| None);
    // Bumped by Delete and Duplicate, which put another environment at an
    // index the variables table may already show, so the table starts over
    // (revealed secrets hidden again). Not the name: renaming must not
    // reset the table.
    let mut replaced = use_signal(|| 0u64);

    let selected_index = workspace.read().selected_env_index;
    let selected_env =
        selected_index.and_then(|idx| app_data.read().environments.get(idx).cloned());

    let status_line = status.read().clone().map(|(ok, message)| {
        let color = if ok {
            "text-emerald-400"
        } else {
            "text-rose-400"
        };
        rsx! {
            span { class: "flex items-center gap-1.5 {color}",
                if ok { CircleCheck { size: 14 } } else { AlertCircle { size: 14 } }
                "{message}"
                button {
                    class: "ml-1 p-0.5 rounded text-slate-500 hover:text-slate-100",
                    onclick: move |_| status.set(None),
                    X { size: 12 }
                }
            }
        }
    });

    let Some(env) = selected_env else {
        return rsx! {
            div { class: "flex-1 flex flex-col items-center justify-center gap-3 text-slate-500",
                div { class: "size-12 rounded-full bg-raised flex items-center justify-center",
                    Layers { size: 22, class: "text-slate-400" }
                }
                p { "Select an environment from the sidebar, or create one with +" }
                button {
                    class: "{theme::BUTTON_SECONDARY} mt-1",
                    onclick: move |_| import_from_file(app_data, workspace, status),
                    Upload { size: 16 }
                    "Import environment"
                }
                {status_line}
            }
        };
    };
    let idx = selected_index.unwrap_or_default();
    let env_name = env.name.clone();
    let is_active = env.is_active;
    let total_vars = env.variables.len();
    let enabled_vars = env.variables.iter().filter(|v| v.enabled).count();
    let dot_color = theme::env_dot_class(&env.name);
    let env_for_export = env.clone();

    rsx! {
        div { class: "flex-1 flex flex-col min-h-0 bg-canvas",
            div { class: "flex-1 overflow-y-auto px-8 py-7",
                div { class: "flex items-start justify-between gap-6 mb-6",
                    div { class: "flex-1 min-w-0",
                        div { class: "group flex items-center gap-3",
                            span { class: "size-2.5 rounded-full shrink-0 {dot_color}" }
                            input {
                                autocorrect: "off",
                                autocapitalize: "off",
                                spellcheck: false,
                                class: "min-w-0 max-w-md text-xl font-bold bg-transparent text-slate-100 outline-none border-b-2 border-transparent hover:border-edge focus:border-accent transition-colors pb-0.5",
                                // Sized to the name, so the pencil sits right after it.
                                size: "{env_name.chars().count().max(4) + 1}",
                                value: "{env_name}",
                                placeholder: "Environment name",
                                oninput: move |evt| {
                                    if let Some(env) = app_data.write().environments.get_mut(idx) {
                                        env.name = evt.value();
                                    }
                                }
                            }
                            Pencil { size: 14, class: "text-slate-600 group-hover:text-slate-400 shrink-0 transition-colors" }
                        }
                        p { class: "mt-1.5 ml-5.5 text-sm text-slate-400", "Manage environment-specific variables and their values." }
                    }
                    div { class: "flex items-center gap-2 shrink-0",
                        button {
                            class: if is_active { "inline-flex items-center justify-center gap-2 bg-accent/15 hover:bg-accent/20 border border-accent/40 text-accent-ink px-4 py-2 rounded-md text-sm font-semibold transition-colors" } else { theme::BUTTON_SECONDARY },
                            onclick: move |_| {
                                for (i, e) in app_data.write().environments.iter_mut().enumerate() {
                                    e.is_active = i == idx && !is_active;
                                }
                            },
                            title: if is_active { "Click to deactivate" } else { "Use this environment for requests" },
                            if is_active { CircleCheck { size: 16 } } else { Circle { size: 16 } }
                            if is_active { "Active" } else { "Set Active" }
                        }
                        button {
                            class: theme::BUTTON_SECONDARY,
                            title: "Make a copy of this environment",
                            onclick: move |_| {
                                let mut data = app_data.write();
                                let Some(source) = data.environments.get(idx).cloned() else { return };
                                let mut copy = source;
                                copy.name = format!("{} copy", copy.name);
                                copy.is_active = false;
                                data.environments.insert(idx + 1, copy);
                                drop(data);
                                replaced += 1;
                                workspace.write().selected_env_index = Some(idx + 1);
                            },
                            CopyIcon { size: 16 }
                            "Duplicate"
                        }
                        button {
                            class: "inline-flex items-center gap-2 px-3 py-2 rounded-md text-sm font-semibold text-rose-400 border border-edge hover:bg-rose-500/10 hover:border-rose-500/40 transition-colors",
                            onclick: move |_| {
                                let mut d = app_data.write();
                                d.environments.remove(idx);
                                let new_sel = if d.environments.is_empty() {
                                    None
                                } else {
                                    Some(idx.saturating_sub(1))
                                };
                                drop(d);
                                replaced += 1;
                                workspace.write().selected_env_index = new_sel;
                            },
                            Trash2 { size: 16 }
                            "Delete"
                        }
                    }
                }

                VariableTable { source: VarSource::Environment(idx), identity: "env-{idx}-{replaced}" }

                div { class: "mt-4 flex items-start gap-2 text-slate-500",
                    Info { size: 14, class: "mt-0.5 shrink-0" }
                    p { class: "text-xs leading-relaxed max-w-2xl",
                        "Selecting an environment makes its variables available across all requests in the workspace using the "
                        code { class: "font-mono text-accent-ink", "{{{{variable_name}}}}" }
                        " syntax. Values can reference other variables too."
                    }
                }
            }
            div { class: "h-11 shrink-0 flex items-center gap-6 px-8 border-t border-edge bg-panel text-xs",
                div { class: "flex items-center gap-2",
                    span { class: theme::SECTION_LABEL, "Active scope" }
                    if is_active {
                        span { class: "px-2 py-0.5 rounded bg-accent/15 text-accent-ink font-semibold border border-accent/30", "Environment ({env_name})" }
                    } else {
                        span { class: "px-2 py-0.5 rounded bg-raised text-slate-400 border border-edge", "Not active" }
                    }
                }
                div { class: "flex items-center gap-2",
                    span { class: theme::SECTION_LABEL, "Total variables" }
                    span { class: "font-mono text-slate-300",
                        if enabled_vars == total_vars { "{total_vars} defined" } else { "{total_vars} defined, {enabled_vars} enabled" }
                    }
                }
                div { class: "flex-1 flex justify-end items-center gap-4",
                    {status_line}
                    button {
                        class: "inline-flex items-center gap-1.5 text-slate-400 hover:text-slate-100 transition-colors",
                        title: "Save this environment as a Postman environment file (initial values only)",
                        onclick: move |_| {
                            let env = env_for_export.clone();
                            spawn(async move {
                                let Some(handle) = rfd::AsyncFileDialog::new()
                                    .set_file_name(format!("{}.postman_environment.json", env.name))
                                    .add_filter("JSON", &["json"])
                                    .save_file()
                                    .await
                                else {
                                    return;
                                };
                                match handle.write(export_environment(&env).as_bytes()).await {
                                    Ok(()) => status.set(Some((true, format!("Exported to {}", handle.file_name())))),
                                    Err(e) => status.set(Some((false, format!("Export failed: {}", e)))),
                                }
                            });
                        },
                        Download { size: 14 }
                        "Export"
                    }
                    button {
                        class: "inline-flex items-center gap-1.5 text-slate-400 hover:text-slate-100 transition-colors",
                        title: "Add an environment from a Postman environment file",
                        onclick: move |_| import_from_file(app_data, workspace, status),
                        Upload { size: 14 }
                        "Import"
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::models::{AppView, EnvVariable, Environment, Tab};
    use dioxus::dioxus_core::NoOpMutations;

    fn env(name: &str, key: &str) -> Environment {
        Environment {
            name: name.into(),
            variables: vec![EnvVariable::new(key.to_string(), "value")],
            is_active: false,
        }
    }

    #[component]
    fn Page(environments: Vec<Environment>) -> Element {
        use_context_provider(|| {
            Signal::new(AppData {
                environments,
                ..Default::default()
            })
        });
        use_context_provider(|| {
            Signal::new(Workspace {
                tabs: vec![Tab::blank(1)],
                active_tab_id: 1,
                next_tab_id: 2,
                active_view: AppView::Environments,
                selected_env_index: Some(0),
                sidebar_width: 272.0,
                response_height: 320.0,
                save_requests: 0,
                send_requests: 0,
                selected_folder: None,
                focus_variable: None,
            })
        });
        rsx! { EnvironmentManager {} }
    }

    fn page(environments: Vec<Environment>) -> VirtualDom {
        let mut dom = VirtualDom::new_with_props(Page, PageProps { environments });
        dom.rebuild_in_place();
        dom
    }

    fn render(dom: &mut VirtualDom) -> String {
        dom.render_immediate(&mut NoOpMutations);
        dioxus_ssr::render(dom)
    }

    #[test]
    fn switching_environment_switches_the_variables_table() {
        let mut dom = page(vec![
            env("DevEnv", "dev_only_var"),
            env("ProdEnv", "prod_only_var"),
        ]);
        let html = render(&mut dom);
        assert!(html.contains("dev_only_var") && !html.contains("prod_only_var"));

        // What a click on ProdEnv in the sidebar does.
        dom.in_scope(ScopeId::APP, || {
            consume_context::<Signal<Workspace>>()
                .write()
                .selected_env_index = Some(1);
        });
        let html = render(&mut dom);
        assert!(html.contains("ProdEnv"), "{html}");
        assert!(html.contains("prod_only_var"), "{html}");
        assert!(!html.contains("dev_only_var"), "{html}");
    }
}
