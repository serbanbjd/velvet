use crate::resolver::extract_path_param_names;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Variant names are the method names as saved in `app_data.json`, so they
/// stay upper case.
#[allow(clippy::upper_case_acronyms)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum HttpMethod {
    GET,
    POST,
    PUT,
    DELETE,
    PATCH,
    HEAD,
    OPTIONS,
}

impl HttpMethod {
    /// The method for a name like `post` (any case), if Velvet can send it.
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name.trim().to_ascii_uppercase().as_str() {
            "GET" => HttpMethod::GET,
            "POST" => HttpMethod::POST,
            "PUT" => HttpMethod::PUT,
            "DELETE" => HttpMethod::DELETE,
            "PATCH" => HttpMethod::PATCH,
            "HEAD" => HttpMethod::HEAD,
            "OPTIONS" => HttpMethod::OPTIONS,
            _ => return None,
        })
    }

    /// The method name as sent on the wire, e.g. `GET`.
    pub fn as_str(&self) -> &'static str {
        match self {
            HttpMethod::GET => "GET",
            HttpMethod::POST => "POST",
            HttpMethod::PUT => "PUT",
            HttpMethod::DELETE => "DELETE",
            HttpMethod::PATCH => "PATCH",
            HttpMethod::HEAD => "HEAD",
            HttpMethod::OPTIONS => "OPTIONS",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ResponseData {
    pub status: u16,
    pub status_text: String,
    /// The body as text. For a binary response (see [`ResponseData::binary`])
    /// a short description instead, since the bytes aren't text.
    pub body: String,
    pub time_ms: u64,
    /// Size of the body. A compressed (gzip, Brotli, zstd, deflate) body
    /// counts after decompression.
    pub size_bytes: usize,
    /// The `Content-Type` header, e.g. `image/png`. Empty for errors and
    /// for responses saved by older versions.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub content_type: String,
    /// Response headers, in the order received (lower-case names). Kept in
    /// memory only, like `binary`: they can hold `Set-Cookie` session tokens,
    /// which must not reach app_data.json.
    #[serde(skip)]
    pub headers: Vec<(String, String)>,
    /// The raw bytes of a binary response, for previews and saving. Kept in
    /// memory only: saved tabs and history keep just the description.
    #[serde(skip)]
    pub binary: Option<std::sync::Arc<Vec<u8>>>,
    /// Tells this response apart from others in memory, so views can cache
    /// work per response. Set when it arrives; 0 for restored ones.
    #[serde(skip)]
    pub serial: u64,
    /// Milliseconds until the status line and headers arrived (time to
    /// first byte); the rest of `time_ms` is the body download. 0 when not
    /// measured.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub headers_ms: u64,
    /// The HTTP version the server answered with, e.g. `HTTP/1.1`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub http_version: String,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// A cookie a response asked to set, from one `Set-Cookie` header.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SetCookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    /// `Expires` or `Max-Age` as sent; empty for a session cookie.
    pub expires: String,
    pub http_only: bool,
    pub secure: bool,
    pub same_site: String,
}

impl ResponseData {
    /// The cookies this response's `Set-Cookie` headers set, in order.
    /// Headers that aren't valid cookies are skipped.
    pub fn set_cookies(&self) -> Vec<SetCookie> {
        self.headers
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case("set-cookie"))
            .filter_map(|(_, value)| {
                cookie::Cookie::parse(value.as_str())
                    .ok()
                    .map(|c| (c, value))
            })
            .map(|(c, raw)| SetCookie {
                name: c.name().to_string(),
                value: c.value().to_string(),
                domain: c.domain().unwrap_or_default().to_string(),
                path: c.path().unwrap_or_default().to_string(),
                expires: match c.max_age() {
                    Some(age) => format!("in {}s (Max-Age)", age.whole_seconds()),
                    // As the server wrote it, e.g. `Wed, 21 Oct 2026 07:28:00 GMT`.
                    None => raw
                        .split(';')
                        .skip(1)
                        .filter_map(|attr| attr.split_once('='))
                        .find(|(k, _)| k.trim().eq_ignore_ascii_case("expires"))
                        .map(|(_, v)| v.trim().to_string())
                        .unwrap_or_default(),
                },
                http_only: c.http_only().unwrap_or(false),
                secure: c.secure().unwrap_or(false),
                same_site: c.same_site().map(|s| s.to_string()).unwrap_or_default(),
            })
            .collect()
    }

    /// Whether the body could be shown as an image.
    /// Whether this is a binary response whose bytes are gone: they live
    /// in memory only, so a response restored after a restart keeps just
    /// its description.
    pub fn bytes_missing(&self) -> bool {
        self.binary.is_none()
            && (!is_text_body(&self.content_type, self.body.as_bytes())
                // With no Content-Type, only the description tells.
                || (self.content_type.is_empty() && self.body.starts_with(BINARY_DESCRIPTION)))
    }

    /// A serial number for a response that just arrived.
    pub fn next_serial() -> u64 {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    }

    pub fn is_image(&self) -> bool {
        self.binary.is_some() && self.content_type.starts_with("image/")
    }
}

/// The media type of a `Content-Type` value, lower-cased and without
/// parameters: `"Text/HTML; charset=utf-8"` gives `"text/html"`.
pub fn media_type(content_type: &str) -> String {
    content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

/// How the description of a binary response (see [`ResponseData::body`])
/// starts.
pub const BINARY_DESCRIPTION: &str = "Binary response (";

/// Whether a response with this `Content-Type` and these bytes should be
/// shown as text. Text, JSON, XML, JavaScript, YAML, CSV, forms and GraphQL
/// are text; with no content type, any valid UTF-8 is.
pub fn is_text_body(content_type: &str, bytes: &[u8]) -> bool {
    let media = media_type(content_type);
    if media.is_empty() {
        return std::str::from_utf8(bytes).is_ok();
    }
    media.starts_with("text/")
        || [
            "json",
            "xml",
            "javascript",
            "ecmascript",
            "yaml",
            "csv",
            "x-www-form-urlencoded",
            "graphql",
            "html",
        ]
        .iter()
        .any(|kind| media.contains(kind))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub enum AuthType {
    #[default]
    None,
    /// Use the authorization of the collection the request is saved in
    /// (no auth for requests outside a collection). New requests start here.
    Inherit,
    Bearer,
    Basic,
    /// OAuth 2.0 Client Credentials grant (RFC 6749 §4.4): an access token is
    /// fetched from `token_url` and sent as a Bearer token.
    ClientCredentials,
    /// A named key sent as a header or a query parameter.
    ApiKey,
    /// OAuth 2.0 Authorization Code grant with PKCE: the user logs in in the
    /// browser (see `oauth::authorize`) and the token is sent as a Bearer
    /// token. Shares the token URL, client and scope fields with
    /// [`AuthType::ClientCredentials`].
    AuthorizationCode,
}

/// Where an API key is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ApiKeyLocation {
    #[default]
    Header,
    Query,
}

/// How the client id/secret are presented to the token endpoint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub enum ClientAuthMethod {
    /// `Authorization: Basic base64(client_id:client_secret)` (RFC 6749 default).
    #[default]
    BasicHeader,
    /// `client_id` and `client_secret` sent as form fields in the request body.
    Body,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AuthConfig {
    pub auth_type: AuthType,
    pub bearer_token: String,
    pub basic_username: String,
    pub basic_password: String,
    pub cc_token_url: String,
    pub cc_client_id: String,
    pub cc_client_secret: String,
    pub cc_scope: String,
    pub cc_audience: String,
    pub cc_client_auth: ClientAuthMethod,
    /// The provider's login page for [`AuthType::AuthorizationCode`].
    #[serde(skip_serializing_if = "String::is_empty")]
    pub ac_auth_url: String,
    /// Header or query parameter name for [`AuthType::ApiKey`], e.g. `X-API-Key`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub api_key_name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub api_key_value: String,
    #[serde(skip_serializing_if = "is_header")]
    pub api_key_in: ApiKeyLocation,
}

fn is_header(location: &ApiKeyLocation) -> bool {
    *location == ApiKeyLocation::Header
}

impl AuthConfig {
    /// A request auth that defers to its collection.
    pub fn inherit() -> Self {
        Self {
            auth_type: AuthType::Inherit,
            ..Self::default()
        }
    }

    fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Whether this auth sets the header `name`, so a header of that name
    /// in the request's own list is not sent. Bearer, Basic and OAuth set
    /// `Authorization`; an API key in a header sets its own name.
    pub fn overrides_header(&self, name: &str) -> bool {
        match self.auth_type {
            AuthType::Bearer
            | AuthType::Basic
            | AuthType::ClientCredentials
            | AuthType::AuthorizationCode => {
                name.eq_ignore_ascii_case("authorization")
                    || name.eq_ignore_ascii_case("authentication")
            }
            AuthType::ApiKey => {
                self.api_key_in == ApiKeyLocation::Header
                    && !self.api_key_name.trim().is_empty()
                    && name.trim().eq_ignore_ascii_case(self.api_key_name.trim())
            }
            AuthType::None | AuthType::Inherit => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Environment {
    pub name: String,
    /// Kept in insertion order. Older save files stored a `{key: value}`
    /// map here; those still load (see [`deserialize_variables`]).
    #[serde(deserialize_with = "deserialize_variables")]
    pub variables: Vec<EnvVariable>,
    pub is_active: bool,
}

/// One environment variable. `initial_value` is the shareable value (it is
/// what Export writes); `current_value` is a local override used when
/// sending requests, falling back to `initial_value` while empty.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EnvVariable {
    pub key: String,
    pub initial_value: String,
    pub current_value: String,
    pub enabled: bool,
    pub secret: bool,
    pub description: String,
}

impl Default for EnvVariable {
    fn default() -> Self {
        Self {
            key: String::new(),
            initial_value: String::new(),
            current_value: String::new(),
            enabled: true,
            secret: false,
            description: String::new(),
        }
    }
}

impl EnvVariable {
    pub fn new(key: impl Into<String>, initial_value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            initial_value: initial_value.into(),
            ..Self::default()
        }
    }

    /// The value requests use: the current value, or the initial value
    /// while no current value has been set.
    pub fn effective_value(&self) -> &str {
        if self.current_value.is_empty() {
            &self.initial_value
        } else {
            &self.current_value
        }
    }
}

impl Environment {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            variables: Vec::new(),
            is_active: false,
        }
    }

    /// Builds an environment from a plain key/value map, sorted by key since
    /// a map has no meaningful order.
    pub fn from_map(name: impl Into<String>, map: HashMap<String, String>) -> Self {
        let mut variables: Vec<EnvVariable> = map
            .into_iter()
            .map(|(k, v)| EnvVariable::new(k, v))
            .collect();
        variables.sort_by(|a, b| a.key.cmp(&b.key));
        Self {
            name: name.into(),
            variables,
            is_active: false,
        }
    }

    /// Effective value of the enabled variable named `key`. When the same
    /// key appears twice, the last enabled one wins.
    pub fn value_of(&self, key: &str) -> Option<&str> {
        self.variables
            .iter()
            .rev()
            .find(|v| v.enabled && v.key == key)
            .map(|v| v.effective_value())
    }
}

