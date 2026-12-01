//! Bruno import. Bruno keeps a collection as a folder of `.bru` files (read
//! by [`crate::bru`]) and can also export it as one JSON file. Both are read
//! into the shape of that JSON export first, so this module maps one shape
//! onto Velvet's model:
//!
//! - folders, requests (HTTP and GraphQL) and their order (`seq`);
//! - query and path parameters (`:id` becomes Velvet's `{id}`), headers and
//!   bodies;
//! - auth: the collection's auth becomes the collection auth, and a request
//!   that inherits from a folder with its own auth gets a copy of it, since
//!   Velvet only keeps auth on the collection;
//! - collection and folder headers are copied onto each request below them;
//! - collection and folder pre-request variables become collection
//!   variables, and post-response variables (`res.body.token`) become
//!   "set variable from response" captures;
//! - environments, with secret variables marked secret.
//!
//! - docs, on the collection, folders and requests.
//!
//! Scripts, tests and assertions have no Velvet equivalent and are left
//! out, as are gRPC and WebSocket requests.

use crate::format::parse_json_or_yaml;
use crate::models::{
    sync_path_params, ApiKeyLocation, AuthConfig, AuthType, BodyType, CaptureSource,
    ClientAuthMethod, CollectionItem, EnvVariable, Environment, HttpMethod, KeyValue,
    MultipartField, RequestBody, RequestState, ResponseCapture,
};
use serde_json::Value;

/// Whether `v` is a Bruno JSON export: a top-level `items` list (Postman
/// uses `item`) of Bruno-typed items, or Bruno's own config alongside it.
pub fn is_bruno_collection(v: &Value) -> bool {
    let Some(items) = v["items"].as_array() else {
        return false;
    };
    v["brunoConfig"].is_object()
        || items.iter().any(|i| {
            matches!(
                i["type"].as_str(),
                Some("http-request" | "graphql-request" | "folder")
            )
        })
}

/// Parses a Bruno JSON export into a collection and its environments.
pub fn parse_bruno_json(content: &str) -> Result<(CollectionItem, Vec<Environment>), String> {
    let v = parse_json_or_yaml(content)?;
    if !is_bruno_collection(&v) {
        return Err("Not a Bruno collection export (no 'items' list)".to_string());
    }
    Ok(convert(&v))
}

/// Maps a collection in the shape of Bruno's JSON export (see the module
/// docs) to a Velvet collection and its environments.
pub(crate) fn convert(v: &Value) -> (CollectionItem, Vec<Environment>) {
    let name = v["name"]
        .as_str()
        .filter(|n| !n.trim().is_empty())
        .unwrap_or("Imported Collection")
        .to_string();
    let root = &v["root"]["request"];

    let mut variables = Vec::new();
    add_variables(&mut variables, &root["vars"]["req"]);
    let auth = auth_of(&root["auth"], "none").unwrap_or_default();
    let inherited = Inherited {
        headers: crate::models::rows(enabled_pairs(&root["headers"])),
        auth: None,
    };
    let items = build_items(&v["items"], &inherited, &mut variables);

    let environments = v["environments"]
        .as_array()
        .map(|envs| envs.iter().map(environment).collect())
        .unwrap_or_default();

    (
        CollectionItem::Folder {
            name,
            items,
            source_url: None,
            variables,
            auth,
            path: None,
            scripts: Default::default(),
            headers: Vec::new(),
            description: docs_of(&v["root"]),
        },
        environments,
    )
}

/// What a request gets from the folders above it.
#[derive(Clone)]
struct Inherited {
    /// Collection and folder headers, outermost first.
    headers: Vec<KeyValue>,
    /// The nearest folder's own auth. `None` defers to the collection.
    auth: Option<AuthConfig>,
}

