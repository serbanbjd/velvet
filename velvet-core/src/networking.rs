use crate::models::{
    decode_raw_rows, is_text_body, media_type, percent_decode, split_url, ApiKeyLocation,
    AuthConfig, AuthType, BodyType, ClientAuthMethod, Environment, HttpMethod, KeyValue,
    RequestState, ResponseData,
};
use crate::network::Clients;
use crate::resolver::{resolve_path_params, resolve_variables};
use once_cell::sync::Lazy;
use std::collections::HashMap;
use std::sync::Mutex;
use web_time::{Duration, Instant};

/// Why a request could not be sent or got no response. Its message is what
/// the response pane and velvet-cli show.
#[derive(Debug, Clone, PartialEq)]
pub enum SendError {
    /// `{{name}}` variables with no value in the active scope.
    MissingVariables(Vec<String>),
    /// `{name}` tokens in the URL with no path parameter value.
    MissingPathParams(Vec<String>),
    EmptyUrl,
    /// The URL after resolving variables has no `scheme://`.
    MissingProtocol(String),
    /// A body file (multipart field or binary body) could not be read.
    FileRead {
        path: String,
        reason: String,
    },
    /// An OAuth 2 access token could not be obtained.
    Token(String),
    /// A value the request uses is a reference to a keychain entry that
    /// isn't on this computer (see [`crate::secrets`]).
    MissingSecret,
    /// A pre-request script failed, so the request was not sent. Holds the
    /// script's error (see [`crate::scripting`]).
    Script(String),
    /// The body could not be built (for example GraphQL variables that
    /// aren't a JSON object).
    Body(String),
    /// The user stopped the request before a response arrived.
    Cancelled,
    /// The request was sent but failed (DNS, connection, TLS, timeout...).
    Network {
        message: String,
        time_ms: u64,
    },
}

impl std::fmt::Display for SendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Request failed: ")?;
        match self {
            SendError::MissingVariables(names) => write!(
                f,
                "the following variables are not defined: {}",
                names.join(", ")
            ),
            SendError::MissingPathParams(names) => write!(
                f,
                "the following path parameters are not defined: {}",
                names.join(", ")
            ),
            SendError::EmptyUrl => write!(f, "URL is empty"),
            SendError::MissingProtocol(url) => write!(
                f,
                "Invalid URL '{}' - missing protocol (e.g., http:// or https://)",
                url
            ),
            SendError::FileRead { path, reason } => {
                write!(f, "failed to read file '{}': {}", path, reason)
            }
            SendError::MissingSecret => write!(f, "{}", crate::secrets::MISSING_SECRET_MESSAGE),
            SendError::Cancelled => write!(f, "cancelled before a response arrived"),
            SendError::Body(message) => write!(f, "{}", message),
            SendError::Script(message) => {
                write!(f, "not sent, because a script failed.\n\n{}", message)
            }
            SendError::Token(message) | SendError::Network { message, .. } => {
                write!(f, "{}", message)
            }
        }
    }
}

impl std::error::Error for SendError {}

impl SendError {
    /// How long the request ran before failing; 0 when it was never sent.
    pub fn time_ms(&self) -> u64 {
        match self {
            SendError::Network { time_ms, .. } => *time_ms,
            _ => 0,
        }
    }

