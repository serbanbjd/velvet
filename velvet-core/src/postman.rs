use crate::format::parse_json_or_yaml;
use crate::models::{
    ApiKeyLocation, AuthConfig, AuthType, BodyType, ClientAuthMethod, CollectionItem, EnvVariable,
    HttpMethod, KeyValue, MultipartField, RequestBody, RequestState,
};
use serde_json::Value;

pub fn is_postman_collection(v: &Value) -> bool {
    if let Some(schema) = v["info"]["schema"].as_str() {
        return schema.contains("getpostman.com");
    }
    v["item"].is_array() && v["openapi"].is_null() && v["swagger"].is_null()
}

pub fn parse_postman(content: &str) -> Result<CollectionItem, String> {
    let v: Value = parse_json_or_yaml(content)?;

    let title = v["info"]["name"]
        .as_str()
        .unwrap_or("Imported Collection")
        .to_string();

    let items_val = v["item"]
        .as_array()
        .ok_or_else(|| "No 'item' array found in Postman collection".to_string())?;

    let items = parse_items(items_val);

    let variables = parse_variables(&v["variable"]);

    Ok(CollectionItem::Folder {
        name: title,
        items,
        source_url: None,
        variables,
        auth: parse_auth(&v["auth"]).unwrap_or_default(),
        path: None,
        scripts: Default::default(),
        headers: Vec::new(),
        description: description_text(&v["info"]["description"]),
    })
}