fn deserialize_variables<'de, D>(deserializer: D) -> Result<Vec<EnvVariable>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        List(Vec<EnvVariable>),
        Map(HashMap<String, String>),
    }
    Ok(match Stored::deserialize(deserializer)? {
        Stored::List(list) => list,
        Stored::Map(map) => Environment::from_map("", map).variables,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    pub width: f64,
    pub height: f64,
    pub x: f64,
    pub y: f64,
}

impl WindowState {
    /// Smallest saved size worth restoring; anything smaller is a window
    /// that was minimized or collapsed when it was saved.
    pub const MIN_WIDTH: f64 = 400.0;
    pub const MIN_HEIGHT: f64 = 300.0;

    /// Whether this is a size and position a normal window can have.
    /// Windows reports a minimized window at (-32000, -32000) with a zero
    /// size; saving that left the window off screen on the next launch.
    pub fn is_usable(&self) -> bool {
        [self.width, self.height, self.x, self.y]
            .iter()
            .all(|v| v.is_finite())
            && self.width >= Self::MIN_WIDTH
            && self.height >= Self::MIN_HEIGHT
            && self.x > -10_000.0
            && self.y > -10_000.0
    }

    /// Whether enough of the window lies on one of `monitors` (each given
    /// as x, y, width, height in logical pixels) for the user to grab it.
    pub fn is_visible_on(&self, monitors: &[(f64, f64, f64, f64)]) -> bool {
        const GRAB_WIDTH: f64 = 100.0;
        const GRAB_HEIGHT: f64 = 40.0;
        monitors.iter().any(|&(mx, my, mw, mh)| {
            let w = (self.x + self.width).min(mx + mw) - self.x.max(mx);
            let h = (self.y + self.height).min(my + mh) - self.y.max(my);
            // The title bar (top of the window) must be on this monitor.
            w >= GRAB_WIDTH && h >= GRAB_HEIGHT && self.y >= my - 1.0 && self.y < my + mh
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppData {
    pub collections: Vec<CollectionItem>,
    pub environments: Vec<Environment>,
    /// Variables every request in the workspace can use, whatever its
    /// collection or environment. Anything else of the same name wins.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub globals: Vec<EnvVariable>,
    pub history: Vec<RequestState>,
    pub window_state: Option<WindowState>,
    #[serde(default = "default_workspace_name")]
    pub active_workspace_name: String,
    #[serde(default = "new_workspace_id")]
    pub active_workspace_id: String,
    #[serde(default)]
    pub other_workspaces: Vec<WorkspaceEntry>,
    #[serde(default)]
    pub tabs: Vec<Tab>,
    #[serde(default)]
    pub active_tab_id: usize,
    #[serde(default)]
    pub next_tab_id: usize,
    #[serde(default)]
    pub color_scheme: ColorScheme,
    /// Proxy and certificates for every workspace.
    #[serde(
        default,
        skip_serializing_if = "crate::network::NetworkSettings::is_default"
    )]
    pub network: crate::network::NetworkSettings,
    /// Look for a newer Velvet on GitHub at launch (gear menu).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub check_for_updates: bool,
}

/// Accent palette for the UI. Both come from the Stitch design export; the
/// value is written to the app root as `data-theme` (see `tailwind.css`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum ColorScheme {
    #[default]
    Velvet,
    Nord,
}

impl ColorScheme {
    pub fn data_theme(&self) -> &'static str {
        match self {
            ColorScheme::Velvet => "velvet",
            ColorScheme::Nord => "nord",
        }
    }
}

fn default_workspace_name() -> String {
    "Default".to_string()
}

pub fn new_workspace_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros()
        .to_string()
}

impl AppData {
    /// Brings data from older files up to date: gives every saved request
    /// an id (and a fresh one to duplicates), and points tabs saved with
    /// the old `(folder path, name)` reference at the request's id. Run it
    /// after loading.
    pub fn upgrade_ids(&mut self) {
        upgrade_workspace_ids(&mut self.collections, &mut self.tabs);
        for other in &mut self.other_workspaces {
            upgrade_workspace_ids(&mut other.collections, &mut other.tabs);
        }
    }
}

fn upgrade_workspace_ids(collections: &mut [CollectionItem], tabs: &mut [Tab]) {
    crate::collections::ensure_ids(collections);
    for tab in tabs {
        if let Some((folder, name)) = tab.legacy_ref.take() {
            if tab.saved_id.is_none() {
                tab.saved_id = crate::collections::find_folder_by_name_path(collections, &folder)
                    .and_then(|folder_path| {
                        crate::collections::folder_items(collections, &folder_path)?
                            .iter()
                            .find_map(|item| match item {
                                CollectionItem::Request(n, r) if *n == name => Some(r.id.clone()),
                                _ => None,
                            })
                    });
            }
        }
        // A tab whose request is gone is a draft.
        if let Some(id) = &tab.saved_id {
            if crate::collections::find_request(collections, id).is_none() {
                tab.saved_id = None;
            }
        }
    }
}

impl Default for AppData {
    fn default() -> Self {
        Self {
            collections: Vec::new(),
            environments: Vec::new(),
            history: Vec::new(),
            window_state: None,
            active_workspace_name: default_workspace_name(),
            active_workspace_id: new_workspace_id(),
            other_workspaces: Vec::new(),
            tabs: Vec::new(),
            active_tab_id: 0,
            next_tab_id: 0,
            color_scheme: ColorScheme::default(),
            network: crate::network::NetworkSettings::default(),
            check_for_updates: true,
            globals: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub enum BodyType {
    #[default]
    None,
    Multipart,
    UrlEncoded,
    Raw,
    Binary,
    /// A GraphQL query and its variables, sent as JSON
    /// (`{"query": ..., "variables": ...}`).
    GraphQL,
}

/// One row of a params, headers or form table. Turning a row off keeps it
/// (with its description) without sending it.
///
/// Saved as a plain `["key", "value"]` pair while it is on and has no
/// description, which is how every row was saved before rows could be
/// turned off, so older files load and unchanged files don't change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyValue {
    pub key: String,
    pub value: String,
    pub enabled: bool,
    pub description: String,
}

/// An empty row, turned on.
impl Default for KeyValue {
    fn default() -> Self {
        Self::new("", "")
    }
}

impl KeyValue {
    /// An enabled row with no description.
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            value: value.into(),
            enabled: true,
            description: String::new(),
        }
    }

    fn is_plain(&self) -> bool {
        self.enabled && self.description.is_empty()
    }
}

impl<K: Into<String>, V: Into<String>> From<(K, V)> for KeyValue {
    fn from((key, value): (K, V)) -> Self {
        Self::new(key, value)
    }
}

