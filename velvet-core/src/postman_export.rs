//! Export a collection (or one folder of it) as a Postman Collection v2.1
//! file, which Postman, Insomnia, Bruno, Hoppscotch and Velvet can import.
//!
//! What maps:
//! - folders, requests and their order, docs (as descriptions);
//! - query params, headers and form fields, turned-off rows included;
//! - `{id}` path parameters as Postman's `:id`, with their values;
//! - raw, URL-encoded, multipart and file bodies;
//! - follow-redirects and TLS-check settings (`protocolProfileBehavior`);
//! - auth on the collection, folders and requests (no auth on a request
//!   means it inherits, as in Velvet). Tokens, passwords, API key values
//!   and client secrets are left empty unless they are a `{{variable}}`,
//!   since Velvet keeps them in the keychain, not in shared files;
//! - collection and folder variables (initial values; secret ones are
//!   marked secret and left empty, so a shared file doesn't carry them).
//!
//! Postman folders have no default headers, so a folder's headers are
//! copied onto the requests below it (a request's own header of the same
//! name wins). Scripts are Rhai, not JavaScript, so they're left out.

use crate::models::{
    ApiKeyLocation, AuthConfig, AuthType, BodyType, ClientAuthMethod, CollectionItem, EnvVariable,
    KeyValue, RequestState,
};
use crate::resolver::scan_path_param_tokens;
use serde_json::{json, Map, Value};

const SCHEMA: &str = "https://schema.getpostman.com/json/collection/v2.1.0/collection.json";

/// The collection or folder at `path` (index path) as Postman JSON. A
/// folder takes along what it gets from the folders above it: their
/// headers, variables and the auth it inherits. `None` if `path` isn't a
/// folder.
pub fn export_postman(collections: &[CollectionItem], path: &[usize]) -> Option<String> {
    let Some(CollectionItem::Folder {
        name,
        items,
        description,
        ..
    }) = crate::collections::item_at(collections, path)
    else {
        return None;
    };
    let headers = crate::variables::inherited_headers_in(collections, Some(path));
    let auth = crate::variables::inherited_auth_in(collections, Some(path));
    let variables = crate::variables::folder_variables_in(collections, Some(path));

    let mut info = json!({ "name": name, "schema": SCHEMA });
    if !description.trim().is_empty() {
        info["description"] = json!(description);
    }
    let mut doc = Map::new();
    doc.insert("info".into(), info);
    doc.insert("item".into(), Value::Array(export_items(items, &headers)));
    if let Some(auth) = export_auth(&auth) {
        doc.insert("auth".into(), auth);
    }
    if !variables.is_empty() {
        doc.insert("variable".into(), export_variables(&variables));
    }
    serde_json::to_string_pretty(&Value::Object(doc)).ok()
}

fn export_items(items: &[CollectionItem], headers: &[KeyValue]) -> Vec<Value> {
    items
        .iter()
        .map(|item| match item {
            CollectionItem::Folder {
                name,
                items,
                variables,
                auth,
                headers: own,
                description,
                ..
            } => {
                let headers = crate::variables::with_inherited_headers(
                    headers.to_vec(),
                    own.iter().filter(|h| h.enabled).cloned().collect(),
                );
                let mut folder = Map::new();
                folder.insert("name".into(), json!(name));
                if !description.trim().is_empty() {
                    folder.insert("description".into(), json!(description));
                }
                folder.insert("item".into(), Value::Array(export_items(items, &headers)));
                // A folder's "no auth" passes its parent's on, like Inherit.
                if auth.auth_type != AuthType::None {
                    if let Some(auth) = export_auth(auth) {
                        folder.insert("auth".into(), auth);
                    }
                }
                if !variables.is_empty() {
                    folder.insert("variable".into(), export_variables(variables));
                }
                Value::Object(folder)
            }
            CollectionItem::Request(name, request) => {
                let mut item = json!({
                    "name": name,
                    "request": export_request(request, headers),
                });
                let settings = &request.settings;
                if !settings.follow_redirects || !settings.verify_tls {
                    item["protocolProfileBehavior"] = json!({
                        "followRedirects": settings.follow_redirects,
                        "strictSSL": settings.verify_tls,
                    });
                }
                item
            }
        })
        .collect()
}

