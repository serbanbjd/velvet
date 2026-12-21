use crate::engine::models::{ApiKeyLocation, AppData, AuthConfig, AuthType, ClientAuthMethod};
use crate::engine::oauth::{self, AuthCodeSettings, TokenStatus};
use crate::engine::variables::request_scope;
use crate::icons::*;
use crate::theme;
use dioxus::core::{spawn_forever, Task};
use dioxus::prelude::*;
use std::collections::HashMap;

/// One change to the edited auth, applied by the owner to its own copy so
/// edits never race a stale clone.
pub type AuthEdit = Box<dyn FnOnce(&mut AuthConfig)>;

pub fn auth_type_label(auth_type: &AuthType) -> &'static str {
    match auth_type {
        AuthType::None => "No Auth",
        AuthType::Inherit => "Inherit",
        AuthType::Bearer => "Bearer Token",
        AuthType::Basic => "Basic Auth",
        AuthType::ApiKey => "API Key",
        AuthType::ClientCredentials => "OAuth 2.0 Client Credentials",
        AuthType::AuthorizationCode => "OAuth 2.0 Authorization Code (PKCE)",
    }
}

/// Auth type picker and its fields, shared by the request Auth tab and the
/// collection Authorization page. `children` is shown for `Inherit`.
#[component]
pub fn AuthEditor(
    auth: AuthConfig,
    allow_inherit: bool,
    on_edit: EventHandler<AuthEdit>,
    /// Index path of the folder the request is in (or that is being
    /// edited), for resolving `{{variables}}`
    /// when logging in with the Authorization Code grant.
    #[props(default)]
    at: Option<Vec<usize>>,
    /// Offer "No Auth". A sub-folder can't turn auth off (its requests
    /// would still get the outer folder's), so it doesn't.
    #[props(default = true)]
    allow_none: bool,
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
                        AuthType::AuthorizationCode => "AuthorizationCode",
                    },
                    onchange: move |evt| edit(
                        |a, v| {
                            a.auth_type = match v.as_str() {
                                "Inherit" => AuthType::Inherit,
                                "Bearer" => AuthType::Bearer,
                                "Basic" => AuthType::Basic,
                                "ApiKey" => AuthType::ApiKey,
                                "ClientCredentials" => AuthType::ClientCredentials,
                                "AuthorizationCode" => AuthType::AuthorizationCode,
                                _ => AuthType::None,
                            }
                        },
                        evt.value(),
                    ),
                    if allow_inherit {
                        option { value: "Inherit", {auth_type_label(&AuthType::Inherit)} }
                    }
                    if allow_none {
                        option { value: "None", {auth_type_label(&AuthType::None)} }
                    }
                    option { value: "Bearer", {auth_type_label(&AuthType::Bearer)} }
                    option { value: "Basic", {auth_type_label(&AuthType::Basic)} }
                    option { value: "ApiKey", {auth_type_label(&AuthType::ApiKey)} }
                    option { value: "ClientCredentials", {auth_type_label(&AuthType::ClientCredentials)} }
                    option { value: "AuthorizationCode", {auth_type_label(&AuthType::AuthorizationCode)} }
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
                AuthType::AuthorizationCode => rsx! {
                    AuthCodeFields { auth: auth.clone(), on_edit, at: at.clone() }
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

/// Field row: label in the first grid column, input in the second.
#[component]
fn TextField(
    label: &'static str,
    value: String,
    #[props(default)] placeholder: &'static str,
    #[props(default)] password: bool,
    on_input: EventHandler<String>,
) -> Element {
    rsx! {
        span { class: "text-slate-300 font-medium", "{label}" }
        input {
            autocorrect: "off",
            autocapitalize: "off",
            spellcheck: false,
            r#type: if password { "password" } else { "text" },
            placeholder,
            class: theme::INPUT_MONO,
            value: "{value}",
            oninput: move |evt| on_input.call(evt.value()),
        }
    }
}

#[derive(Clone, PartialEq)]
enum Login {
    Waiting(Task),
    Failed(String),
}

/// Browser logins in progress or failed, by token ([`AuthCodeSettings::key`]).
/// Kept outside the Auth tab, and run with `spawn_forever`, so a login goes
/// on while the user looks at another tab, and its state is there when the
/// tab is shown again.
static LOGINS: GlobalSignal<HashMap<String, Login>> = Signal::global(HashMap::new);

/// Authorization Code (PKCE) settings and the Get token button, which logs
/// in through the browser. The token is kept in memory and sent as Bearer.
#[component]
fn AuthCodeFields(
    auth: AuthConfig,
    on_edit: EventHandler<AuthEdit>,
    at: Option<Vec<usize>>,
) -> Element {
    let app_data = use_context::<Signal<AppData>>();
    let clients = use_context::<Signal<crate::engine::network::Clients>>();
    let edit = move |f: fn(&mut AuthConfig, String), value: String| {
        on_edit.call(Box::new(move |a: &mut AuthConfig| f(a, value)))
    };

    let scope = request_scope(&app_data.read(), at.as_deref());
    let settings = AuthCodeSettings::resolve(&auth, scope.as_ref());
    let status = match &settings {
        Ok(settings) => match oauth::token_status(settings) {
            TokenStatus::None => "No token yet".to_string(),
            TokenStatus::Valid { expires_in: None } => "Token ready".to_string(),
            TokenStatus::Valid {
                expires_in: Some(left),
            } => {
                let minutes = left.as_secs().div_ceil(60);
                format!(
                    "Token ready, expires in {minutes} minute{}",
                    if minutes == 1 { "" } else { "s" }
                )
            }
            TokenStatus::Refreshable => {
                "Token expired; it will be refreshed on the next send".to_string()
            }
            TokenStatus::Expired => "Token expired; get a new one".to_string(),
        },
        Err(reason) => format!("Can't log in yet: {reason}"),
    };
    let ready = settings.is_ok();
    let login = settings
        .as_ref()
        .ok()
        .and_then(|s| LOGINS.read().get(&s.key()).cloned());
    let waiting = matches!(login, Some(Login::Waiting(_)));
    let login_key = settings.as_ref().ok().map(|s| s.key());

    let get_token = move |_| {
        let Ok(settings) = settings.clone() else {
            return;
        };
        let key = settings.key();
        let client = match clients.read().for_url(&settings.token_url) {
            Ok(client) => client.clone(),
            Err(reason) => {
                LOGINS.write().insert(key, Login::Failed(reason));
                return;
            }
        };
        let task = spawn_forever({
            let key = key.clone();
            async move {
                let result = oauth::authorize(&client, &settings, |url| {
                    webbrowser::open(url).map_err(|e| e.to_string())
                })
                .await;
                // Also re-renders the Auth tab, which reads the new token status.
                let mut logins = LOGINS.write();
                match result {
                    Ok(()) => logins.remove(&key),
                    Err(reason) => logins.insert(key, Login::Failed(reason)),
                };
            }
        });
        LOGINS.write().insert(key, Login::Waiting(task));
    };
    // Stops waiting for a login the user abandoned (e.g. closed the tab).
    let cancel_login = move |_| {
        let Some(key) = &login_key else { return };
        if let Some(Login::Waiting(task)) = LOGINS.write().remove(key) {
            task.cancel();
        }
    };

    rsx! {
        TextField {
            label: "Authorization URL",
            value: auth.ac_auth_url.clone(),
            placeholder: "https://auth.example.com/authorize",
            on_input: move |v| edit(|a, v| a.ac_auth_url = v, v),
        }
        TextField {
            label: "Token URL",
            value: auth.cc_token_url.clone(),
            placeholder: "https://auth.example.com/oauth/token",
            on_input: move |v| edit(|a, v| a.cc_token_url = v, v),
        }
        TextField {
            label: "Client ID",
            value: auth.cc_client_id.clone(),
            on_input: move |v| edit(|a, v| a.cc_client_id = v, v),
        }
        TextField {
            label: "Client Secret",
            value: auth.cc_client_secret.clone(),
            placeholder: "Optional",
            password: true,
            on_input: move |v| edit(|a, v| a.cc_client_secret = v, v),
        }
        TextField {
            label: "Scope",
            value: auth.cc_scope.clone(),
            placeholder: "Optional, space-separated",
            on_input: move |v| edit(|a, v| a.cc_scope = v, v),
        }
        TextField {
            label: "Audience",
            value: auth.cc_audience.clone(),
            placeholder: "Optional",
            on_input: move |v| edit(|a, v| a.cc_audience = v, v),
        }
        span { class: "text-slate-300 font-medium", "Access token" }
        div { class: "flex flex-wrap items-center gap-3",
            button {
                class: "{theme::BUTTON_SECONDARY} h-9",
                disabled: !ready || waiting,
                onclick: get_token,
                if waiting {
                    span { class: "size-4 rounded-full border-2 border-slate-500/40 border-t-slate-200 animate-spin" }
                    "Waiting for the browser"
                } else {
                    "Get token"
                    ExternalLink { size: 14 }
                }
            }
            if waiting {
                button {
                    class: "{theme::BUTTON_GHOST} h-9",
                    onclick: cancel_login,
                    "Cancel"
                }
            }
            span { class: "text-xs text-slate-400", "{status}" }
        }
        if let Some(Login::Failed(reason)) = &login {
            span {}
            p { class: "flex items-start gap-2 text-xs text-rose-300 whitespace-pre-wrap break-words",
                AlertCircle { size: 14, class: "shrink-0 mt-px" }
                "{reason}"
            }
        }
        span {}
        p { class: "flex items-start gap-2 text-xs text-slate-500",
            Info { size: 14, class: "shrink-0 mt-px" }
            "Get token opens the login page in your browser, which sends you back to Velvet on 127.0.0.1. Register http://127.0.0.1/callback as a redirect URI (any port) with your provider. Tokens stay in memory until Velvet quits and are refreshed automatically when the provider sends a refresh token."
        }
    }
}