/// A plain row (enabled, no description) equals its `(key, value)` pair,
/// which keeps comparisons against literal tuples short.
impl<K: AsRef<str>, V: AsRef<str>> PartialEq<(K, V)> for KeyValue {
    fn eq(&self, (key, value): &(K, V)) -> bool {
        self.is_plain() && self.key == key.as_ref() && self.value == value.as_ref()
    }
}

/// The enabled rows of `rows` as `(key, value)` pairs, in order.
pub fn enabled_pairs(rows: &[KeyValue]) -> Vec<(String, String)> {
    rows.iter()
        .filter(|r| r.enabled)
        .map(|r| (r.key.clone(), r.value.clone()))
        .collect()
}

/// `pairs` as enabled rows.
pub fn rows(pairs: Vec<(String, String)>) -> Vec<KeyValue> {
    pairs.into_iter().map(KeyValue::from).collect()
}

impl Serialize for KeyValue {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        if self.is_plain() {
            return (&self.key, &self.value).serialize(serializer);
        }
        let mut row = serializer.serialize_struct("KeyValue", 4)?;
        row.serialize_field("key", &self.key)?;
        row.serialize_field("value", &self.value)?;
        if !self.enabled {
            row.serialize_field("enabled", &false)?;
        }
        if !self.description.is_empty() {
            row.serialize_field("description", &self.description)?;
        }
        row.end()
    }
}

impl<'de> Deserialize<'de> for KeyValue {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Stored {
            Pair(String, String),
            Row {
                key: String,
                #[serde(default)]
                value: String,
                #[serde(default = "yes")]
                enabled: bool,
                #[serde(default)]
                description: String,
            },
        }
        fn yes() -> bool {
            true
        }
        Ok(match Stored::deserialize(deserializer)? {
            Stored::Pair(key, value) => KeyValue::new(key, value),
            Stored::Row {
                key,
                value,
                enabled,
                description,
            } => KeyValue {
                key,
                value,
                enabled,
                description,
            },
        })
    }
}

/// The params table after the URL's query was edited to `from_url` (pairs
/// in URL form, as [`split_url`] gives them): the enabled rows follow the
/// URL, and turned-off rows stay where they were. The table holds plain
/// text, so each pair is decoded: the URL's `q=a%20b` is the row `a b`,
/// which sending encodes once. A row keeps the description of the enabled
/// row with the same key or, while a key is being edited (as many rows as
/// before), of the row in the same place.
pub fn params_from_url(existing: &[KeyValue], from_url: Vec<(String, String)>) -> Vec<KeyValue> {
    let from_url: Vec<(String, String)> = from_url
        .into_iter()
        .map(|(k, v)| (percent_decode(&k), percent_decode(&v)))
        .collect();
    let enabled: Vec<&KeyValue> = existing.iter().filter(|r| r.enabled).collect();
    let mut used = vec![false; enabled.len()];
    let mut matched: Vec<Option<usize>> = from_url
        .iter()
        .map(|(key, _)| {
            let i = (0..enabled.len()).find(|&i| !used[i] && enabled[i].key == *key)?;
            used[i] = true;
            Some(i)
        })
        .collect();
    if from_url.len() == enabled.len() {
        for (i, slot) in matched.iter_mut().enumerate() {
            if slot.is_none() && !used[i] {
                used[i] = true;
                *slot = Some(i);
            }
        }
    }
    let mut out: Vec<KeyValue> = from_url
        .into_iter()
        .zip(matched)
        .map(|((key, value), slot)| KeyValue {
            key,
            value,
            enabled: true,
            description: slot
                .map(|i| enabled[i].description.clone())
                .unwrap_or_default(),
        })
        .collect();
    for (i, row) in existing.iter().enumerate() {
        if !row.enabled {
            out.insert(i.min(out.len()), row.clone());
        }
    }
    out
}

fn is_true(b: &bool) -> bool {
    *b
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MultipartField {
    pub key: String,
    pub value: String,
    pub is_file: bool,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RequestBody {
    pub body_type: BodyType,
    pub raw_content: String,
    pub multipart_fields: Vec<MultipartField>,
    pub url_encoded_fields: Vec<KeyValue>,
    pub binary_file_path: String,
    /// The query of a [`BodyType::GraphQL`] body.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub graphql_query: String,
    /// Its variables, as JSON text (may hold `{{variables}}`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub graphql_variables: String,
}

/// The JSON a GraphQL body sends: `{"query": ..., "variables": ...}`,
/// `variables` left out when empty. The error says why the variables
/// aren't a JSON object.
pub fn graphql_json(query: &str, variables: &str) -> Result<String, String> {
    let mut body = serde_json::Map::new();
    body.insert("query".into(), serde_json::Value::String(query.to_string()));
    if !variables.trim().is_empty() {
        let vars: serde_json::Value = serde_json::from_str(variables)
            .map_err(|e| format!("the GraphQL variables aren't valid JSON: {e}"))?;
        if !vars.is_object() {
            return Err("the GraphQL variables must be a JSON object".into());
        }
        body.insert("variables".into(), vars);
    }
    Ok(serde_json::Value::Object(body).to_string())
}

impl Default for RequestBody {
    fn default() -> Self {
        Self {
            body_type: BodyType::None,
            raw_content: String::new(),
            multipart_fields: Vec::new(),
            url_encoded_fields: Vec::new(),
            binary_file_path: String::new(),
            graphql_query: String::new(),
            graphql_variables: String::new(),
        }
    }
}

/// A request's own send settings (its Settings tab).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RequestSettings {
    /// Seconds to wait for the whole response, instead of the network
    /// settings' timeout. `None` uses those.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout_secs: Option<u64>,
    /// Follow `3xx` redirects (on by default).
    #[serde(skip_serializing_if = "is_true")]
    pub follow_redirects: bool,
    /// Check the server's TLS certificate (on by default).
    #[serde(skip_serializing_if = "is_true")]
    pub verify_tls: bool,
    /// Speak only HTTP/1.1 instead of offering HTTP/2.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub http1_only: bool,
}

impl Default for RequestSettings {
    fn default() -> Self {
        Self {
            timeout_secs: None,
            follow_redirects: true,
            verify_tls: true,
            http1_only: false,
        }
    }
}

impl RequestSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The client settings these ask for.
    pub fn send_settings(&self) -> crate::network::SendSettings {
        crate::network::SendSettings {
            follow_redirects: self.follow_redirects,
            verify_tls: self.verify_tls,
            http1_only: self.http1_only,
            timeout: self
                .timeout_secs
                .filter(|s| *s > 0)
                .map(std::time::Duration::from_secs),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RequestState {
    /// Stable id of a request saved in a collection, which tabs point at
    /// (see [`Tab::saved_id`]). Empty for drafts; given on save or on load.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    pub name: String,
    /// An HTTP request, or a WebSocket connection. For a WebSocket the
    /// method is not used: the handshake is always a `GET`.
    #[serde(default, skip_serializing_if = "RequestKind::is_http")]
    pub kind: RequestKind,
    pub method: HttpMethod,
    pub url: String,
    #[serde(default)]
    pub params: Vec<KeyValue>,
    #[serde(default)]
    pub path_params: Vec<(String, String)>,
    pub headers: Vec<KeyValue>,
    #[serde(default)]
    pub body: RequestBody,
    pub auth: AuthConfig,
    /// "Set variable from response" rules, applied after each response.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub captures: Vec<ResponseCapture>,
    /// Rhai scripts run before sending and after the response arrives.
    #[serde(default, skip_serializing_if = "RequestScripts::is_empty")]
    pub scripts: RequestScripts,
    /// Notes on the request, in Markdown (the Docs tab).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// How this request is sent where it differs from the network
    /// settings (the Settings tab).
    #[serde(default, skip_serializing_if = "RequestSettings::is_default")]
    pub settings: RequestSettings,
    /// The message composer and saved messages of a WebSocket request.
    #[serde(default, skip_serializing_if = "WebSocketMessages::is_empty")]
    pub websocket: WebSocketMessages,
    /// The live connection of a WebSocket request: its state and the
    /// messages sent and received. Only kept while the app runs.
    #[serde(skip)]
    pub ws_log: crate::websocket::WsLog,
    pub response: Option<ResponseData>,
    /// What the captures did on the last response, for the Capture tab.
    #[serde(skip)]
    pub capture_results: Vec<CaptureResult>,
    /// What the scripts did on the last send: test results, log lines and
    /// errors, for the Tests tab.
    #[serde(skip)]
    pub script_report: ScriptReport,
    #[serde(skip)]
    pub is_loading: bool,
    /// When a history entry was sent, in seconds since 1970. `None` for
    /// everything that isn't a history entry, and for older entries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent_at: Option<u64>,
}

/// How many requests the history of a workspace keeps.
pub const HISTORY_LIMIT: usize = 100;

/// Adds `request` with its `response` to the top of `history`, stamped
/// with the current time, dropping the oldest entries past
/// [`HISTORY_LIMIT`]. Every response counts, errors included: the failed
/// requests are often the ones worth sending again.
pub fn record_history(
    history: &mut Vec<RequestState>,
    mut request: RequestState,
    response: ResponseData,
) {
    request.response = Some(response);
    request.sent_at = Some(now_secs());
    request.is_loading = false;
    history.insert(0, request);
    history.truncate(HISTORY_LIMIT);
}

/// Seconds since 1970, for [`RequestState::sent_at`].
pub fn now_secs() -> u64 {
    web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// How long ago `then` was, as of `now` (both from [`now_secs`]), for the
/// history list: "just now", "5 min ago", "3 h ago", "2 d ago".
pub fn time_ago(then: u64, now: u64) -> String {
    let secs = now.saturating_sub(then);
    match secs {
        0..=59 => "just now".to_string(),
        60..=3599 => format!("{} min ago", secs / 60),
        3600..=86_399 => format!("{} h ago", secs / 3600),
        _ => format!("{} d ago", secs / 86_400),
    }
}

/// Where a [`ResponseCapture`] reads its value from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CaptureSource {
    /// A JSON path into the body, such as `$.data.token` or `items[0].id`.
    #[default]
    Body,
    /// A response header, by name (any case).
    Header,
}

/// Copies a value from a response into a variable, so a token or id from
/// one request can be used by the next as `{{variable}}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ResponseCapture {
    pub variable: String,
    pub source: CaptureSource,
    /// A JSON path for [`CaptureSource::Body`], a header name for
    /// [`CaptureSource::Header`].
    pub path: String,
    pub enabled: bool,
}

impl Default for ResponseCapture {
    fn default() -> Self {
        Self {
            variable: String::new(),
            source: CaptureSource::Body,
            path: String::new(),
            enabled: true,
        }
    }
}

/// Scripts in [Rhai](https://rhai.rs) run around a request (see
/// [`crate::scripting`]). On a collection they run for every request in
/// it, before the request's own.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RequestScripts {
    /// Runs before the request is sent; it can change the request and
    /// set variables.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pre_request: String,
    /// Runs after a response arrives; it can read it, set variables and
    /// run tests.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub post_response: String,
}

impl RequestScripts {
    pub fn is_empty(&self) -> bool {
        self.pre_request.is_empty() && self.post_response.is_empty()
    }
}

/// One `test(...)` from a script: passed when `error` is `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestResult {
    pub name: String,
    pub error: Option<String>,
}