fn export_request(req: &RequestState, inherited: &[KeyValue]) -> Value {
    let mut out = Map::new();
    out.insert("method".into(), json!(req.method.as_str()));
    let headers = crate::variables::with_inherited_headers(inherited.to_vec(), req.headers.clone());
    out.insert(
        "header".into(),
        Value::Array(headers.iter().map(row).collect()),
    );
    if let Some(body) = export_body(req) {
        out.insert("body".into(), body);
    }
    out.insert("url".into(), export_url(req));
    // No auth means "inherit from parent" in Postman.
    if let Some(auth) = export_auth(&req.auth) {
        out.insert("auth".into(), auth);
    }
    if !req.description.trim().is_empty() {
        out.insert("description".into(), json!(req.description));
    }
    Value::Object(out)
}

/// The URL with Velvet's `{id}` path parameters as Postman's `:id`, its
/// query rows, and the path parameters' values.
///
/// Postman only reads a whole path segment as a parameter, so a `{name}`
/// anywhere else (in the host, inside a segment, in the query) is written
/// as its value instead, or left as is when it has none.
fn export_url(req: &RequestState) -> Value {
    let url = req.url.as_str();
    let value_of = |name: &str| {
        req.path_params
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
            .unwrap_or("")
    };
    let query_at = url.find(['?', '#']).unwrap_or(url.len());
    let mut names: Vec<String> = Vec::new();
    let mut raw = String::with_capacity(url.len());
    let mut last = 0;
    for (start, end, name) in scan_path_param_tokens(url) {
        raw.push_str(&url[last..start]);
        last = end;
        let before = &url[..start];
        let whole_segment = start < query_at
            && before.ends_with('/')
            && !before.ends_with("//")
            && url[end..]
                .chars()
                .next()
                .is_none_or(|c| matches!(c, '/' | '?' | '#'))
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        if whole_segment {
            raw.push(':');
            raw.push_str(&name);
            if !names.contains(&name) {
                names.push(name);
            }
        } else {
            match value_of(&name) {
                "" => raw.push_str(&url[start..end]),
                value => raw.push_str(value),
            }
        }
    }
    raw.push_str(&url[last..]);
    let mut url = json!({ "raw": raw });
    if !req.params.is_empty() {
        url["query"] = Value::Array(req.params.iter().map(row).collect());
    }
    if !names.is_empty() {
        url["variable"] = Value::Array(
            names
                .iter()
                .map(|name| json!({ "key": name, "value": value_of(name) }))
                .collect(),
        );
    }
    url
}

/// A query, header or form row.
fn row(kv: &KeyValue) -> Value {
    let mut row = json!({ "key": kv.key, "value": kv.value });
    if !kv.enabled {
        row["disabled"] = json!(true);
    }
    if !kv.description.is_empty() {
        row["description"] = json!(kv.description);
    }
    row
}

fn export_body(req: &RequestState) -> Option<Value> {
    let body = &req.body;
    Some(match body.body_type {
        BodyType::None => return None,
        BodyType::Raw => {
            let mut raw = json!({ "mode": "raw", "raw": body.raw_content });
            if let Some(language) = raw_language(req) {
                raw["options"] = json!({ "raw": { "language": language } });
            }
            raw
        }
        BodyType::UrlEncoded => json!({
            "mode": "urlencoded",
            "urlencoded": body.url_encoded_fields.iter().map(row).collect::<Vec<_>>(),
        }),
        BodyType::Multipart => json!({
            "mode": "formdata",
            "formdata": body
                .multipart_fields
                .iter()
                .map(|f| {
                    let mut field = if f.is_file {
                        json!({ "key": f.key, "type": "file", "src": f.value })
                    } else {
                        json!({ "key": f.key, "value": f.value, "type": "text" })
                    };
                    if !f.enabled {
                        field["disabled"] = json!(true);
                    }
                    if !f.description.is_empty() {
                        field["description"] = json!(f.description);
                    }
                    field
                })
                .collect::<Vec<_>>(),
        }),
        BodyType::Binary => json!({ "mode": "file", "file": { "src": body.binary_file_path } }),
        BodyType::GraphQL => json!({
            "mode": "graphql",
            "graphql": { "query": body.graphql_query, "variables": body.graphql_variables },
        }),
    })
}

/// Postman's editor language for a raw body, from its Content-Type.
fn raw_language(req: &RequestState) -> Option<&'static str> {
    let content_type = req
        .headers
        .iter()
        .find(|h| h.enabled && h.key.eq_ignore_ascii_case("content-type"))?
        .value
        .to_ascii_lowercase();
    [
        ("json", "json"),
        ("xml", "xml"),
        ("html", "html"),
        ("javascript", "javascript"),
        ("text", "text"),
    ]
    .into_iter()
    .find(|(needle, _)| content_type.contains(needle))
    .map(|(_, language)| language)
}