fn build_items(
    list: &Value,
    inherited: &Inherited,
    vars: &mut Vec<EnvVariable>,
) -> Vec<CollectionItem> {
    let Some(list) = list.as_array() else {
        return Vec::new();
    };
    let mut sorted: Vec<&Value> = list.iter().collect();
    // Bruno orders siblings by `seq`; items without one keep their place
    // after the numbered ones.
    sorted.sort_by(|a, b| {
        let key = |v: &Value| seq_of(v).unwrap_or(f64::MAX);
        key(a)
            .partial_cmp(&key(b))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut result = Vec::new();
    for item in sorted {
        match item["type"].as_str() {
            Some("folder") => {
                let root = &item["root"]["request"];
                add_variables(vars, &root["vars"]["req"]);
                let mut inner = inherited.clone();
                merge_headers(
                    &mut inner.headers,
                    crate::models::rows(enabled_pairs(&root["headers"])),
                );
                if let Some(auth) = auth_of(&root["auth"], "inherit") {
                    inner.auth = Some(auth);
                }
                let name = item["name"]
                    .as_str()
                    .or_else(|| item["root"]["meta"]["name"].as_str())
                    .unwrap_or("Folder")
                    .to_string();
                result.push(CollectionItem::Folder {
                    name,
                    items: build_items(&item["items"], &inner, vars),
                    source_url: None,
                    variables: vec![],
                    auth: Default::default(),
                    path: None,
                    scripts: Default::default(),
                    headers: Vec::new(),
                    description: docs_of(&item["root"]),
                });
            }
            Some(kind @ ("http-request" | "graphql-request")) => {
                let name = item["name"].as_str().unwrap_or("Request").to_string();
                let request = request(
                    &item["request"],
                    &name,
                    kind == "graphql-request",
                    inherited,
                );
                result.push(CollectionItem::Request(name, request));
            }
            // gRPC and WebSocket requests have no Velvet equivalent.
            _ => {}
        }
    }
    result
}

/// A collection or folder `root`'s docs. Exports keep them beside
/// `request`; some versions put them inside it.
fn docs_of(root: &Value) -> String {
    let docs = text(&root["docs"]);
    let docs = if docs.trim().is_empty() {
        text(&root["request"]["docs"])
    } else {
        docs
    };
    docs.trim().to_string()
}

fn seq_of(v: &Value) -> Option<f64> {
    let seq = &v["seq"];
    seq.as_f64()
        .or_else(|| seq.as_str().and_then(|s| s.trim().parse().ok()))
}

fn request(r: &Value, name: &str, graphql: bool, inherited: &Inherited) -> RequestState {
    let method = match r["method"].as_str().unwrap_or("").to_uppercase().as_str() {
        "POST" => HttpMethod::POST,
        "PUT" => HttpMethod::PUT,
        "DELETE" => HttpMethod::DELETE,
        "PATCH" => HttpMethod::PATCH,
        "HEAD" => HttpMethod::HEAD,
        "OPTIONS" => HttpMethod::OPTIONS,
        "" if graphql => HttpMethod::POST,
        _ => HttpMethod::GET,
    };
    let mut req = RequestState::new(method);
    req.name = name.to_string();
    req.url = path_params_to_braces(r["url"].as_str().unwrap_or("").trim());

    let mut path_values = Vec::new();
    for p in r["params"].as_array().into_iter().flatten() {
        let Some(key) = p["name"].as_str().filter(|k| !k.is_empty()) else {
            continue;
        };
        let value = text(&p["value"]);
        if p["type"].as_str() == Some("path") {
            if is_enabled(p) {
                path_values.push((key.to_string(), value));
            }
        } else {
            req.params.push(KeyValue {
                key: key.to_string(),
                value,
                enabled: is_enabled(p),
                description: text(&p["description"]),
            });
        }
    }
    req.path_params = sync_path_params(&req.url, &path_values);

    req.headers = inherited.headers.clone();
    merge_headers(&mut req.headers, all_rows(&r["headers"]));

    let (body, content_type) = body(&r["body"], graphql);
    req.body = body;
    if let Some(content_type) = content_type {
        let has = req
            .headers
            .iter()
            .any(|h| h.enabled && h.key.eq_ignore_ascii_case("content-type"));
        if !has {
            req.headers
                .push(KeyValue::new("Content-Type", content_type));
        }
    }

    req.auth = match auth_of(&r["auth"], "none") {
        Some(auth) => auth,
        None => inherited.auth.clone().unwrap_or_else(AuthConfig::inherit),
    };

    req.description = text(&r["docs"]).trim().to_string();
    req.captures = r["vars"]["res"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(capture)
        .collect();
    req
}

/// Bruno's `:id` path parameters as Velvet's `{id}`. Only whole path
/// segments that start with `:` are rewritten, so `http://host:8080` and
/// `{{baseUrl}}` stay as they are.
pub(crate) fn path_params_to_braces(url: &str) -> String {
    let (before_query, query) = match url.find(['?', '#']) {
        Some(i) => url.split_at(i),
        None => (url, ""),
    };
    // Leave the scheme and host alone: only segments after the first
    // single `/` that follows them are path segments.
    let path_start = match before_query.find("://") {
        Some(i) => before_query[i + 3..]
            .find('/')
            .map(|j| i + 3 + j)
            .unwrap_or(before_query.len()),
        None => 0,
    };
    let (head, path) = before_query.split_at(path_start);
    let path: Vec<String> = path
        .split('/')
        .map(|segment| match segment.strip_prefix(':') {
            Some(name)
                if !name.is_empty()
                    && name
                        .chars()
                        .all(|c| c.is_alphanumeric() || c == '_' || c == '-') =>
            {
                format!("{{{name}}}")
            }
            _ => segment.to_string(),
        })
        .collect();
    format!("{head}{}{query}", path.join("/"))
}

fn is_enabled(v: &Value) -> bool {
    v["enabled"].as_bool().unwrap_or(true)
}

/// A scalar as text. Bruno writes values as strings, but numbers and
/// booleans can appear in hand-edited exports.
fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// The enabled `{name, value}` pairs of a list.
fn enabled_pairs(list: &Value) -> Vec<(String, String)> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter(|p| is_enabled(p))
        .filter_map(|p| {
            let name = p["name"].as_str().filter(|n| !n.is_empty())?;
            Some((name.to_string(), text(&p["value"])))
        })
        .collect()
}

/// Every named row of a Bruno list, turned-off ones included.
fn all_rows(list: &Value) -> Vec<KeyValue> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let name = p["name"].as_str().filter(|n| !n.is_empty())?;
            Some(KeyValue {
                key: name.to_string(),
                value: text(&p["value"]),
                enabled: is_enabled(p),
                description: text(&p["description"]),
            })
        })
        .collect()
}