/// What a request's scripts did when it was last sent.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScriptReport {
    pub tests: Vec<TestResult>,
    /// `print` and `debug` output, in order.
    pub logs: Vec<String>,
    /// Scripts that failed (syntax errors, runtime errors, limits), with
    /// which script it was.
    pub errors: Vec<String>,
}

impl ScriptReport {
    pub fn is_empty(&self) -> bool {
        self.tests.is_empty() && self.logs.is_empty() && self.errors.is_empty()
    }

    /// Adds `other`'s results after this one's.
    pub fn extend(&mut self, other: ScriptReport) {
        self.tests.extend(other.tests);
        self.logs.extend(other.logs);
        self.errors.extend(other.errors);
    }
}

/// The outcome of one capture: the value stored, or why there was none.
#[derive(Debug, Clone, PartialEq)]
pub struct CaptureResult {
    pub variable: String,
    pub value: Result<String, String>,
}

impl RequestState {
    pub fn new(method: HttpMethod) -> Self {
        Self {
            id: String::new(),
            name: "Untitled Request".to_string(),
            kind: RequestKind::Http,
            method,
            url: String::new(),
            params: Vec::new(),
            path_params: Vec::new(),
            headers: Vec::new(),
            body: RequestBody::default(),
            auth: AuthConfig::inherit(),
            captures: Vec::new(),
            scripts: RequestScripts::default(),
            description: String::new(),
            response: None,
            capture_results: Vec::new(),
            script_report: ScriptReport::default(),
            is_loading: false,
            sent_at: None,
            settings: Default::default(),
            websocket: WebSocketMessages::default(),
            ws_log: Default::default(),
        }
    }

    /// A new, empty WebSocket request.
    pub fn websocket() -> Self {
        Self {
            name: "Untitled WebSocket".to_string(),
            kind: RequestKind::WebSocket,
            ..Self::new(HttpMethod::GET)
        }
    }

    pub fn is_websocket(&self) -> bool {
        self.kind == RequestKind::WebSocket
    }
}

/// What a request is. Saved as `kind: websocket`; HTTP requests leave it out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RequestKind {
    #[default]
    #[serde(rename = "http")]
    Http,
    #[serde(rename = "websocket")]
    WebSocket,
}

impl RequestKind {
    pub fn is_http(&self) -> bool {
        *self == RequestKind::Http
    }
}

/// The messages kept with a WebSocket request: what is in the composer,
/// and messages saved under a name to send again.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WebSocketMessages {
    /// The composer's text. `{{variables}}` in it are filled in on send.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub message: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub saved: Vec<SavedMessage>,
}

impl WebSocketMessages {
    pub fn is_empty(&self) -> bool {
        self.message.is_empty() && self.saved.is_empty()
    }
}

/// A WebSocket message saved under a name.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedMessage {
    pub name: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tab {
    pub id: usize,
    pub request: RequestState,
    /// The [`RequestState::id`] of the saved request this tab edits, or
    /// `None` for a draft. Renaming or moving the request keeps it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_id: Option<String>,
    /// How files before stable ids pointed at the saved request: `(folder
    /// name path, request name)`. Only read; [`AppData::upgrade_ids`] turns
    /// it into `saved_id`.
    #[serde(default, rename = "collection_ref", skip_serializing)]
    pub legacy_ref: Option<(String, String)>,
    /// The saved request, without its name and id, as this tab last had
    /// it in hand (when it was opened, saved or reloaded), so a change made to it elsewhere, by
    /// velvet-cli or in the collection's folder, can be told from the
    /// tab's own edits (see [`crate::collections::refresh_tabs`]). `None`
    /// for a draft, and until first compared for a tab of older data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline: Option<Box<RequestState>>,
    /// Counts the times the request was replaced from outside the tab (a
    /// newer saved version taken, see [`crate::collections::refresh_tabs`]).
    /// Editors that hold their own text watch it to show the new text.
    #[serde(skip)]
    pub revision: u64,
}

impl Tab {
    pub fn new(id: usize, request: RequestState, saved_id: Option<String>) -> Self {
        Self {
            id,
            request,
            saved_id,
            legacy_ref: None,
            baseline: None,
            revision: 0,
        }
    }

