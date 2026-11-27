use crate::engine::models::{
    split_url, AuthConfig, AuthType, BodyType, ClientAuthMethod, Environment, HttpMethod,
    RequestState, ResponseData,
};
use crate::engine::resolver::{resolve_path_params, resolve_variables};
use once_cell::sync::Lazy;
use std::collections::HashMap;
use std::sync::Mutex;
use web_time::{Duration, Instant};

fn error_response(body: String) -> ResponseData {
    ResponseData {
        status: 0,
        status_text: "Error".to_string(),
        body,
        time_ms: 0,
        size_bytes: 0,
    }
}

/// Resolves `url` to the final address to send the request to: substitutes
/// `{name}` path-param tokens first, then `{{name}}` environment variables,
/// then validates the result is non-empty and has a protocol. Kept
/// synchronous and side-effect-free so it's unit testable without an async
/// runtime.
fn resolve_request_url(
    url: &str,
    path_params: &[(String, String)],
    active_env: Option<&Environment>,
) -> Result<String, ResponseData> {
    let path_resolved = resolve_path_params(url, path_params).map_err(|missing| {
        error_response(format!(
            "Request failed: the following path parameters are not defined: {}",
            missing.join(", ")
        ))
    })?;

    let resolved_url = resolve_variables(&path_resolved, active_env).map_err(|missing| {
        error_response(format!(
            "Request failed: the following variables are not defined: {}",
            missing.join(", ")
        ))
    })?;

    if resolved_url.trim().is_empty() {
        return Err(error_response("Request failed: URL is empty".to_string()));
    }

    if !resolved_url.contains("://") {
        return Err(error_response(format!(
            "Request failed: Invalid URL '{}' - missing protocol (e.g., http:// or https://)",
            resolved_url
        )));
    }

    Ok(resolved_url)
}

fn resolve_or_error(value: &str, active_env: Option<&Environment>) -> Result<String, ResponseData> {
    resolve_variables(value, active_env).map_err(|missing| {
        error_response(format!(
            "Request failed: the following variables are not defined: {}",
            missing.join(", ")
        ))
    })
}

/// Client Credentials settings after `{{env_var}}` interpolation. Doubles as
/// the token cache key, so changing any field forces a fresh token.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ClientCredentials {
    token_url: String,
    client_id: String,
    client_secret: String,
    scope: String,
    audience: String,
    send_in_body: bool,
}

impl ClientCredentials {
    fn resolve(auth: &AuthConfig, active_env: Option<&Environment>) -> Result<Self, ResponseData> {
        let creds = Self {
            token_url: resolve_or_error(auth.cc_token_url.trim(), active_env)?,
            client_id: resolve_or_error(&auth.cc_client_id, active_env)?,
            client_secret: resolve_or_error(&auth.cc_client_secret, active_env)?,
            scope: resolve_or_error(auth.cc_scope.trim(), active_env)?,
            audience: resolve_or_error(auth.cc_audience.trim(), active_env)?,
            send_in_body: auth.cc_client_auth == ClientAuthMethod::Body,
        };
        if creds.token_url.is_empty() {
            return Err(error_response(
                "Request failed: Client Credentials token URL is empty".to_string(),
            ));
        }
        if !creds.token_url.contains("://") {
            return Err(error_response(format!(
                "Request failed: Invalid token URL '{}' - missing protocol (e.g., http:// or https://)",
                creds.token_url
            )));
        }
        Ok(creds)
    }

    /// Form fields for the token request body (RFC 6749 §4.4.2).
    fn form_fields(&self) -> Vec<(&'static str, String)> {
        let mut fields = vec![("grant_type", "client_credentials".to_string())];
        if !self.scope.is_empty() {
            fields.push(("scope", self.scope.clone()));
        }
        if !self.audience.is_empty() {
            fields.push(("audience", self.audience.clone()));
        }
        if self.send_in_body {
            fields.push(("client_id", self.client_id.clone()));
            fields.push(("client_secret", self.client_secret.clone()));
        }
        fields
    }
}