/// Adds `extra` to `headers`; an enabled one replaces any enabled header of
/// the same name (any case), so a request's own header wins over its
/// folder's.
fn merge_headers(headers: &mut Vec<KeyValue>, extra: Vec<KeyValue>) {
    for row in extra {
        if row.enabled {
            headers.retain(|h| !(h.enabled && h.key.eq_ignore_ascii_case(&row.key)));
        }
        headers.push(row);
    }
}

/// Adds enabled pre-request variables that aren't defined yet. Velvet keeps
/// variables on the collection only, so the first definition wins.
fn add_variables(vars: &mut Vec<EnvVariable>, list: &Value) {
    for (name, value) in enabled_pairs(list) {
        if !vars.iter().any(|v| v.key == name) {
            vars.push(EnvVariable::new(name, value));
        }
    }
}

/// The request body and the `Content-Type` Bruno would send with it.
fn body(b: &Value, graphql: bool) -> (RequestBody, Option<&'static str>) {
    let mut body = RequestBody::default();
    let raw = |body: &mut RequestBody, content: &Value| {
        body.body_type = BodyType::Raw;
        body.raw_content = text(content);
    };
    let mode = b["mode"]
        .as_str()
        .unwrap_or(if graphql { "graphql" } else { "none" });
    let content_type = match mode {
        "json" => {
            raw(&mut body, &b["json"]);
            Some("application/json")
        }
        "text" => {
            raw(&mut body, &b["text"]);
            Some("text/plain")
        }
        "xml" => {
            raw(&mut body, &b["xml"]);
            Some("application/xml")
        }
        "sparql" => {
            raw(&mut body, &b["sparql"]);
            Some("application/sparql-query")
        }
        "graphql" => {
            let query = text(&b["graphql"]["query"]);
            let vars_text = text(&b["graphql"]["variables"]);
            let variables = if vars_text.trim().is_empty() {
                Value::Object(Default::default())
            } else {
                // Variables may hold `{{placeholders}}` that aren't valid
                // JSON yet; keep them as written in that case.
                serde_json::from_str(&vars_text).unwrap_or(Value::Null)
            };
            body.body_type = BodyType::Raw;
            body.raw_content = if variables.is_null() {
                format!(
                    "{{\n  \"query\": {},\n  \"variables\": {}\n}}",
                    Value::String(query),
                    vars_text.trim()
                )
            } else {
                serde_json::to_string_pretty(
                    &serde_json::json!({ "query": query, "variables": variables }),
                )
                .unwrap_or_default()
            };
            Some("application/json")
        }
        "formUrlEncoded" => {
            body.body_type = BodyType::UrlEncoded;
            body.url_encoded_fields = all_rows(&b["formUrlEncoded"]);
            None
        }
        "multipartForm" => {
            body.body_type = BodyType::Multipart;
            for f in b["multipartForm"].as_array().into_iter().flatten() {
                let Some(key) = f["name"].as_str().filter(|k| !k.is_empty()) else {
                    continue;
                };
                let is_file = f["type"].as_str() == Some("file");
                // A file field holds a list of paths; Velvet sends one.
                let value = match &f["value"] {
                    Value::Array(paths) => paths.first().map(text).unwrap_or_default(),
                    other => text(other),
                };
                body.multipart_fields.push(MultipartField {
                    key: key.to_string(),
                    value,
                    is_file,
                    enabled: is_enabled(f),
                    description: text(&f["description"]),
                });
            }
            None
        }
        "file" => {
            let files = b["file"].as_array().cloned().unwrap_or_default();
            let chosen = files
                .iter()
                .find(|f| f["selected"].as_bool() == Some(true))
                .or_else(|| files.first());
            if let Some(file) = chosen {
                body.body_type = BodyType::Binary;
                body.binary_file_path = text(&file["filePath"]);
            }
            None
        }
        _ => None,
    };
    (body, content_type)
}

