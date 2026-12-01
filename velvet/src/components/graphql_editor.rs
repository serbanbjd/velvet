use crate::components::body_editor::straighten_quotes;
use crate::components::workbench::update_active;
use crate::engine::graphql::{errors_in, Schema, SchemaField, INTROSPECTION_QUERY};
use crate::engine::models::{AppData, BodyType, Workspace};
use crate::engine::networking::send_request;
use crate::engine::variables::{
    folder_path_for, inherited_headers, request_auth, request_scope, with_inherited_headers,
};
use crate::icons::*;
use crate::theme;
use dioxus::document::eval;
use dioxus::prelude::*;

/// Sets a textarea's text without moving the caret to the end on every
/// render (Dioxus would if `value` were bound).
fn set_textarea(id: &str, text: &str) {
    let js_value = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string());
    let _ = eval(&format!(
        "const ta = document.getElementById('{id}'); if (ta) ta.value = {js_value};"
    ));
}

/// Writes straightened text back into a textarea, keeping the cursor.
fn replace_textarea(id: &str, text: &str) {
    let js_value = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string());
    let _ = eval(&format!(
        "const ta = document.getElementById('{id}'); if (ta) {{ const pos = ta.selectionStart; ta.value = {js_value}; ta.setSelectionRange(pos, pos); }}"
    ));
}

/// `text` with every `{{name}}` replaced by `0`, a valid JSON value inside
/// or outside a string.
fn placeholders_as_values(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let Some(len) = rest[start..].find("}}") else {
            break;
        };
        out.push_str(&rest[..start]);
        out.push('0');
        rest = &rest[start + len + 2..];
    }
    out.push_str(rest);
    out
}