/// Parses a token endpoint response body into `(access_token, expires_in_secs)`.
fn parse_token_response(body: &str) -> Result<(String, Option<u64>), String> {
    let json: serde_json::Value = serde_json::from_str(body)
        .map_err(|e| format!("token response is not valid JSON: {}", e))?;
    let token = json
        .get("access_token")
        .and_then(|v| v.as_str())
        .filter(|t| !t.is_empty())
        .ok_or_else(|| "token response has no 'access_token' field".to_string())?;
    // Some servers send expires_in as a string.
    let expires_in = json.get("expires_in").and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
    });
    Ok((token.to_string(), expires_in))
}

/// Tokens are refreshed this long before the server-reported expiry so a
/// request doesn't go out with a token that expires in flight.
const TOKEN_EXPIRY_MARGIN: Duration = Duration::from_secs(30);

static TOKEN_CACHE: Lazy<Mutex<HashMap<ClientCredentials, (String, Instant)>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

/// Returns an access token for the Client Credentials grant, reusing a
/// cached one until shortly before it expires. Tokens without `expires_in`
/// are not cached.
async fn fetch_client_credentials_token(
    client: &reqwest::Client,
    auth: &AuthConfig,
    active_env: Option<&Environment>,
) -> Result<String, ResponseData> {
    let creds = ClientCredentials::resolve(auth, active_env)?;

    if let Ok(cache) = TOKEN_CACHE.lock() {
        if let Some((token, expires_at)) = cache.get(&creds) {
            if Instant::now() < *expires_at {
                return Ok(token.clone());
            }
        }
    }

    let mut token_request = client
        .post(&creds.token_url)
        .header(reqwest::header::ACCEPT, "application/json")
        .form(&creds.form_fields());
    if !creds.send_in_body {
        token_request = token_request.basic_auth(&creds.client_id, Some(&creds.client_secret));
    }

    let res = token_request.send().await.map_err(|e| {
        error_response(format!(
            "Request failed: could not fetch Client Credentials token: {}",
            e
        ))
    })?;
    let status = res.status();
    let body = res.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(error_response(format!(
            "Request failed: token endpoint returned {}\n\n{}",
            status, body
        )));
    }

    let (token, expires_in) = parse_token_response(&body)
        .map_err(|e| error_response(format!("Request failed: {}\n\n{}", e, body)))?;

    if let Some(secs) = expires_in {
        let lifetime = Duration::from_secs(secs);
        if lifetime > TOKEN_EXPIRY_MARGIN {
            if let Ok(mut cache) = TOKEN_CACHE.lock() {
                cache.insert(
                    creds,
                    (
                        token.clone(),
                        Instant::now() + lifetime - TOKEN_EXPIRY_MARGIN,
                    ),
                );
            }
        }
    }

    Ok(token)
}