/// Postman auth. `None` for Inherit, which is Postman's default.
fn export_auth(auth: &AuthConfig) -> Option<Value> {
    // Secrets Velvet keeps in the keychain are left out of a file meant for
    // sharing, unless they are only a {{variable}} reference.
    let secret = |v: &'_ str| -> String {
        if v.contains("{{") {
            v.to_string()
        } else {
            String::new()
        }
    };
    let bearer_token = secret(&auth.bearer_token);
    let basic_password = secret(&auth.basic_password);
    let api_key_value = secret(&auth.api_key_value);
    let client_secret = secret(&auth.cc_client_secret);
    let fields = |pairs: &[(&str, &str)]| -> Value {
        Value::Array(
            pairs
                .iter()
                .map(|(k, v)| json!({ "key": k, "value": shareable(v), "type": "string" }))
                .collect(),
        )
    };
    let client_auth = match auth.cc_client_auth {
        ClientAuthMethod::Body => "body",
        _ => "header",
    };
    Some(match auth.auth_type {
        AuthType::Inherit => return None,
        AuthType::None => json!({ "type": "noauth" }),
        AuthType::Bearer => json!({
            "type": "bearer",
            "bearer": fields(&[("token", &bearer_token)]),
        }),
        AuthType::Basic => json!({
            "type": "basic",
            "basic": fields(&[
                ("username", &auth.basic_username),
                ("password", &basic_password),
            ]),
        }),
        AuthType::ApiKey => json!({
            "type": "apikey",
            "apikey": fields(&[
                ("key", &auth.api_key_name),
                ("value", &api_key_value),
                ("in", match auth.api_key_in {
                    ApiKeyLocation::Query => "query",
                    _ => "header",
                }),
            ]),
        }),
        AuthType::ClientCredentials => json!({
            "type": "oauth2",
            "oauth2": fields(&[
                ("grant_type", "client_credentials"),
                ("accessTokenUrl", &auth.cc_token_url),
                ("clientId", &auth.cc_client_id),
                ("clientSecret", &client_secret),
                ("scope", &auth.cc_scope),
                ("audience", &auth.cc_audience),
                ("client_authentication", client_auth),
            ]),
        }),
        AuthType::AuthorizationCode => json!({
            "type": "oauth2",
            "oauth2": fields(&[
                ("grant_type", "authorization_code_with_pkce"),
                ("authUrl", &auth.ac_auth_url),
                ("accessTokenUrl", &auth.cc_token_url),
                ("clientId", &auth.cc_client_id),
                ("clientSecret", &client_secret),
                ("scope", &auth.cc_scope),
                ("client_authentication", client_auth),
            ]),
        }),
    })
}

/// A value as written to the file: a reference to a keychain secret this
/// computer couldn't read means nothing elsewhere, so it's left empty.
fn shareable(value: &str) -> &str {
    if crate::secrets::is_unresolved(value) {
        ""
    } else {
        value
    }
}