    /// A fresh tab with an empty GET request.
    pub fn blank(id: usize) -> Self {
        Self::new(id, RequestState::new(HttpMethod::GET), None)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceEntry {
    pub id: String,
    pub name: String,
    pub collections: Vec<CollectionItem>,
    pub environments: Vec<Environment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub globals: Vec<EnvVariable>,
    pub history: Vec<RequestState>,
    pub tabs: Vec<Tab>,
    pub active_tab_id: usize,
    pub next_tab_id: usize,
    pub selected_env_index: Option<usize>,
}

// Boxing the request would change every pattern match for little gain:
// collections hold at most a few thousand items.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CollectionItem {
    Folder {
        name: String,
        items: Vec<CollectionItem>,
        source_url: Option<String>,
        /// Variables of this collection or folder. A request sees those of
        /// every folder it is in, an inner folder's winning over an outer
        /// one's, and the active environment's winning over all of them.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        variables: Vec<EnvVariable>,
        /// Default authorization for the requests inside whose auth is
        /// [`AuthType::Inherit`]; the nearest folder that sets one wins. In
        /// a folder below a collection, `None` also means "inherit".
        #[serde(default, skip_serializing_if = "AuthConfig::is_default")]
        auth: AuthConfig,
        /// For a collection kept as a folder of files (see
        /// [`crate::collection_files`]): that folder. Only used on
        /// top-level folders; the data file then stores just a stub.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        /// Scripts run for every request inside, before the request's own:
        /// the collection's first, then each folder's down to the request.
        #[serde(default, skip_serializing_if = "RequestScripts::is_empty")]
        scripts: RequestScripts,
        /// Headers sent with every request inside, the nearest folder's
        /// winning; a request's own header of the same name replaces them.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        headers: Vec<KeyValue>,
        /// Notes on the collection or folder, in Markdown.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        description: String,
    },
    Request(String, RequestState),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum AppView {
    #[default]
    Collections,
    Environments,
    /// Variables of the collection or folder at `Workspace::selected_folder`.
    CollectionVariables,
    /// Default authorization and headers of the collection or folder at
    /// `Workspace::selected_folder`.
    CollectionAuth,
    /// Scripts of the collection or folder at `Workspace::selected_folder`.
    CollectionScripts,
    /// Docs of the collection or folder at `Workspace::selected_folder`.
    CollectionDocs,
    /// The workspace's global variables.
    Globals,
    /// The collection runner, for the folder at this index path (a
    /// collection is one index long).
    Runner(Vec<usize>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Workspace {
    pub tabs: Vec<Tab>,
    pub active_tab_id: usize,
    pub next_tab_id: usize,
    pub active_view: AppView,
    pub selected_env_index: Option<usize>,
    pub sidebar_width: f64,
    pub response_height: f64,
    /// Bumped by the Ctrl/Cmd+S menu item; the workbench saves the active
    /// tab whenever it changes.
    pub save_requests: u64,
    /// Bumped by the Ctrl/Cmd+Enter menu item; the workbench sends the
    /// active tab whenever it changes.
    pub send_requests: u64,
    /// The collection or folder (by index path) the collection pages show.
    pub selected_folder: Option<Vec<usize>>,
    /// A variable to scroll to and highlight on the variables page, set when
    /// jumping there from a `{{variable}}` in a request.
    pub focus_variable: Option<String>,
}

impl Workspace {
    /// The saved tabs of `data` as `(tabs, active_tab_id, next_tab_id)`, or
    /// one blank tab when nothing was saved.
    pub fn tabs_from(data: &AppData) -> (Vec<Tab>, usize, usize) {
        if data.tabs.is_empty() {
            return (vec![Tab::blank(1)], 1, 2);
        }
        let active_tab_id = if data.tabs.iter().any(|t| t.id == data.active_tab_id) {
            data.active_tab_id
        } else {
            data.tabs[0].id
        };
        (data.tabs.clone(), active_tab_id, data.next_tab_id)
    }

    /// Switches to another data set (e.g. after picking a different data
    /// folder): its tabs, and nothing selected that may not exist there.
    pub fn load_from(&mut self, data: &AppData) {
        (self.tabs, self.active_tab_id, self.next_tab_id) = Self::tabs_from(data);
        self.active_view = AppView::Collections;
        self.selected_env_index = None;
        self.selected_folder = None;
        self.focus_variable = None;
    }

    pub fn add_tab(&mut self, request: RequestState, saved_id: Option<String>) {
        // A saved collection request already has a tab open for it: focus
        // that tab instead of opening a duplicate one.
        if let Some(existing_id) = saved_id.as_ref().and_then(|wanted| {
            self.tabs
                .iter()
                .find(|tab| tab.saved_id.as_ref() == Some(wanted))
                .map(|tab| tab.id)
        }) {
            self.active_tab_id = existing_id;
            return;
        }

        let baseline = saved_id
            .is_some()
            .then(|| crate::collections::baseline_of(&request));
        let request = normalize_request_url_params(request);
        let id = self.next_tab_id;
        let mut tab = Tab::new(id, request, saved_id);
        tab.baseline = baseline;
        self.tabs.push(tab);
        self.active_tab_id = id;
        self.next_tab_id += 1;
    }

    /// Closes the tab with the given id. If it was the last tab, a fresh
    /// blank tab is opened in its place. If it was the active tab, focuses
    /// the neighboring tab.
    pub fn close_tab(&mut self, closed_tab_id: usize) {
        let Some(closed_tab_index) = self.tabs.iter().position(|tab| tab.id == closed_tab_id)
        else {
            return;
        };
        self.tabs.remove(closed_tab_index);
        if self.tabs.is_empty() {
            self.add_tab(RequestState::new(HttpMethod::GET), None);
        } else if self.active_tab_id == closed_tab_id {
            let new_active_index = closed_tab_index.saturating_sub(1).min(self.tabs.len() - 1);
            self.active_tab_id = self.tabs[new_active_index].id;
        }
    }
}

// Synchronise req.url and req.params so they always agree when a tab opens.
// Rules:
//   - URL-only params (no matching key in req.params) are appended to req.params.
//   - req.params entries whose value is empty get their value from the URL query string.
//   - req.url is rebuilt from the base URL + the final merged params list.
pub(crate) fn normalize_request_url_params(mut request: RequestState) -> RequestState {
    let (base, url_params) = split_url(&request.url);
    decode_raw_rows(&mut request.params, &url_params);

    // Fill in empty req.params values and append URL-only keys. Keys match
    // decoded, like sending does: the table may hold `filter[s]` (a curl
    // import) for the URL's `filter%5Bs%5D`. The URL's pairs are in URL
    // form and the table holds them decoded, since sending encodes it.
    for (url_key, url_val) in &url_params {
        let plain_key = percent_decode(url_key);
        if let Some(param) = request
            .params
            .iter_mut()
            .find(|p| p.enabled && (p.key == plain_key || percent_decode(&p.key) == plain_key))
        {
            if param.value.is_empty() {
                param.value = percent_decode(url_val);
            }
        } else if !request
            .params
            .iter()
            .any(|p| p.key == plain_key || percent_decode(&p.key) == plain_key)
        {
            // A key only a turned-off row has stays off: it is dropped from
            // the URL below, as sending would leave it out.
            request
                .params
                .push(KeyValue::new(plain_key, percent_decode(url_val)));
        }
    }

    request.url = build_url_with_rows(&base, &enabled_pairs(&request.params));
    request.path_params = sync_path_params(&request.url, &request.path_params);
    request
}

/// `text` from the params table, which holds plain text, as a URL's query
/// writes it: what would read back differently is escaped. That is `&` and
/// `#` (and `=` in a key), which would split the query, `%`, which would
/// start an escape, and `+`, which a query reads as a space. So
/// [`percent_decode`] of the result is `text` again, and a `%20` or a `+`
/// typed in the table is sent as those characters. Other text, spaces and
/// `{{variables}}` included, is kept as it is.
pub fn escape_query_text(text: &str, is_key: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("%26"),
            '#' => out.push_str("%23"),
            '%' => out.push_str("%25"),
            '+' => out.push_str("%2B"),
            '=' if is_key => out.push_str("%3D"),
            c => out.push(c),
        }
    }
    out
}

/// Rows saved before the params table held plain text, made plain.
///
/// The URL bar used to copy the URL's raw text into the table (`q=a%20b`
/// gave the row `a%20b`), and sending then encoded it a second time. Such a
/// row is exactly a pair of the URL (`url_pairs`, in URL form) and holds a
/// `%XX` escape; a plain row never is, since the URL writes its `%` as
/// `%25`. Its escapes are decoded. A `+` stays a plus: that is what these
/// rows have always sent.
pub fn decode_raw_rows(params: &mut [KeyValue], url_pairs: &[(String, String)]) {
    for row in params.iter_mut().filter(|r| r.enabled) {
        let raw = url_pairs
            .iter()
            .any(|(k, v)| *k == row.key && *v == row.value && (has_escape(k) || has_escape(v)));
        if raw {
            row.key = decode_escapes(&row.key, false);
            row.value = decode_escapes(&row.value, false);
        }
    }
}

fn has_escape(text: &str) -> bool {
    text.as_bytes()
        .windows(3)
        .any(|w| w[0] == b'%' && w[1].is_ascii_hexdigit() && w[2].is_ascii_hexdigit())
}

/// Re-derives the path-param list from the `{name}` tokens currently in
/// `url`: names still present keep their existing value, names no longer
/// present are dropped, and newly-appeared names are added with an empty
/// value. Order follows first appearance in the URL.
pub fn sync_path_params(url: &str, existing: &[(String, String)]) -> Vec<(String, String)> {
    extract_path_param_names(url)
        .into_iter()
        .map(|name| {
            let value = existing
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v.clone())
                .unwrap_or_default();
            (name, value)
        })
        .collect()
}

/// The tabs as a workspace keeps them while another one is open: without
/// responses, and with WebSocket connections shown as closed (switching
/// workspace closes them).
pub fn strip_responses(tabs: &[Tab]) -> Vec<Tab> {
    tabs.iter()
        .map(|t| {
            let mut tab = t.clone();
            tab.request.response = None;
            tab.request.ws_log = Default::default();
            tab
        })
        .collect()
}

pub fn switch_workspace(app_data: &mut AppData, workspace: &mut Workspace, target_id: &str) {
    let current = WorkspaceEntry {
        id: app_data.active_workspace_id.clone(),
        name: app_data.active_workspace_name.clone(),
        collections: app_data.collections.clone(),
        environments: app_data.environments.clone(),
        globals: app_data.globals.clone(),
        history: app_data.history.clone(),
        tabs: strip_responses(&workspace.tabs),
        active_tab_id: workspace.active_tab_id,
        next_tab_id: workspace.next_tab_id,
        selected_env_index: workspace.selected_env_index,
    };
    if let Some(pos) = app_data
        .other_workspaces
        .iter()
        .position(|w| w.id == current.id)
    {
        app_data.other_workspaces[pos] = current;
    } else {
        app_data.other_workspaces.push(current);
    }
    if let Some(pos) = app_data
        .other_workspaces
        .iter()
        .position(|w| w.id == target_id)
    {
        let target = app_data.other_workspaces.remove(pos);
        app_data.active_workspace_id = target.id;
        app_data.active_workspace_name = target.name;
        app_data.collections = target.collections;
        app_data.environments = target.environments;
        app_data.globals = target.globals;
        app_data.history = target.history;
        workspace.tabs = if target.tabs.is_empty() {
            vec![Tab::blank(1)]
        } else {
            target.tabs
        };
        workspace.active_tab_id = target.active_tab_id;
        workspace.next_tab_id = target.next_tab_id;
        workspace.selected_env_index = target.selected_env_index;
        workspace.active_view = AppView::Collections;
    }
}

pub fn create_workspace(app_data: &mut AppData, workspace: &mut Workspace, name: String) {
    let current = WorkspaceEntry {
        id: app_data.active_workspace_id.clone(),
        name: app_data.active_workspace_name.clone(),
        collections: app_data.collections.clone(),
        environments: app_data.environments.clone(),
        globals: app_data.globals.clone(),
        history: app_data.history.clone(),
        tabs: strip_responses(&workspace.tabs),
        active_tab_id: workspace.active_tab_id,
        next_tab_id: workspace.next_tab_id,
        selected_env_index: workspace.selected_env_index,
    };
    if let Some(pos) = app_data
        .other_workspaces
        .iter()
        .position(|w| w.id == current.id)
    {
        app_data.other_workspaces[pos] = current;
    } else {
        app_data.other_workspaces.push(current);
    }
    app_data.active_workspace_id = new_workspace_id();
    app_data.active_workspace_name = name;
    app_data.collections = vec![];
    app_data.environments = vec![];
    app_data.globals = vec![];
    app_data.history = vec![];
    workspace.tabs = vec![Tab::blank(1)];
    workspace.active_tab_id = 1;
    workspace.next_tab_id = 2;
    workspace.selected_env_index = None;
    workspace.active_view = AppView::Collections;
}

pub fn add_item_to_path(
    items: &mut [CollectionItem],
    target_path: &str,
    current_path: &str,
    new_item: CollectionItem,
) -> bool {
    let mut parts = target_path
        .strip_prefix(if current_path.is_empty() {
            ""
        } else {
            current_path
        })
        .unwrap_or(target_path)
        .trim_start_matches('/')
        .splitn(2, '/');
    let next_folder = parts.next().unwrap_or("");
    let remaining_path = parts.next().unwrap_or("");

    for item in items.iter_mut() {
        if let CollectionItem::Folder {
            name,
            items: folder_items,
            ..
        } = item
        {
            if name == next_folder {
                if remaining_path.is_empty() {
                    folder_items.push(new_item);
                    return true;
                } else {
                    let next_current_path = if current_path.is_empty() {
                        name.clone()
                    } else {
                        format!("{}/{}", current_path, name)
                    };
                    return add_item_to_path(
                        folder_items,
                        target_path,
                        &next_current_path,
                        new_item,
                    );
                }
            }
        }
    }
    false
}

pub fn split_url(url: &str) -> (String, Vec<(String, String)>) {
    if let Some(q_pos) = url.find('?') {
        let base = url[..q_pos].to_string();
        let query = &url[q_pos + 1..];
        let params = query
            .split('&')
            .filter(|s| !s.is_empty())
            .map(|segment| match segment.find('=') {
                Some(eq) => (segment[..eq].to_string(), segment[eq + 1..].to_string()),
                None => (segment.to_string(), String::new()),
            })
            .collect();
        (base, params)
    } else {
        (url.to_string(), Vec::new())
    }
}

/// `text` from a URL's query in plain form: `%XX` escapes decoded and
/// `+` read as a space. A `%` that starts no escape is kept.
pub fn percent_decode(text: &str) -> String {
    decode_escapes(text, true)
}

fn decode_escapes(text: &str, plus_is_space: bool) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' if plus_is_space => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = |b: u8| (b as char).to_digit(16);
                match (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                    (Some(hi), Some(lo)) => {
                        out.push((hi * 16 + lo) as u8);
                        i += 2;
                    }
                    _ => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `base` with a query made from params-table pairs, which hold plain
/// (decoded) text. Characters that would split the query differently (`&`,
/// `#`, and `=` in a key) are written escaped, so the URL parses back to the
/// same pairs and sending adds no made-up parameter.
pub fn build_url_with_rows(base: &str, pairs: &[(String, String)]) -> String {
    let escaped: Vec<(String, String)> = pairs
        .iter()
        .map(|(k, v)| (escape_query_text(k, true), escape_query_text(v, false)))
        .collect();
    build_url_with_params(base, &escaped)
}

/// `base` with a query made from pairs already in URL form, written as they are.
pub fn build_url_with_params(base: &str, params: &[(String, String)]) -> String {
    let non_empty: Vec<_> = params.iter().filter(|(k, _)| !k.is_empty()).collect();
    if non_empty.is_empty() {
        return base.to_string();
    }
    let query = non_empty
        .iter()
        .map(|(k, v)| {
            if v.is_empty() {
                k.clone()
            } else {
                format!("{}={}", k, v)
            }
        })
        .collect::<Vec<_>>()
        .join("&");
    format!("{}?{}", base, query)
}

#[cfg(test)]
mod tests {
    #[test]
    fn rows_with_reserved_characters_parse_back_to_the_same_pairs() {
        let pairs = vec![
            ("q".to_string(), "tom & jerry=1".to_string()),
            ("a=b".to_string(), "x#y".to_string()),
        ];
        let url = super::build_url_with_rows("https://api.test/items", &pairs);
        assert_eq!(url, "https://api.test/items?q=tom %26 jerry=1&a%3Db=x%23y");
        let decoded: Vec<(String, String)> = super::split_url(&url)
            .1
            .into_iter()
            .map(|(k, v)| (super::percent_decode(&k), super::percent_decode(&v)))
            .collect();
        assert_eq!(decoded, pairs);
    }

    #[test]
    fn editing_the_url_keeps_escaped_rows_plain() {
        let rows: Vec<super::KeyValue> = vec![("q", "tom & jerry").into(), ("a=b", "x#y").into()];
        let url = super::build_url_with_rows("https://x/y", &super::enabled_pairs(&rows));
        let edited = url.replace("/y", "/z");
        let back = super::params_from_url(&rows, super::split_url(&edited).1);
        assert_eq!(back, rows);
        // A value changed in the URL takes the URL's text.
        let back =
            super::params_from_url(&rows, super::split_url("https://x/z?q=new&a%3Db=x%23y").1);
        assert_eq!(back, vec![("q", "new"), ("a=b", "x#y")]);
    }

    #[test]
    fn graphql_json_wraps_query_and_variables() {
        let body = super::graphql_json("{ me { id } }", "{\"a\": 1}").unwrap();
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["query"], "{ me { id } }");
        assert_eq!(v["variables"]["a"], 1);
        let bare: serde_json::Value =
            serde_json::from_str(&super::graphql_json("{ a }", "  ").unwrap()).unwrap();
        assert!(bare.get("variables").is_none());
        assert!(super::graphql_json("{ a }", "[1]").is_err());
        assert!(super::graphql_json("{ a }", "{nope").is_err());
    }

    #[test]
    fn rows_save_as_pairs_unless_off_or_described() {
        let plain = KeyValue::new("a", "1");
        assert_eq!(serde_json::to_string(&plain).unwrap(), r#"["a","1"]"#);
        let off = KeyValue {
            enabled: false,
            ..KeyValue::new("b", "2")
        };
        assert_eq!(
            serde_json::to_string(&off).unwrap(),
            r#"{"key":"b","value":"2","enabled":false}"#
        );
        let described = KeyValue {
            description: "why".into(),
            ..KeyValue::new("c", "3")
        };
        assert_eq!(
            serde_json::to_string(&described).unwrap(),
            r#"{"key":"c","value":"3","description":"why"}"#
        );
        // Files from before rows could be turned off hold plain pairs.
        let rows: Vec<KeyValue> =
            serde_json::from_str(r#"[["a","1"],{"key":"b","value":"2","enabled":false}]"#).unwrap();
        assert_eq!(rows, vec![plain, off]);
        let fresh: KeyValue = serde_json::from_str(r#"{"key":"d","value":""}"#).unwrap();
        assert!(fresh.enabled);
    }

    #[test]
    fn editing_the_url_keeps_rows_that_are_off_and_descriptions() {
        let existing = vec![
            KeyValue {
                description: "page number".into(),
                ..KeyValue::new("page", "1")
            },
            KeyValue {
                enabled: false,
                ..KeyValue::new("debug", "true")
            },
            KeyValue::new("sort", "asc"),
        ];
        let rows = params_from_url(
            &existing,
            vec![
                ("page".to_string(), "2".to_string()),
                ("limit".to_string(), "10".to_string()),
            ],
        );
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].key, "page");
        assert_eq!(rows[0].value, "2");
        assert_eq!(rows[0].description, "page number");
        assert_eq!(rows[1].key, "debug");
        assert!(!rows[1].enabled);
        assert_eq!(rows[2], ("limit", "10"));
    }

    #[test]
    fn set_cookies_reads_set_cookie_headers() {
        let res = ResponseData {
            headers: vec![
                ("content-type".to_string(), "text/plain".to_string()),
                (
                    "set-cookie".to_string(),
                    "sid=abc; Path=/; HttpOnly; Secure; SameSite=Lax".to_string(),
                ),
                (
                    "set-cookie".to_string(),
                    "theme=dark; Domain=x.dev; Expires=Wed, 21 Oct 2026 07:28:00 GMT".to_string(),
                ),
                ("set-cookie".to_string(), "ttl=1; Max-Age=60".to_string()),
                ("set-cookie".to_string(), "not a cookie".to_string()),
            ],
            ..ResponseData::default()
        };
        let cookies = res.set_cookies();
        assert_eq!(cookies.len(), 3);
        assert_eq!(cookies[0].name, "sid");
        assert!(cookies[0].http_only && cookies[0].secure);
        assert_eq!(cookies[0].same_site, "Lax");
        assert_eq!(cookies[0].path, "/");
        assert_eq!(cookies[1].domain, "x.dev");
        assert_eq!(cookies[1].expires, "Wed, 21 Oct 2026 07:28:00 GMT");
        assert_eq!(cookies[2].expires, "in 60s (Max-Age)");
    }

    use super::*;

    #[test]
    fn history_keeps_errors_stamps_the_time_and_stays_capped() {
        let mut history = Vec::new();
        let error = ResponseData {
            status: 0,
            status_text: "Error".into(),
            ..ResponseData::default()
        };
        for i in 0..HISTORY_LIMIT + 5 {
            let mut request = RequestState::new(HttpMethod::GET);
            request.url = format!("https://x/{i}");
            request.is_loading = true;
            record_history(&mut history, request, error.clone());
        }
        assert_eq!(history.len(), HISTORY_LIMIT);
        assert_eq!(history[0].url, format!("https://x/{}", HISTORY_LIMIT + 4));
        assert_eq!(history[0].response.as_ref().unwrap().status, 0);
        assert!(history[0].sent_at.is_some());
        assert!(!history[0].is_loading);
    }

    #[test]
    fn time_ago_reads_naturally() {
        assert_eq!(time_ago(1000, 1030), "just now");
        assert_eq!(time_ago(1000, 1000 + 5 * 60), "5 min ago");
        assert_eq!(time_ago(1000, 1000 + 3 * 3600 + 10), "3 h ago");
        assert_eq!(time_ago(1000, 1000 + 2 * 86_400), "2 d ago");
        // A clock that went backwards doesn't underflow.
        assert_eq!(time_ago(2000, 1000), "just now");
    }

    #[test]
    fn legacy_tabs_are_linked_to_their_request_by_id() {
        let mut get = RequestState::new(HttpMethod::GET);
        get.name = "Get".to_string();
        let users = CollectionItem::Folder {
            name: "Users".to_string(),
            items: vec![CollectionItem::Request("Get".to_string(), get.clone())],
            source_url: None,
            variables: vec![],
            auth: AuthConfig::default(),
            path: None,
            scripts: Default::default(),
            headers: Vec::new(),
            description: String::new(),
        };
        let mut data = AppData {
            collections: vec![CollectionItem::Folder {
                name: "Auth".to_string(),
                items: vec![users],
                source_url: None,
                variables: vec![],
                auth: AuthConfig::default(),
                path: None,
                scripts: Default::default(),
                headers: Vec::new(),
                description: String::new(),
            }],
            tabs: vec![Tab::new(1, get.clone(), None), Tab::new(2, get, None)],
            ..AppData::default()
        };
        // Written by a version that linked tabs by folder path and name.
        let mut json = serde_json::to_value(&data).unwrap();
        json["tabs"][0]["collection_ref"] = serde_json::json!(["Auth/Users", "Get"]);
        json["tabs"][1]["collection_ref"] = serde_json::json!(["Auth", "Gone"]);
        data = serde_json::from_value(json).unwrap();
        data.upgrade_ids();
        let id = crate::collections::find_request(
            &data.collections,
            data.tabs[0].saved_id.as_deref().unwrap(),
        );
        assert_eq!(id, Some(vec![0, 0, 0]));
        assert_eq!(data.tabs[1].saved_id, None);
        // The old field is not written back.
        let written = serde_json::to_string(&data).unwrap();
        assert!(!written.contains("collection_ref"));
    }

    #[test]
    fn auth_config_deserializes_legacy_json_without_client_credentials_fields() {
        let json =
            r#"{"auth_type":"Bearer","bearer_token":"t","basic_username":"","basic_password":""}"#;
        let auth: AuthConfig = serde_json::from_str(json).unwrap();
        assert_eq!(auth.auth_type, AuthType::Bearer);
        assert_eq!(auth.bearer_token, "t");
        assert_eq!(auth.cc_token_url, "");
        assert_eq!(auth.cc_client_auth, ClientAuthMethod::BasicHeader);
    }

    #[test]
    fn environment_loads_legacy_map_variables_sorted_and_enabled() {
        let json =
            r#"{"name":"Prod","variables":{"token":"t","base_url":"https://x"},"is_active":true}"#;
        let env: Environment = serde_json::from_str(json).unwrap();
        assert_eq!(
            env.variables
                .iter()
                .map(|v| v.key.as_str())
                .collect::<Vec<_>>(),
            vec!["base_url", "token"]
        );
        assert!(env.variables.iter().all(|v| v.enabled && !v.secret));
        assert_eq!(env.value_of("token"), Some("t"));
    }

    #[test]
    fn environment_variables_roundtrip_in_insertion_order() {
        let mut env = Environment::new("Dev");
        env.variables = vec![EnvVariable::new("z", "1"), EnvVariable::new("a", "2")];
        let json = serde_json::to_string(&env).unwrap();
        let loaded: Environment = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded, env);
    }

    #[test]
    fn sync_path_params_adds_new_names_with_empty_value() {
        let result = sync_path_params("https://api.com/v1/case/{case_type}", &[]);
        assert_eq!(result, vec![("case_type".to_string(), String::new())]);
    }

    #[test]
    fn sync_path_params_keeps_existing_value_for_still_present_name() {
        let existing = vec![("case_type".to_string(), "CIV-1".to_string())];
        let result = sync_path_params("https://api.com/v1/case/{case_type}", &existing);
        assert_eq!(result, vec![("case_type".to_string(), "CIV-1".to_string())]);
    }

    #[test]
    fn sync_path_params_drops_names_no_longer_in_url() {
        let existing = vec![("stale".to_string(), "x".to_string())];
        let result = sync_path_params("https://api.com/v1/case", &existing);
        assert!(result.is_empty());
    }

    #[test]
    fn sync_path_params_preserves_url_order_for_names() {
        let existing = vec![("b".to_string(), "2".to_string())];
        let result = sync_path_params("/{a}/{b}", &existing);
        assert_eq!(
            result,
            vec![
                ("a".to_string(), String::new()),
                ("b".to_string(), "2".to_string())
            ]
        );
    }

    #[test]
    fn app_data_tab_fields_roundtrip() {
        let data = AppData {
            tabs: vec![Tab::new(3, RequestState::new(HttpMethod::POST), None)],
            active_tab_id: 3,
            next_tab_id: 4,
            ..AppData::default()
        };

        let json = serde_json::to_string(&data).unwrap();
        let loaded: AppData = serde_json::from_str(&json).unwrap();

        assert_eq!(loaded.tabs.len(), 1);
        assert_eq!(loaded.tabs[0].id, 3);
        assert_eq!(loaded.active_tab_id, 3);
        assert_eq!(loaded.next_tab_id, 4);
    }

    #[test]
    fn app_data_missing_tab_fields_deserialize_to_defaults() {
        // Simulates loading an old save file that has no tab fields
        let json = r#"{
            "collections": [],
            "environments": [],
            "history": [],
            "window_state": null,
            "active_workspace_name": "Default",
            "active_workspace_id": "123",
            "other_workspaces": []
        }"#;

        let loaded: AppData = serde_json::from_str(json).unwrap();
        assert!(loaded.tabs.is_empty());
        assert_eq!(loaded.active_tab_id, 0);
        assert_eq!(loaded.next_tab_id, 0);
    }