    /// The error as a response with status 0, which is how the response
    /// pane, saved tabs and velvet-cli show a failed send.
    pub fn to_response(&self) -> ResponseData {
        ResponseData {
            status: 0,
            status_text: "Error".to_string(),
            body: self.to_string(),
            time_ms: self.time_ms(),
            ..ResponseData::default()
        }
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
) -> Result<String, SendError> {
    let path_resolved =
        resolve_path_params(url, path_params).map_err(SendError::MissingPathParams)?;
    let resolved_url = resolve_or_error(&path_resolved, active_env)?;

    if resolved_url.trim().is_empty() {
        return Err(SendError::EmptyUrl);
    }

    if !resolved_url.contains("://") {
        return Err(SendError::MissingProtocol(resolved_url));
    }

    Ok(resolved_url)
}

pub(crate) fn resolve_or_error(
    value: &str,
    active_env: Option<&Environment>,
) -> Result<String, SendError> {
    let resolved = resolve_variables(value, active_env).map_err(SendError::MissingVariables)?;
    // Only what the request actually sends gets here, so a missing secret
    // it doesn't use never stops it.
    if crate::secrets::is_unresolved(&resolved) {
        return Err(SendError::MissingSecret);
    }
    Ok(resolved)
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
    fn resolve(auth: &AuthConfig, active_env: Option<&Environment>) -> Result<Self, SendError> {
        let creds = Self {
            token_url: resolve_or_error(auth.cc_token_url.trim(), active_env)?,
            client_id: resolve_or_error(&auth.cc_client_id, active_env)?,
            client_secret: resolve_or_error(&auth.cc_client_secret, active_env)?,
            scope: resolve_or_error(auth.cc_scope.trim(), active_env)?,
            audience: resolve_or_error(auth.cc_audience.trim(), active_env)?,
            send_in_body: auth.cc_client_auth == ClientAuthMethod::Body,
        };
        if creds.token_url.is_empty() {
            return Err(SendError::Token(
                "Client Credentials token URL is empty".to_string(),
            ));
        }
        if !creds.token_url.contains("://") {
            return Err(SendError::Token(format!(
                "Invalid token URL '{}' - missing protocol (e.g., http:// or https://)",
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
    clients: &Clients,
    auth: &AuthConfig,
    active_env: Option<&Environment>,
) -> Result<String, SendError> {
    let creds = ClientCredentials::resolve(auth, active_env)?;

    if let Ok(cache) = TOKEN_CACHE.lock() {
        if let Some((token, expires_at)) = cache.get(&creds) {
            if Instant::now() < *expires_at {
                return Ok(token.clone());
            }
        }
    }

    let mut token_request = clients
        .for_url(&creds.token_url)
        .map_err(SendError::Token)?
        .post(&creds.token_url)
        .header(reqwest::header::ACCEPT, "application/json")
        .form(&creds.form_fields());
    if !creds.send_in_body {
        token_request = token_request.basic_auth(&creds.client_id, Some(&creds.client_secret));
    }

    let res = token_request.send().await.map_err(|e| {
        SendError::Token(format!("could not fetch Client Credentials token: {}", e))
    })?;
    let status = res.status();
    let body = res.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(SendError::Token(format!(
            "token endpoint returned {}\n\n{}",
            status, body
        )));
    }

    let (token, expires_in) =
        parse_token_response(&body).map_err(|e| SendError::Token(format!("{}\n\n{}", e, body)))?;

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

/// Sends `req` with `{{variables}}` resolved from `active_env`. Any HTTP
/// status counts as a response; [`SendError`] covers everything that kept a
/// response from arriving. Use [`SendError::to_response`] to show an error
/// where a response is expected.
pub async fn send_request(
    clients: &Clients,
    req: RequestState,
    active_env: Option<Environment>,
) -> Result<ResponseData, SendError> {
    let request_builder = build_request(clients, &req, active_env.as_ref()).await?;

    // Where a timeout comes from, for its error.
    let timeout_hint = match req.settings.timeout_secs.filter(|s| *s > 0) {
        Some(secs) => format!("{secs} s, this request's Settings tab"),
        None => "see Network settings".to_string(),
    };
    let start_time = web_time::Instant::now();
    let elapsed_ms = || start_time.elapsed().as_millis() as u64;
    let response = request_builder.send().await;

    match response {
        Ok(res) => {
            let headers_ms = elapsed_ms();
            let http_version = format!("{:?}", res.version());
            let status = res.status().as_u16();
            let status_text = res
                .status()
                .canonical_reason()
                .unwrap_or("Unknown")
                .to_string();

            let content_type = res
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            let headers = res
                .headers()
                .iter()
                .map(|(name, value)| {
                    (
                        name.to_string(),
                        String::from_utf8_lossy(value.as_bytes()).into_owned(),
                    )
                })
                .collect();
            // The time includes reading the body, not just the headers.
            let bytes = res.bytes().await.map_err(|err| SendError::Network {
                message: format!(
                    "the server answered {status} but the response body could not be read{}: {}",
                    if err.is_timeout() {
                        format!(" in time ({timeout_hint})")
                    } else {
                        String::new()
                    },
                    error_chain(&err)
                ),
                time_ms: elapsed_ms(),
            })?;
            let bytes = bytes.to_vec();
            let time_ms = elapsed_ms();
            Ok(ResponseData {
                headers,
                headers_ms,
                http_version,
                serial: ResponseData::next_serial(),
                ..response_from_bytes(status, status_text, content_type, bytes, time_ms)
            })
        }
        Err(err) => Err(SendError::Network {
            message: if err.is_timeout() {
                format!(
                    "no answer from the server in time ({timeout_hint}): {}",
                    error_chain(&err)
                )
            } else {
                error_chain(&err)
            },
            time_ms: elapsed_ms(),
        }),
    }
}

/// `err` and its causes, so a TLS or proxy failure says what went wrong
/// instead of only "error sending request".
fn error_chain(err: &dyn std::error::Error) -> String {
    let mut message = err.to_string();
    let mut source = err.source();
    while let Some(cause) = source {
        let text = cause.to_string();
        if !message.contains(&text) {
            message.push_str(": ");
            message.push_str(&text);
        }
        source = cause.source();
    }
    message
}

/// Builds the response for a body: text bodies are decoded (invalid UTF-8
/// is replaced), binary ones keep their bytes and get a short description.
fn response_from_bytes(
    status: u16,
    status_text: String,
    content_type: String,
    bytes: Vec<u8>,
    time_ms: u64,
) -> ResponseData {
    let size_bytes = bytes.len();
    if is_text_body(&content_type, &bytes) {
        return ResponseData {
            status,
            status_text,
            body: String::from_utf8_lossy(&bytes).into_owned(),
            time_ms,
            size_bytes,
            content_type,
            ..ResponseData::default()
        };
    }
    let kind = if content_type.is_empty() {
        "binary data".to_string()
    } else {
        media_type(&content_type)
    };
    ResponseData {
        status,
        status_text,
        body: format!(
            "{}{kind}, {size_bytes} bytes), not shown as text.",
            crate::models::BINARY_DESCRIPTION
        ),
        time_ms,
        size_bytes,
        content_type,
        binary: Some(std::sync::Arc::new(bytes)),
        ..ResponseData::default()
    }
}

fn reqwest_method(method: &HttpMethod) -> reqwest::Method {
    match method {
        HttpMethod::GET => reqwest::Method::GET,
        HttpMethod::POST => reqwest::Method::POST,
        HttpMethod::PUT => reqwest::Method::PUT,
        HttpMethod::DELETE => reqwest::Method::DELETE,
        HttpMethod::PATCH => reqwest::Method::PATCH,
        HttpMethod::HEAD => reqwest::Method::HEAD,
        HttpMethod::OPTIONS => reqwest::Method::OPTIONS,
    }
}

/// Resolves a key/value pair, failing on the first undefined variable.
fn resolve_pair(
    key: &str,
    value: &str,
    active_env: Option<&Environment>,
) -> Result<(String, String), SendError> {
    Ok((
        resolve_or_error(key, active_env)?,
        resolve_or_error(value, active_env)?,
    ))
}

/// Everything needed to send `req`, with variables resolved and files read.
/// A WebSocket request's `ws://`/`wss://` URL is sent as `http://`/`https://`
/// (its handshake is a plain HTTP request).
pub(crate) async fn build_request(
    clients: &Clients,
    req: &RequestState,
    active_env: Option<&Environment>,
) -> Result<reqwest::RequestBuilder, SendError> {
    let (base_url, query) = url_and_query(req, active_env)?;
    let base_url = if req.is_websocket() {
        crate::websocket::handshake_url(&base_url)
    } else {
        base_url
    };
    let client = clients
        .for_request(&base_url, &req.settings.send_settings())
        .map_err(|message| SendError::Network {
            message,
            time_ms: 0,
        })?;
    let mut builder = client.request(reqwest_method(&req.method), &base_url);
    // A request's own timeout covers the whole exchange.
    if let Some(secs) = req.settings.timeout_secs.filter(|s| *s > 0) {
        builder = builder.timeout(std::time::Duration::from_secs(secs));
    }
    if !query.is_empty() {
        builder = builder.query(&query);
    }
    for (key, value) in header_pairs(req, active_env)? {
        builder = builder.header(key, value);
    }
    builder = apply_auth(builder, clients, &req.auth, active_env).await?;
    apply_body(builder, req, active_env).await
}

/// The URL to send to without its query, and the query pairs (not yet
/// encoded), with variables resolved: what sending uses.
pub fn url_and_query(
    req: &RequestState,
    active_env: Option<&Environment>,
) -> Result<(String, Vec<(String, String)>), SendError> {
    let path_resolved =
        resolve_path_params(&req.url, &req.path_params).map_err(SendError::MissingPathParams)?;
    // Strip the query string from the URL; params are the source of truth.
    // It's split off and decoded before variables are filled in, so a
    // value like `a+b` or `%41` coming from a variable is sent as it is.
    let (base_url, url_params) = split_url(&path_resolved);
    // A request saved before the table held plain text is read as plain.
    let mut params = req.params.clone();
    decode_raw_rows(&mut params, &url_params);
    let url_params: Vec<(String, String)> = url_params
        .into_iter()
        .map(|(k, v)| (percent_decode(&k), percent_decode(&v)))
        .collect();
    let base_url = resolve_request_url(&base_url, &[], active_env)?;
    let query = query_params(&params, &url_params, active_env)?;
    Ok((base_url, query))
}

/// A URL query pair after its variables are filled in. A bare `{{common}}`
/// whose value is query text (`page=1&limit=50`) is that text's pairs, as
/// it was when the whole URL was filled in before splitting.
///
/// `written` is the key as the URL has it, before variables: only a key
/// that held a variable is split, so an encoded `%3D` in a plain key stays.
pub fn query_text_pairs(written: &str, (key, value): (String, String)) -> Vec<(String, String)> {
    if !value.is_empty() || !written.contains("{{") || !(key.contains('=') || key.contains('&')) {
        return vec![(key, value)];
    }
    key.split('&')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (k, v) = part.split_once('=').unwrap_or((part, ""));
            (percent_decode(k), percent_decode(v))
        })
        .collect()
}

/// The query string to send. The params table holds plain text and is
/// encoded once here, whatever it holds: a `%20` in a row is sent as
/// `%2520`. For backward compatibility the table is merged with the URL's
/// own query: a non-empty table value wins, an empty one falls back to the
/// URL's value, and URL-only params are appended so old saved requests keep
/// working. `url_params` are decoded. An old row may still hold its key in
/// URL form (see [`decode_raw_rows`]), so a table key matches a URL key
/// either as it is or decoded.
fn query_params(
    params: &[KeyValue],
    url_params: &[(String, String)],
    active_env: Option<&Environment>,
) -> Result<Vec<(String, String)>, SendError> {
    let mut query = Vec::new();
    // A row that is turned off isn't sent, even if the URL still has it.
    let mut seen_keys: Vec<String> = params
        .iter()
        .filter(|p| !p.enabled)
        .flat_map(|p| [percent_decode(&p.key), p.key.clone()])
        .collect();

    for (k, v) in params
        .iter()
        .filter(|p| p.enabled)
        .map(|p| (&p.key, &p.value))
    {
        if k.is_empty() {
            continue;
        }
        let effective_v = if v.is_empty() {
            let decoded = percent_decode(k);
            url_params
                .iter()
                .find(|(uk, _)| uk == k || *uk == decoded)
                .map(|(_, uv)| uv.as_str())
                .unwrap_or("")
        } else {
            v.as_str()
        };
        let pair = resolve_pair(k, effective_v, active_env)?;
        seen_keys.push(percent_decode(&pair.0));
        seen_keys.push(pair.0.clone());
        query.push(pair);
    }

    for (k, v) in url_params {
        if k.is_empty() {
            continue;
        }
        for pair in query_text_pairs(k, resolve_pair(k, v, active_env)?) {
            // `pair.0` is decoded already; decoding again would turn a
            // `%2B` that became `+` into a space.
            if seen_keys.contains(&pair.0) {
                continue;
            }
            query.push(pair);
        }
    }
    Ok(query)
}

/// The request's own headers, minus the ones a body type or auth sets.
fn header_pairs(
    req: &RequestState,
    active_env: Option<&Environment>,
) -> Result<Vec<(String, String)>, SendError> {
    let form_body = matches!(
        req.body.body_type,
        BodyType::Multipart | BodyType::UrlEncoded
    );
    // An API key name may itself be a `{{variable}}`.
    let mut auth = req.auth.clone();
    if let Ok(name) = resolve_variables(&auth.api_key_name, active_env) {
        auth.api_key_name = name;
    }

    let mut headers = Vec::new();
    for (k, v) in req
        .headers
        .iter()
        .filter(|h| h.enabled)
        .map(|h| (&h.key, &h.value))
    {
        let k_lower = k.to_lowercase();
        // reqwest sets the multipart boundary / form content type itself.
        if form_body && k_lower == "content-type" {
            continue;
        }
        // The auth type sets this header itself; don't send two.
        if auth.overrides_header(k) {
            continue;
        }
        headers.push(resolve_pair(k, v, active_env)?);
    }
    Ok(headers)
}

async fn apply_auth(
    builder: reqwest::RequestBuilder,
    clients: &Clients,
    auth: &AuthConfig,
    active_env: Option<&Environment>,
) -> Result<reqwest::RequestBuilder, SendError> {
    Ok(match auth.auth_type {
        AuthType::Bearer => builder.bearer_auth(resolve_or_error(&auth.bearer_token, active_env)?),
        AuthType::Basic => {
            let user = resolve_or_error(&auth.basic_username, active_env)?;
            let pass = resolve_or_error(&auth.basic_password, active_env)?;
            builder.basic_auth(user, Some(pass))
        }
        AuthType::ClientCredentials => {
            builder.bearer_auth(fetch_client_credentials_token(clients, auth, active_env).await?)
        }
        AuthType::AuthorizationCode => {
            let settings = crate::oauth::AuthCodeSettings::resolve(auth, active_env)
                .map_err(|e| SendError::Token(format!("OAuth 2.0 Authorization Code: {e}")))?;
            let client = clients
                .for_url(&settings.token_url)
                .map_err(SendError::Token)?;
            let token = crate::oauth::access_token(client, &settings)
                .await
                .map_err(|e| SendError::Token(format!("OAuth 2.0 Authorization Code: {e}")))?;
            builder.bearer_auth(token)
        }
        AuthType::ApiKey => {
            let name = resolve_or_error(&auth.api_key_name, active_env)?;
            let value = resolve_or_error(&auth.api_key_value, active_env)?;
            if name.trim().is_empty() {
                builder
            } else {
                match auth.api_key_in {
                    ApiKeyLocation::Header => builder.header(name.trim(), value),
                    ApiKeyLocation::Query => builder.query(&[(name.trim(), value)]),
                }
            }
        }
        // Callers resolve Inherit to the collection's auth (see
        // `variables::request_auth`); one left over sends nothing.
        AuthType::None | AuthType::Inherit => builder,
    })
}

/// Reads a file for the request body without blocking the UI's executor.
async fn read_body_file(path: &str) -> Result<Vec<u8>, SendError> {
    tokio::fs::read(path)
        .await
        .map_err(|e| SendError::FileRead {
            path: path.to_string(),
            reason: e.to_string(),
        })
}

async fn apply_body(
    builder: reqwest::RequestBuilder,
    req: &RequestState,
    active_env: Option<&Environment>,
) -> Result<reqwest::RequestBuilder, SendError> {
    let body = &req.body;
    Ok(match body.body_type {
        BodyType::Multipart => {
            let mut form = reqwest::multipart::Form::new();
            for field in body.multipart_fields.iter().filter(|f| f.enabled) {
                let (key, value) = resolve_pair(&field.key, &field.value, active_env)?;
                if field.is_file {
                    let bytes = read_body_file(&value).await?;
                    let filename = std::path::Path::new(&value)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("file")
                        .to_string();
                    form = form.part(
                        key,
                        reqwest::multipart::Part::bytes(bytes).file_name(filename),
                    );
                } else {
                    form = form.text(key, value);
                }
            }
            builder.multipart(form)
        }
        BodyType::UrlEncoded => {
            let fields = body
                .url_encoded_fields
                .iter()
                .filter(|f| f.enabled)
                .map(|f| resolve_pair(&f.key, &f.value, active_env))
                .collect::<Result<Vec<_>, _>>()?;
            builder.form(&fields)
        }
        BodyType::Binary => {
            let path = resolve_or_error(&body.binary_file_path, active_env)?;
            if path.is_empty() {
                builder
            } else {
                builder.body(read_body_file(&path).await?)
            }
        }
        BodyType::Raw => builder.body(resolve_or_error(&body.raw_content, active_env)?),
        BodyType::GraphQL => {
            let query = resolve_or_error(&body.graphql_query, active_env)?;
            let variables = resolve_or_error(&body.graphql_variables, active_env)?;
            let json = crate::models::graphql_json(&query, &variables).map_err(SendError::Body)?;
            let has_content_type = req
                .headers
                .iter()
                .any(|h| h.enabled && h.key.eq_ignore_ascii_case("content-type"));
            let builder = if has_content_type {
                builder
            } else {
                builder.header(reqwest::header::CONTENT_TYPE, "application/json")
            };
            builder.body(json)
        }
        BodyType::None => builder,
    })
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
            .to_string()
            .contains("the following path parameters are not defined: case_type"));
    }

    #[test]
    fn resolve_request_url_errors_on_empty_url() {
        let result = resolve_request_url("", &[], None);
        let response = result.expect_err("expected empty url to error");
        assert_eq!(response, SendError::EmptyUrl);
        assert_eq!(response.to_string(), "Request failed: URL is empty");
    }

    #[test]
    fn resolve_request_url_errors_on_missing_protocol() {
        let result = resolve_request_url("api.com/case", &[], None);
        let response = result.expect_err("expected missing protocol to error");
        assert!(response.to_string().contains("missing protocol"));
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
            .to_string()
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
        assert!(response.to_string().contains("token URL is empty"));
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

    fn kv(items: &[(&str, &str)]) -> Vec<KeyValue> {
        items.iter().map(|&pair| pair.into()).collect()
    }

    fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
        items
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn query_params_merge_table_and_url_query() {
        let env = env_with(&[("id", "42")]);
        let params = kv(&[("id", "{{id}}"), ("page", ""), ("", "ignored")]);
        let url_params = pairs(&[("page", "2"), ("sort", "asc"), ("id", "1")]);
        let query = query_params(&params, &url_params, Some(&env)).unwrap();
        assert_eq!(
            query,
            pairs(&[("id", "42"), ("page", "2"), ("sort", "asc")])
        );
    }

    #[test]
    fn rows_that_are_off_are_not_sent_even_from_the_url() {
        let mut params = kv(&[("debug", "1"), ("page", "2")]);
        params[0].enabled = false;
        let url_params = pairs(&[("debug", "1"), ("page", "2")]);
        let query = query_params(&params, &url_params, None).unwrap();
        assert_eq!(query, pairs(&[("page", "2")]));

        let mut req = RequestState::new(HttpMethod::GET);
        req.headers = kv(&[("X-Off", "1"), ("X-On", "2")]);
        req.headers[0].enabled = false;
        assert_eq!(header_pairs(&req, None).unwrap(), pairs(&[("X-On", "2")]));
    }

    #[test]
    fn an_encoded_equals_in_a_plain_key_is_kept() {
        let mut req = RequestState::new(HttpMethod::GET);
        req.url = "https://x.dev/s?dG9rZW4%3D".into();
        let opened = crate::models::normalize_request_url_params(req);
        let (_, query) = url_and_query(&opened, None).unwrap();
        assert_eq!(query, vec![("dG9rZW4=".to_string(), String::new())]);
    }

    #[test]
    fn a_curl_imported_plus_key_is_sent_once() {
        let req = crate::curl::parse_curl("curl 'https://x.dev/s?a%2Bb=1&c%2Bd='").unwrap();
        let (_, query) = url_and_query(&req, None).unwrap();
        assert_eq!(
            query,
            vec![
                ("a+b".to_string(), "1".to_string()),
                ("c+d".to_string(), String::new())
            ]
        );
    }

    /// The request as the URL bar leaves it after `url` was typed or pasted.
    fn typed(url: &str) -> RequestState {
        let mut req = RequestState::new(HttpMethod::GET);
        req.params = crate::models::params_from_url(&[], split_url(url).1);
        req.url = url.into();
        req
    }

    #[test]
    fn an_encoded_plus_in_a_key_is_sent_once() {
        let req = typed("https://x.dev/s?a%2Bb=1");
        let (_, query) = url_and_query(&req, None).unwrap();
        assert_eq!(query, pairs(&[("a+b", "1")]));
    }

    #[test]
    fn a_typed_url_with_escapes_is_sent_as_written() {
        for (url, expected) in [
            ("https://x.dev/y?q=a%20b", ("q", "a b")),
            (
                "https://x.dev/y?filter%5Bstatus%5D=active",
                ("filter[status]", "active"),
            ),
            ("https://x.dev/y?email=a%40b.com", ("email", "a@b.com")),
            ("https://x.dev/y?q=a%2Bb", ("q", "a+b")),
            ("https://x.dev/y?q=a+b", ("q", "a b")),
        ] {
            let (_, query) = url_and_query(&typed(url), None).unwrap();
            assert_eq!(query, pairs(&[expected]), "{url}");
        }
    }

    #[test]
    fn editing_the_url_after_a_curl_paste_keeps_values_decoded() {
        let mut req = crate::curl::parse_curl("curl 'http://x.dev/s?q=a%20b&t=1%2B1'").unwrap();
        let edited = req.url.replace("/s?", "/s2?");
        req.params = crate::models::params_from_url(&req.params, split_url(&edited).1);
        req.url = edited;
        let (base, query) = url_and_query(&req, None).unwrap();
        assert_eq!(base, "http://x.dev/s2");
        assert_eq!(query, pairs(&[("q", "a b"), ("t", "1+1")]));
    }

    #[test]
    fn a_table_value_edited_in_the_url_stays_plain() {
        let rows = kv(&[("q", "tom & jerry")]);
        let url = crate::models::build_url_with_rows(
            "http://x.dev/y",
            &crate::models::enabled_pairs(&rows),
        );
        let mut req = typed(&format!("{url}s"));
        req.params = crate::models::params_from_url(&rows, split_url(&req.url).1);
        let (_, query) = url_and_query(&req, None).unwrap();
        assert_eq!(query, pairs(&[("q", "tom & jerrys")]));
    }

    #[test]
    fn escapes_typed_in_the_table_are_sent_as_text() {
        let mut req = RequestState::new(HttpMethod::GET);
        req.params = kv(&[("q", "100%20 a+b")]);
        req.url = crate::models::build_url_with_rows(
            "http://x.dev/y",
            &crate::models::enabled_pairs(&req.params),
        );
        assert_eq!(req.url, "http://x.dev/y?q=100%2520 a%2Bb");
        let (_, query) = url_and_query(&req, None).unwrap();
        assert_eq!(query, pairs(&[("q", "100%20 a+b")]));
        // The URL reads back to the same row.
        let back = crate::models::params_from_url(&req.params, split_url(&req.url).1);
        assert_eq!(back, req.params);
    }

    #[test]
    fn a_request_saved_with_raw_rows_is_sent_once_encoded() {
        // Before the table held plain text the URL bar copied the raw text.
        let mut req = RequestState::new(HttpMethod::GET);
        req.url = "https://x.dev/y?q=a%20b&filter%5Bs%5D=1&p=a+b".into();
        req.params = kv(&[("q", "a%20b"), ("filter%5Bs%5D", "1"), ("p", "a+b")]);
        let (_, query) = url_and_query(&req, None).unwrap();
        // A `+` in such a row was always sent as a plus.
        assert_eq!(
            query,
            pairs(&[("q", "a b"), ("filter[s]", "1"), ("p", "a+b")])
        );
        // Opening it repairs the table and the URL.
        let opened = crate::models::normalize_request_url_params(req);
        assert_eq!(
            opened.params,
            kv(&[("q", "a b"), ("filter[s]", "1"), ("p", "a+b")])
        );
        assert_eq!(opened.url, "https://x.dev/y?q=a b&filter[s]=1&p=a%2Bb");
        let (_, again) = url_and_query(&opened, None).unwrap();
        assert_eq!(again, query);
    }

    #[tokio::test]
    async fn a_pasted_url_reaches_the_server_as_written() {
        let reply = b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\n\r\n";
        let (url, server) = one_shot_server(reply, std::time::Duration::ZERO).await;
        let req = typed(&format!(
            "{url}y?q=a%20b&filter%5Bs%5D=1&e=a%40b.com&p=a%2Bb"
        ));
        send_request(&clients_with_timeout(5), req, None)
            .await
            .unwrap();
        let sent = server.await.unwrap();
        let line = sent.lines().next().unwrap();
        assert_eq!(
            line,
            "GET /y?q=a+b&filter%5Bs%5D=1&e=a%40b.com&p=a%2Bb HTTP/1.1"
        );
    }

    #[test]
    fn a_variable_holding_query_text_is_split_into_pairs() {
        let env = env_with(&[("host", "https://x.dev"), ("common", "page=1&limit=50")]);
        let mut req = RequestState::new(HttpMethod::GET);
        req.url = "{{host}}/items?{{common}}&q=a".into();
        let (_, query) = url_and_query(&req, Some(&env)).unwrap();
        assert_eq!(query, pairs(&[("page", "1"), ("limit", "50"), ("q", "a")]));
    }

    #[test]
    fn a_variable_in_the_url_query_is_sent_as_it_is() {
        let env = env_with(&[("host", "https://x.dev"), ("sig", "a+b/c==%41")]);
        let mut req = RequestState::new(HttpMethod::GET);
        req.url = "{{host}}/s?sig={{sig}}&q=a%2Bb".into();
        let (base, query) = url_and_query(&req, Some(&env)).unwrap();
        assert_eq!(base, "https://x.dev/s");
        assert_eq!(query, pairs(&[("sig", "a+b/c==%41"), ("q", "a+b")]));
    }

    #[test]
    fn an_encoded_query_key_is_sent_once() {
        // Browser "Copy as cURL" output encodes brackets in keys.
        let req =
            crate::curl::parse_curl("curl 'https://x.dev/s?filter%5Bstatus%5D=active&q=a%20b'")
                .unwrap();
        let (base, query) = url_and_query(&req, None).unwrap();
        assert_eq!(base, "https://x.dev/s");
        assert_eq!(query, pairs(&[("filter[status]", "active"), ("q", "a b")]));

        // Typed into the URL bar, the table holds the key decoded too.
        let req = typed("https://x.dev/s?filter%5Bs%5D=1");
        assert_eq!(req.params, kv(&[("filter[s]", "1")]));
        let (_, query) = url_and_query(&req, None).unwrap();
        assert_eq!(query, pairs(&[("filter[s]", "1")]));
    }

    #[test]
    fn query_params_error_names_the_missing_variable() {
        let params = kv(&[("id", "{{nope}}")]);
        let err = query_params(&params, &[], None).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Request failed: the following variables are not defined: nope"
        );
    }

    #[test]
    fn header_pairs_drop_headers_that_auth_and_form_bodies_set() {
        let mut req = RequestState::new(HttpMethod::POST);
        req.headers = kv(&[
            ("Authorization", "Bearer old"),
            ("Content-Type", "text/plain"),
            ("X-Trace", "{{trace}}"),
        ]);
        req.auth.auth_type = AuthType::Bearer;
        req.body.body_type = BodyType::UrlEncoded;
        let env = env_with(&[("trace", "abc")]);
        let headers = header_pairs(&req, Some(&env)).unwrap();
        assert_eq!(headers, pairs(&[("X-Trace", "abc")]));
    }

    #[test]
    fn header_pairs_keep_authorization_without_auth_type() {
        let mut req = RequestState::new(HttpMethod::GET);
        req.auth.auth_type = AuthType::None;
        req.headers = kv(&[("Authorization", "Bearer mine")]);
        assert_eq!(
            header_pairs(&req, None).unwrap(),
            crate::models::enabled_pairs(&req.headers)
        );
    }

    fn api_key_auth(location: ApiKeyLocation) -> AuthConfig {
        AuthConfig {
            auth_type: AuthType::ApiKey,
            api_key_name: "{{key_name}}".into(),
            api_key_value: "{{key}}".into(),
            api_key_in: location,
            ..AuthConfig::default()
        }
    }

    #[tokio::test]
    async fn api_key_is_sent_as_a_header_or_query_parameter() {
        let client = Clients::default();
        let env = env_with(&[("key_name", "X-API-Key"), ("key", "s3cret")]);
        let mut req = RequestState::new(HttpMethod::GET);
        req.url = "https://api.example.com/items?page=2".into();
        req.headers = kv(&[("x-api-key", "stale"), ("Authorization", "Bearer mine")]);

        req.auth = api_key_auth(ApiKeyLocation::Header);
        let built = build_request(&client, &req, Some(&env))
            .await
            .unwrap()
            .build()
            .unwrap();
        let keys: Vec<_> = built.headers().get_all("x-api-key").iter().collect();
        assert_eq!(keys, vec!["s3cret"]);
        assert_eq!(built.headers()["authorization"], "Bearer mine");
        assert_eq!(built.url().query(), Some("page=2"));

        req.auth = api_key_auth(ApiKeyLocation::Query);
        let built = build_request(&client, &req, Some(&env))
            .await
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(built.url().query(), Some("page=2&X-API-Key=s3cret"));
        assert_eq!(built.headers()["x-api-key"], "stale");
    }

    #[tokio::test]
    async fn only_secrets_the_request_uses_must_be_in_the_keychain() {
        let client = Clients::default();
        let mut env = env_with(&[("base", "https://api.example.com"), ("unused", "x")]);
        env.variables[1].initial_value = format!("{}gone", crate::secrets::REFERENCE_PREFIX);
        let mut req = RequestState::new(HttpMethod::GET);
        req.url = "{{base}}/health".into();
        // An unused secret, and a stale password under another auth type.
        req.auth.basic_password = format!("{}old", crate::secrets::REFERENCE_PREFIX);
        assert!(build_request(&client, &req, Some(&env)).await.is_ok());

        req.auth.auth_type = AuthType::Bearer;
        req.auth.bearer_token = "{{unused}}".into();
        let err = build_request(&client, &req, Some(&env))
            .await
            .err()
            .unwrap();
        assert!(matches!(err, SendError::MissingSecret));
    }

    /// A one-shot HTTP server on localhost that reads the request, writes
    /// `reply` and then waits `hold_open` before closing. Returns its URL
    /// and the request it received.
    async fn one_shot_server(
        reply: &'static [u8],
        hold_open: std::time::Duration,
    ) -> (String, tokio::task::JoinHandle<String>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let task = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buf = [0u8; 1024];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = stream.read(&mut buf).await.unwrap();
                if n == 0 {
                    break;
                }
                request.extend_from_slice(&buf[..n]);
            }
            stream.write_all(reply).await.unwrap();
            stream.flush().await.unwrap();
            tokio::time::sleep(hold_open).await;
            String::from_utf8_lossy(&request).into_owned()
        });
        (url, task)
    }

    fn clients_with_timeout(secs: u64) -> Clients {
        let settings = crate::network::NetworkSettings {
            timeout_secs: Some(secs),
            ..Default::default()
        };
        Clients::build(&settings, None).unwrap()
    }

    #[tokio::test]
    async fn settings_that_cannot_be_applied_send_nothing() {
        // A "proxy" that must not be bypassed, and a CA file that is gone.
        let target = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let settings = crate::network::NetworkSettings {
            proxy: "http://127.0.0.1:9".into(),
            ca_certificates: vec!["/nonexistent/velvet-test-ca.pem".into()],
            ..Default::default()
        };
        let error = Clients::build(&settings, None).err().unwrap();
        assert!(error.contains("could not read"), "{error}");
        let clients = Clients::refusing(&error);

        let mut req = RequestState::new(HttpMethod::GET);
        req.url = format!("http://{}/secret", target.local_addr().unwrap());
        req.auth.auth_type = AuthType::Bearer;
        req.auth.bearer_token = "s3cret".into();
        let err = send_request(&clients, req.clone(), None).await.unwrap_err();
        let SendError::Network { message, .. } = err else {
            panic!("expected a network error");
        };
        assert!(message.contains("velvet-test-ca.pem"), "{message}");
        // The same with settings of the request's own, and for a token.
        req.settings.follow_redirects = false;
        assert!(send_request(&clients, req, None).await.is_err());
        assert!(clients.for_url("http://127.0.0.1/token").is_err());

        // Nothing connected to the target.
        let accepted =
            tokio::time::timeout(std::time::Duration::from_millis(200), target.accept()).await;
        assert!(accepted.is_err(), "a request went out directly");
    }

    #[tokio::test]
    async fn sends_a_default_user_agent_that_a_header_overrides() {
        let reply = b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\n\r\n";
        let zero = std::time::Duration::ZERO;
        let (url, server) = one_shot_server(reply, zero).await;
        let mut req = RequestState::new(HttpMethod::GET);
        req.url = url;
        let res = send_request(&clients_with_timeout(5), req.clone(), None)
            .await
            .unwrap();
        assert_eq!(res.http_version, "HTTP/1.1");
        assert!(res.headers_ms <= res.time_ms);
        let sent = server.await.unwrap().to_ascii_lowercase();
        let expected = format!("user-agent: {}", crate::network::USER_AGENT).to_ascii_lowercase();
        assert!(sent.contains(&expected), "{sent}");

        let (url, server) = one_shot_server(reply, zero).await;
        req.url = url;
        req.headers = kv(&[("User-Agent", "mine/1.0")]);
        send_request(&clients_with_timeout(5), req, None)
            .await
            .unwrap();
        let sent = server.await.unwrap().to_ascii_lowercase();
        assert!(sent.contains("user-agent: mine/1.0"), "{sent}");
        assert!(!sent.contains("velvet/"), "{sent}");
    }

    #[tokio::test]
    async fn a_body_cut_off_halfway_is_an_error_not_an_empty_response() {
        // Promises 100 bytes, sends 5 and closes.
        let reply = b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nhello";
        let (url, _server) = one_shot_server(reply, std::time::Duration::ZERO).await;
        let mut req = RequestState::new(HttpMethod::GET);
        req.url = url;
        let err = send_request(&clients_with_timeout(5), req, None)
            .await
            .unwrap_err();
        assert!(matches!(err, SendError::Network { .. }));
        assert!(err.to_string().contains("answered 200"), "{err}");
    }

    #[tokio::test]
    async fn the_time_includes_the_body_and_a_silent_server_times_out() {
        // Headers right away, then nothing: the read timeout fires.
        let reply = b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n";
        let (url, _server) = one_shot_server(reply, std::time::Duration::from_secs(5)).await;
        let mut req = RequestState::new(HttpMethod::GET);
        req.url = url;
        let err = send_request(&clients_with_timeout(1), req, None)
            .await
            .unwrap_err();
        assert!(err.time_ms() >= 900, "{}", err.time_ms());
    }

    #[tokio::test]
    async fn a_request_can_stop_at_a_redirect() {
        let reply = b"HTTP/1.1 302 Found\r\nLocation: /elsewhere\r\nContent-Length: 0\r\n\r\n";
        let (url, _server) = one_shot_server(reply, std::time::Duration::ZERO).await;
        let mut req = RequestState::new(HttpMethod::GET);
        req.url = url;
        req.settings.follow_redirects = false;
        let res = send_request(&clients_with_timeout(5), req, None)
            .await
            .unwrap();
        assert_eq!(res.status, 302);
    }

    #[tokio::test]
    async fn a_gzip_body_is_decompressed() {
        use std::io::Write;
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(b"{\"ok\":true}").unwrap();
        let body = gz.finish().unwrap();
        let mut reply = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",
            body.len()
        )
        .into_bytes();
        reply.extend(body);
        let reply: &'static [u8] = Box::leak(reply.into_boxed_slice());
        let (url, server) = one_shot_server(reply, std::time::Duration::ZERO).await;
        let mut req = RequestState::new(HttpMethod::GET);
        req.url = url;
        let res = send_request(&clients_with_timeout(5), req, None)
            .await
            .unwrap();
        assert_eq!(res.body, "{\"ok\":true}");
        let sent = server.await.unwrap().to_ascii_lowercase();
        assert!(
            sent.lines()
                .any(|l| l.starts_with("accept-encoding:") && l.contains("gzip")),
            "{sent}"
        );
    }

    #[tokio::test]
    async fn a_request_timeout_covers_the_whole_exchange() {
        let reply = b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n";
        let (url, _server) = one_shot_server(reply, std::time::Duration::from_secs(5)).await;
        let mut req = RequestState::new(HttpMethod::GET);
        req.url = url;
        req.settings.timeout_secs = Some(1);
        let err = send_request(&clients_with_timeout(0), req, None)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("Settings tab"), "{err}");
    }

    #[tokio::test]
    async fn a_request_timeout_can_be_longer_than_the_network_one() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf).await;
            // Slower than the network timeout (1 s), within the request's.
            tokio::time::sleep(std::time::Duration::from_millis(1800)).await;
            let _ = stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
                .await;
        });
        let mut req = RequestState::new(HttpMethod::GET);
        req.url = url;
        req.settings.timeout_secs = Some(10);
        let res = send_request(&clients_with_timeout(1), req, None)
            .await
            .unwrap();
        assert_eq!(res.body, "ok");
    }

    #[test]
    fn timeout_defaults_and_zero_means_wait_forever() {
        use crate::network::NetworkSettings;
        use std::time::Duration;
        let default = NetworkSettings::default();
        assert_eq!(default.timeout(), Some(Duration::from_secs(30)));
        assert!(default.is_default());
        let never = NetworkSettings {
            timeout_secs: Some(0),
            ..Default::default()
        };
        assert_eq!(never.timeout(), None);
        assert!(!never.is_default());
    }

    #[test]
    fn send_error_to_response_keeps_the_old_error_shape() {
        let err = SendError::Network {
            message: "error sending request".to_string(),
            time_ms: 12,
        };
        let response = err.to_response();
        assert_eq!(response.status, 0);
        assert_eq!(response.status_text, "Error");
        assert_eq!(response.body, "Request failed: error sending request");
        assert_eq!(response.time_ms, 12);
    }

    #[test]
    fn missing_variables_keep_their_names() {
        let err = query_params(&kv(&[("a", "{{x}}{{y}}")]), &[], None).unwrap_err();
        assert_eq!(
            err,
            SendError::MissingVariables(vec!["x".into(), "y".into()])
        );
    }

    #[test]
    fn response_from_bytes_decodes_text_and_keeps_binary() {
        let text = response_from_bytes(
            200,
            "OK".into(),
            "application/json; charset=utf-8".into(),
            br#"{"a":1}"#.to_vec(),
            5,
        );
        assert_eq!(text.body, r#"{"a":1}"#);
        assert_eq!(text.size_bytes, 7);
        assert!(text.binary.is_none());

        let png = vec![0x89, b'P', b'N', b'G', 0, 0xff];
        let image = response_from_bytes(200, "OK".into(), "image/png".into(), png.clone(), 5);
        assert_eq!(image.binary.as_deref(), Some(&png));
        assert_eq!(image.size_bytes, 6);
        assert!(image.is_image());
        assert_eq!(
            image.body,
            "Binary response (image/png, 6 bytes), not shown as text."
        );

        let untyped = response_from_bytes(200, "OK".into(), String::new(), vec![0xff, 0xfe], 5);
        assert!(untyped.binary.is_some());
        assert!(!untyped.is_image());
    }
}