/// A collection's or folder's `variable` array: `[{key, value, disabled?,
/// type?}]`.
fn parse_variables(list: &Value) -> Vec<EnvVariable> {
    list.as_array()
        .map(|vars| {
            vars.iter()
                .filter_map(|var| {
                    let key = var["key"].as_str()?;
                    let value = match &var["value"] {
                        Value::String(s) => s.clone(),
                        Value::Null => String::new(),
                        other => other.to_string(),
                    };
                    let mut variable = EnvVariable::new(key, value);
                    variable.enabled = !var["disabled"].as_bool().unwrap_or(false);
                    variable.secret = var["type"].as_str() == Some("secret");
                    variable.description = description_text(&var["description"]);
                    Some(variable)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Postman `auth` object: `{type, <type>: [{key, value}]}`. `None` when
/// absent, which for a request means it inherits from its parent. Types
/// Velvet doesn't support import as no auth.
fn parse_auth(auth_val: &Value) -> Option<AuthConfig> {
    let auth_type = auth_val["type"].as_str()?;
    let field = |name: &str| -> String {
        auth_val[auth_type]
            .as_array()
            .and_then(|fields| fields.iter().find(|f| f["key"].as_str() == Some(name)))
            .and_then(|f| f["value"].as_str())
            .unwrap_or("")
            .to_string()
    };
    let mut auth = AuthConfig::default();
    match auth_type {
        "bearer" => {
            auth.auth_type = AuthType::Bearer;
            auth.bearer_token = field("token");
        }
        "basic" => {
            auth.auth_type = AuthType::Basic;
            auth.basic_username = field("username");
            auth.basic_password = field("password");
        }
        "apikey" => {
            auth.auth_type = AuthType::ApiKey;
            auth.api_key_name = field("key");
            auth.api_key_value = field("value");
            if field("in") == "query" {
                auth.api_key_in = ApiKeyLocation::Query;
            }
        }
        "oauth2"
            if matches!(
                field("grant_type").as_str(),
                "authorization_code" | "authorization_code_with_pkce"
            ) =>
        {
            auth.auth_type = AuthType::AuthorizationCode;
            auth.ac_auth_url = field("authUrl");
            auth.cc_token_url = field("accessTokenUrl");
            auth.cc_client_id = field("clientId");
            auth.cc_client_secret = field("clientSecret");
            auth.cc_scope = field("scope");
            if field("client_authentication") == "body" {
                auth.cc_client_auth = ClientAuthMethod::Body;
            }
        }
        "oauth2" if field("grant_type") == "client_credentials" => {
            auth.auth_type = AuthType::ClientCredentials;
            auth.cc_token_url = field("accessTokenUrl");
            auth.cc_client_id = field("clientId");
            auth.cc_client_secret = field("clientSecret");
            auth.cc_scope = field("scope");
            auth.cc_audience = field("audience");
            if field("client_authentication") == "body" {
                auth.cc_client_auth = ClientAuthMethod::Body;
            }
        }
        _ => {}
    }
    Some(auth)
}

fn parse_items(items: &[Value]) -> Vec<CollectionItem> {
    let mut result = Vec::new();
    for item in items {
        if let Some(sub_items) = item["item"].as_array() {
            let folder_name = item["name"].as_str().unwrap_or("Folder").to_string();
            result.push(CollectionItem::Folder {
                name: folder_name,
                items: parse_items(sub_items),
                source_url: None,
                variables: parse_variables(&item["variable"]),
                // A folder's own auth, which its requests that inherit use.
                auth: parse_auth(&item["auth"]).unwrap_or_default(),
                path: None,
                scripts: Default::default(),
                headers: Vec::new(),
                description: description_text(&item["description"]),
            });
        } else if let Some(request_val) = item.get("request") {
            let request_name = item["name"].as_str().unwrap_or("Request").to_string();
            if let Some(mut req) = parse_request(request_val, &request_name) {
                let behavior = &item["protocolProfileBehavior"];
                if let Some(follow) = behavior["followRedirects"].as_bool() {
                    req.settings.follow_redirects = follow;
                }
                if let Some(strict) = behavior["strictSSL"].as_bool() {
                    req.settings.verify_tls = strict;
                }
                result.push(CollectionItem::Request(request_name, req));
            }
        }
    }
    result
}

fn parse_request(request_val: &Value, name: &str) -> Option<RequestState> {
    let method_str = request_val["method"].as_str().unwrap_or("GET");
    let method = match method_str.to_uppercase().as_str() {
        "GET" => HttpMethod::GET,
        "POST" => HttpMethod::POST,
        "PUT" => HttpMethod::PUT,
        "DELETE" => HttpMethod::DELETE,
        "PATCH" => HttpMethod::PATCH,
        "HEAD" => HttpMethod::HEAD,
        "OPTIONS" => HttpMethod::OPTIONS,
        _ => HttpMethod::GET,
    };

    let mut req = RequestState::new(method);
    req.name = name.to_string();
    req.description = description_text(&request_val["description"]);

    let url_val = &request_val["url"];
    req.url = if let Some(s) = url_val.as_str() {
        s.to_string()
    } else if let Some(raw) = url_val["raw"].as_str() {
        raw.to_string()
    } else {
        String::new()
    };

    // Postman's `:id` path variables are Velvet's `{id}`.
    req.url = crate::bruno::path_params_to_braces(&req.url);
    let path_values: Vec<(String, String)> = url_val["variable"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let key = v["key"].as_str()?;
            Some((
                key.to_string(),
                v["value"].as_str().unwrap_or("").to_string(),
            ))
        })
        .collect();
    req.path_params = crate::models::sync_path_params(&req.url, &path_values);

    if let Some(query) = url_val["query"].as_array() {
        for q in query {
            if let Some(row) = postman_row(q) {
                req.params.push(row);
            }
        }
    }

    if let Some(headers) = request_val["header"].as_array() {
        for h in headers {
            if let Some(row) = postman_row(h) {
                req.headers.push(row);
            }
        }
    }

    if let Some(body_val) = request_val.get("body") {
        if !body_val.is_null() {
            req.body = parse_body(body_val);
        }
    }

    if let Some(auth) = parse_auth(&request_val["auth"]) {
        req.auth = auth;
    }

    Some(req)
}

/// One Postman key/value row (query, header or form field), turned-off
/// rows included. Rows with no key are skipped.
fn postman_row(row: &Value) -> Option<KeyValue> {
    let key = row["key"].as_str().unwrap_or("").to_string();
    if key.is_empty() {
        return None;
    }
    Some(KeyValue {
        key,
        value: row["value"].as_str().unwrap_or("").to_string(),
        enabled: row["disabled"].as_bool() != Some(true),
        description: description_text(&row["description"]),
    })
}

/// Postman descriptions are a string or `{ "content": ... }`.
fn description_text(value: &Value) -> String {
    value
        .as_str()
        .or_else(|| value["content"].as_str())
        .unwrap_or("")
        .to_string()
}

fn parse_body(body_val: &Value) -> RequestBody {
    let mut body = RequestBody::default();
    match body_val["mode"].as_str().unwrap_or("") {
        "raw" => {
            body.body_type = BodyType::Raw;
            body.raw_content = body_val["raw"].as_str().unwrap_or("").to_string();
        }
        "graphql" => {
            body.body_type = BodyType::GraphQL;
            let graphql = &body_val["graphql"];
            body.graphql_query = graphql["query"].as_str().unwrap_or("").to_string();
            body.graphql_variables = match &graphql["variables"] {
                Value::String(text) => text.trim().to_string(),
                Value::Null => String::new(),
                other => serde_json::to_string_pretty(other).unwrap_or_default(),
            };
        }
        "urlencoded" => {
            body.body_type = BodyType::UrlEncoded;
            if let Some(fields) = body_val["urlencoded"].as_array() {
                for f in fields {
                    if let Some(row) = postman_row(f) {
                        body.url_encoded_fields.push(row);
                    }
                }
            }
        }
        "formdata" => {
            body.body_type = BodyType::Multipart;
            if let Some(fields) = body_val["formdata"].as_array() {
                for f in fields {
                    if let Some(row) = postman_row(f) {
                        // A file field names its file in `src`.
                        let is_file = f["type"].as_str() == Some("file");
                        let value = match (is_file, f["src"].as_str()) {
                            (true, Some(src)) if row.value.is_empty() => src.to_string(),
                            _ => row.value,
                        };
                        body.multipart_fields.push(MultipartField {
                            key: row.key,
                            value,
                            is_file,
                            enabled: row.enabled,
                            description: row.description,
                        });
                    }
                }
            }
        }
        "file" => {
            body.body_type = BodyType::Binary;
        }
        _ => {}
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{BodyType, CollectionItem};

    fn sample_collection() -> &'static str {
        r#"{
          "info": {
            "name": "Test API",
            "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
          },
          "item": [
            {
              "name": "auth",
              "item": [
                {
                  "name": "Get token",
                  "request": {
                    "method": "POST",
                    "header": [
                      { "key": "Content-Type", "value": "application/json" }
                    ],
                    "body": {
                      "mode": "raw",
                      "raw": "{\"username\": \"user\", \"password\": \"pass\"}"
                    },
                    "url": {
                      "raw": "{{baseUrl}}/auth/token",
                      "host": ["{{baseUrl}}"],
                      "path": ["auth", "token"]
                    }
                  }
                }
              ]
            },
            {
              "name": "List items",
              "request": {
                "method": "GET",
                "header": [],
                "url": {
                  "raw": "{{baseUrl}}/items?page=1&size=20",
                  "host": ["{{baseUrl}}"],
                  "path": ["items"],
                  "query": [
                    { "key": "page", "value": "1" },
                    { "key": "size", "value": "20" }
                  ]
                }
              }
            }
          ]
        }"#
    }

    #[test]
    fn test_is_postman_collection() {
        let v: Value = serde_json::from_str(sample_collection()).unwrap();
        assert!(is_postman_collection(&v));
    }

    #[test]
    fn test_parse_folder_structure() {
        let result = parse_postman(sample_collection()).unwrap();
        if let CollectionItem::Folder { name, items, .. } = result {
            assert_eq!(name, "Test API");
            assert_eq!(items.len(), 2);

            if let CollectionItem::Folder { name, items, .. } = &items[0] {
                assert_eq!(name, "auth");
                assert_eq!(items.len(), 1);
                if let CollectionItem::Request(req_name, req) = &items[0] {
                    assert_eq!(req_name, "Get token");
                    assert_eq!(req.url, "{{baseUrl}}/auth/token");
                    assert_eq!(req.body.body_type, BodyType::Raw);
                    assert!(req.body.raw_content.contains("username"));
                    assert!(req.headers.iter().any(|r| r.key == "Content-Type"));
                } else {
                    panic!("expected Request");
                }
            } else {
                panic!("expected Folder 'auth'");
            }

            if let CollectionItem::Request(req_name, req) = &items[1] {
                assert_eq!(req_name, "List items");
                assert_eq!(req.url, "{{baseUrl}}/items?page=1&size=20");
                assert!(req.params.iter().any(|r| r.key == "page" && r.value == "1"));
                assert!(req
                    .params
                    .iter()
                    .any(|r| r.key == "size" && r.value == "20"));
            } else {
                panic!("expected Request 'List items'");
            }
        } else {
            panic!("expected root Folder");
        }
    }

    #[test]
    fn test_is_not_postman_openapi() {
        let openapi = r#"{"openapi": "3.0.0", "info": {"title": "Test"}}"#;
        let v: Value = serde_json::from_str(openapi).unwrap();
        assert!(!is_postman_collection(&v));
    }

    #[test]
    fn test_disabled_header_kept_off() {
        let content = r#"{
          "info": { "name": "T", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json" },
          "item": [{
            "name": "req",
            "request": {
              "method": "GET",
              "header": [
                { "key": "X-Active", "value": "yes" },
                { "key": "X-Disabled", "value": "no", "disabled": true }
              ],
              "url": { "raw": "{{baseUrl}}/test" }
            }
          }]
        }"#;
        let result = parse_postman(content).unwrap();
        if let CollectionItem::Folder { items, .. } = result {
            if let CollectionItem::Request(_, req) = &items[0] {
                assert_eq!(req.headers.len(), 2);
                assert_eq!(req.headers[0].key, "X-Active");
                assert!(!req.headers[1].enabled);
            } else {
                panic!("expected Request");
            }
        } else {
            panic!("expected Folder");
        }
    }

    #[test]
    fn imports_collection_variables() {
        let content = r#"{
          "info": {"name": "Vars", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"},
          "item": [],
          "variable": [
            {"key": "baseUrl", "value": "https://api.example.com"},
            {"key": "off", "value": 1, "disabled": true}
          ]
        }"#;
        match parse_postman(content).unwrap() {
            CollectionItem::Folder { variables, .. } => {
                assert_eq!(variables.len(), 2);
                assert_eq!(variables[0].initial_value, "https://api.example.com");
                assert_eq!(variables[1].initial_value, "1");
                assert!(!variables[1].enabled);
            }
            other => panic!("expected folder, got {:?}", other),
        }
    }

    #[test]
    fn test_authorization_code_auth() {
        let json = r#"{
            "info": {"name": "API", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"},
            "auth": {"type": "oauth2", "oauth2": [
                {"key": "grant_type", "value": "authorization_code_with_pkce"},
                {"key": "authUrl", "value": "https://id/authorize"},
                {"key": "accessTokenUrl", "value": "https://id/token"},
                {"key": "clientId", "value": "app"},
                {"key": "scope", "value": "openid"}
            ]},
            "item": []
        }"#;
        let CollectionItem::Folder { auth, .. } = parse_postman(json).unwrap() else {
            panic!("expected folder")
        };
        assert_eq!(auth.auth_type, AuthType::AuthorizationCode);
        assert_eq!(auth.ac_auth_url, "https://id/authorize");
        assert_eq!(auth.cc_token_url, "https://id/token");
        assert_eq!(auth.cc_client_id, "app");
        assert_eq!(auth.cc_scope, "openid");
    }

    #[test]
    fn test_api_key_auth() {
        let json = r#"{
            "info": {"name": "API", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"},
            "auth": {"type": "apikey", "apikey": [
                {"key": "key", "value": "api_key"},
                {"key": "value", "value": "{{key}}"},
                {"key": "in", "value": "query"}
            ]},
            "item": []
        }"#;
        let CollectionItem::Folder { auth, .. } = parse_postman(json).unwrap() else {
            panic!("expected folder")
        };
        assert_eq!(auth.auth_type, AuthType::ApiKey);
        assert_eq!(auth.api_key_name, "api_key");
        assert_eq!(auth.api_key_value, "{{key}}");
        assert_eq!(auth.api_key_in, ApiKeyLocation::Query);
    }

    #[test]
    fn test_collection_client_credentials_auth_is_inherited() {
        let json = r#"{
            "info": {"name": "API", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"},
            "auth": {"type": "oauth2", "oauth2": [
                {"key": "grant_type", "value": "client_credentials"},
                {"key": "accessTokenUrl", "value": "{{idp}}/token"},
                {"key": "clientId", "value": "id"},
                {"key": "clientSecret", "value": "secret"},
                {"key": "client_authentication", "value": "body"}
            ]},
            "item": [
                {"name": "Inherits", "request": {"method": "GET", "url": "https://x"}},
                {"name": "Open", "request": {"method": "GET", "url": "https://x", "auth": {"type": "noauth"}}}
            ]
        }"#;
        let CollectionItem::Folder { auth, items, .. } = parse_postman(json).unwrap() else {
            panic!("expected folder")
        };
        assert_eq!(auth.auth_type, AuthType::ClientCredentials);
        assert_eq!(auth.cc_token_url, "{{idp}}/token");
        assert_eq!(auth.cc_client_auth, ClientAuthMethod::Body);
        let auth_of = |i: usize| match &items[i] {
            CollectionItem::Request(_, r) => r.auth.auth_type.clone(),
            _ => panic!("expected request"),
        };
        assert_eq!(auth_of(0), AuthType::Inherit);
        assert_eq!(auth_of(1), AuthType::None);
    }

    #[test]
    fn folders_keep_their_auth() {
        let content = r#"{
          "info": { "name": "T", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json" },
          "item": [{
            "name": "Admin",
            "auth": { "type": "bearer", "bearer": [{ "key": "token", "value": "{{adminToken}}" }] },
            "item": [{ "name": "req", "request": { "method": "GET", "url": "https://x.dev" } }]
          }]
        }"#;
        let CollectionItem::Folder { items, .. } = parse_postman(content).unwrap() else {
            panic!()
        };
        let CollectionItem::Folder { auth, .. } = &items[0] else {
            panic!()
        };
        assert_eq!(auth.auth_type, AuthType::Bearer);
        assert_eq!(auth.bearer_token, "{{adminToken}}");
    }
}