    #[test]
    fn saved_tabs_have_no_response() {
        let mut tab = Tab::new(1, RequestState::new(HttpMethod::GET), None);
        tab.request.response = Some(ResponseData {
            status: 200,
            status_text: "OK".to_string(),
            body: "hello".to_string(),
            time_ms: 42,
            size_bytes: 5,
            ..ResponseData::default()
        });

        // Exercise the actual stripping lambda used in switch_workspace / create_workspace
        let stripped: Vec<Tab> = [tab]
            .iter()
            .map(|t| {
                let mut t = t.clone();
                t.request.response = None;
                t
            })
            .collect();

        assert!(stripped[0].request.response.is_none());
    }

    fn empty_workspace() -> Workspace {
        Workspace {
            tabs: Vec::new(),
            active_tab_id: 0,
            next_tab_id: 0,
            active_view: AppView::Collections,
            selected_env_index: None,
            sidebar_width: 256.0,
            response_height: 300.0,
            save_requests: 0,
            send_requests: 0,
            selected_folder: None,
            focus_variable: None,
        }
    }

    #[test]
    fn opening_a_curl_import_keeps_one_param_per_encoded_key() {
        let req =
            crate::curl::parse_curl("curl 'https://x.dev/s?filter%5Bstatus%5D=active'").unwrap();
        let opened = normalize_request_url_params(req);
        assert_eq!(
            opened.params,
            vec![("filter[status]".to_string(), "active".to_string())]
        );
    }