/// Bruno auth as Velvet's. `None` when the auth inherits (or is missing and
/// `missing` is "inherit"); kinds Velvet can't send import as no auth.
fn auth_of(a: &Value, missing: &str) -> Option<AuthConfig> {
    let mode = a["mode"].as_str().unwrap_or(missing);
    let field = |kind: &str, name: &str| text(&a[kind][name]);
    let mut auth = AuthConfig::default();
    match mode {
        "inherit" => return None,
        "bearer" => {
            auth.auth_type = AuthType::Bearer;
            auth.bearer_token = field("bearer", "token");
        }
        "basic" => {
            auth.auth_type = AuthType::Basic;
            auth.basic_username = field("basic", "username");
            auth.basic_password = field("basic", "password");
        }
        "apikey" => {
            auth.auth_type = AuthType::ApiKey;
            auth.api_key_name = field("apikey", "key");
            auth.api_key_value = field("apikey", "value");
            if field("apikey", "placement") == "queryparams" {
                auth.api_key_in = ApiKeyLocation::Query;
            }
        }
        "oauth2" => {
            let grant = field("oauth2", "grantType");
            auth.auth_type = match grant.as_str() {
                "client_credentials" => AuthType::ClientCredentials,
                "authorization_code" => AuthType::AuthorizationCode,
                // Password and implicit grants aren't supported.
                _ => return Some(AuthConfig::default()),
            };
            auth.cc_token_url = field("oauth2", "accessTokenUrl");
            auth.ac_auth_url = if auth.auth_type == AuthType::AuthorizationCode {
                field("oauth2", "authorizationUrl")
            } else {
                String::new()
            };
            auth.cc_client_id = field("oauth2", "clientId");
            auth.cc_client_secret = field("oauth2", "clientSecret");
            auth.cc_scope = field("oauth2", "scope");
            if field("oauth2", "credentialsPlacement") == "body" {
                auth.cc_client_auth = ClientAuthMethod::Body;
            }
        }
        _ => {}
    }
    Some(auth)
}