pub async fn send_request(
    client: reqwest::Client,
    req: RequestState,
    active_env: Option<Environment>,
) -> ResponseData {
    let resolved_url = match resolve_request_url(&req.url, &req.path_params, active_env.as_ref()) {
        Ok(url) => url,
        Err(response) => return response,
    };

    let method = match req.method {
        HttpMethod::GET => reqwest::Method::GET,
        HttpMethod::POST => reqwest::Method::POST,
        HttpMethod::PUT => reqwest::Method::PUT,
        HttpMethod::DELETE => reqwest::Method::DELETE,
        HttpMethod::PATCH => reqwest::Method::PATCH,
    };

    // Strip the query string from the URL; params are the source of truth.
    // For backward compat, merge: req.params non-empty value wins, URL query fills in empty values,
    // and URL-only params are appended so old saved requests keep working.
    let (base_url, url_params) = split_url(&resolved_url);
    let mut request_builder = client.request(method, &base_url);

    let mut query_params: Vec<(String, String)> = Vec::new();
    let mut seen_keys: Vec<String> = Vec::new();

    for (k, v) in &req.params {
        if k.is_empty() {
            continue;
        }
        let resolved_k = match resolve_variables(k, active_env.as_ref()) {
            Ok(val) => val,
            Err(missing) => {
                return ResponseData {
                    status: 0,
                    status_text: "Error".to_string(),
                    body: format!(
                        "Request failed: the following variables are not defined: {}",
                        missing.join(", ")
                    ),
                    time_ms: 0,
                    size_bytes: 0,
                };
            }
        };
        // When params tab has an empty value, fall back to the value in the URL query string.
        let effective_v = if v.is_empty() {
            url_params
                .iter()
                .find(|(uk, _)| uk == k)
                .map(|(_, uv)| uv.as_str())
                .unwrap_or("")
                .to_string()
        } else {
            v.clone()
        };
        let resolved_v = match resolve_variables(&effective_v, active_env.as_ref()) {
            Ok(val) => val,
            Err(missing) => {
                return ResponseData {
                    status: 0,
                    status_text: "Error".to_string(),
                    body: format!(
                        "Request failed: the following variables are not defined: {}",
                        missing.join(", ")
                    ),
                    time_ms: 0,
                    size_bytes: 0,
                };
            }
        };
        seen_keys.push(resolved_k.clone());
        query_params.push((resolved_k, resolved_v));
    }

    // Include URL-only params not already handled via req.params (backward compat for old saves).
    for (k, v) in &url_params {
        if k.is_empty() || seen_keys.iter().any(|sk| sk == k) {
            continue;
        }
        let resolved_k = match resolve_variables(k, active_env.as_ref()) {
            Ok(val) => val,
            Err(missing) => {
                return ResponseData {
                    status: 0,
                    status_text: "Error".to_string(),
                    body: format!(
                        "Request failed: the following variables are not defined: {}",
                        missing.join(", ")
                    ),
                    time_ms: 0,
                    size_bytes: 0,
                };
            }
        };
        let resolved_v = match resolve_variables(v, active_env.as_ref()) {
            Ok(val) => val,
            Err(missing) => {
                return ResponseData {
                    status: 0,
                    status_text: "Error".to_string(),
                    body: format!(
                        "Request failed: the following variables are not defined: {}",
                        missing.join(", ")
                    ),
                    time_ms: 0,
                    size_bytes: 0,
                };
            }
        };
        query_params.push((resolved_k, resolved_v));
    }

    if !query_params.is_empty() {
        request_builder = request_builder.query(&query_params);
    }

    for (k, v) in &req.headers {
        if (req.body.body_type == BodyType::Multipart || req.body.body_type == BodyType::UrlEncoded)
            && k.to_lowercase() == "content-type"
        {
            continue;
        }

        // Skip common authentication headers if a dedicated Auth type is active to avoid conflicts
        if !matches!(req.auth.auth_type, AuthType::None | AuthType::Inherit) {
            let k_lower = k.to_lowercase();
            if k_lower == "authorization" || k_lower == "authentication" {
                continue;
            }
        }

        let resolved_k = match resolve_variables(k, active_env.as_ref()) {
            Ok(val) => val,
            Err(missing) => {
                return ResponseData {
                    status: 0,
                    status_text: "Error".to_string(),
                    body: format!(
                        "Request failed: the following variables are not defined: {}",
                        missing.join(", ")
                    ),
                    time_ms: 0,
                    size_bytes: 0,
                };
            }
        };
        let resolved_v = match resolve_variables(v, active_env.as_ref()) {
            Ok(val) => val,
            Err(missing) => {
                return ResponseData {
                    status: 0,
                    status_text: "Error".to_string(),
                    body: format!(
                        "Request failed: the following variables are not defined: {}",
                        missing.join(", ")
                    ),
                    time_ms: 0,
                    size_bytes: 0,
                };
            }
        };
        request_builder = request_builder.header(resolved_k, resolved_v);
    }

    match req.auth.auth_type {
        AuthType::Bearer => {
            let token = match resolve_variables(&req.auth.bearer_token, active_env.as_ref()) {
                Ok(val) => val,
                Err(missing) => {
                    return ResponseData {
                        status: 0,
                        status_text: "Error".to_string(),
                        body: format!(
                            "Request failed: the following variables are not defined: {}",
                            missing.join(", ")
                        ),
                        time_ms: 0,
                        size_bytes: 0,
                    };
                }
            };
            request_builder = request_builder.bearer_auth(token);
        }
        AuthType::Basic => {
            let user = match resolve_variables(&req.auth.basic_username, active_env.as_ref()) {
                Ok(val) => val,
                Err(missing) => {
                    return ResponseData {
                        status: 0,
                        status_text: "Error".to_string(),
                        body: format!(
                            "Request failed: the following variables are not defined: {}",
                            missing.join(", ")
                        ),
                        time_ms: 0,
                        size_bytes: 0,
                    };
                }
            };
            let pass = match resolve_variables(&req.auth.basic_password, active_env.as_ref()) {
                Ok(val) => val,
                Err(missing) => {
                    return ResponseData {
                        status: 0,
                        status_text: "Error".to_string(),
                        body: format!(
                            "Request failed: the following variables are not defined: {}",
                            missing.join(", ")
                        ),
                        time_ms: 0,
                        size_bytes: 0,
                    };
                }
            };
            request_builder = request_builder.basic_auth(user, Some(pass));
        }
        AuthType::ClientCredentials => {
            match fetch_client_credentials_token(&client, &req.auth, active_env.as_ref()).await {
                Ok(token) => request_builder = request_builder.bearer_auth(token),
                Err(response) => return response,
            }
        }
        // Callers resolve Inherit to the collection's auth (see
        // `variables::request_auth`); one left over sends nothing.
        AuthType::None | AuthType::Inherit => {}
    }

    match &req.body.body_type {
        BodyType::Multipart => {
            let mut form = reqwest::multipart::Form::new();
            for field in &req.body.multipart_fields {
                let resolved_k = match resolve_variables(&field.key, active_env.as_ref()) {
                    Ok(val) => val,
                    Err(missing) => {
                        return ResponseData {
                            status: 0,
                            status_text: "Error".to_string(),
                            body: format!(
                                "Request failed: the following variables are not defined: {}",
                                missing.join(", ")
                            ),
                            time_ms: 0,
                            size_bytes: 0,
                        };
                    }
                };
                let resolved_v = match resolve_variables(&field.value, active_env.as_ref()) {
                    Ok(val) => val,
                    Err(missing) => {
                        return ResponseData {
                            status: 0,
                            status_text: "Error".to_string(),
                            body: format!(
                                "Request failed: the following variables are not defined: {}",
                                missing.join(", ")
                            ),
                            time_ms: 0,
                            size_bytes: 0,
                        };
                    }
                };

                if field.is_file {
                    match std::fs::read(&resolved_v) {
                        Ok(bytes) => {
                            let filename = std::path::Path::new(&resolved_v)
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("file")
                                .to_string();
                            form = form.part(
                                resolved_k,
                                reqwest::multipart::Part::bytes(bytes).file_name(filename),
                            );
                        }
                        Err(e) => {
                            return ResponseData {
                                status: 0,
                                status_text: "Error".to_string(),
                                body: format!(
                                    "Request failed: failed to read file '{}': {}",
                                    resolved_v, e
                                ),
                                time_ms: 0,
                                size_bytes: 0,
                            };
                        }
                    }
                } else {
                    form = form.text(resolved_k, resolved_v);
                }
            }
            request_builder = request_builder.multipart(form);
        }
        BodyType::UrlEncoded => {
            let mut fields = Vec::new();
            for (k, v) in &req.body.url_encoded_fields {
                let resolved_k = match resolve_variables(k, active_env.as_ref()) {
                    Ok(val) => val,
                    Err(missing) => {
                        return ResponseData {
                            status: 0,
                            status_text: "Error".to_string(),
                            body: format!(
                                "Request failed: the following variables are not defined: {}",
                                missing.join(", ")
                            ),
                            time_ms: 0,
                            size_bytes: 0,
                        };
                    }
                };
                let resolved_v = match resolve_variables(v, active_env.as_ref()) {
                    Ok(val) => val,
                    Err(missing) => {
                        return ResponseData {
                            status: 0,
                            status_text: "Error".to_string(),
                            body: format!(
                                "Request failed: the following variables are not defined: {}",
                                missing.join(", ")
                            ),
                            time_ms: 0,
                            size_bytes: 0,
                        };
                    }
                };
                fields.push((resolved_k, resolved_v));
            }
            request_builder = request_builder.form(&fields);
        }
        BodyType::Binary => {
            let resolved_path =
                match resolve_variables(&req.body.binary_file_path, active_env.as_ref()) {
                    Ok(val) => val,
                    Err(missing) => {
                        return ResponseData {
                            status: 0,
                            status_text: "Error".to_string(),
                            body: format!(
                                "Request failed: the following variables are not defined: {}",
                                missing.join(", ")
                            ),
                            time_ms: 0,
                            size_bytes: 0,
                        };
                    }
                };
            if !resolved_path.is_empty() {
                match std::fs::read(&resolved_path) {
                    Ok(bytes) => {
                        request_builder = request_builder.body(bytes);
                    }
                    Err(e) => {
                        return ResponseData {
                            status: 0,
                            status_text: "Error".to_string(),
                            body: format!(
                                "Request failed: failed to read file '{}': {}",
                                resolved_path, e
                            ),
                            time_ms: 0,
                            size_bytes: 0,
                        };
                    }
                }
            }
        }
        BodyType::Raw => {
            let resolved_body = match resolve_variables(&req.body.raw_content, active_env.as_ref())
            {
                Ok(val) => val,
                Err(missing) => {
                    return ResponseData {
                        status: 0,
                        status_text: "Error".to_string(),
                        body: format!(
                            "Request failed: the following variables are not defined: {}",
                            missing.join(", ")
                        ),
                        time_ms: 0,
                        size_bytes: 0,
                    };
                }
            };
            request_builder = request_builder.body(resolved_body);
        }
        BodyType::None => {}
    }

    let start_time = web_time::Instant::now();
    let response = request_builder.send().await;
    let time_ms = start_time.elapsed().as_millis() as u64;

    match response {
        Ok(res) => {
            let status = res.status().as_u16();
            let status_text = res
                .status()
                .canonical_reason()
                .unwrap_or("Unknown")
                .to_string();

            // Note: res.text() consumes the response body
            let body = res.text().await.unwrap_or_else(|_| "".to_string());
            let size_bytes = body.len();

            ResponseData {
                status,
                status_text,
                body,
                time_ms,
                size_bytes,
            }
        }
        Err(err) => ResponseData {
            status: 0,
            status_text: "Error".to_string(),
            body: format!("Request failed: {}", err),
            time_ms,
            size_bytes: 0,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env_with(vars: &[(&str, &str)]) -> Environment {
        let mut env = Environment::from_map(
            "test",
            vars.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<HashMap<_, _>>(),
        );
        env.is_active = true;
        env
    }

    #[test]
    fn resolve_request_url_substitutes_path_params_before_env_vars() {
        let env = env_with(&[("base_url", "https://api.example.com")]);
        let path_params = vec![("case_type".to_string(), "CIV-1".to_string())];
        let result = resolve_request_url("{{base_url}}/case/{case_type}", &path_params, Some(&env));
        assert_eq!(result, Ok("https://api.example.com/case/CIV-1".to_string()));
    }

    #[test]
    fn resolve_request_url_errors_on_missing_path_param() {
        let result = resolve_request_url("https://api.com/case/{case_type}", &[], None);
        let response = result.expect_err("expected missing path parameter to error");
        assert!(response
            .body
            .contains("the following path parameters are not defined: case_type"));
    }

    #[test]
    fn resolve_request_url_errors_on_empty_url() {
        let result = resolve_request_url("", &[], None);
        let response = result.expect_err("expected empty url to error");
        assert_eq!(response.body, "Request failed: URL is empty");
    }

    #[test]
    fn resolve_request_url_errors_on_missing_protocol() {
        let result = resolve_request_url("api.com/case", &[], None);
        let response = result.expect_err("expected missing protocol to error");
        assert!(response.body.contains("missing protocol"));
    }

    fn cc_auth() -> AuthConfig {
        AuthConfig {
            auth_type: AuthType::ClientCredentials,
            cc_token_url: "{{idp}}/oauth/token".to_string(),
            cc_client_id: "{{client_id}}".to_string(),
            cc_client_secret: "shh".to_string(),
            cc_scope: "read write".to_string(),
            ..AuthConfig::default()
        }
    }

    #[test]
    fn client_credentials_resolve_interpolates_env_vars() {
        let env = env_with(&[("idp", "https://idp.example.com"), ("client_id", "abc")]);
        let creds = ClientCredentials::resolve(&cc_auth(), Some(&env)).unwrap();
        assert_eq!(creds.token_url, "https://idp.example.com/oauth/token");
        assert_eq!(creds.client_id, "abc");
        assert!(!creds.send_in_body);
    }

    #[test]
    fn client_credentials_resolve_errors_on_missing_variable() {
        let response = ClientCredentials::resolve(&cc_auth(), None)
            .expect_err("expected missing vars to error");
        assert!(response
            .body
            .contains("the following variables are not defined: idp"));
    }

    #[test]
    fn client_credentials_resolve_errors_on_empty_token_url() {
        let auth = AuthConfig {
            cc_token_url: "  ".to_string(),
            ..cc_auth()
        };
        let env = env_with(&[("client_id", "abc")]);
        let response =
            ClientCredentials::resolve(&auth, Some(&env)).expect_err("expected empty url to error");
        assert!(response.body.contains("token URL is empty"));
    }

    #[test]
    fn client_credentials_form_fields_omit_credentials_for_basic_header() {
        let env = env_with(&[("idp", "https://idp.example.com"), ("client_id", "abc")]);
        let creds = ClientCredentials::resolve(&cc_auth(), Some(&env)).unwrap();
        assert_eq!(
            creds.form_fields(),
            vec![
                ("grant_type", "client_credentials".to_string()),
                ("scope", "read write".to_string())
            ]
        );
    }

    #[test]
    fn client_credentials_form_fields_include_credentials_for_body() {
        let auth = AuthConfig {
            cc_client_auth: ClientAuthMethod::Body,
            cc_scope: String::new(),
            cc_audience: "https://api.example.com".to_string(),
            ..cc_auth()
        };
        let env = env_with(&[("idp", "https://idp.example.com"), ("client_id", "abc")]);
        let creds = ClientCredentials::resolve(&auth, Some(&env)).unwrap();
        assert_eq!(
            creds.form_fields(),
            vec![
                ("grant_type", "client_credentials".to_string()),
                ("audience", "https://api.example.com".to_string()),
                ("client_id", "abc".to_string()),
                ("client_secret", "shh".to_string()),
            ]
        );
    }

    #[test]
    fn parse_token_response_reads_token_and_expiry() {
        let body = r#"{"access_token":"tok","token_type":"Bearer","expires_in":3600}"#;
        assert_eq!(
            parse_token_response(body),
            Ok(("tok".to_string(), Some(3600)))
        );
    }

    #[test]
    fn parse_token_response_accepts_string_expiry_and_missing_expiry() {
        assert_eq!(
            parse_token_response(r#"{"access_token":"t","expires_in":"60"}"#),
            Ok(("t".to_string(), Some(60)))
        );
        assert_eq!(
            parse_token_response(r#"{"access_token":"t"}"#),
            Ok(("t".to_string(), None))
        );
    }

    #[test]
    fn parse_token_response_errors_without_access_token() {
        assert!(parse_token_response(r#"{"error":"invalid_client"}"#)
            .unwrap_err()
            .contains("access_token"));
        assert!(parse_token_response("not json")
            .unwrap_err()
            .contains("not valid JSON"));
    }
}
