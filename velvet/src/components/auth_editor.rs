use crate::engine::models::{ApiKeyLocation, AuthConfig, AuthType, ClientAuthMethod};
use crate::icons::*;
use crate::theme;
use dioxus::prelude::*;

/// One change to the edited auth, applied by the owner to its own copy so
/// edits never race a stale clone.
pub type AuthEdit = Box<dyn FnOnce(&mut AuthConfig)>;

pub fn auth_type_label(auth_type: &AuthType) -> &'static str {
    match auth_type {
        AuthType::None => "No Auth",
        AuthType::Inherit => "Inherit from collection",
        AuthType::Bearer => "Bearer Token",
        AuthType::Basic => "Basic Auth",
        AuthType::ApiKey => "API Key",
        AuthType::ClientCredentials => "OAuth 2.0 Client Credentials",
    }
}

/// Auth type picker and its fields, shared by the request Auth tab and the
/// collection Authorization page. `children` is shown for `Inherit`.
#[component]
pub fn AuthEditor(
    auth: AuthConfig,
    allow_inherit: bool,
    on_edit: EventHandler<AuthEdit>,
    children: Element,
) -> Element {
    let edit = move |f: fn(&mut AuthConfig, String), value: String| {
        on_edit.call(Box::new(move |a: &mut AuthConfig| f(a, value)))
    };

    rsx! {
        div { class: "grid grid-cols-[180px_minmax(0,1fr)] gap-x-6 gap-y-4 items-center max-w-3xl",
            span { class: "text-slate-300 font-medium", "Type" }
            div { class: "relative max-w-xs",
                select {
                    class: theme::SELECT,
                    value: match auth.auth_type {
                        AuthType::None => "None",
                        AuthType::Inherit => "Inherit",
                        AuthType::Bearer => "Bearer",
                        AuthType::Basic => "Basic",
                        AuthType::ApiKey => "ApiKey",
                        AuthType::ClientCredentials => "ClientCredentials",
                    },
                    onchange: move |evt| edit(
                        |a, v| {
                            a.auth_type = match v.as_str() {
                                "Inherit" => AuthType::Inherit,
                                "Bearer" => AuthType::Bearer,
                                "Basic" => AuthType::Basic,
                                "ApiKey" => AuthType::ApiKey,
                                "ClientCredentials" => AuthType::ClientCredentials,
                                _ => AuthType::None,
                            }
                        },
                        evt.value(),
                    ),
                    if allow_inherit {
                        option { value: "Inherit", {auth_type_label(&AuthType::Inherit)} }
                    }
                    option { value: "None", {auth_type_label(&AuthType::None)} }
                    option { value: "Bearer", {auth_type_label(&AuthType::Bearer)} }
                    option { value: "Basic", {auth_type_label(&AuthType::Basic)} }
                    option { value: "ApiKey", {auth_type_label(&AuthType::ApiKey)} }
                    option { value: "ClientCredentials", {auth_type_label(&AuthType::ClientCredentials)} }
                }
                ChevronDown { size: 14, class: "absolute right-3 top-1/2 -translate-y-1/2 pointer-events-none text-slate-400" }
            }
            match auth.auth_type {
                AuthType::None => rsx! {
                    span {}
                    p { class: "text-slate-500", "No authorization is sent." }
                },
                AuthType::Inherit => rsx! {
                    span {}
                    {children}
                },
                AuthType::Bearer => rsx! {
                    span { class: "text-slate-300 font-medium", "Token" }
                    input {
                        autocorrect: "off",
                        autocapitalize: "off",
                        spellcheck: false,
                        class: theme::INPUT_MONO,
                        placeholder: "{{{{token}}}}",
                        value: "{auth.bearer_token}",
                        oninput: move |evt| edit(|a, v| a.bearer_token = v, evt.value()),
                    }
                },
                AuthType::Basic => rsx! {
                    span { class: "text-slate-300 font-medium", "Username" }
                    input {
                        autocorrect: "off",
                        autocapitalize: "off",
                        spellcheck: false,
                        class: theme::INPUT_MONO,
                        value: "{auth.basic_username}",
                        oninput: move |evt| edit(|a, v| a.basic_username = v, evt.value()),
                    }
                    span { class: "text-slate-300 font-medium", "Password" }
                    input {
                        autocorrect: "off",
                        autocapitalize: "off",
                        spellcheck: false,
                        r#type: "password",
                        class: theme::INPUT_MONO,
                        value: "{auth.basic_password}",
                        oninput: move |evt| edit(|a, v| a.basic_password = v, evt.value()),
                    }
                },
                AuthType::ApiKey => rsx! {
                    span { class: "text-slate-300 font-medium", "Key" }
                    input {
                        autocorrect: "off",
                        autocapitalize: "off",
                        spellcheck: false,
                        class: theme::INPUT_MONO,
                        placeholder: "X-API-Key",
                        value: "{auth.api_key_name}",
                        oninput: move |evt| edit(|a, v| a.api_key_name = v, evt.value()),
                    }
                    span { class: "text-slate-300 font-medium", "Value" }
                    input {
                        autocorrect: "off",
                        autocapitalize: "off",
                        spellcheck: false,
                        r#type: "password",
                        class: theme::INPUT_MONO,
                        placeholder: "{{{{api_key}}}}",
                        value: "{auth.api_key_value}",
                        oninput: move |evt| edit(|a, v| a.api_key_value = v, evt.value()),
                    }
                    span { class: "text-slate-300 font-medium", "Add to" }
                    div { class: "relative max-w-xs",
                        select {
                            class: theme::SELECT,
                            value: match auth.api_key_in {
                                ApiKeyLocation::Header => "Header",
                                ApiKeyLocation::Query => "Query",
                            },
                            onchange: move |evt| edit(
                                |a, v| {
                                    a.api_key_in = match v.as_str() {
                                        "Query" => ApiKeyLocation::Query,
                                        _ => ApiKeyLocation::Header,
                                    }
                                },
                                evt.value(),
                            ),
                            option { value: "Header", "Header" }
                            option { value: "Query", "Query parameter" }
                        }
                        ChevronDown { size: 14, class: "absolute right-3 top-1/2 -translate-y-1/2 pointer-events-none text-slate-400" }
                    }
                },
                AuthType::ClientCredentials => rsx! {
                    span { class: "text-slate-300 font-medium", "Token URL" }
                    input {
                        autocorrect: "off",
                        autocapitalize: "off",
                        spellcheck: false,
                        placeholder: "https://auth.example.com/oauth/token",
                        class: theme::INPUT_MONO,
                        value: "{auth.cc_token_url}",
                        oninput: move |evt| edit(|a, v| a.cc_token_url = v, evt.value()),
                    }
                    span { class: "text-slate-300 font-medium", "Client ID" }
                    input {
                        autocorrect: "off",
                        autocapitalize: "off",
                        spellcheck: false,
                        class: theme::INPUT_MONO,
                        value: "{auth.cc_client_id}",
                        oninput: move |evt| edit(|a, v| a.cc_client_id = v, evt.value()),
                    }
                    span { class: "text-slate-300 font-medium", "Client Secret" }
                    input {
                        autocorrect: "off",
                        autocapitalize: "off",
                        spellcheck: false,
                        r#type: "password",
                        class: theme::INPUT_MONO,
                        value: "{auth.cc_client_secret}",
                        oninput: move |evt| edit(|a, v| a.cc_client_secret = v, evt.value()),
                    }
                    span { class: "text-slate-300 font-medium", "Scope" }
                    input {
                        autocorrect: "off",
                        autocapitalize: "off",
                        spellcheck: false,
                        placeholder: "Optional, space-separated",
                        class: theme::INPUT_MONO,
                        value: "{auth.cc_scope}",
                        oninput: move |evt| edit(|a, v| a.cc_scope = v, evt.value()),
                    }
                    span { class: "text-slate-300 font-medium", "Audience" }
                    input {
                        autocorrect: "off",
                        autocapitalize: "off",
                        spellcheck: false,
                        placeholder: "Optional",
                        class: theme::INPUT_MONO,
                        value: "{auth.cc_audience}",
                        oninput: move |evt| edit(|a, v| a.cc_audience = v, evt.value()),
                    }
                    span { class: "text-slate-300 font-medium", "Client authentication" }
                    div { class: "relative max-w-sm",
                        select {
                            class: theme::SELECT,
                            value: match auth.cc_client_auth {
                                ClientAuthMethod::BasicHeader => "BasicHeader",
                                ClientAuthMethod::Body => "Body",
                            },
                            onchange: move |evt| edit(
                                |a, v| {
                                    a.cc_client_auth = match v.as_str() {
                                        "Body" => ClientAuthMethod::Body,
                                        _ => ClientAuthMethod::BasicHeader,
                                    }
                                },
                                evt.value(),
                            ),
                            option { value: "BasicHeader", "Send as Basic Auth header" }
                            option { value: "Body", "Send client credentials in body" }
                        }
                        ChevronDown { size: 14, class: "absolute right-3 top-1/2 -translate-y-1/2 pointer-events-none text-slate-400" }
                    }
                    span {}
                    p { class: "flex items-start gap-2 text-xs text-slate-500",
                        Info { size: 14, class: "shrink-0 mt-px" }
                        "An access token is fetched from the token URL and sent as a Bearer token. Tokens are cached until they expire."
                    }
                },
            }
        }
    }
}