/// A post-response variable as a capture: `res.body.data.token` (or
/// `res("data.token")`) reads the body, `res.headers['x-id']` a header.
/// Other expressions (`res.status`, JavaScript) are left out.
fn capture(var: &Value) -> Option<ResponseCapture> {
    let variable = var["name"].as_str().filter(|n| !n.is_empty())?;
    let expr = text(&var["value"]);
    let expr = expr.trim();
    let (source, path) = if let Some(rest) = expr.strip_prefix("res.body") {
        if !(rest.is_empty() || rest.starts_with('.') || rest.starts_with('[')) {
            return None;
        }
        (CaptureSource::Body, format!("${rest}"))
    } else if let Some(rest) = expr.strip_prefix("res.headers") {
        let name = if let Some(name) = rest.strip_prefix('.') {
            name
        } else {
            let inner = rest.strip_prefix('[')?.strip_suffix(']')?.trim();
            ['"', '\'']
                .iter()
                .find_map(|q| inner.strip_prefix(*q)?.strip_suffix(*q))?
        };
        if name.is_empty() {
            return None;
        }
        (CaptureSource::Header, name.to_string())
    } else {
        let inner = expr.strip_prefix("res(")?.strip_suffix(')')?.trim();
        let query = ['"', '\'', '`']
            .iter()
            .find_map(|q| inner.strip_prefix(*q)?.strip_suffix(*q))?;
        let path = if query.starts_with('[') {
            format!("${query}")
        } else {
            format!("$.{query}")
        };
        (CaptureSource::Body, path)
    };
    Some(ResponseCapture {
        variable: variable.to_string(),
        source,
        path,
        enabled: is_enabled(var),
    })
}