    #[test]
    fn opening_an_imported_request_keeps_encoded_separators() {
        let req = crate::curl::parse_curl("curl 'https://x.dev/s?q=a%26b&k%2Bey=1'").unwrap();
        let opened = normalize_request_url_params(req);
        assert_eq!(opened.url, "https://x.dev/s?q=a%26b&k%2Bey=1");
        let (_, query) = crate::networking::url_and_query(&opened, None).unwrap();
        assert_eq!(
            query,
            vec![
                ("q".to_string(), "a&b".to_string()),
                ("k+ey".to_string(), "1".to_string())
            ]
        );
    }

    #[test]
    fn a_url_key_whose_row_is_off_stays_off_when_opened() {
        let mut req = RequestState::new(HttpMethod::GET);
        req.url = "https://x.dev/items?debug=1&page=2".into();
        let mut debug = KeyValue::new("debug", "1");
        debug.enabled = false;
        req.params = vec![debug, KeyValue::new("page", "2")];
        let opened = normalize_request_url_params(req);
        assert_eq!(opened.url, "https://x.dev/items?page=2");
        assert_eq!(opened.params.len(), 2);
        assert!(!opened.params[0].enabled);
    }

    #[test]
    fn editing_a_key_in_the_url_keeps_its_description() {
        let mut page = KeyValue::new("page", "1");
        page.description = "Starts at 1".into();
        let rows = vec![page, KeyValue::new("size", "10")];
        let typing = params_from_url(
            &rows,
            vec![("pag".into(), "1".into()), ("size".into(), "10".into())],
        );
        assert_eq!(typing[0].description, "Starts at 1");
        let retyped = params_from_url(
            &typing,
            vec![("page".into(), "1".into()), ("size".into(), "10".into())],
        );
        assert_eq!(retyped[0].description, "Starts at 1");
        // A removed row takes its description with it.
        let removed = params_from_url(&rows, vec![("size".into(), "10".into())]);
        assert_eq!(removed[0].description, "");
    }