/// The GraphQL body: the query, its variables (a JSON object) and, once
/// loaded, the server's root fields. Clicking a field types its name into
/// the query at the caret.
#[component]
pub fn GraphqlEditor(tab_id: usize, query: String, variables: String) -> Element {
    let workspace = use_context::<Signal<Workspace>>();
    let app_data = use_context::<Signal<AppData>>();
    let clients = use_context::<Signal<crate::engine::network::Clients>>();
    let mut schema = use_signal(|| None::<Result<Schema, String>>);
    let mut loading = use_signal(|| false);

    let query_id = format!("graphql-query-{tab_id}");
    let vars_id = format!("graphql-vars-{tab_id}");
    // `{{variables}}` are filled in before sending, so each one counts as a
    // value here: `{"id": {{userId}}}` is fine.
    let vars_error = if variables.trim().is_empty() {
        None
    } else {
        crate::engine::models::graphql_json("", &placeholders_as_values(&variables)).err()
    };

    let load_schema = move |_| {
        let request = {
            let ws = workspace.read();
            let Some(tab) = ws.tabs.iter().find(|t| t.id == ws.active_tab_id) else {
                return;
            };
            let app = app_data.read();
            let at = folder_path_for(&app, tab.saved_id.as_deref());
            let mut request = tab.request.clone();
            request.auth = request_auth(&app, at.as_deref(), &request.auth);
            request.headers =
                with_inherited_headers(inherited_headers(&app, at.as_deref()), request.headers);
            request.method = crate::engine::models::HttpMethod::POST;
            request.body.body_type = BodyType::GraphQL;
            request.body.graphql_query = INTROSPECTION_QUERY.to_string();
            request.body.graphql_variables = String::new();
            (request, request_scope(&app, at.as_deref()))
        };
        loading.set(true);
        spawn(async move {
            let (request, scope) = request;
            let result = match send_request(&clients(), request, scope).await {
                Ok(response) if response.status >= 400 => Schema::from_response(&response.body)
                    .map_err(|_| {
                        errors_in(&response.body).unwrap_or_else(|| {
                            format!(
                                "The server answered {} {}.",
                                response.status, response.status_text
                            )
                        })
                    }),
                Ok(response) => Schema::from_response(&response.body),
                Err(err) => Err(err.to_string()),
            };
            schema.set(Some(result));
            loading.set(false);
        });
    };

    let query_for_mount = query.clone();
    let vars_for_mount = variables.clone();
    let query_mount_id = query_id.clone();
    let vars_mount_id = vars_id.clone();
    let query_input_id = query_id.clone();
    let vars_input_id = vars_id.clone();
    rsx! {
        div { class: "flex-1 min-h-[240px] flex gap-3",
            div { class: "flex-[3] min-w-0 flex flex-col rounded-lg border border-edge bg-panel overflow-hidden focus-within:border-accent/60",
                div { class: "h-9 shrink-0 flex items-center justify-between px-3 border-b border-edge bg-raised/60",
                    span { class: theme::SECTION_LABEL, "Query" }
                    button {
                        class: "flex items-center gap-1.5 px-2.5 py-1 rounded-md text-xs font-medium text-slate-400 hover:text-slate-100 hover:bg-hover transition-colors disabled:opacity-50",
                        disabled: loading(),
                        title: "Ask the server for its schema (an introspection query sent with this request's URL, headers and auth)",
                        onclick: load_schema,
                        RotateCw { size: 13 }
                        if loading() { "Loading schema…" } else if schema.read().is_some() { "Reload schema" } else { "Load schema" }
                    }
                }
                textarea {
                    id: "{query_id}",
                    autocorrect: "off",
                    autocapitalize: "off",
                    spellcheck: false,
                    class: "flex-1 min-h-0 bg-transparent text-slate-200 px-4 py-3 outline-none font-mono text-[13px] leading-relaxed resize-none placeholder:text-slate-600",
                    placeholder: "query {{\n  me {{ id name }}\n}}",
                    onmounted: move |_| set_textarea(&query_mount_id, &query_for_mount),
                    oninput: move |evt| {
                        // macOS smart quotes would break the query.
                        let raw = evt.value();
                        let text = straighten_quotes(&raw);
                        update_active(workspace, |t| t.request.body.graphql_query = text.clone());
                        if text != raw {
                            replace_textarea(&query_input_id, &text);
                        }
                    },
                }
            }
            div { class: "flex-[2] min-w-0 flex flex-col gap-3",
                div { class: "flex-1 min-h-0 flex flex-col rounded-lg border border-edge bg-panel overflow-hidden focus-within:border-accent/60",
                    div { class: "h-9 shrink-0 flex items-center justify-between px-3 border-b border-edge bg-raised/60",
                        span { class: theme::SECTION_LABEL, "Variables" }
                        if let Some(error) = vars_error {
                            span { class: "text-xs text-red-400 truncate ml-3", title: "{error}", "Not a JSON object" }
                        }
                    }
                    textarea {
                        id: "{vars_id}",
                        autocorrect: "off",
                        autocapitalize: "off",
                        spellcheck: false,
                        class: "flex-1 min-h-0 bg-transparent text-slate-200 px-4 py-3 outline-none font-mono text-[13px] leading-relaxed resize-none placeholder:text-slate-600",
                        placeholder: "{{ \"id\": \"{{{{userId}}}}\" }}",
                        onmounted: move |_| set_textarea(&vars_mount_id, &vars_for_mount),
                        oninput: move |evt| {
                            let raw = evt.value();
                            let text = straighten_quotes(&raw);
                            update_active(workspace, |t| t.request.body.graphql_variables = text.clone());
                            if text != raw {
                                replace_textarea(&vars_input_id, &text);
                            }
                        },
                    }
                }
                match &*schema.read() {
                    None => rsx! {},
                    Some(Err(error)) => rsx! {
                        div { class: "rounded-lg border border-red-500/30 bg-red-500/5 px-3 py-2 text-xs text-red-300 whitespace-pre-wrap max-h-40 overflow-y-auto",
                            "{error}"
                        }
                    },
                    Some(Ok(s)) => rsx! {
                        div { class: "flex-1 min-h-0 rounded-lg border border-edge bg-panel overflow-y-auto",
                            SchemaGroup { title: "Queries", fields: s.queries.clone(), target: query_id.clone() }
                            SchemaGroup { title: "Mutations", fields: s.mutations.clone(), target: query_id.clone() }
                            SchemaGroup { title: "Subscriptions", fields: s.subscriptions.clone(), target: query_id.clone() }
                        }
                    },
                }
            }
        }
    }
}

#[component]
fn SchemaGroup(title: &'static str, fields: Vec<SchemaField>, target: String) -> Element {
    if fields.is_empty() {
        return rsx! {};
    }
    rsx! {
        div { class: "px-3 pt-2.5 pb-1 {theme::SECTION_LABEL} sticky top-0 bg-panel", "{title}" }
        for field in fields {
            {
                let name = field.name.clone();
                let target = target.clone();
                let tip = if field.description.is_empty() {
                    "Insert into the query".to_string()
                } else {
                    field.description.clone()
                };
                rsx! {
                    button {
                        key: "{title}-{field.name}",
                        class: "w-full text-left px-3 py-1 font-mono text-xs text-slate-300 hover:bg-hover hover:text-slate-100 truncate",
                        title: "{tip}",
                        onclick: move |_| {
                            let js_name = serde_json::to_string(&name).unwrap_or_default();
                            let _ = eval(&format!(
                                "const ta = document.getElementById('{target}'); if (ta) {{ ta.focus(); ta.setRangeText({js_name}, ta.selectionStart, ta.selectionEnd, 'end'); ta.dispatchEvent(new Event('input', {{ bubbles: true }})); }}"
                            ));
                        },
                        "{field.signature()}"
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::placeholders_as_values;

    #[test]
    fn placeholders_count_as_values() {
        assert_eq!(
            placeholders_as_values(r#"{"id": {{userId}}, "s": "{{name}}"}"#),
            r#"{"id": 0, "s": "0"}"#
        );
        assert_eq!(placeholders_as_values("{{open"), "{{open");
    }
}