fn environment(env: &Value) -> Environment {
    let mut result = Environment::new(env["name"].as_str().unwrap_or("Environment"));
    for var in env["variables"].as_array().into_iter().flatten() {
        let Some(key) = var["name"].as_str().filter(|k| !k.is_empty()) else {
            continue;
        };
        result.variables.push(EnvVariable {
            key: key.to_string(),
            initial_value: text(&var["value"]),
            enabled: is_enabled(var),
            secret: var["secret"].as_bool().unwrap_or(false),
            ..EnvVariable::default()
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn export() -> &'static str {
        r#"{
          "name": "Shop API",
          "version": "1",
          "items": [
            {
              "type": "folder",
              "name": "Admin",
              "seq": 2,
              "root": {
                "request": {
                  "headers": [{ "name": "X-Admin", "value": "yes", "enabled": true }],
                  "auth": { "mode": "basic", "basic": { "username": "root", "password": "{{adminPass}}" } },
                  "vars": { "req": [{ "name": "adminPath", "value": "/admin", "enabled": true }] }
                },
                "docs": "Admin only."
              },
              "items": [
                {
                  "type": "http-request",
                  "name": "Delete user",
                  "seq": 1,
                  "request": {
                    "method": "DELETE",
                    "url": "{{baseUrl}}/users/:id",
                    "params": [{ "name": "id", "value": "42", "type": "path", "enabled": true }],
                    "headers": [{ "name": "x-admin", "value": "override", "enabled": true }],
                    "auth": { "mode": "inherit" },
                    "body": { "mode": "none" }
                  }
                }
              ]
            },
            {
              "type": "http-request",
              "name": "Login",
              "seq": 1,
              "request": {
                "method": "POST",
                "url": "{{baseUrl}}/login?remember=1",
                "params": [
                  { "name": "remember", "value": "1", "type": "query", "enabled": true },
                  { "name": "debug", "value": "1", "type": "query", "enabled": false }
                ],
                "headers": [{ "name": "X-Off", "value": "1", "enabled": false }],
                "auth": { "mode": "none" },
                "body": { "mode": "json", "json": "{\n  \"user\": \"{{user}}\"\n}" },
                "docs": "Logs in as **{{user}}**.\n",
                "vars": {
                  "res": [
                    { "name": "token", "value": "res.body.data.token", "enabled": true },
                    { "name": "reqId", "value": "res.headers['x-request-id']", "enabled": true },
                    { "name": "status", "value": "res.status", "enabled": true }
                  ]
                }
              }
            },
            { "type": "grpc-request", "name": "Stream", "seq": 3, "request": {} }
          ],
          "environments": [
            {
              "name": "Local",
              "variables": [
                { "name": "baseUrl", "value": "http://localhost:3000", "enabled": true, "secret": false },
                { "name": "adminPass", "value": "", "enabled": true, "secret": true }
              ]
            }
          ],
          "root": {
            "request": {
              "headers": [{ "name": "Accept", "value": "application/json", "enabled": true }],
              "auth": { "mode": "bearer", "bearer": { "token": "{{token}}" } },
              "vars": { "req": [{ "name": "user", "value": "ada", "enabled": true }] }
            }
          },
          "brunoConfig": { "version": "1", "name": "Shop API", "type": "collection" }
        }"#
    }

    fn parsed() -> (CollectionItem, Vec<Environment>) {
        parse_bruno_json(export()).unwrap()
    }

    fn folder(item: &CollectionItem) -> (&str, &[CollectionItem], &[EnvVariable], &AuthConfig) {
        match item {
            CollectionItem::Folder {
                name,
                items,
                variables,
                auth,
                ..
            } => (name, items, variables, auth),
            _ => panic!("expected a folder"),
        }
    }

    fn request_of(item: &CollectionItem) -> &RequestState {
        match item {
            CollectionItem::Request(_, r) => r,
            _ => panic!("expected a request"),
        }
    }

    #[test]
    fn detects_bruno_exports_only() {
        let v: Value = serde_json::from_str(export()).unwrap();
        assert!(is_bruno_collection(&v));
        let postman = serde_json::json!({ "info": {}, "item": [] });
        assert!(!is_bruno_collection(&postman));
        let openapi = serde_json::json!({ "openapi": "3.0.0", "paths": {} });
        assert!(!is_bruno_collection(&openapi));
    }

    #[test]
    fn keeps_order_folders_and_skips_grpc() {
        let (collection, _) = parsed();
        let (name, items, _, _) = folder(&collection);
        assert_eq!(name, "Shop API");
        assert_eq!(items.len(), 2, "gRPC request is left out");
        assert_eq!(request_of(&items[0]).name, "Login");
        let (admin, admin_items, _, _) = folder(&items[1]);
        assert_eq!(admin, "Admin");
        assert_eq!(request_of(&admin_items[0]).name, "Delete user");
    }

    #[test]
    fn maps_collection_auth_and_variables() {
        let (collection, _) = parsed();
        let (_, _, vars, auth) = folder(&collection);
        assert_eq!(auth.auth_type, AuthType::Bearer);
        assert_eq!(auth.bearer_token, "{{token}}");
        let keys: Vec<_> = vars
            .iter()
            .map(|v| (v.key.as_str(), v.initial_value.as_str()))
            .collect();
        assert_eq!(keys, vec![("user", "ada"), ("adminPath", "/admin")]);
    }

    #[test]
    fn maps_a_request() {
        let (collection, _) = parsed();
        let login = request_of(&folder(&collection).1[0]);
        assert_eq!(login.method, HttpMethod::POST);
        assert_eq!(login.url, "{{baseUrl}}/login?remember=1");
        assert_eq!(login.description, "Logs in as **{{user}}**.");
        let CollectionItem::Folder { description, .. } = &folder(&collection).1[1] else {
            panic!("expected the Admin folder");
        };
        assert_eq!(description, "Admin only.");
        // A param that is turned off in Bruno comes in turned off.
        assert_eq!(login.params[0], ("remember", "1"));
        assert_eq!(login.params[1].key, "debug");
        assert!(!login.params[1].enabled);
        assert_eq!(
            crate::models::enabled_pairs(&login.headers),
            vec![
                ("Accept".to_string(), "application/json".to_string()),
                ("Content-Type".to_string(), "application/json".to_string()),
            ]
        );
        assert!(login.headers.iter().any(|h| h.key == "X-Off" && !h.enabled));
        assert_eq!(login.body.body_type, BodyType::Raw);
        assert!(login.body.raw_content.contains("{{user}}"));
        assert_eq!(login.auth.auth_type, AuthType::None);
        assert_eq!(login.captures.len(), 2, "res.status is left out");
        assert_eq!(login.captures[0].variable, "token");
        assert_eq!(login.captures[0].source, CaptureSource::Body);
        assert_eq!(login.captures[0].path, "$.data.token");
        assert_eq!(login.captures[1].source, CaptureSource::Header);
        assert_eq!(login.captures[1].path, "x-request-id");
    }

    #[test]
    fn folder_auth_headers_and_path_params_reach_requests() {
        let (collection, _) = parsed();
        let admin = folder(&folder(&collection).1[1]).1;
        let delete = request_of(&admin[0]);
        assert_eq!(delete.method, HttpMethod::DELETE);
        assert_eq!(delete.url, "{{baseUrl}}/users/{id}");
        assert_eq!(
            delete.path_params,
            vec![("id".to_string(), "42".to_string())]
        );
        assert_eq!(delete.auth.auth_type, AuthType::Basic);
        assert_eq!(delete.auth.basic_username, "root");
        assert_eq!(
            delete.headers,
            vec![("Accept", "application/json"), ("x-admin", "override"),]
        );
    }

    #[test]
    fn maps_environments() {
        let (_, envs) = parsed();
        assert_eq!(envs.len(), 1);
        assert_eq!(envs[0].name, "Local");
        assert!(!envs[0].is_active);
        assert_eq!(envs[0].value_of("baseUrl"), Some("http://localhost:3000"));
        assert!(envs[0].variables[1].secret);
    }

    #[test]
    fn request_inheriting_up_to_the_collection_inherits() {
        let v = serde_json::json!({
            "name": "c",
            "items": [{ "type": "http-request", "name": "r", "request": {
                "method": "GET", "url": "http://x", "auth": { "mode": "inherit" } } }]
        });
        let (collection, _) = convert(&v);
        let r = request_of(&folder(&collection).1[0]);
        assert_eq!(r.auth.auth_type, AuthType::Inherit);
    }

    #[test]
    fn rewrites_only_path_segment_params() {
        assert_eq!(
            path_params_to_braces("http://localhost:8080/a/:id/b/:name?q=:x"),
            "http://localhost:8080/a/{id}/b/{name}?q=:x"
        );
        assert_eq!(path_params_to_braces("{{base}}/:id"), "{{base}}/{id}");
        assert_eq!(path_params_to_braces("/plain/path"), "/plain/path");
    }

    #[test]
    fn graphql_becomes_a_json_post() {
        let v = serde_json::json!({
            "name": "g",
            "items": [{ "type": "graphql-request", "name": "q", "request": {
                "method": "POST", "url": "http://x/graphql",
                "body": { "mode": "graphql", "graphql": {
                    "query": "{ me { id } }", "variables": "{\"a\": 1}" } } } }]
        });
        let (collection, _) = convert(&v);
        let r = request_of(&folder(&collection).1[0]);
        assert_eq!(r.method, HttpMethod::POST);
        let body: Value = serde_json::from_str(&r.body.raw_content).unwrap();
        assert_eq!(body["query"], "{ me { id } }");
        assert_eq!(body["variables"]["a"], 1);
        assert!(r
            .headers
            .iter()
            .any(|r| *r == ("Content-Type", "application/json")));
    }

    #[test]
    fn maps_forms_files_and_oauth() {
        let v = serde_json::json!({
            "name": "f",
            "items": [
              { "type": "http-request", "name": "upload", "request": {
                "method": "POST", "url": "http://x",
                "auth": { "mode": "oauth2", "oauth2": {
                    "grantType": "client_credentials", "accessTokenUrl": "http://x/token",
                    "clientId": "id", "clientSecret": "s", "scope": "read",
                    "credentialsPlacement": "body" } },
                "body": { "mode": "multipartForm", "multipartForm": [
                    { "name": "note", "value": "hi", "type": "text", "enabled": true },
                    { "name": "doc", "value": ["/tmp/a.pdf"], "type": "file", "enabled": true },
                    { "name": "off", "value": "x", "type": "text", "enabled": false }
                ] } } },
              { "type": "http-request", "name": "form", "request": {
                "method": "POST", "url": "http://x",
                "auth": { "mode": "apikey", "apikey": { "key": "k", "value": "v", "placement": "queryparams" } },
                "body": { "mode": "formUrlEncoded", "formUrlEncoded": [
                    { "name": "a", "value": "1", "enabled": true } ] } } },
              { "type": "http-request", "name": "bin", "request": {
                "method": "PUT", "url": "http://x",
                "body": { "mode": "file", "file": [
                    { "filePath": "a.bin", "selected": false },
                    { "filePath": "b.bin", "selected": true } ] } } }
            ]
        });
        let (collection, _) = convert(&v);
        let items = folder(&collection).1;

        let upload = request_of(&items[0]);
        assert_eq!(upload.auth.auth_type, AuthType::ClientCredentials);
        assert_eq!(upload.auth.cc_token_url, "http://x/token");
        assert_eq!(upload.auth.cc_client_auth, ClientAuthMethod::Body);
        assert_eq!(upload.body.body_type, BodyType::Multipart);
        assert_eq!(upload.body.multipart_fields.len(), 3);
        assert!(!upload.body.multipart_fields[2].enabled);
        assert!(upload.body.multipart_fields[1].is_file);
        assert_eq!(upload.body.multipart_fields[1].value, "/tmp/a.pdf");

        let form = request_of(&items[1]);
        assert_eq!(form.auth.auth_type, AuthType::ApiKey);
        assert_eq!(form.auth.api_key_in, ApiKeyLocation::Query);
        assert_eq!(form.body.url_encoded_fields, vec![("a", "1")]);

        let bin = request_of(&items[2]);
        assert_eq!(bin.body.body_type, BodyType::Binary);
        assert_eq!(bin.body.binary_file_path, "b.bin");
        assert_eq!(bin.auth.auth_type, AuthType::None, "missing auth is none");
    }

    #[test]
    fn res_query_captures() {
        let var = serde_json::json!({ "name": "id", "value": "res('items[0].id')" });
        let c = capture(&var).unwrap();
        assert_eq!(c.path, "$.items[0].id");
        let var = serde_json::json!({ "name": "e", "value": "res.headers.etag" });
        assert_eq!(capture(&var).unwrap().path, "etag");
        let var = serde_json::json!({ "name": "x", "value": "res.bodyText" });
        assert!(capture(&var).is_none());
    }
}