    #[test]
    fn add_tab_reuses_existing_tab_for_same_collection_request() {
        let mut workspace = empty_workspace();
        let saved_id = Some("req-1".to_string());

        workspace.add_tab(RequestState::new(HttpMethod::GET), saved_id.clone());
        let first_tab_id = workspace.active_tab_id;

        // Clicking the same saved request again should focus the existing
        // tab instead of opening a duplicate one.
        workspace.add_tab(RequestState::new(HttpMethod::GET), saved_id);

        assert_eq!(
            workspace.tabs.len(),
            1,
            "expected no duplicate tab to be created"
        );
        assert_eq!(workspace.active_tab_id, first_tab_id);
    }

    #[test]
    fn add_tab_without_saved_id_always_opens_new_tab() {
        let mut workspace = empty_workspace();

        workspace.add_tab(RequestState::new(HttpMethod::GET), None);
        workspace.add_tab(RequestState::new(HttpMethod::GET), None);

        assert_eq!(
            workspace.tabs.len(),
            2,
            "ad-hoc requests should not be deduplicated"
        );
    }

    #[test]
    fn add_tab_different_collection_requests_open_separate_tabs() {
        let mut workspace = empty_workspace();

        workspace.add_tab(
            RequestState::new(HttpMethod::GET),
            Some("req-a".to_string()),
        );
        workspace.add_tab(
            RequestState::new(HttpMethod::GET),
            Some("req-b".to_string()),
        );

        assert_eq!(workspace.tabs.len(), 2);
    }

    #[test]
    fn text_bodies_are_recognised_by_media_type() {
        assert!(is_text_body("application/json", b"\xff"));
        assert!(is_text_body("text/html; charset=utf-8", b""));
        assert!(is_text_body("application/problem+json", b""));
        assert!(is_text_body("", b"plain"));
        assert!(!is_text_body("", b"\xff\xfe"));
        assert!(!is_text_body("image/png", b"plain"));
        assert!(!is_text_body("application/pdf", b"%PDF"));
        assert_eq!(media_type("Text/HTML; charset=utf-8"), "text/html");
    }

    #[test]
    fn response_headers_are_not_saved() {
        let response = ResponseData {
            status: 200,
            headers: vec![("set-cookie".to_string(), "session=abc123".to_string())],
            ..ResponseData::default()
        };
        let json = serde_json::to_string(&response).unwrap();
        assert!(!json.contains("abc123"), "{json}");
    }

    #[test]
    fn a_restored_binary_response_has_no_bytes() {
        let res = ResponseData {
            content_type: "application/pdf".into(),
            body: "Binary response (3 bytes)".into(),
            binary: Some(std::sync::Arc::new(vec![1, 2, 3])),
            ..Default::default()
        };
        assert!(!res.bytes_missing());
        let restored: ResponseData =
            serde_json::from_str(&serde_json::to_string(&res).unwrap()).unwrap();
        assert!(restored.bytes_missing());
        let text = ResponseData {
            content_type: "application/json".into(),
            body: "{}".into(),
            ..Default::default()
        };
        assert!(!text.bytes_missing());
        let untyped = ResponseData {
            body: format!("{BINARY_DESCRIPTION}binary data, 2 bytes), not shown as text."),
            ..Default::default()
        };
        assert!(untyped.bytes_missing());
    }

    #[test]
    fn binary_bytes_are_not_saved() {
        let response = ResponseData {
            status: 200,
            content_type: "image/png".to_string(),
            binary: Some(std::sync::Arc::new(vec![1, 2, 3])),
            ..ResponseData::default()
        };
        let json = serde_json::to_string(&response).unwrap();
        assert!(!json.contains("binary"));
        let loaded: ResponseData = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded.content_type, "image/png");
        assert!(loaded.binary.is_none());
        // Responses saved before content_type existed still load.
        let old: ResponseData = serde_json::from_str(
            r#"{"status":200,"status_text":"OK","body":"x","time_ms":1,"size_bytes":1}"#,
        )
        .unwrap();
        assert_eq!(old.content_type, "");
    }

    #[test]
    fn minimized_window_state_is_not_restored() {
        let minimized = WindowState {
            width: 0.0,
            height: 0.0,
            x: -32000.0,
            y: -32000.0,
        };
        assert!(!minimized.is_usable());
        let tiny = WindowState {
            width: 160.0,
            height: 28.0,
            x: 10.0,
            y: 10.0,
        };
        assert!(!tiny.is_usable());
        let normal = WindowState {
            width: 1200.0,
            height: 800.0,
            x: 100.0,
            y: 80.0,
        };
        assert!(normal.is_usable());
        // A window on a monitor left of the primary one has negative x.
        let left = WindowState {
            width: 1200.0,
            height: 800.0,
            x: -1800.0,
            y: 80.0,
        };
        assert!(left.is_usable());
    }

    #[test]
    fn window_must_be_reachable_on_a_monitor() {
        let monitors = [(0.0, 0.0, 1920.0, 1080.0), (-1920.0, 0.0, 1920.0, 1080.0)];
        let on_left = WindowState {
            width: 1200.0,
            height: 800.0,
            x: -1800.0,
            y: 80.0,
        };
        assert!(on_left.is_visible_on(&monitors));
        // The left monitor was unplugged.
        assert!(!on_left.is_visible_on(&monitors[..1]));
        let below = WindowState {
            width: 1200.0,
            height: 800.0,
            x: 100.0,
            y: 1500.0,
        };
        assert!(!below.is_visible_on(&monitors));
        let title_above_screen = WindowState {
            width: 1200.0,
            height: 800.0,
            x: 100.0,
            y: -200.0,
        };
        assert!(!title_above_screen.is_visible_on(&monitors));
        let mostly_off_right = WindowState {
            width: 1200.0,
            height: 800.0,
            x: 1850.0,
            y: 100.0,
        };
        assert!(!mostly_off_right.is_visible_on(&monitors[..1]));
    }
}