/// Variables with their initial values: current values stay on this
/// machine, as in Postman. Secret ones go out empty, marked secret, so a
/// shared file doesn't carry them.
fn export_variables(variables: &[EnvVariable]) -> Value {
    Value::Array(
        variables
            .iter()
            .map(|v| {
                let mut var = json!({
                    "key": v.key,
                    "value": if v.secret { "" } else { shareable(&v.initial_value) },
                    "type": if v.secret { "secret" } else { "string" },
                });
                if !v.enabled {
                    var["disabled"] = json!(true);
                }
                if !v.description.is_empty() {
                    var["description"] = json!(v.description);
                }
                var
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{HttpMethod, MultipartField};

    fn sample() -> Vec<CollectionItem> {
        let mut get = RequestState::new(HttpMethod::GET);
        get.name = "Get user".into();
        get.url = "{{base}}/users/{id}?verbose=1".into();
        get.path_params = vec![("id".into(), "7".into())];
        get.params = vec![
            KeyValue::new("verbose", "1"),
            KeyValue {
                key: "debug".into(),
                value: "1".into(),
                enabled: false,
                description: "Server logs".into(),
            },
        ];
        get.headers = vec![KeyValue::new("X-Team", "mine")];
        get.description = "Returns **one** user.".into();
        get.settings.verify_tls = false;

        let mut post = RequestState::new(HttpMethod::POST);
        post.name = "Upload".into();
        post.url = "{{base}}/files".into();
        post.auth = AuthConfig {
            auth_type: AuthType::Basic,
            basic_username: "ada".into(),
            basic_password: "{{pass}}".into(),
            ..Default::default()
        };
        post.body.body_type = BodyType::Multipart;
        post.body.multipart_fields = vec![
            MultipartField {
                key: "file".into(),
                value: "/tmp/a.png".into(),
                is_file: true,
                enabled: true,
                description: String::new(),
            },
            MultipartField {
                key: "note".into(),
                value: "hi".into(),
                is_file: false,
                enabled: true,
                description: String::new(),
            },
        ];

        let mut secret = EnvVariable::new("key", "s3cret");
        secret.secret = true;
        let mut team_var = EnvVariable::new("team", "core");
        team_var.description = "Owner".into();
        vec![CollectionItem::Folder {
            name: "Shop".into(),
            items: vec![
                CollectionItem::Folder {
                    name: "Users".into(),
                    items: vec![CollectionItem::Request("Get user".into(), get)],
                    source_url: None,
                    variables: vec![team_var],
                    auth: AuthConfig {
                        auth_type: AuthType::Bearer,
                        bearer_token: "{{token}}".into(),
                        ..Default::default()
                    },
                    path: None,
                    scripts: Default::default(),
                    headers: vec![
                        KeyValue::new("X-Team", "users"),
                        KeyValue::new("X-Area", "users"),
                    ],
                    description: "People.".into(),
                },
                CollectionItem::Request("Upload".into(), post),
            ],
            source_url: None,
            variables: vec![EnvVariable::new("base", "https://shop.dev"), secret],
            auth: AuthConfig {
                auth_type: AuthType::ApiKey,
                api_key_name: "X-Key".into(),
                api_key_value: "{{key}}".into(),
                api_key_in: ApiKeyLocation::Query,
                ..Default::default()
            },
            path: None,
            scripts: Default::default(),
            headers: vec![KeyValue::new("Accept", "application/json")],
            description: "The shop.".into(),
        }]
    }

    #[test]
    fn auth_secrets_are_left_out_unless_they_are_variables() {
        let bearer = AuthConfig {
            auth_type: AuthType::Bearer,
            bearer_token: "s3cr3t".into(),
            ..AuthConfig::default()
        };
        let out = export_auth(&bearer).unwrap();
        assert_eq!(out["bearer"][0]["value"], "");
        let basic = AuthConfig {
            auth_type: AuthType::Basic,
            basic_username: "ana".into(),
            basic_password: "{{password}}".into(),
            ..AuthConfig::default()
        };
        let out = export_auth(&basic).unwrap();
        assert_eq!(out["basic"][0]["value"], "ana");
        assert_eq!(out["basic"][1]["value"], "{{password}}");
    }

    #[test]
    fn writes_postman_v2_1() {
        let json = export_postman(&sample(), &[0]).unwrap();
        let v: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["info"]["schema"], SCHEMA);
        assert_eq!(v["info"]["description"], "The shop.");
        assert_eq!(v["auth"]["type"], "apikey");
        let users = &v["item"][0];
        assert_eq!(users["auth"]["type"], "bearer");
        assert_eq!(users["variable"][0]["key"], "team");
        let get = &users["item"][0]["request"];
        assert_eq!(get["url"]["raw"], "{{base}}/users/:id?verbose=1");
        assert_eq!(get["url"]["variable"][0]["value"], "7");
        assert_eq!(get["url"]["query"][1]["disabled"], true);
        assert!(get.get("auth").is_none(), "inherits");
        // Collection and folder headers go onto the request; its own wins.
        let headers: Vec<(String, String)> = get["header"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| {
                (
                    h["key"].as_str().unwrap().into(),
                    h["value"].as_str().unwrap().into(),
                )
            })
            .collect();
        assert_eq!(
            headers,
            vec![
                ("Accept".to_string(), "application/json".to_string()),
                ("X-Area".to_string(), "users".to_string()),
                ("X-Team".to_string(), "mine".to_string()),
            ]
        );
        let upload = &v["item"][1]["request"];
        assert_eq!(upload["body"]["formdata"][0]["type"], "file");
        assert_eq!(upload["body"]["formdata"][0]["src"], "/tmp/a.png");
    }

    #[test]
    fn graphql_round_trips_through_postman() {
        let mut req = RequestState::new(HttpMethod::POST);
        req.name = "Me".into();
        req.url = "https://x.dev/graphql".into();
        req.body.body_type = BodyType::GraphQL;
        req.body.graphql_query = "{ me { id } }".into();
        req.body.graphql_variables = "{\"a\": 1}".into();
        let items = vec![CollectionItem::Folder {
            name: "G".into(),
            items: vec![CollectionItem::Request("Me".into(), req)],
            source_url: None,
            variables: vec![],
            auth: Default::default(),
            path: None,
            scripts: Default::default(),
            headers: vec![],
            description: String::new(),
        }];
        let json = export_postman(&items, &[0]).unwrap();
        let v: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["item"][0]["request"]["body"]["mode"], "graphql");
        let back = crate::postman::parse_postman(&json).unwrap();
        let CollectionItem::Folder { items, .. } = &back else {
            panic!("expected a folder");
        };
        let CollectionItem::Request(_, r) = &items[0] else {
            panic!("expected a request");
        };
        assert_eq!(r.body.body_type, BodyType::GraphQL);
        assert_eq!(r.body.graphql_query, "{ me { id } }");
        assert_eq!(r.body.graphql_variables, "{\"a\": 1}");
    }

    #[test]
    fn round_trips_through_the_postman_import() {
        let json = export_postman(&sample(), &[0]).unwrap();
        let back = crate::postman::parse_postman(&json).unwrap();
        let CollectionItem::Folder {
            name,
            items,
            variables,
            auth,
            description,
            ..
        } = &back
        else {
            panic!("expected a folder");
        };
        assert_eq!(name, "Shop");
        assert_eq!(description, "The shop.");
        assert_eq!(variables[0].key, "base");
        assert_eq!(auth.auth_type, AuthType::ApiKey);
        assert_eq!(auth.api_key_in, ApiKeyLocation::Query);
        let CollectionItem::Folder {
            items: users,
            variables: user_vars,
            auth: users_auth,
            ..
        } = &items[0]
        else {
            panic!("expected Users");
        };
        assert_eq!(user_vars[0].description, "Owner");
        assert_eq!(users_auth.bearer_token, "{{token}}");
        let CollectionItem::Request(_, get) = &users[0] else {
            panic!("expected a request");
        };
        let original = match &sample()[0] {
            CollectionItem::Folder { items, .. } => match &items[0] {
                CollectionItem::Folder { items, .. } => match &items[0] {
                    CollectionItem::Request(_, r) => r.clone(),
                    _ => unreachable!(),
                },
                _ => unreachable!(),
            },
            _ => unreachable!(),
        };
        assert_eq!(get.url, original.url);
        assert_eq!(get.path_params, original.path_params);
        assert_eq!(get.params, original.params);
        assert_eq!(get.description, original.description);
        assert!(!get.settings.verify_tls);
        assert!(get.settings.follow_redirects);
        assert_eq!(get.auth.auth_type, AuthType::Inherit);
        let CollectionItem::Request(_, upload) = &items[1] else {
            panic!("expected Upload");
        };
        assert_eq!(upload.body.multipart_fields[0].value, "/tmp/a.png");
        assert!(upload.body.multipart_fields[0].is_file);
        assert_eq!(upload.auth.basic_password, "{{pass}}");
    }

    #[test]
    fn a_folder_takes_what_it_inherits() {
        let json = export_postman(&sample(), &[0, 0]).unwrap();
        let v: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["info"]["name"], "Users");
        assert_eq!(v["auth"]["type"], "bearer");
        let keys: Vec<&str> = v["variable"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["key"].as_str().unwrap())
            .collect();
        assert_eq!(keys, ["base", "key", "team"]);
        assert_eq!(v["variable"][1]["value"], "", "secret values stay here");
        assert_eq!(v["variable"][1]["type"], "secret");
        assert!(export_postman(&sample(), &[0, 1]).is_none(), "a request");
    }

    #[test]
    fn only_whole_segments_become_postman_path_variables() {
        let mut req = RequestState::new(HttpMethod::GET);
        req.url =
            "https://{tenant}.example.com/{{base}}/users/{id}/reports/{date}.csv?from={day}".into();
        req.path_params = vec![
            ("tenant".into(), "acme".into()),
            ("id".into(), "7".into()),
            ("date".into(), "2026-12-01".into()),
        ];
        let url = export_url(&req);
        assert_eq!(
            url["raw"],
            "https://acme.example.com/{{base}}/users/:id/reports/2026-12-01.csv?from={day}"
        );
        assert_eq!(url["variable"], json!([{ "key": "id", "value": "7" }]));
    }
}
